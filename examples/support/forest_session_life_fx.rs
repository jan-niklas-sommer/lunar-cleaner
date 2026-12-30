//! E333/E334 fire, steam, line, float and sound of the living planet. Drawn
//! only: no heat, no light energy for the thaw, no contact.
use super::*;
use crate::native_audio::{AudioGroup, NativeAudioGroups};
use ambient_life::models as m;
use bevy::audio::{SpatialAudioSink, SpatialListener, SpatialScale, Volume};
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use std::f32::consts::{FRAC_PI_3, TAU};

const FIRE_ATLAS: &str = "forest/claude/effekte/kaminfeuer.png";
const STEAM_ATLAS: &str = "forest/claude/effekte/dampf.png";
const LINE_PARTS: usize = 7;

#[derive(Resource)]
struct FxAssets {
    fire: Handle<StandardMaterial>,
    steam: Handle<StandardMaterial>,
    spark: Handle<StandardMaterial>,
    line: Handle<StandardMaterial>,
    fire_cells: Vec<Handle<Mesh>>,
    steam_cells: Vec<Handle<Mesh>>,
    dot: Handle<Mesh>,
    thread: Handle<Mesh>,
    images: [Handle<Image>; 2],
}

pub(super) fn install(app: &mut App, root: &Path) {
    let root = root.to_owned();
    app.init_resource::<LifeAudio>()
        .add_systems(Startup, move |world: &mut World| load(world, &root))
        .add_systems(PostUpdate, draw_lines.after(bevy::transform::TransformSystems::Propagate)
            .before(bevy::camera::visibility::VisibilitySystems::CheckVisibility));
}
fn load(world: &mut World, root: &Path) {
    let images = [FIRE_ATLAS, STEAM_ATLAS].map(|p| world.resource::<AssetServer>().load(p));
    let mut painted = |image: &Handle<Image>, color: LinearRgba| {
        world.resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial {
            base_color: color.into(),
            base_color_texture: Some(image.clone()),
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            double_sided: true,
            cull_mode: None,
            ..default()
        })
    };
    let fire = painted(&images[0], LinearRgba::rgb(1.35, 1.2, 1.1));
    let steam = painted(&images[1], LinearRgba::new(1., 0.98, 0.95, 0.30));
    let mut plain = |base_color: LinearRgba, unlit| {
        world.resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial { base_color: base_color.into(), unlit, ..default() })
    };
    let spark = plain(LinearRgba::rgb(2.4, 1.1, 0.28), true);
    let line = plain(LinearRgba::rgb(0.62, 0.64, 0.62), false);
    let mut meshes = world.resource_mut::<Assets<Mesh>>();
    let assets = FxAssets {
        fire, steam, spark, line,
        fire_cells: cells(&mut meshes, 6, 4, 0.955),
        steam_cells: cells(&mut meshes, 4, 4, 0.85),
        dot: meshes.add(Sphere::new(1.).mesh().ico(1).unwrap()),
        thread: meshes.add(Cylinder::new(0.0022, 1.).mesh().resolution(5).without_caps()),
        images,
    };
    world.insert_resource(assets);
    LifeAudio::load(world, root);
}
/// One upright card per atlas cell, origin at the painted pivot.
fn cells(meshes: &mut Assets<Mesh>, columns: usize, rows: usize, pivot: f32) -> Vec<Handle<Mesh>> {
    (0..columns * rows).map(|i| {
        let mut card = Mesh::from(Rectangle::new(1., 1.)).translated_by(Vec3::Y * (pivot - 0.5));
        if let Some(VertexAttributeValues::Float32x2(uvs)) = card.attribute_mut(Mesh::ATTRIBUTE_UV_0) {
            for uv in uvs {
                uv[0] = (uv[0] + (i % columns) as f32) / columns as f32;
                uv[1] = (uv[1] + (i / columns) as f32) / rows as f32;
            }
        }
        meshes.add(card)
    }).collect()
}

