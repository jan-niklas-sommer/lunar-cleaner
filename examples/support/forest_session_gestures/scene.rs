//! Read the same accepted foot, camera, triangle and frost data as native play.
//! No caller can provide coordinates, select a different player or write thaw.
use super::*;
use crate::global_session_controls::{SessionHud, SessionPhase};
use crate::preview_aim::{AimRay, SceneKind};
use crate::preview_scene_contact::SceneContactTag;
use authority::{Hit, Scene, Standing};

pub(super) fn identity(
    play: &NativeSessionPlay,
    hud: &SessionHud,
) -> Option<(SessionBinding, Actor)> {
    if play.bridge.local_split_selected()
        || play.bridge.fault().is_some()
        || play.controls.fault().is_some()
    {
        return None;
    }
    let actor = match (hud.role, hud.phase) {
        (SessionRole::Host, SessionPhase::HostConnected) => Actor::Host,
        (SessionRole::Guest, SessionPhase::GuestReady | SessionPhase::GuestConnecting) => {
            Actor::Guest
        }
        _ => return None,
    };
    // Only the extended owner negotiates the shared WorldTime. Leave
    // classic previews and the local split-screen route completely alone.
    let world = play.bridge.extended_world_identity()?;
    if play.bridge.network_world()? != world {
        return None;
    }
    let binding = SessionBinding::new(world, preview_coop::GUEST_PEER, hud.guest_session?).ok()?;
    Some((binding, actor))
}

pub(super) fn on_foot(w: &World, play: &NativeSessionPlay) -> bool {
    !play.shop
        && !play.fatal_visual
        && play.snow_ready
        && play.history_ready
        && w.get_resource::<NativeVisualSession>()
            .is_some_and(|v| v.active)
        && w.get_resource::<Pilot>().is_some_and(|p| p.captured)
        && w.get_resource::<fleet::Fleet>().is_none_or(|f| !f.seated())
        && w.get_resource::<cozy_menu::FieldState>()
            .is_none_or(|s| s.is_hidden())
        && w.get_resource::<native_interface::NativeMapFrame>()
            .is_some_and(|map| !map.blocks_input())
}

pub(super) fn input(play: &NativeSessionPlay) -> (bool, bool) {
    let Some((frame, _)) = play.queued.as_ref() else {
        return (false, false);
    };
    let local = &frame.local;
    let enabled = !frame.simulation_paused
        && local.controls_enabled
        && !local.shop_open
        && local.shop.is_none()
        && !play.door_offer
        && !play.jetpack_held
        && !local.heat_held;
    let m = &local.movement;
    let still = m.forward == 0.
        && m.right == 0.
        && !m.crouch
        && !m.jump_pressed
        && !m.sprint
        && m.yaw_rad == 0.
        && m.pitch_rad == 0.;
    (enabled, enabled && still)
}

pub(super) fn people(
    w: &World,
    play: &NativeSessionPlay,
    hud: &SessionHud,
    binding: SessionBinding,
    me: Actor,
) -> [Option<Standing>; 2] {
    let person = |pose: Option<WireBodyPose>, free_hands| {
        let p = pose?;
        if !p.grounded || p.crouched || native_swim::occupied_hands(w, &p) {
            return None;
        }
        let foot = DVec3::from_array(p.foot_body);
        let up = foot.try_normalize()?;
        let heading = DVec3::from_array(p.heading)
            .reject_from_normalized(up)
            .try_normalize()?;
        Some(Standing {
            body: motion::Body { foot, heading },
            free_hands,
        })
    };
    match me {
        Actor::Host => {
            let own = play
                .bridge
                .economy()
                .is_some_and(|e| e.selected_index() == 0);
            let peer = hud
                .authoritative_remote_pose
                .as_ref()
                .filter(|p| p.binding == binding && p.simulated_tick.is_some())
                .map(global_coop_adapter::body_pose_from_peer)
                .filter(|p| Some(*p) == hud.confirmed_remote_pose);
            // Same rule as the existing guest heat route. Before a catalogue
            // is negotiated the only possible idle tool is Hauch.
            let free = play
                .bridge
                .host_guest_equipment(binding)
                .is_none_or(|e| e.index == 0);
            [person(hud.confirmed_local_pose, own), person(peer, free)]
        }
        Actor::Guest => {
            let own = play.bridge.guest_equipment_pending().is_none()
                && (play.controls.guest_idle_tool(&play.bridge).is_some()
                    || play
                        .controls
                        .guest_equipment_read(&play.bridge)
                        .is_some_and(|e| e.snapshot.equipped.index == 0));
            // V13 encodes Hauch (and unavailable) as *no prop*. Its actual
            // equipment indices begin at 1. Only a drawn tool vetoes the
            // preview. The Host still checks the exact selected index and
            // body at request, on acceptance and throughout playback.
            let free = play
                .bridge
                .remote_host_tool_stamp()
                .is_none_or(|(b, s)| b == binding && s.equipment().is_none());
            [
                person(hud.confirmed_remote_pose, free),
                person(hud.confirmed_local_pose, own),
            ]
        }
    }
}

