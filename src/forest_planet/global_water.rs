//! E254 optical-only water for the existing clipped spherical stream meshes.
//! One shared forward-blended material, no separate water geometry, camera,
//! simulation, or frosted-area changes. Explicit High reflection candidate
//! may reuse the existing camera's opaque-colour copy and depth prepass.
use bevy::{
    asset::AssetEventSystems,
    camera::{CameraMainTextureUsages, CameraUpdateSystems, Hdr, MainPassResolutionOverride, visibility::RenderLayers},
    core_pipeline::prepass::DepthPrepass,
    pbr::{ExtendedMaterial, MaterialExtension, MaterialPlugin, ScreenSpaceTransmission, ScreenSpaceTransmissionQuality},
    math::DVec3,
    mesh::{Indices,PrimitiveTopology,VertexAttributeValues},
    prelude::*,
    render::{render_resource::{AsBindGroup, TextureFormat, TextureFormatFeatureFlags, TextureUsages, WgpuFeatures},
        renderer::{RenderAdapter, RenderDevice}, view::Msaa},
    shader::ShaderRef,
};
use crate::{preview_streaming_mesh::SurfaceVertex,terrain::WaterKind};

/// These profiles control the optical detail only. High deliberately does
/// NOT advertise accepted SSR: the separately opted-in forward reflection
/// candidate still needs real shader, native visual and GPU-budget proof.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GlobalWaterQuality {
    Low,
    #[default]
    Medium,
    High,
}
#[derive(Resource, Clone, Copy, Debug)]
pub struct GlobalWaterSettings {
    pub quality: GlobalWaterQuality,
    pub reduced_motion: bool,
    /// Linear scene-light colours from the existing E252 sky/light owner.
    /// Safe defaults remain usable when no probe/sky provider is connected.
    pub sky_horizon: Vec3,
    pub sky_zenith: Vec3,
}
impl Default for GlobalWaterSettings {
    fn default() -> Self {
        Self {
            quality: GlobalWaterQuality::Medium,
            reduced_motion: false,
            sky_horizon: Vec3::new(0.20, 0.39, 0.50),
            sky_zenith: Vec3::new(0.085, 0.24, 0.42),
        }
    }
}
#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
struct WaterOptics {
    // Looping phase, ripple strength, second octave, tiny shoreline foam.
    #[uniform(100)]
    wave: Vec4,
    // xyz linear colour. horizon.w is the private explicit reflection gate.
    #[uniform(101)]
    horizon: Vec4,
    #[uniform(102)]
    zenith: Vec4,
    // Body-space centre of an actual water optical receiver. Melt age+1 s,
    // cosmetic precipitation age+3 s (0 inactive). No added alpha/geometry.
    #[uniform(103)]
    rings: [Vec4;MAX_WATER_RINGS],
}
impl MaterialExtension for WaterOptics {
    fn fragment_shader() -> ShaderRef {
        "forest_preview/global_water.wesl".into()
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
}
type WaterMaterial = ExtendedMaterial<StandardMaterial, WaterOptics>;

#[derive(Resource, Clone)]
pub(super) struct WaterPalette(Handle<WaterMaterial>);

impl WaterPalette {
    // Replace the standard handle on exactly the existing water part. A
    // clipped, partly frozen lake must never acquire a second drawn plane.
    pub(super) fn apply(&self, entity: &mut EntityWorldMut) {
        entity
            .remove::<MeshMaterial3d<StandardMaterial>>()
            .insert((
                MeshMaterial3d(self.0.clone()),
                bevy::light::NotShadowCaster,
                bevy::light::NotShadowReceiver,
            ));
    }
}

/// The already-rendered wave phase, shared only with the optical lake bed.
/// No extra simulation clock, authority, geometry or water-level source.
#[derive(Resource, Clone, Copy, Debug, Default)]
pub(crate) struct WaterBedRead(pub Vec4);
const MAX_WATER_RINGS:usize=8;
const MAX_WATER_RING_TRIANGLES:usize=8192;
const RING_LIFE_S:f64=1.25;
const RING_INTERVAL_S:f64=0.11;
const MAX_RAIN_RINGS:usize=2;
const RAIN_RING_LIFE_S:f64=0.65;
#[derive(Clone,Copy,PartialEq,Eq)]
enum RingKind { Melt,Rain }
#[derive(Clone,Copy)]
struct WaterRing { centre:DVec3,at:f64,kind:RingKind }
impl WaterRing {
    fn life(self)->f64 {match self.kind{RingKind::Melt=>RING_LIFE_S,RingKind::Rain=>RAIN_RING_LIFE_S}}
    fn age_offset(self)->f64 {match self.kind{RingKind::Melt=>1.,RingKind::Rain=>3.}}
}
/// One nonpersistent optical ring pool. Direct melt requires actual positive
/// canonical receipts. Weather drops are independent cosmetics, never heat,
/// and use the same validated actual published water geometry.
#[derive(Resource,Default)]
pub(crate) struct WaterRingEvents {
    rings:Vec<WaterRing>,
    last_attempt:Option<f64>,
}
impl WaterRingEvents {
    pub(crate) fn clear(&mut self){self.rings.clear();self.last_attempt=None;}
    pub(crate) fn clear_rain(&mut self){self.rings.retain(|r|r.kind!=RingKind::Rain);}
    fn expire(&mut self,now:f64) {
        self.rings.retain(|r|now>=r.at&&now-r.at<r.life());
        if self.last_attempt.is_some_and(|t|now<t){self.last_attempt=None;}
    }
    pub(crate) fn note_shallow_melt(&mut self,world:&World,stream:&super::GlobalStreamRender,
        paid_point:DVec3,now:f64)->bool {
        if !now.is_finite()||now<0.||!paid_point.is_finite(){return false;}
        self.expire(now);
        if world.get_resource::<GlobalWaterSettings>().is_none_or(|s|
            s.quality==GlobalWaterQuality::Low||s.reduced_motion){return false;}
        let Some(direction)=paid_point.try_normalize()else{return false;};
        let Some(sample)=stream.terrain().sample(direction)else{return false;};
        let Some(radius)=sample.water_surface_radius_m else{return false;};
        let depth=radius-paid_point.length();
        // Real newly thawed ground under a shallow existing lake. Not a
        // made-up transfer from a neighbouring dry point or deep lake floor.
        if sample.water!=WaterKind::Lake||!depth.is_finite()||!(0.0..=0.30).contains(&depth)
            ||self.rings.iter().filter(|r|r.kind==RingKind::Melt).count()>=MAX_WATER_RINGS
            ||self.last_attempt.is_some_and(|t|now-t<RING_INTERVAL_S)
            ||self.rings.iter().any(|r|r.kind==RingKind::Melt&&now-r.at<0.24&&r.centre.distance_squared(direction*radius)<0.14*0.14)
        {return false;}
        self.last_attempt=Some(now); // bounded even if current mesh proof fails
        let Some(centre)=actual_water_surface(world,stream,direction,radius,0.45)else{return false;};
        self.push_melt(centre,now)
    }
    fn push_melt(&mut self,centre:DVec3,now:f64)->bool {
        // Never displace a paid-contact ring for weather. Only a genuinely
        // proven direct contact may replace the oldest decorative rain slot.
        if self.rings.len()>=MAX_WATER_RINGS {
            let Some(i)=self.rings.iter().position(|r|r.kind==RingKind::Rain)else{return false;};
            self.rings.remove(i);
        }
        self.rings.push(WaterRing{centre,at:now,kind:RingKind::Melt});true
    }
    pub(crate) fn note_weather_drop(&mut self,world:&World,stream:&super::GlobalStreamRender,
        direction:DVec3,now:f64,receiver:impl FnOnce(DVec3)->bool)->bool {
        if !now.is_finite()||now<0.||!direction.is_finite(){return false;}
        self.expire(now);
        if world.get_resource::<GlobalWaterSettings>().is_none_or(|s|
            s.quality==GlobalWaterQuality::Low||s.reduced_motion)
            ||self.rings.len()>=MAX_WATER_RINGS
            ||self.rings.iter().filter(|r|r.kind==RingKind::Rain).count()>=MAX_RAIN_RINGS
        {return false;}
        let Some(direction)=direction.try_normalize()else{return false;};
        let Some(sample)=stream.terrain().sample(direction)else{return false;};
        let Some(radius)=sample.water_surface_radius_m else{return false;};
        if sample.water!=WaterKind::Lake||!radius.is_finite()||radius<=0.{return false;}
        let Some(centre)=actual_water_surface(world,stream,direction,radius,f64::MAX)else{return false;};
        // Additional native canonical snow and exterior gate evaluates the
        // exact received surface point, not the preselected direction alone.
        if !receiver(centre){return false;}
        self.rings.push(WaterRing{centre,at:now,kind:RingKind::Rain});true
    }
    fn uniforms(&mut self,now:f64,enabled:bool)->[Vec4;MAX_WATER_RINGS] {
        let mut result=[Vec4::ZERO;MAX_WATER_RINGS];
        if !enabled||!now.is_finite(){self.clear();return result;}
        self.expire(now);
        for (i,r) in self.rings.iter().enumerate() {
            result[i]=r.centre.as_vec3().extend((now-r.at+r.age_offset()) as f32);
        }
        result
    }
}
// Ray from the body origin through the actual authored/streamed clipped
// triangle; triangles are optical witnesses only, not terrain/Frost physics.
fn radial_triangle(direction:DVec3,a:DVec3,b:DVec3,c:DVec3)->Option<(f64,[f64;3])> {
    let ab=b-a;let ac=c-a;
    let n=ab.cross(ac);
    let dot=direction.dot(n);
    if !dot.is_finite()||dot.abs()<1e-10{return None;}
    let t=a.dot(n)/dot;
    if !t.is_finite()||t<=0.{return None;}
    let ap=direction*t-a;
    let d00=ab.dot(ab);let d01=ab.dot(ac);let d11=ac.dot(ac);
    let d20=ap.dot(ab);let d21=ap.dot(ac);
    let div=d00*d11-d01*d01;
    if !div.is_finite()||div<=1e-14{return None;}
    let v=(d11*d20-d01*d21)/div;
    let w=(d00*d21-d01*d20)/div;
    let u=1.-v-w;
    if [u,v,w].iter().any(|x|!x.is_finite()||*x < -1e-7||*x>1.+1e-7){return None;}
    Some((t,[u,v,w]))
}
fn actual_water_surface(world:&World,stream:&super::GlobalStreamRender,
    direction:DVec3,radius:f64,max_depth:f64)->Option<DVec3> {
    let id=stream.state().grid().cell_for(direction)?;
    // Exactly the actually published water part, not staged/desired LOD or
    // another coincident mesh. Parent retains the original mesh ownership.
    let actual=stream.active.get(&id)?;
    let part=actual.water.as_ref()?;
    let marker=world.get::<super::GlobalStreamChunkPart>(part.entity)?;
    let palette=world.get_resource::<WaterPalette>()?;
    let expected=super::entity_transform(stream.frame(),actual.origin_body).ok()?;
    let pose=world.get::<GlobalTransform>(part.entity)?.compute_transform();
    if marker.staged||marker.layer!=super::StreamSurfaceLayer::Water||marker.request!=actual.request
        ||world.get::<Visibility>(part.entity)!=Some(&Visibility::Visible)
        ||!world.get::<InheritedVisibility>(part.entity)?.get()
        ||world.get::<Mesh3d>(part.entity)?.id()!=part.mesh.id()
        ||world.get::<MeshMaterial3d<WaterMaterial>>(part.entity)?.0.id()!=palette.0.id()
        ||world.get::<MeshMaterial3d<StandardMaterial>>(part.entity).is_some()
        ||!pose.translation.is_finite()||!pose.rotation.is_finite()||!pose.scale.is_finite()
        ||pose.translation.distance_squared(expected.translation)>1e-6
        ||pose.rotation.dot(expected.rotation).abs()<1.-1e-6
        ||(pose.scale-expected.scale).abs().max_element()>1e-5
    {return None;}
    let mesh=world.get_resource::<Assets<Mesh>>()?.get(&part.mesh)?;
    if mesh.primitive_topology()!=PrimitiveTopology::TriangleList{return None;}
    let VertexAttributeValues::Float32x2(xy)=mesh.try_attribute(Mesh::ATTRIBUTE_UV_0).ok()? else{return None;};
    let VertexAttributeValues::Float32x2(zd)=mesh.try_attribute(Mesh::ATTRIBUTE_UV_1).ok()? else{return None;};
    let indices=mesh.try_indices_option().ok()??;
    if xy.len()!=zd.len()||indices.len()%3!=0||indices.len()/3>MAX_WATER_RING_TRIANGLES{return None;}
    let vertex=|i:usize|->Option<(DVec3,f64)>{
        let &[x,y]=xy.get(i)?;let &[z,d]=zd.get(i)?;
        let p=DVec3::new(f64::from(x),f64::from(y),f64::from(z));
        (p.is_finite()&&d.is_finite()&&d>=0.).then_some((p,f64::from(d)))
    };
    let mut best:Option<(f64,DVec3)>=None;
    let mut visit=|ia:usize,ib:usize,ic:usize|->Option<()>{
        let (a,ad)=vertex(ia)?;let (b,bd)=vertex(ib)?;let (c,cd)=vertex(ic)?;
        if let Some((t,[u,v,w]))=radial_triangle(direction,a,b,c) {
            let actual_depth=u*ad+v*bd+w*cd;
            let offset=(t-radius).abs();
            if offset<=0.50&&(0.005..=max_depth).contains(&actual_depth)
                &&best.is_none_or(|(d,_)|offset<d) {
                best=Some((offset,direction*t));
            }
        }
        Some(())
    };
    match indices{
        Indices::U16(xs)=>for t in xs.chunks_exact(3){visit(usize::from(t[0]),usize::from(t[1]),usize::from(t[2]))?;},
        Indices::U32(xs)=>for t in xs.chunks_exact(3){visit(usize::try_from(t[0]).ok()?,usize::try_from(t[1]).ok()?,usize::try_from(t[2]).ok()?)?;},
    }
    best.map(|(_,p)|p)
}

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct WaterOpticsReady;
/// Native confirmed ring submit runs before this same-frame material upload.
#[derive(SystemSet,Debug,Clone,Copy,PartialEq,Eq,Hash)]
pub(crate) struct WaterRingUpload;
/// The one existing real HDR/depth/transmission camera selection has been
/// refreshed. Optional reflectors may borrow it after this set, never own it.
#[derive(SystemSet,Debug,Clone,Copy,PartialEq,Eq,Hash)]
pub(crate) struct WaterReflectionReady;

#[derive(Default)]
pub struct GlobalWaterPlugin;
impl Plugin for GlobalWaterPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<GlobalWaterSettings>()
            .init_resource::<WaterBedRead>()
            .init_resource::<WaterRingEvents>()
            .add_plugins(MaterialPlugin::<WaterMaterial>::default())
            .add_systems(Startup, setup_water)
            .add_systems(Update, animate_water.in_set(WaterOpticsReady))
            .add_systems(PostUpdate,upload_water_rings.in_set(WaterRingUpload).before(AssetEventSystems));
        if std::env::var_os("FOREST_WATER_REFLECTION_CANDIDATE").as_deref() == Some(std::ffi::OsStr::new("1")) {
            // Before actual asset event extraction, after the camera's physical
            // target dimensions update. If E252 removes its borrowed depth
            // later in Last, WESL's final extracted layout falls back safely.
            app.init_resource::<ReflectionCandidate>().add_systems(PostUpdate,
                sync_reflection_candidate.in_set(WaterReflectionReady).after(CameraUpdateSystems).before(AssetEventSystems));
        }
    }
}
// The original blended material stays entirely unchanged unless this explicit
// candidate can reuse a real current HDR camera/depth prepass. Bevy's own
// transmissive phase supplies one opaque-colour copy, not a second render.
const REFLECTION_SENTINEL: f32 = 0.0001;
const MAX_REFLECTION_PIXELS: u64 = 4_194_304; // at most 32 MiB RGBA16F copy
#[derive(Resource, Default)]
struct ReflectionCandidate {
    device_ticks: Option<(u32, u32)>,
    max_target: Option<u32>,
    // True only when this candidate introduced the transmission component.
    active: Option<(Entity, bool)>,
}
impl ReflectionCandidate {
    fn recheck_device(&mut self, world: &World) {
        let (Some(device), Some(adapter)) = (world.get_resource_ref::<RenderDevice>(),
            world.get_resource_ref::<RenderAdapter>()) else {
            self.device_ticks = None; self.max_target = None; return;
        };
        let ticks = (device.last_changed().get(), adapter.last_changed().get());
        if self.device_ticks == Some(ticks) { return; }
        self.device_ticks = Some(ticks);
        let features = device.features();
        let usable = |format: TextureFormat| if features.contains(WgpuFeatures::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES) {
            adapter.get_texture_format_features(format)
        } else { format.guaranteed_format_features(features) };
        let colour = usable(TextureFormat::Rgba16Float);
        let depth = usable(TextureFormat::Depth32Float);
        let colour_usages = TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_SRC |
            TextureUsages::COPY_DST | TextureUsages::RENDER_ATTACHMENT;
        let depth_usages = TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST | TextureUsages::RENDER_ATTACHMENT;
        self.max_target = (!cfg!(target_arch = "wasm32") &&
            colour.allowed_usages.contains(colour_usages) &&
            colour.flags.contains(TextureFormatFeatureFlags::FILTERABLE) &&
            depth.allowed_usages.contains(depth_usages))
            .then(|| device.limits().max_texture_dimension_2d);
        if self.max_target.is_none() { warn!("E254_REFLECTION_CANDIDATE_REFUSED: unsupported HDR colour/depth formats"); }
    }
}
fn selected_reflection_camera(world: &mut World, max_target: u32) -> Option<(Entity, bool)> {
    let mut cameras = world.query_filtered::<(Entity, &Camera, &Projection, Has<Hdr>,
        Has<DepthPrepass>, Has<MainPassResolutionOverride>, Option<&Msaa>, Option<&RenderLayers>,
        Option<&ScreenSpaceTransmission>, &CameraMainTextureUsages), With<Camera3d>>();
    let mut active = cameras.iter(world).filter(|(_, c, ..)| c.is_active);
    let (entity, camera, projection, hdr, depth, resolution_override, msaa, layers, transmission, usage) = active.next()?;
    // Only the existing single world view. In particular, never allocate
    // another prepass, change AA or reflect a fieldbook-only layer mask.
    if active.next().is_some() || !hdr || !depth || resolution_override ||
        !matches!(projection, Projection::Perspective(_)) ||
        !msaa.is_some_and(|m| *m == Msaa::Off) ||
        !usage.0.contains(TextureUsages::COPY_SRC) ||
        layers.is_some_and(|l| !l.intersects(&RenderLayers::default())) ||
        transmission.is_some_and(|t| t.steps != 1) { return None; }
    let target = camera.physical_target_size()?;
    let viewport = camera.physical_viewport_size()?;
    if target.min_element() < 16 || viewport.min_element() < 16 ||
        target.max_element() > max_target ||
        u64::from(target.x) * u64::from(target.y) > MAX_REFLECTION_PIXELS ||
        viewport.x > target.x || viewport.y > target.y { return None; }
    if camera.viewport.as_ref().is_some_and(|v|
        v.physical_position.x > target.x - viewport.x ||
        v.physical_position.y > target.y - viewport.y) { return None; }
    Some((entity, transmission.is_some()))
}
/// Read the same current transmission owner, not simply the quality label.
/// The optional caller uses this after WaterReflectionReady. Recheck actual
/// camera/device state because another owner may change the view meanwhile.
/// Query initialization is the only mutable World access; no rendering
/// component, texture, asset, or gameplay state is modified here.
pub(crate) fn current_reflection_camera(world:&mut World)->Option<Entity> {
    let (active,limit,ticks) = {
        let state=world.get_resource::<ReflectionCandidate>()?;
        (state.active?.0,state.max_target?,state.device_ticks?)
    };
    if world.get_resource::<GlobalWaterSettings>()?.quality!=GlobalWaterQuality::High {
        return None;
    }
    let current_ticks=(
        world.get_resource_ref::<RenderDevice>()?.last_changed().get(),
        world.get_resource_ref::<RenderAdapter>()?.last_changed().get(),
    );
    if current_ticks!=ticks {return None;}
    let (camera,has_transmission)=selected_reflection_camera(world,limit)?;
    if camera!=active||!has_transmission {return None;}
    let palette=world.get_resource::<WaterPalette>()?;
    let material=world.get_resource::<Assets<WaterMaterial>>()?.get(&palette.0)?;
    (material.extension.horizon.w==1.0&&material.base.specular_transmission==REFLECTION_SENTINEL)
        .then_some(camera)
}