#[derive(Default)]
pub(super) struct SceneFx {
    root: Option<Entity>,
    flames: Vec<Entity>,
    embers: Vec<Entity>,
    light: Option<Entity>,
    steam: Vec<Entity>,
    float: Option<Entity>,
    line: Vec<Entity>,
    /// Held rod and its tip once it was found.
    rod: Option<(Entity, Option<Entity>)>,
    tip: Option<DVec3>,
    drawn: bool,
}
impl SceneFx {
    pub(super) fn spawn(world: &mut World, place: &Place, frame: LocalFrame) -> Self {
        let mut fx = Self::default();
        let fishing = matches!(place.role, Role::ShoreAngler | Role::BoatAngler);
        if !fishing && !matches!(place.role, Role::Fire | Role::Cook) {
            return fx;
        }
        world.resource_scope(|world, a: Mut<FxAssets>| {
            let flat = || (NotShadowCaster, NotShadowReceiver, SceneContactTag::Ignore);
            let root = world.spawn((LifeOwned, Name::new("Life effects"), local(frame, &place.frame), Visibility::Hidden)).id();
            fx.root = Some(root);
            let mut card = |mesh: &Handle<Mesh>, material: &Handle<StandardMaterial>| {
                world.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(material.clone()), Transform::from_scale(Vec3::ZERO), Visibility::Inherited, flat(), ChildOf(root))).id()
            };
            match place.role {
                Role::Fire => {
                    fx.flames = (0..3).map(|_| card(&a.fire_cells[0], &a.fire)).collect();
                    fx.embers = (0..11).map(|_| card(&a.dot, &a.spark)).collect();
                    fx.light = Some(world.spawn((
                        PointLight { color: Color::srgb(1., 0.66, 0.36), intensity: 0., radius: 0.25, ..default() },
                        Transform::from_translation(m::ANKER_FLAMME.as_vec3() + Vec3::Y * 0.55), ChildOf(root),
                    )).id());
                }
                Role::Cook => fx.steam = (0..10).map(|_| card(&a.steam_cells[0], &a.steam)).collect(),
                _ => {
                    fx.line = (0..LINE_PARTS).map(|_| world.spawn((
                        LifeOwned, Mesh3d(a.thread.clone()), MeshMaterial3d(a.line.clone()), Transform::default(),
                        Visibility::Hidden, NoFrustumCulling, flat(),
                    )).id()).collect();
                    let scene = WorldAssetRoot(world.resource::<AssetServer>().load(GltfAssetLabel::Scene(0).from_asset(model_asset(&m::SCHWIMMER, 0))));
                    fx.float = Some(world.spawn((LifeOwned, scene, local(frame, &place.frame), Visibility::Hidden)).id());
                }
            }
        });
        fx
    }
    pub(super) fn roots(&self) -> impl Iterator<Item = Entity> + '_ {
        self.root.into_iter().chain(self.float).chain(self.line.iter().copied())
    }
    pub(super) fn ready(&self, world: &mut World) -> bool {
        if self.root.is_none() {
            return true;
        }
        let a = world.resource::<FxAssets>();
        if !a.images.iter().all(|i| world.resource::<Assets<Image>>().contains(i)) {
            return false;
        }
        let Some(float) = self.float else { return true };
        if !world.get::<WorldInstance>(float).is_some_and(|i| world.resource::<WorldInstanceSpawner>().instance_is_ready(**i)) {
            return false;
        }
        for e in descendants(world, float) {
            if world.get::<Mesh3d>(e).is_some() && world.get::<SceneContactTag>(e) != Some(&SceneContactTag::Ignore) {
                world.entity_mut(e).insert(SceneContactTag::Ignore);
            }
        }
        true
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn present(&mut self, world: &mut World, place: &Place, frame: LocalFrame, shown: bool, own: f64, out: f32, rod: Option<(Entity, Frame)>, s: &LifeSettings) {
        let Some(root) = self.root else { return };
        let seen = if shown { Visibility::Inherited } else { Visibility::Hidden };
        let show = |world: &mut World, e: Entity, at: Option<Transform>, seen: Visibility| {
            if let Some(mut v) = world.get_mut::<Visibility>(e) {
                v.set_if_neq(seen);
            }
            if let (Some(at), Some(mut t)) = (at, world.get_mut::<Transform>(e)) {
                t.set_if_neq(at);
            }
        };
        show(world, root, Some(local(frame, &place.frame)), seen);
        let t = own.rem_euclid(3600.) as f32;
        let (fire, steam) = {
            let a = world.resource::<FxAssets>();
            (a.fire_cells.clone(), a.steam_cells.clone())
        };
        let turn_page = |world: &mut World, e: Entity, page: &Handle<Mesh>| {
            if let Some(mut m) = world.get_mut::<Mesh3d>(e) && m.0 != *page {
                m.0 = page.clone();
            }
        };
        let flame = m::ANKER_FLAMME.as_vec3();
        // Three standing cards seen from every side, each at its own pace.
        for (i, &e) in self.flames.iter().enumerate() {
            let (phase, speed, wide, high) = [(0.35, 0.83, 0.78, 0.92), (0., 1., -0.70, 0.80), (0.62, 1.16, 0.60, 0.62)][i];
            turn_page(world, e, &fire[((t * speed * 14.) + phase * fire.len() as f32) as usize % fire.len()]);
            let at = Transform::from_translation(flame + Vec3::Y * 0.02).with_rotation(Quat::from_rotation_y(i as f32 * FRAC_PI_3 + 0.4))
                .with_scale(Vec3::new(wide, high, 1.));
            show(world, e, Some(at), Visibility::Inherited);
        }
        for (i, &e) in self.embers.iter().enumerate() {
            let seed = i as f32 * 0.618;
            let clock = t / (1.7 + 1.1 * seed.fract()) + seed;
            let (life, turn) = (clock.fract(), clock.floor());
            let a = (turn * 12.9898 + seed * 78.233).sin() * TAU;
            let wide = 0.10 + 0.16 * life + 0.05 * (life * 9. + seed * 6.).sin();
            let at = flame + Vec3::new(a.cos() * wide, 0.2 + 1.35 * life, a.sin() * wide);
            show(world, e, Some(Transform::from_translation(at).with_scale(Vec3::splat(0.0075 * (1. - life) * (life * 12.).min(1.)))), Visibility::Inherited);
        }
        if let Some(mut light) = self.light.and_then(|e| world.get_mut::<PointLight>(e)) {
            let flicker = 1. + 0.10 * (t * 7.3).sin() + 0.07 * (t * 12.7 + 1.3).sin() + 0.05 * (t * 23.1 + 0.4).sin();
            light.range = s.feuer_reichweite_m as f32;
            light.intensity = if shown { s.feuer_lumen as f32 * flicker } else { 0. };
        }
        for (i, &e) in self.steam.iter().enumerate() {
            let phase = (i / 2) as f32 / 5.;
            let clock = t / 3.4 + phase;
            let (age, turn) = (clock.fract(), clock.floor());
            turn_page(world, e, &steam[(age * steam.len() as f32) as usize % steam.len()]);
            let side = ((turn + phase * 7.) * 2.4).sin() * 0.05;
            let at = m::ANKER_TOPF.as_vec3() + Vec3::new(side + 0.04 * age * age, 0.32 * age, 0.4 * side);
            let size = 0.16 + 0.18 * age;
            show(world, e, Some(Transform::from_translation(at).with_rotation(Quat::from_rotation_y((i % 2) as f32 * TAU / 4. + 0.5))
                .with_scale(Vec3::new(size, size, 1.))), Visibility::Inherited);
        }
        // Float and line.
        let (Some(float), Some(level), Some((rod, stand))) = (self.float, place.water_m, rod) else { return };
        if self.rod.map(|r| r.0) != Some(rod) {
            self.rod = Some((rod, None));
        }
        let far = if place.role == Role::BoatAngler { 3. } else { 4. };
        let up = stand.up;
        let bob = 0.012 * (own * 1.7).sin() + 0.007 * (own * 2.9 + 1.).sin();
        let water = stand.point(DVec3::new(0.12 * (own * 0.23).sin(), 0., -far)).normalize() * (level + bob);
        let hang = self.tip.unwrap_or(stand.point(DVec3::new(0., 2., -1.5))) - up * 0.55;
        let k = f64::from(out);
        // Pulled in and thrown out in a low arc.
        let at = hang.lerp(water, k) + up * (1.1 * k * (1. - k) * 4. * 0.45);
        let lean = 0.10 * (own * 1.3).sin();
        if let Some(f) = Frame::looking(at, up + stand.right * lean, -stand.back) {
            show(world, float, Some(local(frame, &f)), seen);
        }
        self.drawn = shown;
        for &e in &self.line {
            show(world, e, None, seen);
        }
    }
    pub(super) fn sounds(&self, place: &Place, _own: f64, out: &mut Vec<Sound>) {
        if place.role == Role::Fire {
            out.push(Sound { cue: Cue::Fire, id: place.id, body: place.frame.origin, pick: 0 });
        }
    }
}
/// The whole boat with its angler rides the same small swell.
pub(super) fn rock(place: &Place, part: &Frame, t: f64) -> Frame {
    let f = place.frame;
    let (roll, nod) = (0.022 * (t * 0.9).sin() + 0.010 * (t * 1.7 + 1.).sin(), 0.014 * (t * 0.7 + 2.).sin());
    let sway = |d: DVec3| {
        let q = DQuat::from_axis_angle(f.back, roll) * DQuat::from_axis_angle(f.right, nod);
        q * d
    };
    let lift = f.up * (0.014 * (t * 1.1).sin());
    Frame { origin: f.origin + sway(part.origin - f.origin) + lift, right: sway(part.right), up: sway(part.up), back: sway(part.back) }
}

