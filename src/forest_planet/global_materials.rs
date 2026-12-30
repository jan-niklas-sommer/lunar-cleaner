//! E257/E258 on the streamed sphere. Only the two procedural surface
//! meshes and the validated E244 road use this pigment. Never touch glTF UVs,
//! water levels, chunk ownership or the support/collision representation.
use crate::{
    global_streaming_render::{
        GlobalStreamChunkPart, GlobalStreamRender, GlobalStreamingRenderSet, StreamSurfaceLayer,
    },
    layout::VegetationKind,
    preview_global_layout::LocalLayout,
    preview_streaming_mesh::LocalFrame,
    terrain::{ForestTerrain, ForestTerrainSettings, SelectedPlanetRecipe},
};
use bevy::{
    asset::RenderAssetUsages,
    ecs::system::SystemParam,
    image::ImageSampler,
    math::DVec3,
    mesh::VertexAttributeValues::{Float32x2, Float32x3},
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::{AsBindGroup, Extent3d, TextureDimension, TextureFormat, TextureViewDescriptor, TextureViewDimension},
    shader::ShaderRef,
};
#[path = "global_sediment.rs"]
mod bank;
#[path = "ground_detail.rs"]
mod ground_detail;
#[path = "global_wetness.rs"]
mod wetness;
pub use wetness::MeltWetness;
pub(crate) use wetness::PublishedWetAtlas;
#[path = "global_wet_mirror.rs"]
mod wet_mirror;
pub(crate) use wet_mirror::WetMirror;

// A bounded, low-frequency habitat mask. Only updated when the E244
// placement patch changes, never on a camera rebase or a chunk LOD change.
const SIDE: usize = 1024;
#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
pub struct Pigment {
    #[texture(100, dimension = "2d_array")]
    #[sampler(101)]
    strokes: Handle<Image>,
    #[texture(102)]
    #[sampler(103)]
    habitat: Handle<Image>,
    #[uniform(104)]
    chart: Mat3,
    #[uniform(105)]
    lake_radius: f32,
    #[texture(106)]
    #[sampler(107)]
    wetness: Handle<Image>,
    #[uniform(108)]
    water_bed: Vec4,
    // Optional native High wet-surface fallback from the existing sky owner.
    #[uniform(109)]
    wet_sky_horizon:Vec4,
    #[uniform(110)]
    wet_sky_zenith:Vec4,
    // E290: one low-frequency, true-terrain palette on the existing material.
    // Its RGB is linear climate pigment, alpha is only arid share. The mesh's
    // sediment RGBA and all existing UV/rock/road channels remain untouched.
    #[texture(111, dimension = "cube")]
    #[sampler(112)]
    biome_palette: Handle<Image>,
    #[uniform(113)]
    biome_enabled: f32,
    // E292 shares one body-space pigment; a second local chart is only
    // populated when both observers have actual published placement data.
    #[texture(114)]
    #[sampler(115)]
    partner_habitat: Handle<Image>,
    #[uniform(116)]
    partner_chart: Mat3,
    #[uniform(117)]
    partner_chart_enabled: f32,
}
impl MaterialExtension for Pigment {
    fn fragment_shader() -> ShaderRef {
        "forest_preview/global_ground.wesl".into()
    }
}
pub type Ground = ExtendedMaterial<StandardMaterial, Pigment>;
#[derive(Clone, Copy, PartialEq)]
struct BiomePaletteKey {
    seed:u64,
    radius_bits:u64,
    terrain:ForestTerrainSettings,
    recipe:SelectedPlanetRecipe,
}
impl BiomePaletteKey {
    fn current(terrain:&ForestTerrain)->Option<Self> {
        Some(Self {seed:terrain.seed(),radius_bits:terrain.radius_m().to_bits(),
            terrain:terrain.settings(),recipe:terrain.selected_planet_recipe()?})
    }
}
#[derive(Resource)]
struct Palette(Handle<Ground>, Option<BiomePaletteKey>);
/// Explicit native optical-only High feature. No new sky/light owner.
#[derive(Resource)]
pub(crate) struct WetGroundSkyFallback;
pub(crate) fn shared_ground_handle(world:&World)->Option<Handle<Ground>> {
    Some(world.get_resource::<Palette>()?.0.clone())
}
pub(crate) fn ground_wet_atlas(ground:&Ground)->&Handle<Image> {
    &ground.extension.wetness
}

pub struct GlobeMaterials;
impl Plugin for GlobeMaterials {
    fn build(&self, app: &mut App) {
        app.add_plugins(MaterialPlugin::<Ground>::default())
            .init_resource::<MeltWetness>()
            .add_systems(Startup, palette)
            .add_systems(Update, paint_chunks.after(GlobalStreamingRenderSet))
            .add_systems(Update, upload_wetness)
            .add_systems(Update, sync_water_bed.after(crate::global_streaming_render::WaterOpticsReady));
    }
}
use crate::global_decor_render::ice_material::{IceMaterial, IcePalette, IceSettings};
use crate::global_streaming_render::{GlobalWaterQuality, GlobalWaterSettings};

