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
    preferences::Preferences,
    session::{GameState, LocalPlayer, Players, Role, SnapshotEpoch, TickHits, types::*},
    studio::{
        StudioInputs, StudioSet, VisorFeed,
        display::Level,
        heat_fx::{ContactPlane, HeatFxSet, HeatMode, HeatOwner, HeatPresentation, HeatSource},
        visor::{ConfirmedKind, ConfirmedPresentation, ViewContext, VisorSettings},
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
    epoch: Option<u64>,
    last_receipt: Option<u64>,
    pending: Option<Event>,
    recent_heat: BTreeMap<PlayerId, Load>,
}

fn capture(
    epoch: Res<SnapshotEpoch>,
    role: Res<Role>,
    time: Res<Time<Real>>,
    events: Res<ConfirmedLayerEvents>,
    hits: Res<TickHits>,
    local: Res<LocalPlayer>,
    players: Res<Players>,
    mode: Res<InputMode>,
    camera_mode: Res<CameraMode>,
    values: Res<Balancing>,
    mounts: Query<(Entity, &ToolMount), With<ModelReady>>,
    mut state: ResMut<ConfirmedState>,
) {
    if state.epoch != Some(epoch.0) {
        *state = ConfirmedState {
            epoch: Some(epoch.0),
            last_receipt: events.seq,
            ..default()
        };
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

#[derive(Default)]
struct ViewCursor {
    key: Option<(u64, Entity, DVec3, ViewContext)>,
    generation: u64,
    floor: Option<u64>,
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
        actual.pending = None;
        cursor.key = None;
        inputs.visor = None;
        inputs.heat = None;
        return;
    };
    let key = (epoch.0, camera.entity, camera.render_origin, context);
    if cursor.key != Some(key) {
        cursor.generation = cursor.generation.wrapping_add(1);
        cursor.key = Some(key);
        cursor.floor = actual.last_receipt;
        actual.pending = None;
    }
    let event = actual
        .pending
        .take()
        .filter(|_| context == ViewContext::OnFoot)
        .and_then(|e| {
            let radial = e.contact.try_normalize()?;
            let point = (e.contact - camera.render_origin).as_vec3();
            let distance = e.contact.distance(camera.absolute_position) as f32;
            (point.is_finite() && distance.is_finite()).then_some(ConfirmedPresentation {
                epoch: cursor.generation,
                sequence: e.seq,
                kind: e.kind,
                contact: point,
                radial_up: radial.as_vec3(),
                strength: e.strength,
                viewer_distance_m: distance,
            })
        });
    let enabled = context == ViewContext::OnFoot;
    inputs.visor = Some(VisorFeed {
        epoch: cursor.generation,
        receipt_floor: cursor.floor,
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
        epoch: cursor.generation,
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

pub struct StudioConfirmedFxPlugin;
impl Plugin for StudioConfirmedFxPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ConfirmedState>()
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
