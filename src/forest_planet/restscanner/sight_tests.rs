//! A low scalar with a high snow rim. Compare aiming straight at the low
//! point with the marked first hit, then dispatch a single paid breath.
use super::*;
use crate::{
    global_map_adapter::MapPlayerPose,
    global_object_frost::GlobalObjectMarks,
    global_object_heat::dispatch_consumed_pulse,
    preview_economy::ForestEconomy,
    preview_scene_contact::SceneContactTag,
    preview_streaming_mesh::LocalFrame,
    restscanner::{ground::GroundScan, survey::List},
    thaw::{CompactFrostLimits, CompactFrostSnapshot, FINE_FACE_RESOLUTION},
};
use bevy::{
    ecs::system::SystemState,
    prelude::{Assets, Cuboid, GlobalTransform, InheritedVisibility, Mesh, Mesh3d},
};
use std::path::Path;

struct Fixture {
    world: World,
    state: SystemState<SceneContactQuery<'static, 'static>>,
    terrain: ForestTerrain,
    mask: FrostSurface,
    cell: FrostCell,
    economy: ForestEconomy,
    aim: BodyHeatAim,
    target: Target,
}
const SNOW: f64 = 0.15;
impl Fixture {
    fn new() -> Self {
        let terrain = ForestTerrain::new(42, 2000.).unwrap();
        let economy =
            ForestEconomy::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("assets"), false)
                .unwrap();
        let profile = economy
            .server_pulse_profile(economy.selected_index())
            .unwrap()
            .0;
        let mut mask = FrostSurface::new_compact(terrain.radius_m(), FINE_FACE_RESOLUTION).unwrap();
        let cell = mask.cell_at(DVec3::X).unwrap();
        let center = mask.cell_direction(cell).unwrap();
        let quantum = mask.cell_area_m2(cell).unwrap() / 255.;
        let delta = mask
            .apply_budgeted_disc(center, f64::from(profile.radius_m), 254.5 * quantum)
            .unwrap();
        assert_eq!(delta.changed_cells, 1);
        assert_eq!(mask.frost_cell(cell), Some(1));
        let axis = (DVec3::Y - center * center.y).normalize();
        let angle = 1. / mask.radius_m();
        let from = center * angle.cos() - axis * angle.sin();
        let foot = terrain.ground_position(from).unwrap();
        let origin = foot + from * 1.68;
        let frame = LocalFrame::from_radial(foot, from).unwrap();
        let mut scan = GroundScan::new(&mask, from, 6.).unwrap();
        while !scan.complete() {
            assert!(scan.step(&mask, 512).unwrap() > 0);
        }
        let mut list = List::default();
        list.select_cell(
            &scan,
            &mask,
            MapPlayerPose::new(from, axis).unwrap(),
            cell,
            true,
        )
        .unwrap();
        let target = list.rows[0];
        let raw = target.body(&mask, &terrain, SNOW).unwrap();
        let aim = BodyHeatAim {
            origin,
            frame,
            forward: (raw - origin).normalize(),
            eye_height_m: 1.68,
        };
        let mut world = World::new();
        world.insert_resource(Assets::<Mesh>::default());
        let state = SystemState::<SceneContactQuery>::new(&mut world);
        Self {
            world,
            state,
            terrain,
            mask,
            cell,
            economy,
            aim,
            target,
        }
    }
    fn snapshot(&self) -> CompactFrostSnapshot {
        self.mask
            .compact_snapshot(CompactFrostLimits {
                clear_runs: 6,
                mixed_tiles: 1,
                mixed_bytes: 256,
            })
            .unwrap()
    }
    fn probe(&mut self, sight: &mut Sight, available: bool) -> Advice {
        let scene = self.state.get(&self.world).unwrap();
        let pulse = self
            .economy
            .server_pulse_profile(self.economy.selected_index())
            .unwrap()
            .0;
        let q = Query {
            world: &self.world,
            scene: &scene,
            terrain: &self.terrain,
            surface: &self.mask,
            tool: self.economy.selected(),
            pulse,
            aim: self.aim,
            depth_m: SNOW,
            max_pitch_rad: 1.35,
        };
        sight.step(q, self.target, available).unwrap()
    }
    fn find(&mut self, sight: &mut Sight) -> Advice {
        for _ in 0..PROPOSALS {
            let v = self.probe(sight, true);
            if v != Advice::Searching {
                return v;
            }
        }
        panic!("probe exceeded its search allowance")
    }
}

