//! E74: physical instrument faces on the E47 model roots. Every signal uses
//! replicated supply state (not the colour of a HUD hint or expected yield).
use super::registry::ModelSlot;
use crate::{
    balancing::Balancing,
    palette,
    session::{
        GameState,
        types::{BuildKind, BuildingId},
    },
    supply::{
        gas::{GasFlow, GasNetwork},
        placement::{BuildMode, Buildings},
        solar::{PowerNetwork, SolarFlow},
    },
};
use bevy::{light::NotShadowCaster, prelude::*};

pub fn building_slot(mode: BuildMode) -> Option<ModelSlot> {
    Some(match mode {
        BuildMode::Off => return None,
        BuildMode::Gasanschluss => ModelSlot::new("gasanschluss", "models/supply/gasanschluss.glb")
            .with_lod("models/supply/gasanschluss_lod1.glb", 35.)
            .with_lod("models/supply/gasanschluss_lod2.glb", 100.),
        BuildMode::Pipeline => ModelSlot::new("pipeline", "models/supply/pipeline.glb")
            .with_lod("models/supply/pipeline_lod1.glb", 22.)
            .with_lod("models/supply/pipeline_lod2.glb", 65.),
        BuildMode::Solarzelle => ModelSlot::new("solarzelle", "models/supply/solarzelle.glb")
            .with_lod("models/supply/solarzelle_lod1.glb", 35.)
            .with_lod("models/supply/solarzelle_lod2.glb", 100.),
        BuildMode::Speicher => ModelSlot::new("speicher", "models/supply/speicher.glb")
            .with_lod("models/supply/speicher_lod1.glb", 35.)
            .with_lod("models/supply/speicher_lod2.glb", 100.),
    })
}
pub fn pipe_slot(coupling: bool) -> ModelSlot {
    if coupling {
        ModelSlot::new("rohr_muffe", "models/supply/coupling.glb")
            .with_lod("models/supply/coupling_lod1.glb", 18.)
            .with_lod("models/supply/coupling_lod2.glb", 50.)
    } else {
        ModelSlot::new("rohr_segment", "models/supply/pipe.glb")
            .with_lod("models/supply/pipe_lod1.glb", 18.)
            .with_lod("models/supply/pipe_lod2.glb", 50.)
    }
}
pub fn pipe_support_slot() -> ModelSlot {
    ModelSlot::new("rohr_auflager", "models/supply/pipe_support.glb")
        .with_lod("models/supply/pipe_support_lod1.glb", 18.)
        .with_lod("models/supply/pipe_support_lod2.glb", 50.)
}
pub fn gas_field_slot() -> ModelSlot {
    ModelSlot::new("gasfeld_frei", "models/supply/gasfeld.glb")
        .with_lod("models/supply/gasfeld_lod1.glb", 35.)
        .with_lod("models/supply/gasfeld_lod2.glb", 100.)
}

/// Only built machines have a live display; a tinted preview has no state.
#[derive(Component)]
pub struct BuildingVisualId(pub BuildingId);
#[derive(Component)]
struct DisplayAttached;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Status {
    Disconnected,
    Empty,
    Idle,
    Active,
    Delivering,
}
#[derive(Clone, Copy)]
enum Piece {
    Glyph(Status, u8, Vec3),
    Fill(u8, Vec3),
}
#[derive(Component)]
struct DisplayPiece {
    id: BuildingId,
    piece: Piece,
}

#[derive(Resource)]
struct DisplayArt {
    cube: Handle<Mesh>,
    normal: Handle<StandardMaterial>,
    active: Handle<StandardMaterial>,
    warning: Handle<StandardMaterial>,
}
fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
) {
    let mut mat = |c: Color| {
        mats.add(StandardMaterial {
            base_color: c,
            emissive: c.to_linear() * 0.32,
            perceptual_roughness: 0.6,
            ..default()
        })
    };
    commands.insert_resource(DisplayArt {
        cube: meshes.add(Cuboid::from_length(1.0)),
        normal: mat(Color::srgb_u8(0xBE, 0xCE, 0xD5)),
        active: mat(palette::ACCENT_TEAL),
        warning: mat(palette::SIGNAL_AMBER),
    });
}