fn set_reflection_material(world: &mut World, enabled: bool) -> bool {
    let Some(handle) = world.get_resource::<WaterPalette>().map(|p| p.0.clone()) else { return false; };
    let Some(mut materials) = world.get_resource_mut::<Assets<WaterMaterial>>() else { return false; };
    let Some(previous) = materials.get(&handle) else { return false; };
    let flag = if enabled { 1. } else { 0. };
    let sentinel = if enabled { REFLECTION_SENTINEL } else { 0. };
    if previous.extension.horizon.w != flag || previous.base.specular_transmission != sentinel {
        let Some(mut material) = materials.get_mut(&handle) else { return false; };
        // Bevy ExtendedMaterial delegates reads_view_transmission_texture to
        // StandardMaterial. A positive sentinel selects Transmissive *before*
        // Blend, but this custom shader sets its own PBR transmission to zero.
        material.base.specular_transmission = sentinel;
        material.extension.horizon.w = flag;
    }
    true
}
fn release_reflection(world: &mut World, state: &mut ReflectionCandidate) {
    // Restore the original shared material even if the camera disappeared.
    set_reflection_material(world, false);
    if let Some((entity, introduced)) = state.active.take() {
        // Never remove a pre-existing component or one subsequently changed
        // by another camera owner.
        if introduced && world.get::<ScreenSpaceTransmission>(entity)
            .is_some_and(|t| t.steps == 1 && t.quality == ScreenSpaceTransmissionQuality::Low) {
            world.entity_mut(entity).remove::<ScreenSpaceTransmission>();
        }
        info!("E254_REFLECTION_CANDIDATE_OFF");
    }
}
fn sync_reflection_candidate(world: &mut World) {
    world.resource_scope(|world, mut state: Mut<ReflectionCandidate>| {
        state.recheck_device(world);
        let high = world.get_resource::<GlobalWaterSettings>().is_some_and(|s| s.quality == GlobalWaterQuality::High);
        let selected = state.max_target.filter(|_| high).and_then(|limit| selected_reflection_camera(world, limit));
        let Some((entity, has_transmission)) = selected else { release_reflection(world, &mut state); return; };
        if state.active.is_some_and(|(previous, _)| previous != entity) { release_reflection(world, &mut state); }
        if !set_reflection_material(world, true) { release_reflection(world, &mut state); return; }
        let previously_owned = state.active.is_some_and(|(_, introduced)| introduced);
        if !has_transmission {
            world.entity_mut(entity).insert(ScreenSpaceTransmission {
                steps: 1, quality: ScreenSpaceTransmissionQuality::Low,
            });
        }
        if state.active.is_none() { info!("E254_REFLECTION_CANDIDATE_ON: one current HDR view, unverified"); }
        state.active = Some((entity, previously_owned || !has_transmission));
    });
}
fn finite_sky(colour: Vec3, fallback: Vec3) -> Vec4 {
    let colour = if colour.is_finite() {
        colour.clamp(Vec3::ZERO, Vec3::splat(1.75))
    } else {
        fallback
    };
    colour.extend(0.)
}
fn optics(settings: &GlobalWaterSettings, phase: f32) -> WaterOptics {
    let (amplitude, fine, foam) = match settings.quality {
        GlobalWaterQuality::Low => (0.48, 0., 0.45),
        GlobalWaterQuality::Medium => (0.82, 0.65, 0.8),
        GlobalWaterQuality::High => (1., 1., 1.),
    };
    let default = GlobalWaterSettings::default();
    WaterOptics {
        wave: Vec4::new(phase, amplitude, fine, foam),
        horizon: finite_sky(settings.sky_horizon, default.sky_horizon),
        zenith: finite_sky(settings.sky_zenith, default.sky_zenith),
        rings:[Vec4::ZERO;MAX_WATER_RINGS],
    }
}
fn setup_water(
    mut commands: Commands,
    settings: Res<GlobalWaterSettings>,
    mut materials: ResMut<Assets<WaterMaterial>>,
) {
    commands.insert_resource(WaterPalette(materials.add(ExtendedMaterial {
        base: StandardMaterial {
            base_color: Color::WHITE,
            alpha_mode: AlphaMode::Blend,
            double_sided: true,
            cull_mode: None,
            metallic: 0.,
            perceptual_roughness: 0.30,
            reflectance: 0.42,
            ..default()
        },
        extension: optics(&settings, 0.),
    })));
}
fn animate_water(
    time: Res<Time>,
    mut phase: Local<f32>,
    mut bed: ResMut<WaterBedRead>,
    settings: Res<GlobalWaterSettings>,
    palette: Res<WaterPalette>,
    mut materials: ResMut<Assets<WaterMaterial>>,
) {
    // Both wave harmonics use integer multiples of the phase, so wrapping
    // by TAU doesn't create a temporal pop. Reduced motion freezes it.
    if !settings.reduced_motion {
        *phase = (*phase + time.delta_secs().clamp(0., 0.10) * 1.15)
            .rem_euclid(std::f32::consts::TAU);
    }
    let mut next = optics(&settings, *phase);

    let strength = match settings.quality {
        GlobalWaterQuality::Low => 0.,
        GlobalWaterQuality::Medium => 0.14,
        GlobalWaterQuality::High => 0.24,
    };
    // Bed modulation is non-emissive and remains subject to existing
    // PBR illumination; Low makes the ground path free of waves.
    let next_bed = if strength > 0. { Vec4::new(*phase, strength, 0., 0.) } else { Vec4::ZERO };
    let Some(previous) = materials.get(&palette.0) else {
        return;
    };
    // The post-camera candidate owner exclusively controls this explicit flag.
    // Normal Low/Medium/default always retain the original zero.
    next.horizon.w = previous.extension.horizon.w;
    // The independently ordered current receipt upload is the sole owner.
    next.rings=previous.extension.rings;
    if bed.0 != next_bed { bed.0 = next_bed; }
    if previous.extension.wave != next.wave
        || previous.extension.horizon != next.horizon
        || previous.extension.zenith != next.zenith

    {
        if let Some(mut material) = materials.get_mut(&palette.0) {
            material.extension = next;
        }
    }
}

