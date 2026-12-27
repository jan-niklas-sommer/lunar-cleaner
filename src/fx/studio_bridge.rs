//! E191 core-owned local feeds for Studio E177/E179. Existing world hit,
//! E53/E108/E110 FX and E154 materials remain authoritative. No new net state.
use crate::{
    audio::ice_layers::{ConfirmedLayerEvents, LayerContact, LayerSet},
    balancing::{Balancing, strata::ToolFamily},
    input::{CameraMode, InputMode},
    local_presentation::LocalPresentationSet,
    models::{
        early::{ToolMount, model_spec},
        registry::ModelReady,
        wear::{HOT, WearBinding, WearOwner, WearSet},
    },
    planet::ice::IceWorld,
    preferences::Preferences,
    session::{
        GameState, LocalPlayer, Players, Role, RoundSetup, SnapshotEpoch, TickHits, types::*,
    },
    studio::{
        CameraFeed, StudioInputs, StudioSet, VisorFeed,
        display::Level,
        heat_fx::{ContactPlane, HeatFxSet, HeatMode, HeatOwner, HeatPresentation, HeatSource},
        visor::{
            ConfirmedKind, ConfirmedPresentation, ViewContext, VisorSettings, VisorSystems,
            VisorWorldAnchor,
        },
    },
    world_origin::AbsolutePosition,
};
use bevy::{math::DVec3, prelude::*};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ConfirmedUse {
    Breath,
    Burner,
    Impact,
    Other,
}

/// Reject mixed/unknown hit families in a cause. E110's positive volume
/// contact and the HOST's actual emitted thermal family must both agree.
/// Protocol 5 does not send ThermalHit (or a field-wide raw TickHits stream);
/// guessing the guest's receipt family from a later selected tool is wrong.
fn confirmed_use(hits: &[SurfaceHit], cause: Cause) -> Option<ConfirmedUse> {
    let mut matched = None;
    for hit in hits.iter().filter(|h| h.cause == cause) {
        let thermal = hit.thermal?;
        if thermal.energy_uj == 0 {
            return None;
        }
        let kind = match thermal.family {
            ToolFamily::Breath => ConfirmedUse::Breath,
            ToolFamily::Flame => ConfirmedUse::Burner,
            ToolFamily::Lava if matches!(hit.shape, HitShape::Lane { .. }) => ConfirmedUse::Burner,
            ToolFamily::Lava | ToolFamily::Plasma
                if hit.max_area_m2.is_none() && matches!(hit.shape, HitShape::Disc { .. }) =>
            {
                ConfirmedUse::Impact
            }
            _ => ConfirmedUse::Other,
        };
        if matched.is_some_and(|previous| previous != (thermal.family, kind)) {
            return None;
        }
        matched = Some((thermal.family, kind));
    }
    matched.map(|(_, kind)| kind)
}
fn positive_contact(c: &LayerContact) -> bool {
    c.position.is_finite()
        && c.position.length_squared() > 0.
        && c.direct_m3.is_finite()
        && c.direct_m3 > 0.
        && c.patch_m3.is_finite()
        && c.patch_m3 > 0.
        && c.patch_m3 <= c.direct_m3 + 1e-8
}
fn strength(kind: ConfirmedUse, amount: f64) -> f32 {
    // Artistic normalization only, never a heat or currency value.
    let reference = match kind {
        ConfirmedUse::Breath => 0.00015,
        ConfirmedUse::Burner => 0.015,
        ConfirmedUse::Impact => 0.25,
        ConfirmedUse::Other => return 0.,
    };
    (amount / reference).sqrt().clamp(0.0, 1.0) as f32
}
#[derive(Clone, Copy)]
struct Event {
    seq: u64,
    kind: ConfirmedKind,
    contact: DVec3,
    strength: f32,
}
#[derive(Clone, Copy)]
struct Load {
    mount: Entity,
    at: f64,
    seq: u64,
}
#[derive(Resource, Default)]
struct ConfirmedState {
    // Core RoundSetup is a real local session boundary; SnapshotEpoch also
    // advances on same-round resnapshots, so it is NOT the visor receipt
    // generation. A different camera/origin is not another round either.
    round_generation: u64,
    snapshot_epoch: Option<u64>,
    last_receipt: Option<u64>,
    pending: Option<Event>,
    recent_heat: BTreeMap<PlayerId, Load>,
}
impl ConfirmedState {
    fn new_round(&mut self, snapshot: u64) {
        *self = Self {
            round_generation: self.round_generation.wrapping_add(1),
            snapshot_epoch: Some(snapshot),
            ..default()
        };
    }