// The entry publishes the same graphics selection for water and all
// E252 materials, including live fieldbook changes. No separate preference.
fn ice_level(graphics: Option<&GlobalWaterSettings>) -> usize {
    match graphics.map(|g| g.quality).unwrap_or_default() {
        GlobalWaterQuality::Low => 0,
        GlobalWaterQuality::Medium => 1,
        GlobalWaterQuality::High => 2,
    }
}
/// Native entry only. Use its already bound root, including for the first
/// material palette. CPU bridge tests never load the visual asset package.
pub(crate) fn install_ice(app: &mut App, root: &std::path::Path) {
    let settings = IceSettings::load(root).expect("Waldplanet: [eishaut]");
    app.add_plugins(MaterialPlugin::<IceMaterial>::default())
        .add_systems(
            Startup,
            move |mut commands: Commands,
                  server: Res<AssetServer>,
                  mut materials: ResMut<Assets<IceMaterial>>,
                  graphics: Option<Res<GlobalWaterSettings>>| {
                commands.insert_resource(IcePalette::new(
                    &server, &mut materials, settings, ice_level(graphics.as_deref()),
                ));
            },
        )
        .add_systems(Update, ice_quality);
}
fn ice_quality(graphics: Option<Res<GlobalWaterSettings>>, palette: Option<ResMut<IcePalette>>) {
    let Some(mut palette) = palette else { return; };
    let level = ice_level(graphics.as_deref());
    if palette.level != level {
        palette.level = level;
    }
}
// WebGPU cube face order and pixel centre orientation. Coordinate direction
// is body-space, not camera/local frame. Adjacent edges share the same ray;
// cube filtering and the underlying continuous terrain field remove seams.
fn biome_cube_direction(face:u32,u:f64,v:f64)->DVec3 {
    match face {
        0=>DVec3::new(1.,-v,-u),1=>DVec3::new(-1.,-v,u),2=>DVec3::new(u,1.,v),
        3=>DVec3::new(u,-1.,-v),4=>DVec3::new(u,-v,1.),_=>DVec3::new(-u,-v,-1.),
    }.normalize()
}
fn biome_cube_side(radius:f64)->u32 {
    if radius<=1000. {32} else if radius<=2000. {64} else {128}
}
fn biome_palette_image(terrain:Option<&ForestTerrain>)->Image {
    let source=terrain.filter(|t|t.selected_planet_recipe().is_some());
    let side=source.map_or(1,|t|biome_cube_side(t.radius_m()));
    // Fixed max 384 KiB RGBA8 for the broadest world, not a second frost or
    // terrain raster. Rebuilt exactly once per selected immutable recipe.
    let mut data=vec![0u8;(u64::from(side)*u64::from(side)*6*4)as usize];
    if let Some(t)=source {
        for face in 0..6 { for y in 0..side { for x in 0..side {
            let u=2.*(f64::from(x)+0.5)/f64::from(side)-1.;
            let v=2.*(f64::from(y)+0.5)/f64::from(side)-1.;
            let q=biome_cube_direction(face,u,v);
            let mix=t.biome_mix(q).expect("selected immutable terrain habitat query");
            let tint=mix.tint_linear();
            let at=((face*side+y)*side+x)as usize*4;
            data[at..at+4].copy_from_slice(&[tint[0],tint[1],tint[2],mix.dry_fraction()as f32]
                .map(|w|(w.clamp(0.,1.)*255.).round()as u8));
        }}}
    }
    let mut image=Image::new(Extent3d{width:side,height:side,depth_or_array_layers:6},
        TextureDimension::D2,data,TextureFormat::Rgba8Unorm,
        RenderAssetUsages::MAIN_WORLD|RenderAssetUsages::RENDER_WORLD);
    image.texture_descriptor.label=Some("E290_true_terrain_biome_palette");
    image.texture_view_descriptor=Some(TextureViewDescriptor{dimension:Some(TextureViewDimension::Cube),..default()});
    image.sampler=ImageSampler::linear();
    image
}