fn state_of(
    id: BuildingId,
    buildings: &Buildings,
    gas: &GasNetwork,
    gas_flow: &GasFlow,
    power: &PowerNetwork,
    solar_flow: &SolarFlow,
    capacity: f64,
) -> (Status, f32) {
    let Some(b) = buildings.all.get(&id) else {
        return (Status::Disconnected, 0.);
    };
    match b.kind {
        BuildKind::Gasanschluss { .. } | BuildKind::Pipeline { .. } => {
            let status = if gas.source(buildings, id).is_none() {
                Status::Disconnected
            } else if gas_flow.0.contains(&id) {
                Status::Active
            } else {
                Status::Idle
            };
            (status, 0.)
        }
        BuildKind::Solarzelle { speicher } => {
            let connected = buildings
                .all
                .get(&speicher)
                .is_some_and(|s| s.kind == BuildKind::Speicher);
            (
                if !connected {
                    Status::Disconnected
                } else if solar_flow.0.contains(&id) {
                    Status::Active
                } else {
                    Status::Idle
                },
                0.,
            )
        }
        BuildKind::Speicher => {
            let amount = power.stored_kwh.get(&id).copied().unwrap_or(0.);
            let fill = if amount.is_finite() && capacity.is_finite() && capacity > 0. {
                (amount / capacity).clamp(0., 1.) as f32
            } else {
                0.
            };
            let sending = power.delivered_kwh.get(&id).is_some_and(|v| *v > 0.);
            let charging = solar_flow.0.iter().any(|cell| {
                buildings
                    .all
                    .get(cell)
                    .is_some_and(|c| c.kind == BuildKind::Solarzelle { speicher: id })
            });
            (
                if sending {
                    Status::Delivering
                } else if charging {
                    Status::Active
                } else if fill == 0. {
                    Status::Empty
                } else {
                    Status::Idle
                },
                fill,
            )
        }
    }
}

fn glyphs() -> Vec<(Status, u8, Vec2, Vec2, f32)> {
    let mut pieces = vec![
        // X disconnected, an outlined empty cell, a single standby dash,
        // moving three bars while real gas/solar flows, delivery arrow.
        (
            Status::Disconnected,
            0,
            Vec2::ZERO,
            Vec2::new(0.79, 0.12),
            0.785,
        ),
        (
            Status::Disconnected,
            1,
            Vec2::ZERO,
            Vec2::new(0.79, 0.12),
            -0.785,
        ),
        (
            Status::Empty,
            0,
            Vec2::new(0., 0.29),
            Vec2::new(0.76, 0.12),
            0.,
        ),
        (
            Status::Empty,
            1,
            Vec2::new(0., -0.29),
            Vec2::new(0.76, 0.12),
            0.,
        ),
        (
            Status::Empty,
            2,
            Vec2::new(-0.32, 0.),
            Vec2::new(0.12, 0.46),
            0.,
        ),
        (
            Status::Empty,
            3,
            Vec2::new(0.32, 0.),
            Vec2::new(0.12, 0.46),
            0.,
        ),
        (Status::Idle, 0, Vec2::ZERO, Vec2::new(0.72, 0.12), 0.),
        (
            Status::Delivering,
            0,
            Vec2::new(-0.08, 0.),
            Vec2::new(0.66, 0.12),
            0.,
        ),
        (
            Status::Delivering,
            1,
            Vec2::new(0.21, 0.18),
            Vec2::new(0.47, 0.12),
            -0.82,
        ),
        (
            Status::Delivering,
            2,
            Vec2::new(0.21, -0.18),
            Vec2::new(0.47, 0.12),
            0.82,
        ),
    ];
    for i in 0..3 {
        pieces.push((
            Status::Active,
            i,
            Vec2::new((i as f32 - 1.) * 0.28, 0.),
            Vec2::new(0.15, 0.67),
            0.,
        ));
    }
    pieces
}