#[test]
fn the_low_cell_is_hidden_but_the_verified_rim_reaches_its_last_quantum() {
    let mut f = Fixture::new();
    let mut sight = Sight::default();
    let original = f.snapshot();
    let (pulse, dt) = f
        .economy
        .server_pulse_profile(f.economy.selected_index())
        .unwrap();
    let raw = resolve_heat_target(
        &f.world,
        &f.state.get(&f.world).unwrap(),
        &f.terrain,
        &f.mask,
        f.economy.selected(),
        f.aim,
        SNOW,
    )
    .unwrap();
    let HeatTarget::Ground(first) = raw else {
        panic!("expected a higher edge")
    };
    let radius = f.mask.radius_m();
    let miss = arc_m(first.direction, f.target.dir, radius);
    assert!(miss > f64::from(pulse.radius_m), "raw hit {miss}");
    for _ in 0..PROPOSALS {
        assert_eq!(f.probe(&mut sight, false), Advice::Searching);
        assert_eq!(sight.next, 0);
    }
    let Advice::Contact { point, rim: true } = f.find(&mut sight) else {
        panic!("no verified higher contact")
    };
    let adjusted = arc_m(point.normalize(), f.target.dir, radius);
    assert!(
        adjusted + std::f64::consts::SQRT_2 * radius / f64::from(f.mask.face_resolution())
            <= f64::from(pulse.radius_m)
    );
    assert_eq!(original, f.snapshot());
    assert_eq!(f.economy.area(), 0.);
    let aim = BodyHeatAim {
        forward: (point - f.aim.origin).normalize(),
        ..f.aim
    };
    let paid = f.economy.tick_heat(dt, true, true).pop().unwrap();
    let q = f.state.get(&f.world).unwrap();
    let result = dispatch_consumed_pulse(
        &f.world,
        &q,
        &f.terrain,
        &mut f.mask,
        &mut f.economy,
        &mut GlobalObjectMarks::default(),
        aim,
        SNOW,
        paid,
    )
    .unwrap();
    assert!(result.newly_thawed_m2() > 0. && result.newly_thawed_m2() <= pulse.budget_m2);
    assert_eq!(f.mask.frost_cell(f.cell), Some(0));
    assert_eq!(f.probe(&mut sight, true), Advice::Bearing);
    println!(
        "single-quantum aim: raw_offset_m={miss:.6} adjusted_m={adjusted:.6} radius_m={:.6} byte=1->0",
        pulse.radius_m
    );
}

#[test]
fn no_incidental_reach_through_a_solid_or_from_an_unconfirmed_stance() {
    let mut f = Fixture::new();
    let mut sight = Sight::default();
    let original = f.snapshot();
    f.aim.eye_height_m = 0.;
    assert_eq!(f.find(&mut sight), Advice::Nearer);
    f.aim.eye_height_m = 1.68;
    let mid = f.aim.origin + f.aim.forward * 0.8;
    let mesh = f
        .world
        .resource_mut::<Assets<Mesh>>()
        .add(Cuboid::new(0.7, 0.7, 0.7));
    let block = f
        .world
        .spawn((
            Mesh3d(mesh),
            GlobalTransform::from_translation(f.aim.frame.body_to_local(mid).as_vec3()),
            InheritedVisibility::VISIBLE,
            SceneContactTag::SolidBlocker,
        ))
        .id();
    assert_eq!(f.find(&mut sight), Advice::CheckAngle);
    assert_eq!(sight.next, PROPOSALS);
    f.world.despawn(block);
    sight.clear();
    assert!(matches!(f.find(&mut sight), Advice::Contact { .. }));
    assert_eq!(f.snapshot(), original);
    assert_eq!(f.economy.area(), 0.);
}