fn palette(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut ground: ResMut<Assets<Ground>>,
) {
    let mut habitat = Image::new_fill(
        Extent3d {
            width: SIDE as u32,
            height: SIDE as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        &[0; 4],
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );
    habitat.texture_descriptor.label = Some("E257_habitat");
    habitat.sampler = ImageSampler::linear();
    commands.insert_resource(Palette(ground.add(ExtendedMaterial {
        base: StandardMaterial {
            reflectance: 0.16,
            ..default()
        },
        extension: Pigment {
            strokes: images.add(ground_detail::detail_array()),
            habitat: images.add(habitat),
            chart: Mat3::IDENTITY,
            lake_radius: 0.,
            wetness: images.add(wetness::empty_atlas()),
            water_bed: Vec4::ZERO,
            wet_sky_horizon:Vec4::ZERO,
            wet_sky_zenith:Vec4::ZERO,
            biome_palette:images.add(biome_palette_image(None)),
            biome_enabled:0.,
            partner_habitat:images.add(partner_habitat_image(1)),
            partner_chart:Mat3::IDENTITY,
            partner_chart_enabled:0.,
        },
    }),None));
}

/// One shared pigment material receives the already-published water phase.
/// No water plugin -> exact original pigment and no dynamic detail.
fn sync_water_bed(
    water: Option<Res<crate::global_streaming_render::WaterBedRead>>,
    palette: Res<Palette>,
    mut ground: ResMut<Assets<Ground>>,
    sky:Option<Res<crate::global_streaming_render::GlobalWaterSettings>>,
    wet_fallback:Option<Res<WetGroundSkyFallback>>,
) {
    let next = water.as_ref().map_or(Vec4::ZERO, |w| w.0);
    // Borrow the same actual current E252 colours as existing water. Even
    // without an adequate GPU/depth/copy the cheap wet sky fallback remains.
    // Default, Medium/Low and non-native callers retain the original pigment.
    let (horizon,zenith)=sky.as_deref().filter(|s|wet_fallback.is_some()
        &&s.quality==crate::global_streaming_render::GlobalWaterQuality::High
        &&s.sky_horizon.is_finite()&&s.sky_zenith.is_finite()).map_or((Vec4::ZERO,Vec4::ZERO),|s|
        (s.sky_horizon.clamp(Vec3::ZERO,Vec3::splat(1.75)).extend(1.0),
         s.sky_zenith.clamp(Vec3::ZERO,Vec3::splat(1.75)).extend(0.0)));
    if ground.get(&palette.0).is_some_and(|m| m.extension.water_bed != next
        ||m.extension.wet_sky_horizon!=horizon||m.extension.wet_sky_zenith!=zenith) {
        if let Some(mut material) = ground.get_mut(&palette.0) {
            material.extension.water_bed = next;
            material.extension.wet_sky_horizon=horizon;
            material.extension.wet_sky_zenith=zenith;
        }
    }
}

fn upload_wetness(
    time: Res<Time>,
    mut wetness: ResMut<MeltWetness>,
    ground: Res<Assets<Ground>>,
    palette: Res<Palette>,
    mut images: ResMut<Assets<Image>>,
) {
    let Some(material) = ground.get(&palette.0) else { return; };
    let Some(bytes) = wetness.advance(f64::from(time.delta_secs())) else { return; };
    if let Some(mut image) = images.get_mut(&material.extension.wetness) {
        image.data = Some(bytes);
        wetness.note_published(material.extension.wetness.id());
    }
}

#[derive(SystemParam)]
pub struct Painter<'w> {
    images: ResMut<'w, Assets<Image>>,
    ground: ResMut<'w, Assets<Ground>>,
    palette: ResMut<'w, Palette>,
}

fn partner_habitat_image(side: u32) -> Image {
    let mut image = Image::new_fill(
        Extent3d { width: side, height: side, depth_or_array_layers: 1 },
        TextureDimension::D2, &[0;4], TextureFormat::Rgba8Unorm,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );
    image.texture_descriptor.label = Some("E292_partner_habitat");
    image.sampler = ImageSampler::linear();
    image
}

impl Painter<'_> {
    /// Called only with real published road/habitat placement charts.
    /// Both views use exactly the same material; no second terrain state.
    /// Passing None disables and releases the bounded partner mask.
    pub fn partner_habitat(&mut self, local: Option<&LocalLayout>) -> Result<(),String> {
        let mut material = self.ground.get_mut(&self.palette.0).ok_or("globe palette missing")?;
        let pigment = &mut material.extension;
        let mut mask = self.images.get_mut(&pigment.partner_habitat).ok_or("partner habitat image missing")?;
        if let Some(local) = local {
            let extent=local.bounds.max.x*2.;
            if !extent.is_finite() || extent<=0. || !local.basis.radius_m.is_finite() || local.basis.radius_m<=0. {
                return Err("invalid actual partner habitat chart".into());
            }
            if mask.texture_descriptor.size.width != SIDE as u32 {
                *mask=partner_habitat_image(SIDE as u32);
            }
            let bytes=mask.data.as_mut().ok_or("rewritable partner habitat")?;
            if bytes.len()!=SIDE*SIDE*4 { return Err("invalid partner habitat mask".into()); }
            pigment.partner_chart=stamp(local,bytes);
            pigment.partner_chart_enabled=1.;
        } else if pigment.partner_chart_enabled!=0. {
            pigment.partner_chart_enabled=0.;
            pigment.partner_chart=Mat3::IDENTITY;
            *mask=partner_habitat_image(1);
        }
        Ok(())
    }
    pub fn habitat(&mut self, local: &LocalLayout, terrain: &ForestTerrain) {
        let mut material = self.ground.get_mut(&self.palette.0).expect("globe palette");
        let pigment = &mut material.extension;
        {
            let mut mask = self.images.get_mut(&pigment.habitat).expect("habitat map");
            pigment.chart = stamp(local, mask.data.as_mut().expect("rewritable habitat"));
        }
        pigment.lake_radius = (terrain.radius_m() + terrain.settings().lake_level_m) as f32;
        let key=BiomePaletteKey::current(terrain);
        if self.palette.1!=key {
            // Same handle/pipeline across all earth LODs and road mesh. No
            // per-patch rebuild, camera movement or rejoin colour reseeding.
            *self.images.get_mut(&pigment.biome_palette).expect("shared biome palette image")=
                biome_palette_image(key.map(|_|terrain));
            pigment.biome_enabled=if key.is_some(){1.}else{0.};
            self.palette.1=key;
        }
    }
    pub fn road(&self, mesh: &mut Mesh, frame: LocalFrame) -> MeshMaterial3d<Ground> {
        paint_road(mesh, frame);
        MeshMaterial3d(self.palette.0.clone())
    }
}