// Corresponds to inlaid screens in the authored GLBs, facing local -Z.
// The tiny extra gap is a raised emissive inset behind the frame rim, not
// a distant floating bar. A status socket has local dimensions in metres.
fn display_frame(kind: BuildKind) -> (Vec3, f32) {
    match kind {
        BuildKind::Gasanschluss { .. } => (Vec3::new(0., 2.77, -0.443), 0.15),
        BuildKind::Pipeline { .. } => (Vec3::new(0., 0.53, -0.346), 0.12),
        BuildKind::Solarzelle { .. } => (Vec3::new(0., 0.63, -0.258), 0.135),
        BuildKind::Speicher => (Vec3::new(0.60, 1.56, -1.063), 0.23),
    }
}
fn attach(
    mut commands: Commands,
    roots: Query<(Entity, &BuildingVisualId), Without<DisplayAttached>>,
    buildings: Res<Buildings>,
    art: Res<DisplayArt>,
) {
    for (entity, id) in &roots {
        let Some(b) = buildings.all.get(&id.0) else {
            continue;
        };
        let (p, scale) = display_frame(b.kind);
        commands.entity(entity).insert(DisplayAttached);
        for (status, index, xy, size, angle) in glyphs() {
            let dimensions = Vec3::new(size.x * scale, size.y * scale, 0.006);
            commands.spawn((
                Name::new("Instrument / Status"),
                DisplayPiece {
                    id: id.0,
                    piece: Piece::Glyph(status, index, dimensions),
                },
                Mesh3d(art.cube.clone()),
                MeshMaterial3d(art.normal.clone()),
                Transform::from_translation(
                    p + Vec3::new(xy.x * scale, xy.y * scale, -(index as f32) * 0.0015),
                )
                .with_rotation(Quat::from_rotation_z(angle))
                .with_scale(dimensions),
                Visibility::Hidden,
                NotShadowCaster,
                ChildOf(entity),
            ));
        }
        if b.kind == BuildKind::Speicher {
            for i in 0..5 {
                // Filling from bottom leaves a real empty outline visible.
                let at = Vec3::new(-0.16 + i as f32 * 0.115, 1.42, -1.063);
                commands.spawn((
                    Name::new("Instrument / Füllsegment"),
                    DisplayPiece {
                        id: id.0,
                        piece: Piece::Fill(i, at),
                    },
                    Mesh3d(art.cube.clone()),
                    MeshMaterial3d(art.active.clone()),
                    Transform::from_translation(at),
                    Visibility::Hidden,
                    NotShadowCaster,
                    ChildOf(entity),
                ));
            }
        }
    }
}