    /// Keep a same-round high-water floor even across actual received
    /// snapshots. A snapshot may restore transient confirmed contacts; do
    /// not submit them as new visuals. The floor is read from accepted
    /// volume accounting and E110's validated current confirmation.
    fn observe_snapshot(
        &mut self,
        snapshot: u64,
        accounting_floor: Option<u64>,
        validated_floor: Option<u64>,
    ) -> bool {
        if self.snapshot_epoch == Some(snapshot) {
            return false;
        }
        self.snapshot_epoch = Some(snapshot);
        self.last_receipt = self.last_receipt.max(accounting_floor).max(validated_floor);
        self.pending = None;
        self.recent_heat.clear();
        true
    }
}
fn begin_round(epoch: Res<SnapshotEpoch>, mut state: ResMut<ConfirmedState>) {
    state.new_round(epoch.0);
}

fn capture(
    epoch: Res<SnapshotEpoch>,
    role: Res<Role>,
    time: Res<Time<Real>>,
    events: Res<ConfirmedLayerEvents>,
    ice: Res<IceWorld>,
    hits: Res<TickHits>,
    local: Res<LocalPlayer>,
    players: Res<Players>,
    mode: Res<InputMode>,
    camera_mode: Res<CameraMode>,
    values: Res<Balancing>,
    mounts: Query<(Entity, &ToolMount), With<ModelReady>>,
    mut state: ResMut<ConfirmedState>,
) {
    let accounting_floor = ice.volume().and_then(|v| v.accounting.last_seq());
    if state.observe_snapshot(epoch.0, accounting_floor, events.seq) {
        return;
    }
    let Some(seq) = events.seq else { return };
    if state.last_receipt.is_some_and(|old| seq <= old) {
        return;
    }
    state.last_receipt = Some(seq);
    if *role == Role::Guest {
        return;
    } // family absent; existing remote E110 stays active
    let Some(me) = players.get(local.0).filter(|p| p.connected) else {
        return;
    };
    let on_foot =
        *mode == InputMode::Play && *camera_mode == CameraMode::Walk && me.vehicle.is_none();
    let eye = me.pose.pos + me.pose.pos.normalize_or_zero() * values.bewegung.augenhoehe_m;
    let mut best: Option<(f32, Event)> = None;
    for c in events.contacts.iter().filter(|c| positive_contact(c)) {
        let Cause::Player(owner) = c.cause else {
            continue;
        };
        let Some(kind) = confirmed_use(&hits.0, c.cause) else {
            continue;
        };
        if kind == ConfirmedUse::Burner {
            // HOT supplements only the actual still-mounted device which
            // supplied a confirmed direct receipt, never an old projectile.
            if let Some(p) = players
                .get(owner)
                .filter(|p| p.connected && p.vehicle.is_none() && p.using_tool)
            {
                for (root, mount) in &mounts {
                    if mount.player == owner && mount.key == p.tool {
                        state.recent_heat.insert(
                            owner,
                            Load {
                                mount: root,
                                at: time.elapsed_secs_f64(),
                                seq,
                            },
                        );
                        break;
                    }
                }
            }
        }
        if !on_foot {
            continue;
        }
        let distance = c.position.distance(eye);
        let s = strength(kind, c.direct_m3);
        let (kind, priority) = match kind {
            ConfirmedUse::Breath if owner == local.0 && distance <= 3. => {
                (ConfirmedKind::Breath, 2.0)
            }
            ConfirmedUse::Burner if owner == local.0 => (ConfirmedKind::Burner, 1.0),
            ConfirmedUse::Impact if distance <= 4. => (ConfirmedKind::NearbyExplosion, 3.0),
            _ => continue,
        };
        let rank = priority + s;
        if best.as_ref().is_none_or(|(old, _)| rank > *old) {
            best = Some((
                rank,
                Event {
                    seq,
                    kind,
                    contact: c.position,
                    strength: s,
                },
            ));
        }
    }
    if let Some((_, event)) = best {
        // At most one fresh confirmed presentation per Update; no queued
        // replay if multiple fixed ticks or receipts were coalesced.
        state.pending = Some(event);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct VisorContextKey {
    snapshot: u64,
    camera: Entity,
    context: ViewContext,
}

#[derive(Default)]
struct ViewCursor {
    visor_round: Option<u64>,
    visor_key: Option<VisorContextKey>,
    visor_floor: Option<u64>,
    // Existing E179 heat lifecycle remains independent of E233's stable
    // receipt epoch, so no incidental change to its material behaviour.
    heat_key: Option<(u64, Entity, DVec3, ViewContext)>,
    heat_generation: u64,
}
impl ViewCursor {
    /// Origin is deliberately absent. A floating-origin shift only changes
    /// the contact's presentation coordinates, never the visual lifetime,
    /// round generation, or pending fresh receipt.
    fn transition(&mut self, actual: &mut ConfirmedState, next: Option<VisorContextKey>) -> bool {
        if self.visor_round != Some(actual.round_generation) {
            self.visor_round = Some(actual.round_generation);
            self.visor_key = None;
            self.visor_floor = None;
        }
        if self.visor_key == next {
            return false;
        }
        let previous = self.visor_key;
        self.visor_key = next;
        self.visor_floor = self.visor_floor.max(actual.last_receipt);
        actual.pending = None;
        // A replaced camera or accepted snapshot in this same round can
        // invalidate the view. Drop the feed for one Update (not its epoch)
        // so Studio E233 reattaches with the same monotone receipt floor.
        previous
            .zip(next)
            .is_some_and(|(old, new)| old.snapshot != new.snapshot || old.camera != new.camera)
    }

    fn take_visor(&mut self, actual: &mut ConfirmedState) -> (Option<u64>, Option<Event>) {
        // Doti's receipt_floor must describe consumption BEFORE the event
        // submitted in this frame, never that same event's sequence.
        let prior = self.visor_floor;
        let event = actual
            .pending
            .take()
            .filter(|e| prior.is_none_or(|old| e.seq > old));
        self.visor_floor = prior.max(actual.last_receipt);
        (prior, event)
    }
}
fn presentation(event: Event, camera: CameraFeed, round: u64) -> Option<ConfirmedPresentation> {
    let radial = event.contact.try_normalize()?;
    let point = (event.contact - camera.render_origin).as_vec3();
    let distance = event.contact.distance(camera.absolute_position) as f32;
    (point.is_finite() && distance.is_finite()).then_some(ConfirmedPresentation {
        epoch: round,
        sequence: event.seq,
        kind: event.kind,
        contact: point,
        radial_up: radial.as_vec3(),
        strength: event.strength,
        viewer_distance_m: distance,
    })
}

fn view_context(
    playing: bool,
    mode: InputMode,
    camera_mode: CameraMode,
    connected: bool,
    vehicle: bool,
) -> ViewContext {
    if !playing || mode != InputMode::Play || !connected || camera_mode == CameraMode::Fly {
        ViewContext::Menu
    } else if vehicle || camera_mode != CameraMode::Walk {
        ViewContext::Vehicle
    } else {
        ViewContext::OnFoot
    }
}
/// Same logical player slot + non-reused mounted entity generation across
/// both E179 input and E154's fresh packed baseline.
pub(crate) fn heat_owner(owner: WearOwner) -> Option<HeatOwner> {
    if let WearOwner::Tool(root, player) = owner {
        Some(HeatOwner {
            source: u64::from(player.0),
            device: root.to_bits(),
        })
    } else {
        None
    }
}
fn feed(
    epoch: Res<SnapshotEpoch>,
    time: Res<Time<Real>>,
    game: Res<State<GameState>>,
    mode: Res<InputMode>,
    cam_mode: Res<CameraMode>,
    local: Res<LocalPlayer>,
    players: Res<Players>,
    prefs: Res<Preferences>,
    mounts: Query<
        (
            Entity,
            &ToolMount,
            &AbsolutePosition,
            &Transform,
            &Visibility,
        ),
        With<ModelReady>,
    >,
    bindings: Query<&WearBinding>,
    mut actual: ResMut<ConfirmedState>,
    mut cursor: Local<ViewCursor>,
    mut inputs: ResMut<StudioInputs>,
) {
    let me = players.get(local.0);
    let context = view_context(
        *game.get() == GameState::Playing,
        *mode,
        *cam_mode,
        me.is_some_and(|p| p.connected),
        me.is_some_and(|p| p.vehicle.is_some()),
    );
    let Some(camera) = inputs.camera.filter(|c| c.valid()) else {
        cursor.transition(&mut actual, None);
        actual.pending = None;
        cursor.visor_floor = cursor.visor_floor.max(actual.last_receipt);
        cursor.heat_key = None;
        inputs.visor = None;
        inputs.heat = None;
        return;
    };
    let drop_view = cursor.transition(
        &mut actual,
        Some(VisorContextKey {
            snapshot: epoch.0,
            camera: camera.entity,
            context,
        }),
    );
    let heat_key = (epoch.0, camera.entity, camera.render_origin, context);
    if cursor.heat_key != Some(heat_key) {
        cursor.heat_generation = cursor.heat_generation.wrapping_add(1);
        cursor.heat_key = Some(heat_key);
    }
    let (receipt_floor, fresh) = cursor.take_visor(&mut actual);
    let enabled = context == ViewContext::OnFoot;
    let event = fresh
        .filter(|_| enabled && !drop_view)
        .and_then(|e| presentation(e, camera, actual.round_generation));
    inputs.visor = (!drop_view).then_some(VisorFeed {
        epoch: actual.round_generation,
        receipt_floor,
        context,
        event,
        settings: VisorSettings {
            frost: enabled && prefs.visor_frost,
            residue: enabled && prefs.visor_residue,
            // The camera owner must explicitly apply a separate optical
            // copy. Until then avoid an unobserved roll request.
            camera_reaction: false,
            reduced_motion: prefs.reduced_motion,
            frost_corner: false, // existing upper-right heater / diagnostics
        },
    });

    let heat_mode = if context != ViewContext::OnFoot || prefs.graphics.particles == Level::Off {
        HeatMode::Off
    } else if prefs.reduced_motion || prefs.graphics.particles == Level::Low {
        HeatMode::Reduced
    } else {
        HeatMode::Full
    };
    let semantic: BTreeSet<_> = bindings
        .iter()
        .filter_map(|b| (b.flags & HOT != 0).then(|| heat_owner(b.owner)).flatten())
        .collect();
    let mut sources = Vec::new();
    if heat_mode != HeatMode::Off && *game.get() == GameState::Playing {
        for (root, mount, position, transform, vis) in &mounts {
            let Some(p) = players
                .get(mount.player)
                .filter(|p| p.connected && p.vehicle.is_none() && p.tool == mount.key)
            else {
                continue;
            };
            if *vis == Visibility::Hidden {
                continue;
            }
            let owner = heat_owner(WearOwner::Tool(root, mount.player)).unwrap();
            if !semantic.contains(&owner) {
                continue;
            }
            let Some(outlet) = model_spec(&mount.key).and_then(|m| m.outlets[0]) else {
                continue;
            };
            let anchor = ContactPlane {
                point: position.0 + (transform.rotation * outlet).as_dvec3(),
                normal: transform.rotation * Vec3::NEG_Z,
            };
            let heat = actual.recent_heat.get(&p.id).filter(|s| s.mount == root);
            let load =
                if p.using_tool && heat.is_some_and(|s| time.elapsed_secs_f64() - s.at <= 0.16) {
                    1.0
                } else {
                    0.0
                };
            sources.push(HeatSource {
                owner,
                serial_floor: heat.map_or(0, |h| h.seq),
                metal_anchor: Some(anchor),
                load,
                cooling: 0.0, // no authoritative weather/cooling feed yet
                // Our actual heat contacts are ICE, not metal. E53's
                // existing Firestock sparks and E110 ice particles retain
                // ownership. No fabricated metal event or duplicate light.
                contact: None,
                open_light: false,
            });
        }
    }
    sources.sort_by_key(|s| s.owner);
    sources.truncate(crate::studio::heat_fx::MAX_OWNERS);
    inputs.heat = Some(HeatPresentation {
        epoch: cursor.heat_generation,
        mode: heat_mode,
        reduce_flashes: prefs.reduce_flash,
        visual_dt_s: time.delta_secs(),
        render_origin: camera.render_origin,
        camera_absolute: camera.absolute_position,
        camera_right_world: *camera.authoritative.right(),
        sources,
        ..default()
    });
}

// E233 exposes the actual unparented residue roots' body-space positions.
// Mirror them into the EXISTING WorldOriginPlugin, after Studio Draw and
// before PostUpdate recenter/Transform propagation in this same frame.
// Invisible warmup roots are only position mirrors, not new contacts.
fn bind_visor_anchors(
    mut commands: Commands,
    mut roots: Query<(Entity, &VisorWorldAnchor, Option<&mut AbsolutePosition>)>,
) {
    for (entity, anchor, absolute) in &mut roots {
        if !anchor.0.is_finite() {
            continue;
        }
        if let Some(mut absolute) = absolute {
            if absolute.0 != anchor.0 {
                absolute.0 = anchor.0;
            }
        } else {
            commands.entity(entity).insert(AbsolutePosition(anchor.0));
        }
    }
}

pub struct StudioConfirmedFxPlugin;
impl Plugin for StudioConfirmedFxPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ConfirmedState>()
            .add_systems(RoundSetup, begin_round)
            .add_systems(
                FixedUpdate,
                capture
                    .in_set(LayerSet::Feedback)
                    .run_if(in_state(GameState::Playing)),
            )
            .add_systems(
                Update,
                feed.after(LocalPresentationSet::Feed)
                    .before(StudioSet::ApplyInputs),
            )
            .add_systems(Update, bind_visor_anchors.after(VisorSystems::Draw))
            .configure_sets(PostUpdate, HeatFxSet::Advance.before(WearSet));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::thermal::ThermalHit;
    fn hit(family: Option<ToolFamily>) -> SurfaceHit {
        SurfaceHit {
            cause: Cause::Player(PlayerId::HOST),
            shape: HitShape::Disc {
                center: DVec3::Y,
                radius_m: 0.1,
            },
            max_area_m2: None,
            thermal: family.map(|family| ThermalHit {
                family,
                energy_uj: 1,
            }),
        }
    }
    #[test]
    fn only_actual_unambiguous_heat_family_classifies_confirmation() {
        let cause = Cause::Player(PlayerId::HOST);
        assert_eq!(
            confirmed_use(&[hit(Some(ToolFamily::Breath))], cause),
            Some(ConfirmedUse::Breath)
        );
        assert_eq!(
            confirmed_use(&[hit(Some(ToolFamily::Flame))], cause),
            Some(ConfirmedUse::Burner)
        );
        assert_eq!(
            confirmed_use(&[hit(Some(ToolFamily::Plasma))], cause),
            Some(ConfirmedUse::Impact)
        );
        assert_eq!(confirmed_use(&[hit(None)], cause), None); // protocol lacks thermal
        assert_eq!(
            confirmed_use(
                &[hit(Some(ToolFamily::Breath)), hit(Some(ToolFamily::Plasma))],
                cause
            ),
            None
        );
        assert_eq!(confirmed_use(&[], cause), None);
    }
    fn confirmed(seq: u64, contact: DVec3) -> Event {
        Event {
            seq,
            contact,
            kind: ConfirmedKind::Breath,
            strength: 0.7,
        }
    }
    #[test]
    fn e233_same_round_rebase_keeps_pending_and_previous_receipt_floor() {
        let mut actual = ConfirmedState::default();
        actual.new_round(10);
        let mut cursor = ViewCursor::default();
        let mut ecs = World::new();
        let entity = ecs.spawn_empty().id();
        let view = VisorContextKey {
            snapshot: 10,
            camera: entity,
            context: ViewContext::OnFoot,
        };
        assert!(!cursor.transition(&mut actual, Some(view)));
        actual.last_receipt = Some(7);
        let body = DVec3::new(1_002., 2., -1.);
        actual.pending = Some(confirmed(7, body));
        let old_origin = DVec3::ZERO;
        let new_origin = DVec3::new(1_000.1, 0., 0.);
        let old = CameraFeed {
            entity,
            authoritative: Transform::from_translation(Vec3::new(1000.1, 0., 0.)),
            absolute_position: DVec3::new(1_000.1, 0., 0.),
            render_origin: old_origin,
        };
        let new = CameraFeed {
            authoritative: Transform::default(),
            render_origin: new_origin,
            ..old
        };
        // Same actual camera/context/round; origin not in reset identity.
        assert!(!cursor.transition(&mut actual, Some(view)));
        let (floor, fresh) = cursor.take_visor(&mut actual);
        assert_eq!(floor, None);
        let first = presentation(fresh.unwrap(), old, actual.round_generation).unwrap();
        let crossing = presentation(confirmed(7, body), new, actual.round_generation).unwrap();
        assert_eq!(first.epoch, crossing.epoch);
        assert_eq!(first.sequence, crossing.sequence);
        assert!(
            (old_origin + first.contact.as_dvec3() - new_origin - crossing.contact.as_dvec3())
                .length()
                < 1e-5
        );
        assert_eq!(first.viewer_distance_m, crossing.viewer_distance_m);
        actual.pending = Some(confirmed(7, body)); // stale local duplicate
        let (floor, fresh) = cursor.take_visor(&mut actual);
        assert_eq!(floor, Some(7));
        assert!(fresh.is_none());
        actual.last_receipt = Some(8);
        actual.pending = Some(confirmed(8, body));
        let (floor, fresh) = cursor.take_visor(&mut actual);
        assert_eq!(floor, Some(7)); // NOT the simultaneous seq 8
        assert_eq!(fresh.unwrap().seq, 8);
    }

    #[test]
    fn e233_snapshot_and_camera_reattach_keep_epoch_and_high_water_new_round_restarts() {
        let mut actual = ConfirmedState::default();
        actual.new_round(4);
        let round = actual.round_generation;
        let mut cursor = ViewCursor::default();
        let mut ecs = World::new();
        let camera = ecs.spawn_empty().id();
        let mut key = VisorContextKey {
            snapshot: 4,
            camera,
            context: ViewContext::OnFoot,
        };
        cursor.transition(&mut actual, Some(key));
        actual.last_receipt = Some(12);
        actual.pending = Some(confirmed(12, DVec3::Y));
        assert_eq!(cursor.take_visor(&mut actual).1.unwrap().seq, 12);
        assert!(actual.observe_snapshot(5, Some(9), None)); // old same-round snapshot
        assert_eq!(actual.last_receipt, Some(12));
        assert_eq!(actual.round_generation, round);
        key.snapshot = 5;
        assert!(cursor.transition(&mut actual, Some(key))); // drop view without new epoch
        assert_eq!(cursor.visor_floor, Some(12));
        assert!(cursor.take_visor(&mut actual).1.is_none());
        assert!(!cursor.transition(&mut actual, None)); // detached camera
        actual.last_receipt = Some(13);
        actual.pending = Some(confirmed(13, DVec3::Y));
        assert!(!cursor.transition(&mut actual, Some(key))); // no replay on return
        assert!(cursor.take_visor(&mut actual).1.is_none());
        assert_eq!(cursor.visor_floor, Some(13));
        actual.last_receipt = Some(14);
        actual.pending = Some(confirmed(14, DVec3::Y));
        let (prior, fresh) = cursor.take_visor(&mut actual);
        assert_eq!(prior, Some(13));
        assert_eq!(fresh.unwrap().seq, 14);
        assert!(!cursor.transition(
            &mut actual,
            Some(VisorContextKey {
                context: ViewContext::Menu,
                ..key
            })
        ));
        assert_eq!(actual.round_generation, round);
        // Actual new RoundSetup is a new round even with the same seed.
        actual.new_round(6);
        assert_ne!(actual.round_generation, round);
        key.snapshot = 6;
        cursor.transition(&mut actual, Some(key));
        assert_eq!(cursor.visor_floor, None);
        actual.last_receipt = Some(1);
        actual.pending = Some(confirmed(1, DVec3::Y));
        assert_eq!(cursor.take_visor(&mut actual).1.unwrap().seq, 1);
    }

    #[test]
    fn e233_absolute_anchor_follows_actual_world_origin_in_the_crossing_frame() {
        use crate::world_origin::{MainCamera, WorldOrigin, WorldOriginPlugin, render_translation};
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins(WorldOriginPlugin)
            .add_systems(Update, bind_visor_anchors);
        let camera = app
            .world_mut()
            .spawn((MainCamera, Transform::from_xyz(1000.1, 0., 0.)))
            .id();
        let anchor = DVec3::new(1000.7, 2., -1.);
        let entity = app
            .world_mut()
            .spawn((
                VisorWorldAnchor(anchor),
                Transform::from_translation(anchor.as_vec3()),
            ))
            .id();
        app.update();
        let world = app.world();
        let origin = world.resource::<WorldOrigin>().0;
        assert!(origin.length() > 1000.);
        assert_eq!(
            world.get::<Transform>(camera).unwrap().translation,
            Vec3::ZERO
        );
        assert_eq!(world.get::<AbsolutePosition>(entity).unwrap().0, anchor);
        assert_eq!(
            world.get::<Transform>(entity).unwrap().translation,
            render_translation(anchor, origin)
        );
        let revised = anchor + DVec3::new(0.01, 0.02, 0.03);
        app.world_mut()
            .get_mut::<VisorWorldAnchor>(entity)
            .unwrap()
            .0 = revised;
        app.update();
        assert_eq!(
            app.world().get::<AbsolutePosition>(entity).unwrap().0,
            revised
        );
        assert_eq!(
            app.world().get::<Transform>(entity).unwrap().translation,
            render_translation(revised, origin)
        );
    }
    #[test]
    fn modal_vehicle_and_fly_are_not_on_foot_visor() {
        assert_eq!(
            view_context(true, InputMode::Menu, CameraMode::Walk, true, false),
            ViewContext::Menu
        );
        assert_eq!(
            view_context(true, InputMode::Play, CameraMode::Fly, true, false),
            ViewContext::Menu
        );
        assert_eq!(
            view_context(true, InputMode::Play, CameraMode::Walk, true, true),
            ViewContext::Vehicle
        );
        assert_eq!(
            view_context(true, InputMode::Play, CameraMode::Walk, false, false),
            ViewContext::Menu
        );
        assert_eq!(
            view_context(true, InputMode::Play, CameraMode::Walk, true, false),
            ViewContext::OnFoot
        );
    }
}