/// Current optics-only dual chart publication: key and exact shared image
/// handles/matrices from the actual stamped material. Never a collision
/// or heat grant. Revalidate on every split chart witness.
#[derive(Resource,Clone)]
struct SplitHabitatPublication {
    primary:crate::global_decor_runtime::DecorPresentationKey,
    peer:crate::global_decor_runtime::DecorPresentationKey,
    material:Handle<Ground>,
    primary_image:Handle<Image>,peer_image:Handle<Image>,
    primary_chart:Mat3,peer_chart:Mat3,
}
fn actual_chart(local:&LocalLayout)->Mat3{
    let b=local.basis;let extent=local.bounds.max.x*2.;
    Mat3::from_cols((b.east*(b.radius_m/extent)).as_vec3(),(b.south*(b.radius_m/extent)).as_vec3(),b.up.as_vec3()).transpose()
}
pub(crate) fn acknowledge_split_habitat(
    world:&mut World,primary:&crate::global_decor_runtime::DecorPresentationPatch,
    peer:&crate::global_decor_runtime::DecorPresentationPatch,
)->Result<(),String>{
    let handle=shared_ground_handle(world).ok_or("actual shared split ground missing")?;
    let material=world.resource::<Assets<Ground>>().get(&handle).ok_or("actual split pigment missing")?;
    let p=&material.extension;
    if p.partner_chart_enabled!=1.||p.chart!=actual_chart(&primary.layout)||p.partner_chart!=actual_chart(&peer.layout)
        ||p.habitat==p.partner_habitat{return Err("actual split habitat matrices or handles differ".into());}
    let publication=SplitHabitatPublication{primary:primary.key,peer:peer.key,material:handle,
        primary_image:p.habitat.clone(),peer_image:p.partner_habitat.clone(),primary_chart:p.chart,peer_chart:p.partner_chart};
    world.insert_resource(publication);
    if !split_habitat_is_current(world,primary.key,peer.key){
        world.remove_resource::<SplitHabitatPublication>();
        return Err("actual split habitat images not installed".into());
    }
    Ok(())
}
pub(crate) fn revoke_split_habitat(world:&mut World){world.remove_resource::<SplitHabitatPublication>();}
pub(crate) fn split_habitat_is_current(world:&World,primary:crate::global_decor_runtime::DecorPresentationKey,
    peer:crate::global_decor_runtime::DecorPresentationKey)->bool{
    let Some(read)=world.get_resource::<SplitHabitatPublication>()else{return false;};
    if primary!=read.primary||peer!=read.peer||shared_ground_handle(world).as_ref()!=Some(&read.material){return false;}
    let Some(m)=world.get_resource::<Assets<Ground>>().and_then(|a|a.get(&read.material))else{return false;};
    let p=&m.extension;
    if p.partner_chart_enabled!=1.||p.habitat!=read.primary_image||p.partner_habitat!=read.peer_image
        ||p.chart!=read.primary_chart||p.partner_chart!=read.peer_chart{return false;}
    let Some(images)=world.get_resource::<Assets<Image>>()else{return false;};
    [&read.primary_image,&read.peer_image].into_iter().all(|h|images.get(h).is_some_and(|i|
        i.texture_descriptor.size.width==SIDE as u32&&i.texture_descriptor.size.height==SIDE as u32
            &&i.data.as_ref().is_some_and(|d|d.len()==SIDE*SIDE*4)))
}

