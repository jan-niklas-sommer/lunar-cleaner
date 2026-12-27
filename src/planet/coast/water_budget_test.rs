use super::*;
use crate::{balancing::strata::WorldSeed, game::home_base::HomeBase};

/// Exercise the production water system (depth tree, clipped mesh, real
/// Bevy entities, asset handles and LOD ownership), not a rank-only mock.
#[test]
fn farther_wet_surface_survives_more_than_96_nearer_dry_revisions() {
    let (b, Some(strata)) = Balancing::load_bundle(crate::balancing::PATH).unwrap() else {
        panic!("missing production volume profile");
    };
    let profile = strata.freeze(WorldSeed(42), &b.welt).unwrap();
    let grid = PlanetGrid::new(profile.radius_m, b.welt.hex_ziel_m2);
    let home = HomeBase::preview(&grid, &b.homebase);
    let mut volume = VolumeRound::new(profile, &grid, &home).unwrap();
    let deep = super::super::review::find_shore(&grid, &volume, b.bewegung.augenhoehe_m)
        .unwrap()
        .deep;
    let hex = grid.hex_at(deep);
    let cell = (grid.to_local(hex, deep) / CELL_M).floor().as_ivec2();
    let wet = PatchKey {
        hex,
        x: cell.x.div_euclid(64) as i16,
        y: cell.y.div_euclid(64) as i16,
    };
    let mut mask = [0; 64];
    mask[cell.y.rem_euclid(64) as usize] = 1u64 << cell.x.rem_euclid(64);
    let baseline = volume.strata.baseline(&grid, &volume.relief);
    volume
        .excavation
        .depth_mut()
        .edit_mask(wet, &mask, &baseline, |_, _, _| DepthCell::FINISHED)
        .unwrap();

    let wet_local = patch_center(wet);
    let local = wet_local - wet_local.normalize_or(DVec2::X) * 24.;
    let eye = |p: DVec2, height: f64| grid.from_local(hex, p) * (grid.radius() + height);
    let eyes = [eye(local, 3.), eye(local + DVec2::splat(1.), 14.)];
    let wet_surface = eye(wet_local, 0.);
    let centered = (local / PATCH_M).floor().as_ivec2();
    let mut dry = Vec::new();
    let mut middle = [0u64; 64];
    middle[32] = 1 << 32;
    for dx in -8..=8 {
        for dy in -8..=8 {
            let key = PatchKey {
                hex,
                x: (centered.x + dx) as i16,
                y: (centered.y + dy) as i16,
            };
            let point = patch_center(key);
            let dir = grid.from_local(hex, point);
            if dry.len() >= 104 || local.distance(point) > 14. || grid.hex_at(dir) != hex {
                continue;
            }
            if !eyes
                .iter()
                .all(|&e| e.distance_squared(dir * grid.radius()) < e.distance_squared(wet_surface))
            {
                continue;
            }
            // Genuine changed depth cell, but 1 mm of ablation does not
            // expose the bed. Never edit a full patch or invent wet labels.
            let edit = volume
                .excavation
                .depth_mut()
                .edit_mask(key, &middle, &baseline, |col, prior, _| {
                    if col.total_depth_mm() > 1 {
                        DepthCell {
                            removed_mm: 1,
                            residual_heat_uj: 0,
                        }
                    } else {
                        prior
                    }
                })
                .unwrap();
            if edit.changed_cells == 1 {
                dry.push(key);
            }
        }
    }
    assert_eq!(dry.len(), 104);
    assert!(build_partial(&grid, &volume, wet).is_some());
    let mut ice = IceWorld::new(&grid, volume.profile.abschluss_prozent);
    ice.install_volume(volume);
    let mut app = App::new();
    app.insert_resource(grid)
        .insert_resource(ice)
        .insert_resource(WorldOrigin(eyes[0]))
        .insert_resource(SnapshotEpoch(0))
        .insert_resource(CoastArt {
            water: Handle::default(),
        })
        .init_resource::<Assets<Mesh>>()
        .init_resource::<CoastViewState>()
        .add_systems(Update, sync_water);
    app.world_mut().spawn((MainCamera, Transform::default()));
    app.world_mut().spawn((
        VolumeFieldVisible {
            hex,
            complete: false,
        },
        Visibility::Visible,
    ));
    for (pass, pos) in eyes.into_iter().enumerate() {
        if pass == 1 {
            for key in dry.iter().copied().chain([wet]) {
                app.world_mut()
                    .spawn((VolumeFineVisible { key }, Visibility::Visible));
            }
        }
        app.world_mut().resource_mut::<WorldOrigin>().0 = pos;
        // Two bounded probe batches suffice for these 105 sparse patches.
        for _ in 0..3 {
            app.update();
        }
        let w = app.world_mut();
        let entity = w.resource::<CoastViewState>().partial[&wet]
            .entity
            .expect("real water must publish despite preceding dry edits");
        assert_eq!(
            w.get::<WaterSurface>(entity).unwrap().coarse_fallback,
            pass == 0
        );
        assert!(
            w.resource::<Assets<Mesh>>()
                .get(&w.get::<Mesh3d>(entity).unwrap().0)
                .is_some()
        );
        assert_eq!(w.query::<&WaterSurface>().iter(w).count(), 1);
    }
}