// A moving or newly visible obstacle invalidates the accepted line of
// sight. Check the same tagged meshes the picking system uses. A static
// scene needs no further triangle walks during the duet.
pub(super) type ChangedObstacles = Query<
    'static,
    'static,
    &'static SceneContactTag,
    (
        With<Mesh3d>,
        Or<(
            Changed<GlobalTransform>,
            Changed<InheritedVisibility>,
            Changed<SceneContactTag>,
            Changed<Mesh3d>,
            bevy::asset::asset_changed::AssetChanged<Mesh3d>,
        )>,
    ),
>;

pub(super) struct Contacts<'a> {
    pub world: &'a World,
    pub play: &'a NativeSessionPlay,
    pub query: &'a mut ContactState,
    pub reach: f64,
}

impl Contacts<'_> {
    pub(super) fn obstacles_changed(&mut self) -> bool {
        self.query.get(self.world).map_or(true, |(_, changed)| {
            changed.iter().any(|tag| *tag != SceneContactTag::Ignore)
        })
    }

    fn trace(&mut self, origin: DVec3, forward: DVec3, reach: f64) -> Option<Option<Hit>> {
        let frame = self.world.get_resource::<Pilot>()?.frame;
        let view = self.world.get_resource::<WorldView>()?;
        let surface = self.play.bridge.surface()?;
        if !self
            .world
            .get_resource::<GlobalStreamRender>()?
            .observers_ready()
            || view.center != Some(self.world.get_resource::<Pilot>()?.dir)
            || self.play.object_scene_frame != Some(frame)
            || self.play.object_stamp
                != Some(
                    self.play
                        .bridge
                        .confirmed_object_read()?
                        .presentation_stamp()?,
                )
        {
            return None;
        }
        let aim = AimRay::new(
            frame.body_to_local(origin).as_vec3(),
            frame.vector_to_local(forward).as_vec3(),
            reach as f32,
        )?;
        let hit = self
            .query
            .get(self.world)
            .ok()?
            .0
            .collect(aim)
            .ok()?
            .into_iter()
            .min_by(|a, b| a.distance_m.total_cmp(&b.distance_m));
        let ground = crate::global_heat::first_ground_contact(
            &view.terrain,
            surface,
            SNOW_M,
            origin,
            forward,
            reach,
            hit.map(|h| f64::from(h.distance_m)),
        );
        if let Some(g) = ground {
            return Some(Some(Hit {
                point: g.point,
                snow: surface.frost_at(g.direction)? > 0,
                ground: true,
            }));
        }
        Some(hit.map(|h| Hit {
            point: origin + forward * f64::from(h.distance_m),
            snow: matches!(h.kind, SceneKind::SnowSurface(_)),
            ground: false,
        }))
    }
}

impl Scene for Contacts<'_> {
    fn target(&mut self, actor: Actor) -> Option<Hit> {
        let camera = match actor {
            Actor::Host => self.play.controls.presentation_camera(&self.play.bridge)?,
            Actor::Guest => {
                let hud = self.play.controls.hud(&self.play.bridge).ok()?;
                let local = DVec3::from_array(hud.confirmed_local_pose?.foot_body);
                let peer = DVec3::from_array(hud.confirmed_remote_pose?.foot_body);
                if !crate::global_session_controls::hd_peer_near(
                    local,
                    peer,
                    self.play.bridge.surface()?.radius_m(),
                ) {
                    return None;
                }
                self.play
                    .controls
                    .gesture_camera(hud.authoritative_remote_pose?)?
            }
        };
        self.trace(camera.origin_body, camera.forward, self.reach)?
    }

    fn clear(&mut self, from: DVec3, to: DVec3) -> bool {
        let delta = to - from;
        delta
            .try_normalize()
            .is_some_and(|dir| matches!(self.trace(from, dir, delta.length()), Some(None)))
    }
}