fn stamp(local: &LocalLayout, pixels: &mut [u8]) -> Mat3 {
    pixels.fill(0);
    let extent = local.bounds.max.x * 2.;
    let density = (SIDE as f64 / extent) as f32;
    for plant in &local.vegetation {
        let a = plant.anchor;
        // The falloff is a soft contact zone. Maxima make the output
        // independent of visitation order, including shared cell boundaries.
        let (radius, litter, moss, contact, reeds) = match a.kind {
            VegetationKind::Conifer => (4.4, 0.93, 0.28, 1., 0.),
            VegetationKind::Birch | VegetationKind::Broadleaf => (3.8, 0.86, 0.14, 1., 0.),
            VegetationKind::Understory | VegetationKind::Deadwood => (2.5, 0.14, 0.98, 0.83, 0.),
            VegetationKind::ShorePlant => (1.3, 0., 0.43, 0.6, 1.),
            // A tuft has no litter canopy, only a small contact shadow.
            VegetationKind::Meadow => (0.62, 0., 0., 0.92, 0.),
            VegetationKind::FlowerMeadow => (0.70, 0., 0.06, 0.86, 0.),
            VegetationKind::Alpine => (0.68, 0., 0.14, 0.72, 0.),
            VegetationKind::Tundra => (0.70, 0., 0.24, 0.70, 0.),
            VegetationKind::Arid => (0.55, 0., 0., 0.72, 0.),
            VegetationKind::AridRock => (1.85, 0., 0., 0.90, 0.),
        };
        let radius = radius * a.scale_hint as f32 * density;
        let p = Vec2::new(plant.position.x as f32, plant.position.z as f32) * density
            + Vec2::splat(SIDE as f32 * 0.5 - 0.5);
        let lo = (p - Vec2::splat(radius))
            .floor()
            .as_ivec2()
            .max(IVec2::ZERO);
        let hi = (p + Vec2::splat(radius))
            .ceil()
            .as_ivec2()
            .min(IVec2::splat(SIDE as i32 - 1));
        for y in lo.y..=hi.y {
            for x in lo.x..=hi.x {
                let t = 1. - Vec2::new(x as f32, y as f32).distance(p) / radius;
                if t <= 0. {
                    continue;
                }
                let f = t * t * (3. - 2. * t);
                let idx = (y as usize * SIDE + x as usize) * 4;
                for (v, w) in pixels[idx..idx + 4].iter_mut().zip([
                    f * litter,
                    f * moss,
                    t.powi(if matches!(a.kind, VegetationKind::Meadow | VegetationKind::FlowerMeadow
                        | VegetationKind::Alpine | VegetationKind::Tundra | VegetationKind::Arid) {
                        3
                    } else {
                        6
                    }) * contact,
                    f * reeds,
                ]) {
                    *v = (*v).max((w * 255.).round() as u8);
                }
            }
        }
    }
    // Perspective divide recovers exactly PatchBasis::project. There is no
    // dependence on the camera's moving coordinate frame.
    let b = local.basis;
    Mat3::from_cols(
        (b.east * (b.radius_m / extent)).as_vec3(),
        (b.south * (b.radius_m / extent)).as_vec3(),
        b.up.as_vec3(),
    )
    .transpose()
}

fn paint_chunks(
    mut commands: Commands,
    stream: Res<GlobalStreamRender>,
    palette: Res<Palette>,
    mut meshes: ResMut<Assets<Mesh>>,
    new: Query<(Entity, &Mesh3d, &GlobalStreamChunkPart), Added<GlobalStreamChunkPart>>,
) {
    for (entity, mesh, part) in &new {
        let id = part.request.spec.id;
        let terrain = stream.terrain();
        let center = stream.state().grid().center(id).expect("stream id");
        let origin = terrain.ground_position(center).expect("chunk anchor");
        let mut mesh = meshes.get_mut(&mesh.0).expect("new stream mesh");
        match part.layer {
            StreamSurfaceLayer::Earth => {
                paint_earth(&mut mesh, terrain, origin);
                commands
                    .entity(entity)
                    .remove::<MeshMaterial3d<StandardMaterial>>()
                    .insert(MeshMaterial3d(palette.0.clone()));
            }
            StreamSurfaceLayer::Water => {
                // A transparent tint has no second opaque surface. Keep
                // the one cast shadow on the bed visible through the lake.
                commands
                    .entity(entity)
                    .insert((bevy::light::NotShadowCaster, bevy::light::NotShadowReceiver));
                let Some(Float32x3(p)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else {
                    unreachable!()
                };
                let tint = p
                    .iter()
                    .map(|&v| bank::water_tint(terrain, origin + Vec3::from(v).as_dvec3()))
                    .collect::<Vec<_>>();
                mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, tint);
            }
        }
    }
}