/// Runs after the skeleton is in its final place, so the line never lags.
fn draw_lines(world: &mut World) {
    if !world.contains_resource::<NativeLife>() || !world.contains_resource::<Pilot>() {
        return;
    }
    world.resource_scope(|world, mut life: Mut<NativeLife>| {
        let frame = world.resource::<Pilot>().frame;
        for scene in life.scenes.values_mut() {
            let up = frame.vector_to_local(scene.place.frame.up).as_vec3();
            let fx = &mut scene.fx;
            let (Some((rod, tip)), Some(float)) = (&mut fx.rod, fx.float) else { continue };
            if tip.is_none() {
                *tip = descendants(world, *rod).into_iter().find(|e| world.get::<Name>(*e).is_some_and(|n| n.as_str() == "Spitze"));
            }
            let Some(a) = tip.and_then(|e| world.get::<GlobalTransform>(e)).map(GlobalTransform::translation) else { continue };
            fx.tip = Some(frame.local_to_body(a.as_dvec3()));
            let Some(b) = world.get::<GlobalTransform>(float).map(GlobalTransform::translation) else { continue };
            if !fx.drawn {
                continue;
            }
            let sag = 0.05 * a.distance(b);
            let point = |k: f32| a.lerp(b, k) - up * (4. * k * (1. - k) * sag);
            for (i, &e) in fx.line.iter().enumerate() {
                let (p, q) = (point(i as f32 / LINE_PARTS as f32), point((i + 1) as f32 / LINE_PARTS as f32));
                let d = q - p;
                let Some(along) = d.try_normalize() else { continue };
                let t = Transform::from_translation((p + q) * 0.5).with_rotation(Quat::from_rotation_arc(Vec3::Y, along))
                    .with_scale(Vec3::new(1., d.length(), 1.));
                if let Ok(mut e) = world.get_entity_mut(e) {
                    e.insert((t, GlobalTransform::from(t)));
                }
            }
        }
    });
}

