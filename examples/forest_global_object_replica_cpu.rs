//! E249 pure replica tests over real frozen layout/typed marks; no GPU or
//! network/wire/authority write claim. New integration tests use actual IDs.
#![allow(dead_code)]
#[path = "../src/forest_planet/global_paged_replica.rs"]
mod global_paged_replica;
#[path = "../src/forest_planet/global_decor_render.rs"]
mod global_decor_render;
#[path = "../src/forest_planet/global_decor_stream.rs"]
mod global_decor_stream;
#[path = "../src/forest_planet/global_object_frost.rs"]
mod global_object_frost;
#[path = "../src/forest_planet/global_object_replica.rs"]
mod global_object_replica;
#[path = "../src/forest_planet/layout.rs"]
mod layout;
#[path = "../src/forest_planet/preview_aim.rs"]
mod preview_aim;
#[path = "../src/forest_planet/preview_global_layout.rs"]
mod preview_global_layout;
#[path = "../src/forest_planet/preview_scene_contact.rs"]
mod preview_scene_contact;
#[path = "../src/forest_planet/preview_snow_coverage.rs"]
mod preview_snow_coverage;
#[path = "../src/forest_planet/preview_streaming_mesh.rs"]
mod preview_streaming_mesh;
#[path = "../src/forest_planet/preview_world_placements.rs"]
mod preview_world_placements;
#[path = "../src/forest_planet/preview_world_support.rs"]
mod preview_world_support;
#[path = "../src/forest_planet/replica.rs"]
mod replica;
#[path = "../src/forest_planet/streaming.rs"]
mod streaming;
#[path = "../src/forest_planet/terrain.rs"]
mod terrain;
#[path = "../src/forest_planet/thaw.rs"]
mod thaw;
#[path = "../src/forest_planet/transport.rs"]
mod transport;
#[path = "../src/forest_planet/global_world_time.rs"]
mod global_world_time;
fn main() {}
#[cfg(test)]
mod integration {
    use super::*;
    use bevy::{math::DVec3, prelude::Vec3};
    use global_decor_stream::DecorId;
    use global_object_frost::{
        ConfirmedObjectFrostRead, GlobalObjectMarks, MAX_OBJECT_MARKS, ObjectFrostSite,
        ObjectMarkEntry, ObjectMarkSnapshot, ObjectSurface,
    };
    use global_object_replica::{
        GuestObjectReplica, MAX_OBJECT_REPLICA_EDITS, ObjectMarkEdit, ObjectReplicaDelta,
        ObjectReplicaError as E,
    };
    use layout::{ForestLayout, ForestLayoutSettings, NodeId, VegetationId};
    use preview_world_placements::place_village;
    use replica::WorldIdentity;
    use std::sync::Arc;
    use terrain::ForestTerrain;
    use transport::SessionBinding;
    struct Fixture {
        t: Arc<ForestTerrain>,
        l: Arc<ForestLayout>,
        plant: DecorId,
        house: DecorId,
        other: DecorId,
    }
    fn fixture() -> Fixture {
        let t = Arc::new(ForestTerrain::new(42, 2000.).unwrap());
        let l = Arc::new(ForestLayout::new(&t, ForestLayoutSettings::default()).unwrap());
        let plant = (0..l.coarse_cell_count())
            .find_map(|i| {
                l.vegetation_for_cell(&t, NodeId(i as u32))
                    .first()
                    .map(|a| DecorId::Vegetation(a.id))
            })
            .unwrap();
        let home = l.villages().iter().find(|x| x.is_homebase).unwrap();
        let placed = place_village(&l, &t, home.id).unwrap();
        let house = DecorId::Building(placed.buildings[0].id);
        let other = DecorId::Building(placed.buildings[1].id);
        Fixture {
            t,
            l,
            plant,
            house,
            other,
        }
    }
    fn binding(session: u64) -> SessionBinding {
        SessionBinding::new(
            WorldIdentity {
                epoch: 42,
                profile: 88,
            },
            3,
            session,
        )
        .unwrap()
    }
    fn row(id: DecorId, p: Vec3, r: f32) -> ObjectMarkEntry {
        ObjectMarkEntry {
            id,
            point_m: p,
            radius_m: r,
        }
    }
    fn snap(revision: u64, mut entries: Vec<ObjectMarkEntry>) -> ObjectMarkSnapshot {
        entries.sort_by_key(|r| r.id);
        let s = ObjectMarkSnapshot { revision, entries };
        GlobalObjectMarks::from_snapshot(s.clone(), |_| true)
            .unwrap()
            .snapshot()
    }
    fn site(id: DecorId, p: Vec3, body: DVec3) -> ObjectFrostSite {
        ObjectFrostSite {
            id,
            surface: if matches!(id, DecorId::Building(_)) {
                ObjectSurface::BuildingShell
            } else {
                ObjectSurface::VegetationSnow
            },
            model_point: p.as_dvec3(),
            object_point_m: p,
            body_point: body,
        }
    }
    fn edit(id: DecorId, index: u16, p: Vec3, r: f32) -> ObjectMarkEdit {
        ObjectMarkEdit {
            id,
            index,
            point_m: p,
            radius_m: r,
        }
    }
    #[test]
    fn selected_object_stream_exceeds_historic_per_object_cap_across_pages(){
        use global_object_frost::{PagedObjectBuilder,PagedObjectMark,PagedObjectWorldValidator,ObjectDiskBinding,
            write_paged_objects,read_paged_objects,verify_paged_objects_against,validate_paged_object_successor};
        use terrain::{SelectedPlanetRecipe,ForestTerrainSettings};
        let mut settings=ForestLayoutSettings::default();settings.graph_face_side=28;settings.village_count=6;settings.additional_links=2;
        let recipe=SelectedPlanetRecipe{size_id:0,version:1,face_resolution:131_072,graph_face_side:28,village_count:6,additional_links:2,
            vegetation_subdivisions:settings.vegetation_subdivisions,biome_version:terrain::biome::BIOME_RECIPE_VERSION};
        let t=ForestTerrain::with_selected_recipe(42,1000.,ForestTerrainSettings::default(),recipe).unwrap();let l=ForestLayout::new(&t,settings).unwrap();
        let home=l.villages().iter().find(|v|v.is_homebase).unwrap();let id=DecorId::Building(place_village(&l,&t,home.id).unwrap().buildings[0].id);
        let count=8000u64;let mut builder=PagedObjectBuilder::new(count,count).unwrap();let mut known=PagedObjectWorldValidator::default();
        // Exact storage/codec stress fixture on a real stable generated ID,
        // not an asserted native contact/visible surface acceptance test.
        for i in 0..count{builder.append(PagedObjectMark{id,index:i,point_m:Vec3::new((i%100)as f32*0.1,(i/100)as f32*0.1,0.),radius_m:0.1},|id|known.known(&l,&t,id)).unwrap();}
        let marks=builder.finish().unwrap();let pin=marks.pin_paged_cut().unwrap();assert_eq!(pin.count(),count);
        assert_eq!(pin.rows_after(Some((id,1023))).next().unwrap().index,1024);
        assert!(GlobalObjectMarks::from_snapshot(marks.snapshot(),|id|id==pin.rows_after(None).next().unwrap().id).is_err());
        let b=ObjectDiskBinding{world_epoch:42,world_profile:99,source_sequence:8};let mut bytes=Vec::new();write_paged_objects(&mut bytes,b,&marks).unwrap();assert!(bytes.len()>256*1024);
        verify_paged_objects_against(bytes.as_slice(),b,&marks,&l,&t).unwrap();let loaded=read_paged_objects(bytes.as_slice(),b,&l,&t).unwrap();
        validate_paged_object_successor(&marks,&loaded).unwrap();assert!(pin.rows_after(None).eq(loaded.pin_paged_cut().unwrap().rows_after(None)));
        bytes.pop();assert!(read_paged_objects(bytes.as_slice(),b,&l,&t).is_err());
    }
    #[test]
    fn actual_typed_snapshot_sparse_delta_read_and_stale_packets() {
        let f = fixture();
        let b = binding(1);
        let mut guest = GuestObjectReplica::new(b, f.t.clone(), f.l.clone()).unwrap();
        assert!(!guest.ready() && guest.read().is_none());
        let old = snap(
            3,
            vec![
                row(f.house, Vec3::new(0., -0., 0.), 0.2),
                row(f.plant, Vec3::ZERO, 0.2),
            ],
        );
        guest.install_snapshot(b, 0, old.clone()).unwrap();
        assert_eq!(guest.snapshot(), Some(old.clone()));
        assert_eq!(guest.accepted_sequence(), Some(0));
        let nearby = site(f.house, Vec3::new(0.7, 0., 0.), DVec3::new(2001., 0., 0.));
        assert_eq!(guest.read().unwrap().scalar_at(&nearby), Some(255));
        let next = snap(
            7,
            vec![
                row(f.house, Vec3::new(0., -0., 0.), 1.0),
                row(f.house, Vec3::new(2., 0., 0.), 0.15),
                row(f.plant, Vec3::ZERO, 0.2),
                row(f.other, Vec3::new(0., 1., 0.), 0.3),
            ],
        );
        let delta = ObjectReplicaDelta::between(&old, &next).unwrap().unwrap();
        assert_eq!(delta.edits.len(), 3);
        assert_eq!(delta.base_revision, 3);
        assert_eq!(delta.revision, 7);
        let generation = guest.generation();
        assert_eq!(guest.apply_delta(b, 2, delta.clone()), Err(E::SequenceGap));
        assert_eq!(guest.snapshot(), Some(old.clone()));
        assert_eq!(guest.generation(), generation);
        guest.apply_delta(b, 1, delta.clone()).unwrap();
        assert_eq!(guest.snapshot(), Some(next.clone()));
        assert_eq!(guest.accepted_sequence(), Some(1));
        assert_eq!(guest.revision(), 7);
        assert_eq!(guest.generation(), generation + 1);
        let got = guest.scalar_at(&nearby).unwrap();
        assert!(got < 255);
        // Body position/render origin changes do not change the stable site.
        let rebased = ObjectFrostSite {
            body_point: DVec3::new(-2001., 300., 10.),
            ..nearby
        };
        assert_eq!(guest.scalar_at(&rebased), Some(got));
        assert_eq!(
            guest.apply_delta(b, 1, delta.clone()),
            Err(E::StaleSequence)
        );
        assert_eq!(
            guest.apply_delta(binding(2), 2, delta.clone()),
            Err(E::ForeignSession)
        );
        assert_eq!(
            guest.install_snapshot(b, 2, next.clone()),
            Err(E::AlreadyReady)
        );
        assert_eq!(guest.apply_delta(b, 2, delta), Err(E::RevisionMismatch));
        assert_eq!(guest.snapshot(), Some(next.clone()));
        assert!(ObjectReplicaDelta::between(&next, &next).unwrap().is_none());
        let mut ghost = next.clone();
        ghost.revision += 1;
        assert_eq!(
            ObjectReplicaDelta::between(&next, &ghost),
            Err(E::NonMonotone)
        );
        println!(
            "E249_OBJECT_REPLICA actual plant={:?} house={:?} other={:?} sparse_edits=3 canonical_rev=7 visual_before=255 visual_after={got}",
            f.plant, f.house, f.other
        );
    }
    #[test]
    fn exact_rejoin_hides_old_stream_rejects_rewind_moved_mark_and_foreign_layout() {
        let f = fixture();
        let b = binding(1);
        let mut guest = GuestObjectReplica::new(b, f.t.clone(), f.l.clone()).unwrap();
        let old = snap(
            2,
            vec![
                row(f.house, Vec3::new(0., -0., 0.), 0.2),
                row(f.plant, Vec3::ZERO, 0.2),
            ],
        );
        let next = snap(
            4,
            vec![
                row(f.house, Vec3::new(0., -0., 0.), 0.5),
                row(f.plant, Vec3::ZERO, 0.2),
                row(f.plant, Vec3::new(1., 0., 0.), 0.1),
            ],
        );
        guest.install_snapshot(b, 15, old.clone()).unwrap();
        guest
            .apply_delta(
                b,
                16,
                ObjectReplicaDelta::between(&old, &next).unwrap().unwrap(),
            )
            .unwrap();
        let generation = guest.generation();
        let b2 = binding(2);
        guest.begin_session(b2).unwrap();
        assert_eq!(guest.generation(), generation + 1);
        assert!(!guest.ready() && guest.read().is_none() && guest.snapshot().is_none());
        assert_eq!(guest.scalar_at(&site(f.house, Vec3::ZERO, DVec3::X)), None);
        assert_eq!(guest.begin_session(b), Err(E::ForeignSession));
        assert_eq!(
            guest.install_snapshot(b, 17, next.clone()),
            Err(E::ForeignSession)
        );
        assert_eq!(guest.install_snapshot(b2, 0, old), Err(E::NonMonotone));
        let mut conflict = next.clone();
        conflict.revision += 1;
        for r in &mut conflict.entries {
            if r.id == f.house {
                r.point_m.y = 0.;
            }
        }
        assert_eq!(guest.install_snapshot(b2, 0, conflict), Err(E::NonMonotone)); // same numeric float, altered sign bit
        let mut lost = next.clone();
        lost.revision += 1;
        lost.entries.retain(|r| r.id != f.plant);
        assert_eq!(guest.install_snapshot(b2, 0, lost), Err(E::NonMonotone));
        let mut wrong = b2;
        wrong.peer = 4;
        assert_eq!(
            guest.install_snapshot(wrong, 0, next.clone()),
            Err(E::ForeignSession)
        );
        guest.install_snapshot(b2, 0, next.clone()).unwrap();
        assert_eq!(guest.snapshot(), Some(next));
        assert_eq!(guest.accepted_sequence(), Some(0));
        assert_eq!(guest.generation(), generation + 2);
        assert_eq!(guest.revision(), 4);
        let mut settings = f.t.settings();
        settings.moisture_wavelength_m *= 1.1;
        let other = Arc::new(ForestTerrain::with_settings(42, 2000., settings).unwrap());
        assert!(matches!(
            GuestObjectReplica::new(b, other, f.l),
            Err(E::ForeignProfile)
        ));
    }
    #[test]
    fn malformed_oversize_conflicting_delta_and_snapshot_are_transactional() {
        let f = fixture();
        let b = binding(1);
        let mut guest = GuestObjectReplica::new(b, f.t.clone(), f.l.clone()).unwrap();
        let initial = snap(0, vec![]);
        guest.install_snapshot(b, 0, initial.clone()).unwrap();
        let old = snap(
            2,
            vec![row(f.house, Vec3::ZERO, 0.2), row(f.plant, Vec3::ZERO, 0.3)],
        );
        guest
            .apply_delta(
                b,
                1,
                ObjectReplicaDelta::between(&initial, &old)
                    .unwrap()
                    .unwrap(),
            )
            .unwrap();
        let generation = guest.generation();
        let frontier = guest.accepted_sequence();
        let invalid = |edits| ObjectReplicaDelta {
            base_revision: 2,
            revision: 3,
            edits,
        };
        assert_eq!(
            guest.apply_delta(b, 2, invalid(vec![edit(f.house, 0, Vec3::ZERO, 0.1)])),
            Err(E::NonMonotone)
        );
        assert_eq!(
            guest.apply_delta(b, 2, invalid(vec![edit(f.house, 0, Vec3::X, 0.4)])),
            Err(E::NonMonotone)
        );
        assert_eq!(
            guest.apply_delta(b, 2, invalid(vec![edit(f.house, 4, Vec3::X, 0.4)])),
            Err(E::InvalidDelta)
        );
        assert_eq!(
            guest.apply_delta(b, 2, invalid(vec![edit(f.house, 0, Vec3::ZERO, f32::NAN)])),
            Err(E::NonMonotone)
        );
        assert!(matches!(
            guest.apply_delta(
                b,
                2,
                invalid(vec![edit(f.other, 0, Vec3::ZERO, f32::INFINITY)])
            ),
            Err(E::InvalidMarks(_))
        ));
        assert!(matches!(
            guest.apply_delta(
                b,
                2,
                invalid(vec![edit(f.house, 1, Vec3::splat(0.001), 0.4)])
            ),
            Err(E::InvalidMarks(_))
        ));
        assert_eq!(
            guest.apply_delta(
                b,
                2,
                ObjectReplicaDelta {
                    base_revision: 2,
                    revision: 4,
                    edits: vec![
                        edit(f.house, 0, Vec3::ZERO, 0.4),
                        edit(f.house, 0, Vec3::ZERO, 0.5)
                    ]
                }
            ),
            Err(E::InvalidDelta)
        );
        let mut foreign_house = match f.house {
            DecorId::Building(id) => id,
            _ => unreachable!(),
        };
        foreign_house.seed += 1;
        assert!(matches!(
            guest.apply_delta(
                b,
                2,
                invalid(vec![edit(
                    DecorId::Building(foreign_house),
                    0,
                    Vec3::ZERO,
                    0.2
                )])
            ),
            Err(E::InvalidMarks(_))
        ));
        let foreign_plant = DecorId::Vegetation(VegetationId(u64::MAX));
        assert!(matches!(
            guest.apply_delta(b, 2, invalid(vec![edit(foreign_plant, 0, Vec3::ZERO, 0.2)])),
            Err(E::InvalidMarks(_))
        ));
        let road = DecorId::Road(f.l.roads()[0].id);
        assert!(matches!(
            guest.apply_delta(b, 2, invalid(vec![edit(road, 0, Vec3::ZERO, 0.2)])),
            Err(E::InvalidMarks(_))
        ));
        assert_eq!(
            guest.apply_delta(
                b,
                2,
                invalid(vec![
                    edit(f.house, 0, Vec3::ZERO, 0.4);
                    MAX_OBJECT_REPLICA_EDITS + 1
                ])
            ),
            Err(E::Oversize)
        );
        assert_eq!(guest.snapshot(), Some(old.clone()));
        assert_eq!(guest.generation(), generation);
        assert_eq!(guest.accepted_sequence(), frontier);
        let b2 = binding(2);
        guest.begin_session(b2).unwrap();
        let oversized = ObjectMarkSnapshot {
            revision: MAX_OBJECT_MARKS as u64 + 1,
            entries: vec![old.entries[0].clone(); MAX_OBJECT_MARKS + 1],
        };
        assert_eq!(guest.install_snapshot(b2, 0, oversized), Err(E::Oversize));
        assert!(!guest.ready());
        assert_eq!(
            guest.install_snapshot(b2, u64::MAX, old.clone()),
            Err(E::InvalidDelta)
        );
        let mut malformed = old.clone();
        malformed.entries[0].point_m = Vec3::splat(f32::NAN);
        assert!(matches!(
            guest.install_snapshot(b2, 0, malformed),
            Err(E::InvalidMarks(_))
        ));
        guest.install_snapshot(b2, 0, old.clone()).unwrap();
        assert_eq!(guest.snapshot(), Some(old));
    }
}
