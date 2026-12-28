//! E286 isolated, scene-derived vegetation snow for the interactive asset field.
//! No production layout, frost ledger or procedural replacement foliage.
#[path = "vegetation_cap_geometry.rs"]
mod geometry;
use crate::asset_testfield_snow::TestFieldHeatInput;
use bevy::{prelude::*, transform::TransformSystems, world_serialization::WorldInstanceReady};
use geometry::{Anchor, Face, Surface};
use std::collections::BTreeMap;

#[derive(Component)]
pub struct TestVegetationRoot {
    pub path: String,
}
#[derive(Component)]
struct SourceReady;
#[derive(Component)]
struct Prepared;
#[derive(Resource)]
struct SnowMaterial(Handle<StandardMaterial>);
struct Cap {
    entity: Entity,
    handle: Handle<Mesh>,
    surface: Surface,
    initial: Vec<Anchor>,
    initial_indices: Vec<u32>,
    centre: Vec3,
    radius: f32,
    last_refine: Option<Vec3>,
}
#[derive(Resource, Default)]
struct Caps(BTreeMap<Entity, Cap>);

pub fn install(app: &mut App) {
    app.init_resource::<Caps>()
        .add_systems(Startup, setup)
        .add_observer(ready)
        .add_systems(
            PostUpdate,
            (collect, animate)
                .chain()
                .after(TransformSystems::Propagate),
        );
}
fn setup(
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut mats: ResMut<Assets<StandardMaterial>>,
) {
    commands.insert_resource(SnowMaterial(geometry::snow_material(&assets, &mut mats)));
}
fn ready(
    event: On<WorldInstanceReady>,
    roots: Query<(), With<TestVegetationRoot>>,
    mut commands: Commands,
) {
    if roots.contains(event.entity) {
        commands.entity(event.entity).insert(SourceReady);
    }
}
fn collect(
    mut commands: Commands,
    roots: Query<
        (Entity, &TestVegetationRoot, &GlobalTransform),
        (With<SourceReady>, Without<Prepared>),
    >,
    children: Query<&Children>,
    sources: Query<(
        &Mesh3d,
        &GlobalTransform,
        Option<&Name>,
        Option<&InheritedVisibility>,
    )>,
    mat: Res<SnowMaterial>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut caps: ResMut<Caps>,
) {
    // One root per frame; original assets remain untouched. Each root has a
    // unique mutable cap mesh, so melting one tree cannot affect another.
    for (root, marker, global) in &roots {
        let stem = marker.path.as_str();
        let tree = stem.contains("/trees/") || stem.contains("/conifers/");
        let mut st = geometry::style(stem, tree, 0);
        // 44 specimens, preserve every eligible family instead of one huge root consuming memory.
        st.cap = st.cap.min(if tree { 2600 } else { 700 });
        let from_world = global.affine().inverse();
        let mut faces = Vec::<Face>::new();
        let mut pending = false;
        let mut found = false;
        for child in children.iter_descendants(root) {
            let Ok((handle, g, name, visibility)) = sources.get(child) else {
                continue;
            };
            if visibility.is_some_and(|v| !v.get())
                || name.is_some_and(|n| n.as_str().starts_with("COL_"))
            {
                continue;
            }
            found = true;
            let Some(mesh) = meshes.get(&handle.0) else {
                pending = true;
                break;
            };
            geometry::extract(mesh, &(from_world * g.affine()), st, &mut faces);
        }
        if pending || !found {
            continue;
        }
        let exposed = geometry::exposed_faces(faces, st);
        let selected = geometry::choose_faces(&exposed, global, st);
        let surface = geometry::surface(&selected, st.depth, |_, _| 1.);
        if surface.anchors.is_empty() {
            commands.entity(root).insert(Prepared);
            info!("E286 vegetation has no upward eligible faces: {}", stem);
            break;
        }
        let initial = surface.anchors.clone();
        let initial_indices = surface.indices.clone();
        let lo = initial
            .iter()
            .fold(Vec3::splat(f32::INFINITY), |v, a| v.min(a.base));
        let hi = initial
            .iter()
            .fold(Vec3::splat(f32::NEG_INFINITY), |v, a| v.max(a.base));
        let centre = (lo + hi) * 0.5;
        let radius = centre.distance(hi) + 0.25;
        let handle = meshes.add(geometry::mesh_from_anchors(
            &surface.anchors,
            &surface.indices,
        ));
        let entity = commands
            .spawn((
                Name::new("E286 actual vegetation snow"),
                Mesh3d(handle.clone()),
                MeshMaterial3d(mat.0.clone()),
                Transform::IDENTITY,
            ))
            .id();
        info!(
            "E286 VEGETATION_CAP_READY {} source_faces={} cap_faces={} vertices={}",
            stem,
            exposed.len(),
            selected.len(),
            surface.anchors.len()
        );
        caps.0.insert(
            root,
            Cap {
                entity,
                handle,
                surface,
                initial,
                initial_indices,
                centre,
                radius,
                last_refine: None,
            },
        );
        commands.entity(root).insert(Prepared);
        break;
    }
}
// Möller–Trumbore on the actual currently rendered cap triangles. Interpolated
// alpha is only used to reject fully collapsed geometry, never to fade snow.
fn hit_triangle(origin: Vec3, dir: Vec3, a: Anchor, b: Anchor, c: Anchor) -> Option<f32> {
    let p = Vec3::from_array(a.position());
    let q = Vec3::from_array(b.position());
    let r = Vec3::from_array(c.position());
    let e = q - p;
    let f = r - p;
    let h = dir.cross(f);
    let det = e.dot(h);
    if det.abs() < 1e-8 {
        return None;
    }
    let s = origin - p;
    let u = s.dot(h) / det;
    if !(0. ..=1.).contains(&u) {
        return None;
    }
    let v = dir.dot(s.cross(e)) / det;
    if v < 0. || u + v > 1. {
        return None;
    }
    let t = f.dot(s.cross(e)) / det;
    let visible = (if a.shown > 0.0001 { 1. } else { 0. }) * (1. - u - v)
        + (if b.shown > 0.0001 { 1. } else { 0. }) * u
        + (if c.shown > 0.0001 { 1. } else { 0. }) * v;
    (t > 0.01 && visible > 0.0001).then_some(t)
}
fn animate(
    input: Option<Res<TestFieldHeatInput>>,
    roots: Query<(), With<TestVegetationRoot>>,
    mut caps: ResMut<Caps>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut commands: Commands,
) {
    caps.0.retain(|root, cap| {
        if roots.contains(*root) {
            true
        } else {
            commands.entity(cap.entity).despawn();
            meshes.remove(cap.handle.id());
            false
        }
    });
    let Some(input) = input else { return };
    if input.reset {
        for cap in caps.0.values_mut() {
            cap.surface.anchors.clone_from(&cap.initial);
            cap.surface.indices.clone_from(&cap.initial_indices);
            cap.last_refine = None;
            if let Some(mut mesh) = meshes.get_mut(&cap.handle) {
                *mesh = geometry::mesh_from_anchors(&cap.surface.anchors, &cap.surface.indices);
            }
        }
        return;
    }
    if !input.held
        || !input.origin.is_finite()
        || !input.radius_m.is_finite()
        || input.radius_m <= 0.
        || !input.dt_s.is_finite()
    {
        return;
    }
    let Some(dir) = input.direction.try_normalize() else {
        return;
    };
    let radius = input.radius_m.clamp(0.02, 40.);
    let mut nearest = input.hit_limit();
    let mut selected = None;
    for (root, cap) in &caps.0 {
        let delta = cap.centre - input.origin;
        let along = delta.dot(dir);
        if along < -cap.radius
            || along > nearest + cap.radius
            || (delta - dir * along).length_squared() > cap.radius * cap.radius
        {
            continue;
        }
        for ids in cap.surface.indices.chunks_exact(3) {
            let [a, b, c] = [ids[0], ids[1], ids[2]].map(|i| cap.surface.anchors[i as usize]);
            if let Some(t) = hit_triangle(input.origin, dir, a, b, c) {
                if t < nearest {
                    nearest = t;
                    selected = Some(*root);
                }
            }
        }
    }
    let Some(root) = selected else { return };
    let cap = caps.0.get_mut(&root).expect("selected cap");
    let point = input.origin + dir * nearest;
    if cap
        .last_refine
        .is_none_or(|p| p.distance(point) > radius * 0.4)
    {
        let allowance = 30000usize
            .saturating_sub(cap.surface.anchors.len())
            .min(2500);
        cap.surface.refine(&[(point, radius)], allowance);
        cap.last_refine = Some(point);
    }
    let amount = input.dt_s.clamp(0., 0.1) * 2.5;
    let mut dirty = false;
    for anchor in &mut cap.surface.anchors {
        let d = anchor.base.distance(point) / radius;
        if d >= 1. {
            continue;
        }
        let w = (1. - d).clamp(0., 1.);
        let w = w * w * (3. - 2. * w);
        let next = (anchor.shown - amount * w).max(0.);
        dirty |= next != anchor.shown;
        anchor.shown = next;
        anchor.target = next;
    }
    if dirty {
        if let Some(mut mesh) = meshes.get_mut(&cap.handle) {
            *mesh = geometry::mesh_from_anchors(&cap.surface.anchors, &cap.surface.indices);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn actual_thickness_and_ray() {
        let f = Face::new([Vec3::ZERO, Vec3::Z, Vec3::X]).unwrap();
        let s = geometry::surface(&[f], 0.1, |_, _| 1.);
        let mut a = s.anchors[0];
        let initial = Vec3::from_array(a.position());
        a.shown = 0.5;
        let mid = Vec3::from_array(a.position());
        assert!(mid.distance(a.base) < initial.distance(a.base));
        a.shown = 0.;
        assert_eq!(Vec3::from_array(a.position()), a.base);
        assert_eq!(a.rgba()[3], 0.);
        assert_eq!(s.anchors[0].rgba()[3], 1.);
    }
}