// --- sound -----------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Cue {
    Fire,
    Axe,
    Float,
    Song,
}
impl Cue {
    /// Local loudness and audible distance, well below voices and tools.
    const fn mix(self) -> (f32, f64) {
        match self {
            Self::Fire => (0.10, 15.),
            Self::Axe => (0.10, 42.),
            Self::Float => (0.05, 14.),
            Self::Song => (0.06, 34.),
        }
    }
}
pub(super) struct Sound {
    cue: Cue,
    id: LifeId,
    body: DVec3,
    pick: u64,
}
impl Sound {
    pub(super) fn struck(clip: &str, place: &Place, at: &Frame, own: f64) -> Option<Self> {
        let pick = place.id.hash(500 + (own * 3.) as u64);
        let (cue, body) = match clip {
            "Hacken" => (Cue::Axe, place.frame.origin),
            "Singen" => (Cue::Song, at.origin),
            c if c.starts_with("Auswerfen") => (Cue::Float, at.point(DVec3::NEG_Z * 3.5)),
            _ => return None,
        };
        Some(Self { cue, id: place.id, body, pick })
    }
}
struct Voice {
    entity: Entity,
    cue: Cue,
    id: LifeId,
    body: DVec3,
    local: f32,
}
#[derive(Component)]
struct OwnedLifeListener;
#[derive(Resource, Default)]
struct LifeAudio {
    clips: BTreeMap<Cue, Vec<Handle<pcm::PcmClip>>>,
    voices: Vec<Voice>,
    listener: Option<Entity>,
}
impl LifeAudio {
    fn load(world: &mut World, root: &Path) {
        let own = "forest/claude/village_life/klang/";
        let files: [(Cue, Vec<String>); 4] = [
            (Cue::Fire, vec![format!("{own}lagerfeuer.wav")]),
            (Cue::Axe, (0..3).map(|i| format!("{own}axt_{i}.wav")).collect()),
            (Cue::Float, vec![format!("{own}schwimmer.wav")]),
            (Cue::Song, global_weather::ambience::CALL_PATHS.iter().map(|p| (*p).to_owned()).collect()),
        ];
        let mut clips = world.resource_mut::<Assets<pcm::PcmClip>>();
        let mut bank = BTreeMap::new();
        for (cue, paths) in files {
            let found: Result<Vec<_>, String> = paths.iter().map(|p| {
                let bytes = std::fs::read(root.join(p)).map_err(|e| format!("{p}: {e}"))?;
                pcm::PcmClip::from_wav(&bytes).map(|c| clips.add(c)).map_err(|e| format!("{p}: {e}"))
            }).collect();
            match found {
                Ok(list) => {
                    bank.insert(cue, list);
                }
                Err(e) => error!("E334_LIFE_AUDIO original missing: {e}"),
            }
        }
        world.resource_mut::<LifeAudio>().clips = bank;
    }
    fn stop(&mut self, world: &mut World) {
        for v in self.voices.drain(..) {
            if let Ok(e) = world.get_entity_mut(v.entity) {
                e.despawn();
            }
        }
        if let Some(mut e) = self.listener.take().and_then(|e| world.get_entity_mut(e).ok())
            && e.contains::<OwnedLifeListener>()
        {
            e.remove::<(OwnedLifeListener, SpatialListener)>();
        }
    }
}
pub(super) fn silence(world: &mut World) {
    if world.contains_resource::<LifeAudio>() {
        world.resource_scope(|world, mut audio: Mut<LifeAudio>| audio.stop(world));
    }
}
/// Same silence rules as the other world loops: menu, map, seat, lost focus.
fn audible(world: &mut World) -> Option<(Entity, f32, f32)> {
    if world.get_resource::<cozy_menu::FieldState>().is_none_or(|s| !s.is_hidden())
        || world.get_resource::<native_interface::NativeMapFrame>().is_some_and(|m| m.blocks_input())
        || world.get_resource::<fleet::Fleet>().is_some_and(|f| f.seated() || f.garage_open())
        || world.resource::<NativeSessionPlay>().shop
    {
        return None;
    }
    let mut windows = world.query_filtered::<&Window, With<PrimaryWindow>>();
    if !windows.single(world).ok()?.focused {
        return None;
    }
    let mut cameras = world.query_filtered::<(Entity, &Camera), With<GlobalCamera>>();
    let camera = cameras.single(world).ok().filter(|(_, c)| c.is_active)?.0;
    let master = world.get_resource::<GlobalVolume>()?.volume.to_linear();
    let group = world.get_resource::<NativeAudioGroups>()?.gain(AudioGroup::Ambience);
    (master.is_finite() && group.is_finite()).then_some((camera, master, group))
}
pub(super) fn present_sounds(world: &mut World, frame: LocalFrame, bodies: &[DVec3], wanted: Vec<Sound>, dt: f64) {
    world.resource_scope(|world, mut audio: Mut<LifeAudio>| {
        let Some((camera, master, group)) = audible(world) else { return audio.stop(world) };
        let near = |at: DVec3, cue: Cue| {
            let (gain, reach) = cue.mix();
            // The listener sits on the first camera.
            let d = bodies.first().map_or(f64::INFINITY, |b| b.distance(at));
            let k = (1. - d / reach).clamp(0., 1.) as f32;
            gain * k * k * group
        };
        let loops: BTreeSet<LifeId> = wanted.iter().filter(|w| w.cue == Cue::Fire).map(|w| w.id).collect();
        let alpha = (1. - (-dt.min(0.25) / 0.25).exp()) as f32;
        audio.voices.retain_mut(|v| {
            // One shots remove themselves when they have ended.
            if world.get_entity(v.entity).is_err() {
                return false;
            }
            if v.cue == Cue::Fire && !loops.contains(&v.id) {
                world.despawn(v.entity);
                return false;
            }
            let target = near(v.body, v.cue);
            v.local += (target - v.local) * alpha;
            let at = Transform::from_translation(frame.body_to_local(v.body).as_vec3());
            world.entity_mut(v.entity).insert(at);
            if let Some(mut sink) = world.get_mut::<SpatialAudioSink>(v.entity) {
                sink.set_volume(Volume::Linear(v.local * master));
            }
            true
        });
        let fresh: Vec<Sound> = wanted.into_iter()
            .filter(|w| !audio.voices.iter().any(|v| v.id == w.id && v.cue == w.cue))
            .filter(|w| near(w.body, w.cue) > 0.0004).collect();
        if audio.voices.is_empty() && fresh.is_empty() {
            return audio.stop(world);
        }
        let mut q = world.query_filtered::<Entity, With<SpatialListener>>();
        match q.iter(world).take(2).collect::<Vec<_>>().as_slice() {
            [e] if *e == camera => {}
            [] => {
                world.entity_mut(camera).insert((SpatialListener::new(0.3), OwnedLifeListener));
                audio.listener = Some(camera);
            }
            _ => return audio.stop(world),
        }
        for w in fresh {
            let songs = audio.voices.iter().filter(|v| v.cue == w.cue).count();
            if songs >= 2 || audio.voices.len() >= 6 {
                continue;
            }
            let Some(list) = audio.clips.get(&w.cue) else { continue };
            let clip = list[(w.pick % list.len() as u64) as usize].clone();
            let looped = w.cue == Cue::Fire;
            // A loop swells in; a blow has to be there at once.
            let local = near(w.body, w.cue) * if looped { alpha } else { 1. };
            let mode = if looped { PlaybackSettings::LOOP } else { PlaybackSettings::DESPAWN };
            let entity = world.spawn((
                LifeOwned, Name::new("Life sound"), AudioPlayer(clip),
                mode.with_volume(Volume::Linear(local)).with_spatial(true).with_spatial_scale(SpatialScale::new(0.08)),
                Transform::from_translation(frame.body_to_local(w.body).as_vec3()),
            )).id();
            audio.voices.push(Voice { entity, cue: w.cue, id: w.id, body: w.body, local });
        }
    });
}