fn upload_water_rings(time:Res<Time>,settings:Res<GlobalWaterSettings>,
    mut rings:ResMut<WaterRingEvents>,palette:Res<WaterPalette>,mut materials:ResMut<Assets<WaterMaterial>>) {
    let current=rings.uniforms(time.elapsed_secs_f64(),settings.quality!=GlobalWaterQuality::Low&&!settings.reduced_motion);
    if materials.get(&palette.0).is_some_and(|m|m.extension.rings!=current) {
        if let Some(mut m)=materials.get_mut(&palette.0){m.extension.rings=current;}
    }
}

/// Encode only optical attributes, from the exact already clipped water
/// vertices. Body metres are stable across neighbour LODs and camera rebases;
/// actual bed elevation provides depth even at newly clipped shore crossings.
/// The existing earth pigment may overwrite vertex colour; the water shader
/// deliberately uses UVs, not that older tint, so the two adapters coexist.
pub(super) fn prepare_mesh(
    mesh: &mut Mesh,
    vertices: &[SurfaceVertex],
    level_m: f64,
) -> Result<(), &'static str> {
    if !level_m.is_finite() || mesh.count_vertices() != vertices.len() {
        return Err("invalid clipped water optical mesh");
    }
    let mut uv0 = Vec::with_capacity(vertices.len());
    let mut uv1 = Vec::with_capacity(vertices.len());
    for vertex in vertices {
        let p = vertex.body_position.as_vec3();
        let depth = (level_m - vertex.support_elevation_m).max(0.) as f32;
        if !p.is_finite() || p.length_squared() <= 0. || !depth.is_finite() {
            return Err("invalid clipped water optical vertex");
        }
        uv0.push([p.x, p.y]);
        uv1.push([p.z, depth]);
    }
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv0);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, uv1);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![[1.0_f32; 4]; vertices.len()]);
    Ok(())
}

