use super::*;
use crate::museum::{Family, notes};
use bevy::mesh::VertexAttributeValues;
use std::collections::BTreeSet;

// Go through the same contact queries, wallet, tool choice and observer as
// the interactive scene. The full run never assigns a guessed ice fraction.
#[test]
fn museum_all_sites_aim_controls_and_real_save_file() {
    let (mut session, mut case) =
        Session::open(Path::new(env!("CARGO_MANIFEST_DIR")), true, false).unwrap();
    let root = std::env::temp_dir().join(format!(
        "waldmuseum-test-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&root).unwrap();
    let path = root.join("museum.forest-globe");
    session.save = Some(path.clone());
    let mut journal = Journal::default();
    journal.show(&case, None);
    journal.navigate(&case, PageAction::Study);
    assert!(!journal.study && journal.study_id(&case).is_none());
    journal.navigate(&case, PageAction::Close);
    let mut titles = BTreeSet::new();
    let mut kinds = BTreeSet::new();
    for index in 0..case.catalog.sites().len() {
        let site = case.catalog.sites()[index].clone();
        scene::select_tool(&mut session, &site).unwrap();
        let mut partial = false;
        let mut events = Vec::new();
        let baseline = session.wallet.area();
        let initial_pos = session.terrain.ground_position(site.direction).unwrap();
        if kinds.insert(site.id.family) {
            let mount = Drape::load(
                &session.assets,
                &site,
                &session.terrain,
                &session.frost,
                session.profile.identity().nominal_frost_thickness_m,
                false,
            )
            .unwrap();
            let snow = mount.mesh(&session.frost, 1.).unwrap();
            let VertexAttributeValues::Float32x3(p) =
                snow.attribute(Mesh::ATTRIBUTE_POSITION).unwrap()
            else {
                panic!("missing drape positions");
            };
            assert!(p.iter().flatten().all(|v| v.is_finite()));
            let VertexAttributeValues::Float32x4(colors) =
                snow.attribute(Mesh::ATTRIBUTE_COLOR).unwrap()
            else {
                panic!("missing drape coverage");
            };
            assert!(colors.iter().any(|c| c[3] > 0.9));
            assert!(colors.iter().any(|c| c[3] == 0.));
            // The camera is pointed at the visible snow rather than through
            // it. A discarded or empty drape must not be a pointer target.
            let pose = scene::camera_pose(&site, 0.);
            let mouse_ray = Ray3d::new(pose.translation, pose.forward());
            let cell = mount
                .pointer_cell(&snow, mouse_ray, &session.frost)
                .expect("real drape contact");
            let eye = pose.translation.as_dvec3();
            let point = aim_column(&site, &session, cell, eye).expect("reachable column");
            let pulse = heat_at(
                &mut session,
                &mut case,
                index,
                0.1,
                true,
                eye,
                (point - eye).try_normalize(),
            )
            .unwrap();
            assert!(pulse.changed && pulse.discovered.is_empty());
            assert!(session.frost.frost_cell(cell).unwrap() < crate::thaw::FULL_FROST);
            framing(&site);
        }
        let eye = scene::camera_pose(&site, index as f32 * 0.97)
            .translation
            .as_dvec3();
        for step in 0..350 {
            let point = aim_at_ice(&case, &session, index, eye).unwrap_or_else(|| {
                panic!("no actual camera contact at {:?}, step {}", site.id, step)
            });
            let ray = (point - eye).try_normalize().unwrap();
            let pulse = heat_at(
                &mut session,
                &mut case,
                index,
                proof::DT,
                true,
                eye,
                Some(ray),
            )
            .unwrap();
            events.extend(pulse.discovered);
            if case.book.contains(site.id) {
                break;
            }
            if pulse.changed && !case.book.exposure(site.id).unwrap().under_ice() {
                if index == 0 && !partial {
                    session.flush().unwrap();
                    let loaded =
                        load_global(&path, &session.profile, &session.assets, true).unwrap();
                    assert_eq!(case.catalog.project(&loaded.frost).unwrap(), case.book);
                    assert_eq!(
                        loaded.economy.area().to_bits(),
                        session.wallet.area().to_bits()
                    );
                }
                partial = true;
            }
        }
        println!(
            "{:?}: {} | {:.5} free | {:.5} m²",
            site.id.family,
            session.wallet.selected().name,
            case.book.exposure(site.id).unwrap().fraction(),
            session.wallet.area() - baseline
        );
        assert!(partial);
        assert_eq!(events, [site.id]);
        assert_eq!(case.book.recovered(), index + 1);
        assert_eq!(
            initial_pos,
            session.terrain.ground_position(site.direction).unwrap()
        );
        journal.show(&case, Some(site.id));
        assert_eq!(journal.selected, Some(site.id));
        assert_eq!(journal.family, site.id.family);
        journal.navigate(&case, PageAction::Study);
        assert_eq!(journal.study_id(&case), Some(site.id));
        journal.navigate(&case, PageAction::Study);
        assert_eq!(journal.study_id(&case), None);
        assert!(titles.insert(notes::label(site.id.family, Some(site.id)).title));
        let suffix = if site.id.slot == 0 {
            String::new()
        } else {
            assert!(notes::DETAIL_PLATES.contains(&(site.id.family, site.id.slot)));
            format!("_{}", site.id.slot)
        };
        let plate = session.assets.join(format!(
            "museum/illustrations/{}{suffix}.png",
            site.id.family.key()
        ));
        assert!(plate.is_file(), "missing plate {}", plate.display());
        journal.navigate(&case, PageAction::OtherFind);
        if site.id.slot > 0 {
            assert_ne!(journal.selected, Some(site.id));
        }
        journal.navigate(&case, PageAction::Close);
        assert!(!journal.open);
    }
    assert_eq!(kinds.len(), Family::ALL.len());
    assert_eq!(titles.len(), case.book.total());
    session.flush().unwrap();
    let loaded = load_global(&path, &session.profile, &session.assets, true).unwrap();
    assert_eq!(case.catalog.project(&loaded.frost).unwrap(), case.book);
    assert_eq!(
        loaded.economy.area().to_bits(),
        session.wallet.area().to_bits()
    );
    println!(
        "{} recovered from {}-byte standard globe file",
        case.book.total(),
        std::fs::metadata(&path).unwrap().len()
    );
    std::fs::remove_file(path).unwrap();
    std::fs::remove_dir(root).unwrap();
}

/// Conservative cylinder containing every point of the actual GLBs. Test
/// both ends of each generatrix at every lift frame and quarter orbit.
fn framing(site: &crate::museum::Site) {
    let part = crate::museum::display::Specimen::new(site.id, Transform::default());
    let bound = (scene::VERTICAL_FOV * 0.5).tan();
    for quarter in 0..4 {
        let camera = scene::camera_pose(site, quarter as f32 * std::f32::consts::FRAC_PI_2);
        let view = camera.compute_affine().inverse();
        for n in 0..32 {
            let time = n as f32 / 32.;
            let (lift, shown) = part.pose(site, time, *camera.left());
            assert_eq!(shown, Visibility::Inherited);
            for j in 0..72 {
                let (s, c) = (std::f32::consts::TAU * j as f32 / 72.).sin_cos();
                for h in [0., site.height_m as f32] {
                    let r = site.radius_m as f32;
                    let p = view.transform_point3(lift.transform_point(Vec3::new(s * r, h, c * r)));
                    assert!(
                        p.y.abs() < -p.z * bound && p.x.abs() < -p.z * bound * 16. / 9.,
                        "clipped {:?} at {time}, quarter {quarter}: {p}",
                        site.id
                    );
                }
            }
        }
        assert_eq!(part.pose(site, 1., *camera.left()).1, Visibility::Hidden);
    }
}

/// A simulated mouse sweep. Pick visible screen positions on the rendered cap
/// nearest remaining frost, then go exclusively through the real triangle pick.
/// The selected vertex is never passed on to the heater as a cell or a ray.
#[test]
fn museum_pointer_alone_can_release_each_family() {
    let (mut session, mut case) =
        Session::open(Path::new(env!("CARGO_MANIFEST_DIR")), true, false).unwrap();
    let mut families = BTreeSet::new();
    for index in 0..case.catalog.sites().len() {
        let site = case.catalog.sites()[index].clone();
        if !families.insert(site.id.family) {
            continue;
        }
        scene::select_tool(&mut session, &site).unwrap();
        let mount = Drape::load(
            &session.assets,
            &site,
            &session.terrain,
            &session.frost,
            session.profile.identity().nominal_frost_thickness_m,
            true,
        )
        .unwrap();
        let mut lifts = Vec::new();
        let mut hits = 0;
        for _ in 0..100 {
            let outer = case.catalog.remaining_cell(&session.frost, index).unwrap();
            let dir = session.frost.cell_direction(outer).unwrap();
            let target = site
                .frame
                .body_to_local(session.terrain.ground_position(dir).unwrap())
                .as_vec3();
            let mesh = mount.mesh(&session.frost, 1.).unwrap();
            let VertexAttributeValues::Float32x3(p) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap()
            else {
                panic!("no drape")
            };
            let VertexAttributeValues::Float32x4(colors) =
                mesh.attribute(Mesh::ATTRIBUTE_COLOR).unwrap()
            else {
                panic!("missing coverage")
            };
            let mut candidates = p
                .iter()
                .zip(colors)
                .filter(|(_, color)| color[3] > 0.)
                .map(|(p, _)| Vec3::from_array(*p))
                .collect::<Vec<_>>();
            candidates.sort_unstable_by_key(|v| v.xz().distance_squared(target.xz()).to_bits());
            let mut stroke = None;
            let v_bound = (scene::VERTICAL_FOV * 0.5).tan();
            'sweep: for quarter in 0..4 {
                let pose = scene::camera_pose(&site, quarter as f32 * std::f32::consts::FRAC_PI_2);
                for &v in candidates.iter().take(24) {
                    let screen = pose.compute_affine().inverse().transform_point3(v);
                    let u = (screen.x / (-screen.z * v_bound) * 9. / 16. + 1.) * 640.;
                    let w = (1. - screen.y / (-screen.z * v_bound)) * 360.;
                    // Snap to a physical pixel in the 720p viewport between the HUD labels.
                    if !(1.0..1279.).contains(&u) || !(94.0..600.).contains(&w) {
                        continue;
                    }
                    let pixel = Vec3::new(
                        (u.round() / 640. - 1.) * v_bound * 16. / 9.,
                        (1. - w.round() / 360.) * v_bound,
                        -1.,
                    );
                    let ray =
                        Ray3d::new(pose.translation, Dir3::new(pose.rotation * pixel).unwrap());
                    let Some(cell) = mount.pointer_cell(&mesh, ray, &session.frost) else {
                        continue;
                    };
                    let eye = pose.translation.as_dvec3();
                    if let Some(point) = aim_column(&site, &session, cell, eye) {
                        stroke = Some((eye, (point - eye).normalize()));
                        break 'sweep;
                    }
                }
            }
            let (eye, forward) = stroke.unwrap_or_else(|| {
                panic!(
                    "no visible lip on {:?} at {:.4}",
                    site.id,
                    case.book.exposure(site.id).unwrap().fraction()
                )
            });
            let pulse = heat_at(
                &mut session,
                &mut case,
                index,
                0.1,
                true,
                eye,
                Some(forward),
            )
            .unwrap();
            if pulse.changed {
                hits += 1;
            }
            lifts.extend(pulse.discovered);
            if case.book.contains(site.id) {
                break;
            }
        }
        assert_eq!(
            lifts,
            [site.id],
            "pointer {:?} {:.4}",
            site.id,
            case.book.exposure(site.id).unwrap().fraction()
        );
        println!("{:?}: {hits} accepted pointer steps", site.id.family);
    }
    assert_eq!(families.len(), Family::ALL.len());
}