fn update(
    time: Res<Time>,
    values: Res<Balancing>,
    buildings: Res<Buildings>,
    gas: Res<GasNetwork>,
    gas_flow: Res<GasFlow>,
    power: Res<PowerNetwork>,
    solar_flow: Res<SolarFlow>,
    art: Res<DisplayArt>,
    mut pieces: Query<(
        &DisplayPiece,
        &mut Transform,
        &mut Visibility,
        &mut MeshMaterial3d<StandardMaterial>,
    )>,
) {
    // One interpretation per machine; no repeated source traversal per glyph.
    let mut states = std::collections::BTreeMap::new();
    for (piece, mut tr, mut vis, mut mat) in &mut pieces {
        let (status, fill) = *states.entry(piece.id).or_insert_with(|| {
            state_of(
                piece.id,
                &buildings,
                &gas,
                &gas_flow,
                &power,
                &solar_flow,
                values.versorgung.speicher_kwh,
            )
        });
        let (visible, wanted) = match piece.piece {
            Piece::Glyph(kind, i, size) => {
                let visible = kind == status;
                if visible {
                    let y = if kind == Status::Active {
                        size.y
                            * (0.62
                                + 0.38 * (time.elapsed_secs() * 7. - i as f32 * 1.6).cos().abs())
                    } else {
                        size.y
                    };
                    tr.scale = Vec3::new(size.x, y, size.z);
                }
                (
                    visible,
                    match kind {
                        Status::Disconnected | Status::Empty => &art.warning,
                        Status::Active | Status::Delivering => &art.active,
                        Status::Idle => &art.normal,
                    },
                )
            }
            Piece::Fill(index, at) => {
                let portion = (5. * fill - index as f32).clamp(0., 1.);
                let h = 0.25 * portion;
                tr.translation = at + Vec3::Y * (0.5 * h);
                tr.scale = Vec3::new(0.082, h.max(0.0001), 0.006);
                (portion > 0., &art.active)
            }
        };
        vis.set_if_neq(if visible {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
        if mat.0 != *wanted {
            mat.0 = wanted.clone();
        }
    }
}

#[path = "supply_review.rs"]
mod supply_review;

pub struct SupplyModelsPlugin;
impl Plugin for SupplyModelsPlugin {
    fn build(&self, app: &mut App) {
        supply_review::install(app);
        app.add_systems(Startup, setup).add_systems(
            Update,
            (attach, update)
                .chain()
                .run_if(in_state(GameState::Playing)),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        session::types::{GasFieldId, HexId},
        supply::{gas::GasField, placement::Building},
    };
    use bevy::math::DVec3;
    #[test]
    fn instrument_states_use_real_transfer_and_noncolour_geometry() {
        let mut b = Buildings::default();
        for (n, kind) in [
            (
                0,
                BuildKind::Gasanschluss {
                    field: GasFieldId(0),
                },
            ),
            (
                1,
                BuildKind::Pipeline {
                    from: BuildingId(0),
                },
            ),
            (
                2,
                BuildKind::Pipeline {
                    from: BuildingId(99),
                },
            ),
            (3, BuildKind::Speicher),
            (
                4,
                BuildKind::Solarzelle {
                    speicher: BuildingId(3),
                },
            ),
            (
                5,
                BuildKind::Solarzelle {
                    speicher: BuildingId(99),
                },
            ),
        ] {
            let id = BuildingId(n);
            b.all.insert(
                id,
                Building {
                    id,
                    kind,
                    pos: DVec3::Y * 1000.,
                    heading: DVec3::NEG_Z,
                },
            );
        }
        let mut gas = GasNetwork::default();
        gas.fields.push(GasField {
            id: GasFieldId(0),
            hex: HexId(0),
            pos: DVec3::Y * 1000.,
            revealed: true,
        });
        let mut gf = GasFlow::default();
        let mut p = PowerNetwork::default();
        let mut sf = SolarFlow::default();
        let s = |id, gf: &GasFlow, p: &PowerNetwork, sf: &SolarFlow| {
            state_of(BuildingId(id), &b, &gas, gf, p, sf, 100.)
        };
        assert_eq!(s(1, &gf, &p, &sf).0, Status::Idle);
        assert_eq!(s(2, &gf, &p, &sf).0, Status::Disconnected);
        assert_eq!(s(3, &gf, &p, &sf), (Status::Empty, 0.));
        assert_eq!(s(5, &gf, &p, &sf).0, Status::Disconnected);
        gf.0.insert(BuildingId(1));
        sf.0.insert(BuildingId(4));
        p.stored_kwh.insert(BuildingId(3), 42.);
        assert_eq!(s(1, &gf, &p, &sf).0, Status::Active);
        assert_eq!(s(4, &gf, &p, &sf).0, Status::Active);
        assert_eq!(s(3, &gf, &p, &sf), (Status::Active, 0.42));
        p.delivered_kwh.insert(BuildingId(3), 0.05);
        assert_eq!(s(3, &gf, &p, &sf).0, Status::Delivering);
        for status in [
            Status::Disconnected,
            Status::Empty,
            Status::Idle,
            Status::Active,
            Status::Delivering,
        ] {
            assert!(glyphs().iter().any(|g| g.0 == status));
        }
    }
}