#[cfg(test)]
mod water_ring_source_tests {
    use super::*;
    #[test]
    fn actual_triangle_ray_requires_inside_non_degenerate_geometry() {
        let a=DVec3::new(-1.,2000.,-1.);
        let b=DVec3::new(1.,2000.,-1.);
        let c=DVec3::new(0.,2000.,1.);
        let (r,[u,v,w])=radial_triangle(DVec3::Y,a,b,c).unwrap();
        assert_eq!(r,2000.);
        assert!((u+v+w-1.).abs()<1e-9);
        assert!(radial_triangle(DVec3::new(0.01,1.,0.).normalize(),a,b,c).is_none());
        assert!(radial_triangle(DVec3::Y,a,b,b).is_none());
    }
    #[test]
    fn optical_history_expires_and_low_clears_without_replay() {
        let mut state=WaterRingEvents{rings:vec![WaterRing{centre:DVec3::Y*2000.,at:3.,kind:RingKind::Melt}],last_attempt:Some(3.)};
        assert_eq!(state.uniforms(3.2,true)[0].w,1.2);
        assert!(state.uniforms(4.5,true).iter().all(|v|*v==Vec4::ZERO));
        state.rings.push(WaterRing{centre:DVec3::Y*2000.,at:5.,kind:RingKind::Melt});
        assert!(state.uniforms(5.,false).iter().all(|v|*v==Vec4::ZERO));
        assert!(state.uniforms(5.,true).iter().all(|v|*v==Vec4::ZERO));
    }
    #[test]
    fn cosmetic_rain_never_displaces_direct_and_clears_independently() {
        let centre=DVec3::Y*2000.;
        let mut state=WaterRingEvents::default();
        for _ in 0..6 {assert!(state.push_melt(centre,1.));}
        for _ in 0..2 {state.rings.push(WaterRing{centre,at:1.,kind:RingKind::Rain});}
        assert_eq!(state.uniforms(1.25,true)[6].w,3.25);
        assert!(state.push_melt(centre,1.25));
        assert!(state.push_melt(centre,1.25));
        assert!(!state.push_melt(centre,1.25));
        assert!(state.rings.iter().all(|r|r.kind==RingKind::Melt));
        state.rings.truncate(1);
        state.rings.push(WaterRing{centre,at:1.25,kind:RingKind::Rain});
        state.clear_rain();
        assert_eq!(state.uniforms(1.5,true)[0].w,1.5);
        assert_eq!(state.uniforms(1.5,true)[1],Vec4::ZERO);
        state.rings.push(WaterRing{centre,at:1.25,kind:RingKind::Rain});
        assert_eq!(state.uniforms(1.91,true)[1],Vec4::ZERO);
    }
}