// Earth and road share one shader and one texture array. Use the existing
// procedural UV slots for body metres. UV1.y < 0 encodes rock on the earth,
// [0,1] measures the inward path coordinate from rim to centreline.
fn paint_earth(mesh: &mut Mesh, terrain: &ForestTerrain, origin: DVec3) {
    let (Some(Float32x3(p)), Some(Float32x3(n))) = (
        mesh.attribute(Mesh::ATTRIBUTE_POSITION),
        mesh.attribute(Mesh::ATTRIBUTE_NORMAL),
    ) else {
        unreachable!()
    };
    let mut coords = Vec::with_capacity(p.len());
    let mut masks = Vec::with_capacity(p.len());
    let mut pigment = Vec::with_capacity(p.len());
    for (&v, &normal) in p.iter().zip(n) {
        let q = origin + Vec3::from(v).as_dvec3();
        let normal = Vec3::from(normal).as_dvec3();
        let slope = 1. - q.normalize().dot(normal).clamp(0., 1.);
        coords.push([q.x as f32, q.y as f32]);
        masks.push([q.z as f32, -1. - slope as f32]);
        pigment.push(bank::sediment(terrain, q, normal));
    }
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, coords);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, masks);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, pigment);
}

fn paint_road(mesh: &mut Mesh, frame: LocalFrame) {
    let (Some(Float32x3(p)), Some(Float32x2(uv))) = (
        mesh.attribute(Mesh::ATTRIBUTE_POSITION),
        mesh.attribute(Mesh::ATTRIBUTE_UV_0),
    ) else {
        unreachable!()
    };
    // At rounded ends the across-road U alone cannot identify the edge.
    // In a manifold triangle fan each internal neighbour occurs twice,
    // leaving only the two distinct outer neighbours at an open boundary.
    let mut boundary = vec![0usize; p.len()];
    let mut indices = mesh.indices().expect("E244 indexed road").iter();
    while let (Some(a), Some(b), Some(c)) = (indices.next(), indices.next(), indices.next()) {
        boundary[a] ^= b ^ c;
        boundary[b] ^= a ^ c;
        boundary[c] ^= a ^ b;
    }
    drop(indices);
    let mut coords = Vec::with_capacity(p.len());
    let mut masks = Vec::with_capacity(p.len());
    for (i, (&v, &[u, _])) in p.iter().zip(uv).enumerate() {
        let q = frame.local_to_body(Vec3::from(v).as_dvec3());
        let width = if boundary[i] == 0 {
            1. - (2. * u - 1.).abs()
        } else {
            0.
        };
        coords.push([q.x as f32, q.y as f32]);
        masks.push([q.z as f32, width.clamp(0., 1.)]);
    }
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, coords);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, masks);
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_COLOR,
        vec![[0.0_f32; 4]; mesh.count_vertices()],
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        global_streaming_render::{
            GlobalStreamBudget, GlobalStreamMaterials, GlobalStreamingRenderPlugin,
        },
        layout::{ForestLayout, ForestLayoutSettings},
        preview_global_layout::{PatchBasis, PatchBounds, project_patch},
        preview_streaming_mesh::{ChunkMeshSpec, build_chunk_mesh},
        streaming::{ChunkEdge, ChunkGrid, ChunkId, ChunkLod, StreamingSettings},
    };
    use bevy::mesh::VertexAttributeValues::Float32x4;
    use std::sync::Arc;

    fn point(mesh: &Mesh, i: usize) -> (DVec3, f32, [f32; 4]) {
        let Some(Float32x2(xy)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0) else {
            panic!()
        };
        let Some(Float32x2(zw)) = mesh.attribute(Mesh::ATTRIBUTE_UV_1) else {
            panic!()
        };
        let Some(Float32x4(rgba)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR) else {
            panic!()
        };
        (
            Vec3::new(xy[i][0], xy[i][1], zw[i][0]).as_dvec3(),
            zw[i][1],
            rgba[i],
        )
    }

    #[test]
    fn selected_cube_palette_uses_actual_terrain_and_has_bounded_body_space_bytes() {
        let old=ForestTerrain::new(42,1000.).unwrap();
        assert!(BiomePaletteKey::current(&old).is_none());
        let neutral=biome_palette_image(Some(&old));
        assert_eq!(neutral.texture_descriptor.size.width,1);
        assert_eq!(neutral.data.as_ref().unwrap(),&vec![0;24]);
        let selected=ForestTerrain::with_selected_recipe(42,1000.,ForestTerrainSettings::default(),
            SelectedPlanetRecipe{size_id:0,version:1,face_resolution:131_072,
                graph_face_side:28,village_count:6,additional_links:1,vegetation_subdivisions:8,
                biome_version:crate::terrain::biome::BIOME_RECIPE_VERSION}).unwrap();
        assert!(BiomePaletteKey::current(&selected).is_some());
        let image=biome_palette_image(Some(&selected));
        let side=biome_cube_side(selected.radius_m());
        assert_eq!(image.texture_descriptor.size.width,side);
        assert_eq!(image.texture_descriptor.size.depth_or_array_layers,6);
        assert_eq!(image.texture_view_descriptor.as_ref().unwrap().dimension,Some(TextureViewDimension::Cube));
        let data=image.data.as_ref().unwrap();
        assert_eq!(data.len(),(side*side*6*4)as usize);
        assert_eq!(biome_cube_side(6250.),128);
        assert_eq!(biome_cube_direction(0,-1.,0.4),biome_cube_direction(4,1.,0.4));
        assert_eq!(biome_cube_direction(2,-0.25,1.),biome_cube_direction(4,-0.25,-1.));
        for (face,x,y) in [(0,13,16),(2,5,21),(5,30,7)] {
            let u=2.*(f64::from(x)+0.5)/f64::from(side)-1.;
            let v=2.*(f64::from(y)+0.5)/f64::from(side)-1.;
            let mix=selected.biome_mix(biome_cube_direction(face,u,v)).unwrap();
            let c=mix.tint_linear();
            let expected=[c[0],c[1],c[2],mix.dry_fraction()as f32].map(|w|(w*255.).round()as u8);
            let at=((face*side+y)*side+x)as usize*4;
            assert_eq!(data[at..at+4],expected);
        }
        assert!(data.chunks_exact(4).any(|p|p[3]>0));
        assert!(data.chunks_exact(4).any(|p|p[3]==0));
    }

    #[test]
    fn actual_uploaded_edge_keeps_support_and_phase_across_faces() {
        let t = ForestTerrain::new(42, 2000.).unwrap();
        let grid = ChunkGrid::new(56).unwrap();
        let id = ChunkId(1119);
        let edge = ChunkEdge::UMax;
        let other = grid.neighbor(id, edge).unwrap();
        let opposite = grid.reciprocal_edge(id, other).unwrap();
        let build = |id, lod, n, edges| {
            let g = build_chunk_mesh(
                &t,
                grid,
                ChunkMeshSpec::new(id, grid, lod, n, edges).unwrap(),
            )
            .unwrap();
            let origin = g.chunk_origin_body;
            let f = LocalFrame::from_axes(origin, DVec3::X, DVec3::Y, DVec3::Z).unwrap();
            let mut mesh = g.earth_mesh(f).unwrap();
            let old = mesh.clone();
            paint_earth(&mut mesh, &t, origin);
            assert_eq!(
                mesh.indices().unwrap().iter().collect::<Vec<_>>(),
                g.earth
                    .indices
                    .iter()
                    .map(|&i| i as usize)
                    .collect::<Vec<_>>()
            );
            for attr in [Mesh::ATTRIBUTE_POSITION, Mesh::ATTRIBUTE_NORMAL] {
                assert_eq!(
                    mesh.attribute(attr).unwrap().get_bytes(),
                    old.attribute(attr).unwrap().get_bytes()
                );
            }
            for (i, v) in g.earth.vertices.iter().enumerate() {
                let (p, r, w) = point(&mesh, i);
                assert!(p.distance(v.body_position) < 0.0002);
                assert!((-2.0..=-1.0).contains(&r));
                assert!(
                    w.iter().all(|c| (0.0..=1.0).contains(c)) && w.iter().sum::<f32>() <= 1.00001
                );
            }
            (g, mesh)
        };
        let (near, a) = build(id, ChunkLod::Near, 32, [32, 8, 32, 32]);
        let (far, b) = build(other, ChunkLod::Far, 8, [8; 4]);
        for &i in near.edge(edge) {
            let (pos, rock, colour) = point(&a, i as usize);
            let (_, r, c) = far
                .edge(opposite)
                .iter()
                .map(|&j| point(&b, j as usize))
                .find(|v| pos.distance(v.0) < 0.0002)
                .unwrap();
            assert!((rock - r).abs() < 0.00001);
            assert!(
                colour
                    .into_iter()
                    .zip(c)
                    .all(|(x, y)| (x - y).abs() < 0.00003)
            );
        }
    }

    #[test]
    fn actual_road_and_habitat_stay_in_body_space() {
        let t = ForestTerrain::new(42, 2000.).unwrap();
        let layout = ForestLayout::new(&t, ForestLayoutSettings::default()).unwrap();
        let dir = layout
            .villages()
            .iter()
            .find(|v| v.is_homebase)
            .unwrap()
            .direction;
        let basis = PatchBasis::new(dir, 2000.).unwrap();
        let mut local =
            project_patch(&layout, &t, basis, PatchBounds::symmetric(64.).unwrap()).unwrap();
        let frame = LocalFrame::from_radial(t.ground_position(dir).unwrap(), dir).unwrap();
        let mut mesh = crate::preview_global_roads::road_mesh(&t, &layout, &local, frame).unwrap();
        let Some(Float32x3(p)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else {
            panic!()
        };
        let positions = p.clone();
        let mut edges = std::collections::BTreeMap::new();
        for tri in mesh
            .indices()
            .unwrap()
            .iter()
            .collect::<Vec<_>>()
            .chunks_exact(3)
        {
            for k in 0..3 {
                let (a, b) = (tri[k], tri[(k + 1) % 3]);
                *edges.entry((a.min(b), a.max(b))).or_insert(0) += 1;
            }
        }
        paint_road(&mut mesh, frame);
        let mut centers = 0;
        for (i, p) in positions.into_iter().enumerate() {
            let (v, wear, b) = point(&mesh, i);
            assert!(frame.local_to_body(Vec3::from(p).as_dvec3()).distance(v) < 0.0002);
            assert!((0.0..=1.).contains(&wear));
            assert_eq!(b, [0.; 4]);
            centers += usize::from(wear > 0.85);
        }
        assert!(centers > 20);
        for ((i, j), n) in edges {
            if n == 1 {
                assert_eq!(point(&mesh, i).1, 0.);
                assert_eq!(point(&mesh, j).1, 0.);
            }
        }
        let mut mask = vec![0u8; SIDE * SIDE * 4];
        let chart = stamp(&local, &mut mask);
        assert!(mask.iter().any(|&v| v > 160));
        for plant in &local.vegetation {
            let p = chart * plant.anchor.ground_position.as_vec3();
            let xy = (p.truncate() / p.z).as_dvec2() * 128.;
            assert!(xy.distance(basis.project(plant.anchor.direction).unwrap()) < 0.0005);
        }
        let first = mask.clone();
        local.vegetation.reverse();
        assert_eq!(chart, stamp(&local, &mut mask));
        assert_eq!(first, mask);
    }

    #[test]
    fn staged_and_visible_chunks_receive_one_material_and_survive_rebase() {
        let terrain = Arc::new(ForestTerrain::new(42, 2000.).unwrap());
        let q = DVec3::new(-0.6904232312289187, -0.688693909118206, 0.221396615427841);
        let frame = LocalFrame::from_radial(terrain.ground_position(q).unwrap(), q).unwrap();
        let mut stream = GlobalStreamRender::new(
            1,
            Arc::clone(&terrain),
            StreamingSettings::default(),
            frame,
            GlobalStreamMaterials {
                earth: default(),
                water: default(),
            },
            // Deliberately allow preparation to outrun visibility. With the
            // regular budget an initial group can be activated in the same tick.
            GlobalStreamBudget {
                max_activation_groups_per_tick: 1,
                ..default()
            },
        )
        .unwrap();
        stream.set_observers(&[q]).unwrap();
        let mut app = App::new();
        app.insert_resource(Assets::<Mesh>::default())
            .insert_resource(Palette(default(),None))
            .insert_resource(stream)
            .add_plugins(GlobalStreamingRenderPlugin)
            .add_systems(Update, paint_chunks.after(GlobalStreamingRenderSet));
        let mut wet = 0;
        let mut staged = 0;
        for _ in 0..240 {
            app.update();
            let w = app.world_mut();
            let mut parts = w.query::<(Entity, &Mesh3d, &GlobalStreamChunkPart)>();
            for (e, m, p) in parts.iter(w) {
                let mesh = w.resource::<Assets<Mesh>>().get(&m.0).unwrap();
                let standard = w.get::<MeshMaterial3d<StandardMaterial>>(e).is_some();
                let detail = w.get::<MeshMaterial3d<Ground>>(e).is_some();
                assert_ne!(standard, detail);
                assert_eq!(detail, p.layer == StreamSurfaceLayer::Earth);
                assert_eq!(
                    mesh.attribute(Mesh::ATTRIBUTE_COLOR).unwrap().len(),
                    mesh.count_vertices()
                );
                staged += usize::from(p.staged);
                if standard {
                    wet += 1;
                    assert!(w.get::<bevy::light::NotShadowCaster>(e).is_some());
                    assert!(w.get::<bevy::light::NotShadowReceiver>(e).is_some());
                }
            }
        }
        assert!(wet > 0, "no lake mesh");
        assert!(staged > 0, "no hidden staging group");
        let id = ChunkId(5152);
        let snapshot = |w: &World| {
            let s = w.resource::<GlobalStreamRender>();
            let (e, _) = s.active_entities(id).unwrap();
            let m = w.get::<Mesh3d>(e).unwrap();
            let mesh = w.resource::<Assets<Mesh>>().get(&m.0).unwrap();
            (
                m.0.id(),
                point(mesh, 0),
                point(mesh, mesh.count_vertices() - 1),
            )
        };
        let before = snapshot(app.world());
        let dir = frame.local_to_body(DVec3::X).normalize();
        let f = LocalFrame::from_radial(terrain.ground_position(dir).unwrap(), dir).unwrap();
        app.world_mut()
            .resource_mut::<GlobalStreamRender>()
            .set_frame(f);
        app.update();
        assert_eq!(before, snapshot(app.world()));
    }
}
