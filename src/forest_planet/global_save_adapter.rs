//! E249 spherical ForestSurfaceV1 persistence, over the existing FORESTV1 codec.
//! No second wallet, authority or serialization schema. The profile is derived
//! once from the immutable global layout; player position/render LOD do not
//! enter it. A loaded game restarts at a checked caller-owned home spawn.
use crate::{
    global_gameplay_runtime::GlobalGameplayRuntime,
    global_movement::MovementSettings,
    layout::{FOREST_LAYOUT_VERSION, ForestLayout, RoadKind},
    preview_economy::ForestEconomy,
    preview_world_support::WorldSupport,
    save::{
        self, ForestSave, ForestWallet, ForestWalletCatalog, ForestWorldIdentity,
        FrozenLayoutSettings,
    },
    terrain::{FOREST_TERRAIN_VERSION, ForestTerrain, WaterKind},
    thaw::{FINE_FACE_RESOLUTION, FINE_FROST_VERSION, FrostSurface, FrostTileState},
};
use bevy::math::DVec3;
use std::{borrow::Cow, fs, path::Path, sync::OnceLock};
#[path = "planet_size.rs"]
pub mod planet_size;
use planet_size::PlanetSizeProfile;

/// Separate filenames for globe, local prototype, and archived legacy saves.
/// The format itself is still save::FOREST_SAVE_SCHEMA, not a second schema.
pub const GLOBAL_SAVE_EXTENSION: &str = "forest-globe";

#[derive(Clone, Debug, PartialEq)]
pub struct GlobalSaveProfile {
    identity: ForestWorldIdentity,
    // None is the original pre-E289 recipe, regardless of radius. Never infer
    // a selected size from an old Medium save's matching geometry.
    selected_size: Option<PlanetSizeProfile>,
}
impl GlobalSaveProfile {
    pub fn identity(&self) -> &ForestWorldIdentity {
        &self.identity
    }
    pub fn selected_size(&self) -> Option<PlanetSizeProfile> { self.selected_size }
    pub fn face_resolution(&self) -> u32 {
        self.selected_size.map_or(FINE_FACE_RESOLUTION, PlanetSizeProfile::face_resolution)
    }
    pub fn compact_snapshot_version(&self) -> u16 {
        crate::thaw::compact_frost_snapshot_version(self.face_resolution())
    }
    pub fn requires_compact_frost(&self) -> bool { self.selected_size.is_some() }
    /// Recompute against the exact already-selected frozen contract, not the
    /// current TOML or radius alone. Used to check actual layout/support on
    /// restore and by live immutable context validation.
    pub fn rebuild(&self, terrain: &ForestTerrain, layout: &ForestLayout) -> Result<Self, String> {
        global_save_profile_inner(terrain, layout, self.identity.nominal_frost_thickness_m, self.selected_size)
    }
    /// Recreate the same sampler from the frozen identity (including its
    /// selected marker), not the legacy with_settings constructor by accident.
    pub fn recreate_terrain(&self) -> Result<ForestTerrain, String> {
        let id = self.identity();
        if let Some(size) = self.selected_size { size.terrain_with_settings(id.seed, id.terrain.into()) }
        else { ForestTerrain::with_settings(id.seed, id.radius_m, id.terrain.into()).map_err(str::to_owned) }
    }
    /// New selected worlds use the existing compact scalar mask. Legacy paths
    /// keep their prior explicit selection and exact historical resolution.
    pub fn new_frost(&self, compact: bool) -> Result<FrostSurface, String> {
        if self.requires_compact_frost() && !compact {
            return Err("selected Planetengröße requires the compact Frost profile".into());
        }
        if compact { FrostSurface::new_compact(self.identity.radius_m, self.face_resolution()) }
        else { FrostSurface::new(self.identity.radius_m, self.face_resolution()) }
    }
    pub fn matches_frost_geometry(&self, frost: &FrostSurface) -> bool {
        frost.radius_m().to_bits() == self.identity.radius_m.to_bits()
            && frost.face_resolution() == self.face_resolution()
            && (!self.requires_compact_frost() || frost.is_compact())
    }
}

// Four deterministic FNV lanes, making a conservative *identity* digest, not
// authentication, anti-cheat or a cryptographic signature. Exact authored
// placement and support recipe bytes enter the digest, but never render code,
// camera pose or LOD budgets. CRLF/LF normalization matches the local profile.
struct Recipe([u64; 4]);
impl Recipe {
    fn new() -> Self {
        let mut h = [0; 4];
        for (i, lane) in h.iter_mut().enumerate() {
            *lane = 0xcbf2_9ce4_8422_2325 ^ (i as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        }
        Self(h)
    }
    fn add(&mut self, data: &[u8]) {
        for &v in data {
            for lane in &mut self.0 {
                *lane = (*lane ^ u64::from(v)).wrapping_mul(0x0000_0100_0000_01b3);
            }
        }
    }
    fn u64(&mut self, v: u64) {
        self.add(&v.to_le_bytes());
    }
    fn f64(&mut self, v: f64) {
        self.u64(v.to_bits());
    }
    fn vec3(&mut self, v: DVec3) {
        for x in v.to_array() {
            self.f64(x);
        }
    }
    fn recipe(&mut self, name: &[u8], source: &[u8]) {
        self.u64(name.len() as u64);
        self.add(name);
        // Length and bytes include normalize-rule identity; do not hash the
        // platform-dependent raw source length.
        for (i, &byte) in source.iter().enumerate() {
            if byte != b'\r' || source.get(i + 1) != Some(&b'\n') {
                self.add(&[byte]);
            }
        }
        self.add(&[0]);
    }
    fn finish(self) -> [u8; 32] {
        let mut result = [0; 32];
        for (i, v) in self.0.into_iter().enumerate() {
            result[8 * i..8 * i + 8].copy_from_slice(&v.to_le_bytes());
        }
        result
    }
}

// Only the exact versioned E290 insertion may be projected out of the
// historical layout recipe. The old code and the selected current file are
// pinned independently by the same four-lane Recipe digest. Any later change
// (including a changed marker, moved block or unrelated old-code edit) is
// deliberately hashed as ordinary potentially physical source. No copied
// second layout implementation and no silent compatibility expansion.
const LEGACY_LAYOUT_DIGEST: [u8;32] = [
    0x63, 0x7f, 0x37, 0xcc, 0xb7, 0x65, 0x04, 0x9c,
    0xb8, 0x1a, 0x98, 0x0d, 0x48, 0x8e, 0xb3, 0x27,
    0x55, 0x3c, 0x4e, 0x8a, 0x3c, 0x29, 0x6f, 0x16,
    0x0a, 0xaa, 0x49, 0xd4, 0xa1, 0x1f, 0x70, 0x6a,
];
const E290_EXACT_LAYOUT_DIGEST: [u8;32] = [
    0x50, 0x75, 0xce, 0x6b, 0x79, 0xd5, 0x68, 0xc0,
    0x97, 0x86, 0xa4, 0xa3, 0x0f, 0xf9, 0x44, 0x78,
    0x52, 0x10, 0x66, 0xf1, 0x6c, 0xfe, 0xb0, 0x8d,
    0x69, 0xdf, 0xe0, 0x0e, 0x64, 0x14, 0xee, 0xbc,
];
// Exact E289 construction reservation patch. An empty reservation leaves
// every old forest slot intact, so project ONLY this exact four-block source
// back to the pinned E290 file for existing worlds. Otherwise fail closed.
const E289_EXACT_LAYOUT_DIGEST: [u8;32] = [
    0x9b,0x93,0x70,0x9b,0x4d,0x54,0x5a,0xed,
    0xbc,0x3f,0xc5,0x2b,0xd4,0x5e,0xe8,0x62,
    0xc1,0x6c,0x6d,0x9f,0xc8,0x03,0x16,0xe5,
    0x92,0xd2,0x3e,0xbb,0xba,0xc9,0x36,0x92,
];
const LEGACY_SUPPORT_DIGEST: [u8;32] = [
    0x3a, 0x96, 0x66, 0x1b, 0x9e, 0x05, 0x5e, 0x58,
    0xe9, 0x19, 0x59, 0x61, 0xcf, 0x22, 0xfe, 0x8a,
    0xa8, 0x0f, 0x7f, 0xa3, 0x8c, 0x79, 0xc7, 0xde,
    0x6f, 0x9f, 0x49, 0x6f, 0x60, 0x6b, 0xbe, 0xb2,
];
const E290_EXACT_SUPPORT_DIGEST: [u8;32] = [
    0xe2, 0x16, 0x80, 0x46, 0x3b, 0x83, 0x0b, 0xce,
    0x9f, 0x8c, 0x94, 0xfc, 0xd4, 0xf7, 0x1f, 0x5c,
    0xf0, 0xa7, 0x3f, 0x22, 0x90, 0x69, 0xd5, 0x22,
    0xe5, 0xab, 0xee, 0x4b, 0xe5, 0x9b, 0xe8, 0x73,
];
fn isolated_source_recipe_digest(name:&[u8],source:&[u8])->[u8;32]{
    let mut recipe=Recipe::new();
    recipe.recipe(name,source);
    recipe.finish()
}
fn isolated_layout_recipe_digest(source:&[u8])->[u8;32]{
    isolated_source_recipe_digest(b"layout",source)
}
/// Exact source projection, not a general-purpose marker stripper. BOTH
/// complete source digests and the exact marker count must match the pinned
/// pre-extension and post-extension recipes. Otherwise hash the complete
/// current bytes, including any apparent marker sections, as a new recipe.
fn exact_extension_projection<'a>(source:&'a [u8],name:&[u8],selected:[u8;32],legacy:[u8;32],
    begin:&str,end:&str,count:usize)->Cow<'a,[u8]>{
    if isolated_source_recipe_digest(name,source)!=selected{return Cow::Borrowed(source);}
    let Ok(text)=std::str::from_utf8(source)else{return Cow::Borrowed(source);};
    let normalized=text.replace("\r\n","\n");
    let mut result=String::with_capacity(normalized.len());
    let mut inside=false;
    let mut extensions=0;
    for line in normalized.split_inclusive('\n'){
        if line==begin{
            if inside{return Cow::Borrowed(source);}
            inside=true;
        }else if line==end{
            if !inside{return Cow::Borrowed(source);}
            inside=false;extensions+=1;
        }else if !inside{result.push_str(line);}
    }
    if inside||extensions!=count||isolated_source_recipe_digest(name,result.as_bytes())!=legacy{
        return Cow::Borrowed(source);
    }
    Cow::Owned(result.into_bytes())
}
// Test-only audit for an explicit future compatibility policy. The shipped
// V1 identity must remain the current source digest; do not call this from
// the existing save/profile path. Both exact full digests are required before
// offering a reconstructed older source, not a general normalization routine.
#[cfg(test)]
fn audited_pre_spatial_layout_bytes(source:&[u8])->Cow<'_,[u8]>{
    const AUDITED_CURRENT:[u8;32]=[0xa5,0xbf,0x20,0xbb,0x13,0x78,0x78,0xc5,0x76,0x05,0xd4,0xd7,0x26,0x9c,0x70,0xad,0x8f,0xe8,0x26,0xeb,0x48,0x32,0x1f,0x84,0x00,0x85,0xfc,0xb8,0xca,0x0b,0x25,0xc2];
    if isolated_layout_recipe_digest(source)!=AUDITED_CURRENT{return Cow::Borrowed(source);}
    let Ok(text)=std::str::from_utf8(source)else{return Cow::Borrowed(source);};
    let normalized=text.replace("\r\n","\n");
    let lines:Vec<_>=normalized.split_inclusive('\n').collect();
    if lines.len()!=1844{return Cow::Borrowed(source);}
    // Exact reverse diff of 0798a517 + 155b5174 against 1e483971. Zero-based
    // half-open current line ranges; every old replacement is literal source.
    const EDITS:&[(usize,usize,&str)]=&[
        (8,11,""),(195,308,""),(321,324,""),
        (398,399,"            let villages = selected\n"),
        (428,429,"            let road_caps = roads\n"),(432,448,""),
        (459,461,""),(547,557,""),(564,568,""),
        (569,572,"        for (road, (center, half_arc)) in self.roads.iter().zip(&self.road_caps) {\n"),
        (602,610,"        self.villages\n            .iter()\n            .filter_map(|v| {\n"),
        (631,636,"        if sample.water != WaterKind::Dry || !self.allows_vegetation(sample.direction, 2.0) {\n"),
        (651,655,""),(661,684,""),
        (700,701,"                let density=self.forest_density(&sample);\n"),
        (704,705,"                    && rand01(key^0xe290_a2c)<0.35&&self.allows_vegetation(q,2.8)\n"),
        (745,746,"                    let density = self.forest_density(&s);\n"),
        (753,754,"                    let density = self.forest_density(&s);\n"),
        (791,792,"                if !self.allows_vegetation(q, clearance) {\n"),(1509,1587,""),
    ];
    let mut old=String::new();let mut cursor=0;
    for &(start,end,replace) in EDITS{
        for line in &lines[cursor..start]{old.push_str(line);}
        old.push_str(replace);cursor=end;
    }
    for line in &lines[cursor..]{old.push_str(line);}
    if isolated_layout_recipe_digest(old.as_bytes())!=E289_EXACT_LAYOUT_DIGEST{return Cow::Borrowed(source);}
    Cow::Owned(old.into_bytes())
}
fn unreserved_layout_recipe_bytes(source:&[u8])->Cow<'_,[u8]>{
    exact_extension_projection(source,b"layout",E289_EXACT_LAYOUT_DIGEST,E290_EXACT_LAYOUT_DIGEST,
        "// E289_HOMEBASE_RESERVATION_BEGIN\n","// E289_HOMEBASE_RESERVATION_END\n",4)
}
fn pre_e290_layout_recipe_bytes(source:&[u8])->Cow<'_,[u8]>{
    exact_extension_projection(source,b"layout",E290_EXACT_LAYOUT_DIGEST,LEGACY_LAYOUT_DIGEST,
        "// E290_LAYOUT_EXTENSION_BEGIN\n","// E290_LAYOUT_EXTENSION_END\n",20)
}
fn legacy_layout_recipe_bytes(source:&[u8])->Cow<'_,[u8]>{
    match unreserved_layout_recipe_bytes(source){
        Cow::Borrowed(bytes)=>pre_e290_layout_recipe_bytes(bytes),
        Cow::Owned(bytes)=>Cow::Owned(pre_e290_layout_recipe_bytes(&bytes).into_owned()),
    }
}
// Only the constructor's exact V1-or-V2 marker guard changed. The actual
// terrain formulas and selected V1 branches are byte-identical. Verify BOTH
// complete source digests before recovering the exact pre-extension bytes.
const V1_TERRAIN_BEFORE_DIGEST:[u8;32]=[0x7a,0x8d,0xf1,0x64,0x13,0x94,0xa7,0x13,0x69,0xbf,0xe6,0xff,0xd7,0x5d,0x53,0x49,0xc4,0x1d,0x57,0x6a,0x51,0x4a,0x51,0x24,0x3b,0xda,0x8b,0x68,0x40,0x5d,0x13,0x97];
const V2_TERRAIN_GUARD_DIGEST:[u8;32]=[0x76,0xde,0x15,0x0a,0x0f,0x21,0x0e,0x3d,0x47,0xa0,0xe8,0xf5,0xae,0xc4,0x67,0x06,0xb8,0xe4,0xe5,0x1b,0x63,0xe1,0x14,0xe5,0x31,0xaa,0x72,0xe0,0x87,0x0a,0x32,0xe3];
const TERRAIN_WATER_QUERY_DIGEST:[u8;32]=[0x36,0xc2,0x87,0x3b,0x87,0x99,0x12,0x6f,0x37,0xd6,0x2b,0xf5,0x7b,0x1a,0x7b,0xa6,0xf0,0xa0,0x0f,0x2d,0x3c,0x27,0x78,0x77,0x21,0x91,0xb3,0x4e,0xd5,0x92,0x42,0x59];
const V1_TERRAIN_GUARD:&str="if recipe.version != 1 || recipe.biome_version != biome::BIOME_RECIPE_VERSION";
const V2_TERRAIN_GUARD:&str="if !matches!(recipe.version, 1 | 2) || recipe.biome_version != biome::BIOME_RECIPE_VERSION";
fn selected_v1_terrain_guard_bytes(source:&[u8])->Cow<'_,[u8]>{
    let name=b"selected-terrain-relief";
    if isolated_source_recipe_digest(name,source)!=V2_TERRAIN_GUARD_DIGEST{return Cow::Borrowed(source);}
    let Ok(text)=std::str::from_utf8(source)else{return Cow::Borrowed(source);};
    let normalized=text.replace("\r\n","\n");
    if normalized.matches(V2_TERRAIN_GUARD).count()!=1{return Cow::Borrowed(source);}
    let old=normalized.replacen(V2_TERRAIN_GUARD,V1_TERRAIN_GUARD,1);
    if isolated_source_recipe_digest(name,old.as_bytes())!=V1_TERRAIN_BEFORE_DIGEST{return Cow::Borrowed(source);}
    Cow::Owned(old.into_bytes())
}
fn selected_v1_terrain_bytes(source:&[u8])->Cow<'_,[u8]>{
    // Only the exact additive water-only shortcut may project back through
    // the previously audited V2 guard. Any other source is hashed in full.
    match exact_extension_projection(source,b"selected-terrain-relief",TERRAIN_WATER_QUERY_DIGEST,V2_TERRAIN_GUARD_DIGEST,
        "// TERRAIN_WATER_QUERY_BEGIN\n","// TERRAIN_WATER_QUERY_END\n",1){
        Cow::Borrowed(_)=>selected_v1_terrain_guard_bytes(source),
        Cow::Owned(previous)=>match selected_v1_terrain_guard_bytes(&previous){
            Cow::Owned(historical)=>Cow::Owned(historical),
            Cow::Borrowed(_)=>Cow::Borrowed(source),
        },
    }
}
fn compiled_selected_v1_terrain_recipe()->&'static [u8]{
    static RECIPE:OnceLock<Cow<'static,[u8]>>=OnceLock::new();
    RECIPE.get_or_init(||selected_v1_terrain_bytes(include_bytes!("terrain.rs"))).as_ref()
}

fn compiled_unreserved_layout_recipe()->&'static [u8]{
    static RECIPE:OnceLock<Cow<'static,[u8]>>=OnceLock::new();
    RECIPE.get_or_init(||unreserved_layout_recipe_bytes(include_bytes!("layout.rs"))).as_ref()
}
/// The compiled source cannot change within the running process. Compute
/// the verified projection once; live profile checks still hash their actual
/// per-world prefix and exact canonical projected bytes as before.
fn compiled_legacy_layout_recipe()->&'static [u8]{
    static RECIPE:OnceLock<Cow<'static,[u8]>>=OnceLock::new();
    RECIPE.get_or_init(||legacy_layout_recipe_bytes(include_bytes!("layout.rs"))).as_ref()
}

// Only exact V2-marked support and Homebase additions can project to the
// unchanged prior bytes. Exact full pre/post digests and marker counts
// independently pin the physical V1 source; unknown edits fail closed.
const V2_DETAIL_SUPPORT_DIGEST:[u8;32]=[0x54,0xe2,0x5e,0xbd,0x02,0xbd,0x17,0xf3,0x1f,0x6d,0xb4,0x1d,0x7d,0x65,0xe2,0x54,0xb2,0xe2,0xc2,0x6f,0x6c,0xf2,0xe2,0xc9,0x9d,0x4d,0xf6,0xf0,0x4a,0x40,0xe0,0x8b];
const V1_HOMEBASE_DIGEST:[u8;32]=[0xf2,0x56,0x2f,0x86,0x94,0xe3,0xed,0xde,0xe3,0x80,0x25,0xe3,0xcc,0x8d,0x7c,0xd8,0xcc,0xe1,0x45,0x41,0x32,0x3a,0xfa,0xad,0xb5,0x37,0x81,0x9d,0xdc,0xfc,0x2a,0xbf];
const V2_HOMEBASE_INITIAL_DIGEST:[u8;32]=[0xf0,0xe8,0x02,0x6e,0x91,0x03,0x1b,0x6e,0xc1,0x66,0x16,0xe6,0xa8,0x49,0x7e,0xad,0x6a,0xab,0xf4,0xf0,0x7c,0xba,0xd4,0x06,0xbb,0xa9,0xdc,0x6b,0xe5,0x50,0x67,0xbd];
const V2_HOMEBASE_GLOBAL_DIGEST:[u8;32]=[0x71,0xb1,0xb4,0xbc,0xc3,0x79,0xda,0xd0,0x4a,0x83,0x4d,0xec,0x7d,0x93,0x22,0x95,0x4b,0x0d,0xa8,0xc9,0x14,0x25,0x33,0x9e,0x94,0x8a,0x38,0xfa,0x11,0xa6,0x9e,0xa2];
const V2_HOMEBASE_DIGEST:[u8;32]=[0x3b,0x3f,0x23,0xa7,0xdd,0x8f,0xfe,0xff,0x08,0x62,0x62,0x45,0xda,0x5b,0x5d,0x5b,0xb5,0x1c,0x9e,0xc1,0xfe,0xc0,0x8a,0xe3,0xda,0x09,0x9f,0xd2,0xd2,0x33,0x08,0xd0];
const V2_HOMEBASE_PERFORMANCE_DIGEST:[u8;32]=[0x88,0x3e,0x87,0xc5,0xdc,0x50,0x59,0xb2,0x4d,0x11,0xcd,0x09,0x98,0x02,0x34,0xbd,0x1a,0x11,0x65,0xba,0x0f,0xc8,0xb2,0x73,0x97,0x84,0xc5,0x1f,0x9b,0x1d,0xaf,0x6c];
// Final V2 station foundation additions are separately paired and pinned;
// only their exact recovered predecessor can enter the earlier V1 projection.
const V2_STATION_SUPPORT_INITIAL_DIGEST:[u8;32]=[0xb6,0xf9,0xd4,0xe3,0x1e,0x58,0xea,0x2d,0x59,0xc1,0x5d,0x87,0x99,0x92,0x91,0xc4,0x24,0xdb,0x72,0xb9,0x95,0x4b,0xe6,0x7f,0xcf,0x2e,0x46,0x4b,0x57,0xeb,0xf2,0x61];
const V2_STATION_SUPPORT_DIGEST:[u8;32]=[0x3e,0x06,0x41,0xaf,0x21,0xba,0x32,0xac,0xb1,0xd8,0x2d,0xa5,0xbc,0x6b,0xf8,0xb3,0x78,0x79,0xd5,0xd2,0xe0,0x1b,0xcd,0x7b,0xeb,0x5d,0x15,0x94,0xc4,0x1f,0x48,0x78];
fn pre_station_support_bytes(source:&[u8])->Cow<'_,[u8]>{
    let digest=if isolated_source_recipe_digest(b"building-support",source)==V2_STATION_SUPPORT_INITIAL_DIGEST{
        V2_STATION_SUPPORT_INITIAL_DIGEST
    }else{V2_STATION_SUPPORT_DIGEST};
    exact_extension_projection(source,b"building-support",digest,V2_DETAIL_SUPPORT_DIGEST,
        "// V2_STATION_FOUNDATION_BEGIN\n","// V2_STATION_FOUNDATION_END\n",4)
}
fn pre_detail_support_bytes(source:&[u8])->Cow<'_,[u8]>{
    exact_extension_projection(source,b"building-support",V2_DETAIL_SUPPORT_DIGEST,E290_EXACT_SUPPORT_DIGEST,
        "// V2_DETAIL_SUPPORT_BEGIN\n","// V2_DETAIL_SUPPORT_END\n",10)
}
fn selected_v1_support_bytes(source:&[u8])->Cow<'_,[u8]>{
    match pre_station_support_bytes(source){
        Cow::Borrowed(bytes)=>pre_detail_support_bytes(bytes),
        Cow::Owned(bytes)=>Cow::Owned(pre_detail_support_bytes(&bytes).into_owned()),
    }
}
fn pre_e290_support_recipe_bytes(source:&[u8])->Cow<'_,[u8]>{
    exact_extension_projection(source,b"building-support",E290_EXACT_SUPPORT_DIGEST,LEGACY_SUPPORT_DIGEST,
        "// E290_SUPPORT_EXTENSION_BEGIN\n","// E290_SUPPORT_EXTENSION_END\n",10)
}
fn legacy_support_recipe_bytes(source:&[u8])->Cow<'_,[u8]>{
    match selected_v1_support_bytes(source){
        Cow::Borrowed(bytes)=>pre_e290_support_recipe_bytes(bytes),
        Cow::Owned(bytes)=>Cow::Owned(pre_e290_support_recipe_bytes(&bytes).into_owned()),
    }
}
fn compiled_selected_v1_support_recipe()->&'static [u8]{
    static RECIPE:OnceLock<Cow<'static,[u8]>>=OnceLock::new();
    RECIPE.get_or_init(||selected_v1_support_bytes(include_bytes!("preview_world_support.rs"))).as_ref()
}
fn compiled_legacy_support_recipe()->&'static [u8]{
    static RECIPE:OnceLock<Cow<'static,[u8]>>=OnceLock::new();
    RECIPE.get_or_init(||legacy_support_recipe_bytes(include_bytes!("preview_world_support.rs"))).as_ref()
}
fn selected_v1_homebase_bytes(source:&[u8])->Cow<'_,[u8]>{
    // Four independently proven complete files project to identical
    // historical bytes. An earlier exact candidate is not a wildcard.
    let actual=isolated_source_recipe_digest(b"normal-homebase-construction",source);
    let (digest,count)=if actual==V2_HOMEBASE_INITIAL_DIGEST{
        (V2_HOMEBASE_INITIAL_DIGEST,8)
    }else if actual==V2_HOMEBASE_GLOBAL_DIGEST{
        (V2_HOMEBASE_GLOBAL_DIGEST,25)
    }else if actual==V2_HOMEBASE_DIGEST{
        (V2_HOMEBASE_DIGEST,27)
    }else if actual==V2_HOMEBASE_PERFORMANCE_DIGEST{
        (V2_HOMEBASE_PERFORMANCE_DIGEST,32)
    }else{return Cow::Borrowed(source);};
    exact_extension_projection(source,b"normal-homebase-construction",digest,V1_HOMEBASE_DIGEST,
        "// CURATED_V2_HOMEBASE_BEGIN\n","// CURATED_V2_HOMEBASE_END\n",count)
}
fn compiled_homebase_recipe_digest(curated:bool)->&'static [u8;32]{
    static V1:OnceLock<[u8;32]>=OnceLock::new();
    static V2:OnceLock<[u8;32]>=OnceLock::new();
    let name=b"normal-homebase-construction";
    let source=homebase_recipe_bytes::PHYSICAL;
    if curated {V2.get_or_init(||isolated_source_recipe_digest(name,source))}
    else{V1.get_or_init(||isolated_source_recipe_digest(name,&selected_v1_homebase_bytes(source)))}
}

#[cfg(test)]
mod layout_recipe_tests {
    use super::*;
    #[test]
    fn exact_curated_marker_guard_preserves_selected_v1_terrain_bytes_only(){
        let source=include_bytes!("terrain.rs");
        let name=b"selected-terrain-relief";
        assert_eq!(isolated_source_recipe_digest(name,source),TERRAIN_WATER_QUERY_DIGEST);
        assert_ne!(isolated_source_recipe_digest(name,source),V2_TERRAIN_GUARD_DIGEST);
        let prior=exact_extension_projection(source,name,TERRAIN_WATER_QUERY_DIGEST,V2_TERRAIN_GUARD_DIGEST,
            "// TERRAIN_WATER_QUERY_BEGIN\n","// TERRAIN_WATER_QUERY_END\n",1);
        assert_eq!(isolated_source_recipe_digest(name,&prior),V2_TERRAIN_GUARD_DIGEST);
        assert_eq!(isolated_source_recipe_digest(name,&selected_v1_terrain_bytes(&prior)),V1_TERRAIN_BEFORE_DIGEST);
        assert_eq!(isolated_source_recipe_digest(name,&selected_v1_terrain_bytes(source)),V1_TERRAIN_BEFORE_DIGEST);
        let crlf=std::str::from_utf8(source).unwrap().replace("\r\n","\n").replace("\n","\r\n");
        assert_eq!(isolated_source_recipe_digest(name,&selected_v1_terrain_bytes(crlf.as_bytes())),V1_TERRAIN_BEFORE_DIGEST);
        let mut changed=source.to_vec();changed.extend_from_slice(b"\n// any other terrain change remains hashed\n");
        assert_eq!(selected_v1_terrain_bytes(&changed).as_ref(),changed.as_slice());
        let changed_inside=std::str::from_utf8(source).unwrap().replace("\r\n","\n").replacen("// TERRAIN_WATER_QUERY_BEGIN\n",
            "// TERRAIN_WATER_QUERY_BEGIN\n// unreviewed shortcut change\n",1);
        assert_ne!(isolated_source_recipe_digest(name,changed_inside.as_bytes()),TERRAIN_WATER_QUERY_DIGEST);
        assert_eq!(selected_v1_terrain_bytes(changed_inside.as_bytes()).as_ref(),changed_inside.as_bytes());
    }
    #[test]
    fn exact_selected_arch_patch_preserves_old_support_recipe_only(){
        let source=include_bytes!("preview_world_support.rs");
        let name=b"building-support";
        assert_eq!(isolated_source_recipe_digest(name,source),V2_STATION_SUPPORT_DIGEST);
        assert_eq!(isolated_source_recipe_digest(name,&pre_station_support_bytes(source)),V2_DETAIL_SUPPORT_DIGEST);
        assert_eq!(isolated_source_recipe_digest(name,&selected_v1_support_bytes(source)),E290_EXACT_SUPPORT_DIGEST);
        assert_eq!(isolated_source_recipe_digest(name,&legacy_support_recipe_bytes(source)),LEGACY_SUPPORT_DIGEST);
        let normalized=std::str::from_utf8(source).unwrap().replace("\r\n","\n");
        let crlf=normalized.replace("\n","\r\n");
        assert_eq!(isolated_source_recipe_digest(name,&legacy_support_recipe_bytes(crlf.as_bytes())),LEGACY_SUPPORT_DIGEST);
        let mut changed=source.to_vec();
        changed.extend_from_slice(b"\n// any other support change remains hashed\n");
        assert_eq!(legacy_support_recipe_bytes(&changed).as_ref(),changed.as_slice());
        assert_ne!(isolated_source_recipe_digest(name,&changed),LEGACY_SUPPORT_DIGEST);
    }
    #[test]
    fn exact_curated_homebase_extension_preserves_v1_source_only(){
        let source=homebase_recipe_bytes::PHYSICAL;
        let name=b"normal-homebase-construction";
        assert_eq!(isolated_source_recipe_digest(name,source),V2_HOMEBASE_PERFORMANCE_DIGEST);
        assert_eq!(isolated_source_recipe_digest(name,&selected_v1_homebase_bytes(source)),V1_HOMEBASE_DIGEST);
        assert_eq!(*compiled_homebase_recipe_digest(false),V1_HOMEBASE_DIGEST);
        assert_eq!(*compiled_homebase_recipe_digest(true),V2_HOMEBASE_PERFORMANCE_DIGEST);
        assert_ne!(*compiled_homebase_recipe_digest(true),V2_HOMEBASE_DIGEST);
        let crlf=std::str::from_utf8(source).unwrap().replace("\r\n","\n").replace("\n","\r\n");
        assert_eq!(isolated_source_recipe_digest(name,&selected_v1_homebase_bytes(crlf.as_bytes())),V1_HOMEBASE_DIGEST);
        let changed=[source,b"\n// unreviewed homebase change\n"].concat();
        assert_eq!(selected_v1_homebase_bytes(&changed).as_ref(),changed.as_slice());
        let changed_inside=std::str::from_utf8(source).unwrap().replace("\r\n","\n").replacen("// CURATED_V2_HOMEBASE_BEGIN\n",
            "// CURATED_V2_HOMEBASE_BEGIN\n// unreviewed inside-marker change\n",1);
        assert_ne!(isolated_source_recipe_digest(name,changed_inside.as_bytes()),V2_HOMEBASE_PERFORMANCE_DIGEST);
        assert_eq!(selected_v1_homebase_bytes(changed_inside.as_bytes()).as_ref(),changed_inside.as_bytes());
    }
    #[test]
    fn audited_spatial_projection_is_explicit_only_not_current_v1_migration(){
        let source=include_bytes!("layout.rs");
        let old=audited_pre_spatial_layout_bytes(source);
        assert_eq!(isolated_layout_recipe_digest(&old),E289_EXACT_LAYOUT_DIGEST);
        assert_eq!(isolated_layout_recipe_digest(&unreserved_layout_recipe_bytes(&old)),E290_EXACT_LAYOUT_DIGEST);
        assert_eq!(isolated_layout_recipe_digest(&legacy_layout_recipe_bytes(&old)),LEGACY_LAYOUT_DIGEST);
        // No shipped profile switches to this older identity implicitly.
        assert_eq!(unreserved_layout_recipe_bytes(source).as_ref(),source.as_slice());
        assert_eq!(legacy_layout_recipe_bytes(source).as_ref(),source.as_slice());
        let crlf=std::str::from_utf8(source).unwrap().replace("\r\n","\n").replace("\n","\r\n");
        assert_eq!(audited_pre_spatial_layout_bytes(crlf.as_bytes()).as_ref(),old.as_ref());
        let changed=[source.as_slice(),b"\n// unreviewed layout change\n"].concat();
        assert_eq!(audited_pre_spatial_layout_bytes(&changed).as_ref(),changed.as_slice());
    }
    #[test]
    fn exact_selected_biome_patch_preserves_old_layout_recipe_only() {
        let source=include_bytes!("layout.rs");
        assert_eq!(isolated_layout_recipe_digest(source),E289_EXACT_LAYOUT_DIGEST);
        assert_eq!(isolated_layout_recipe_digest(&unreserved_layout_recipe_bytes(source)),E290_EXACT_LAYOUT_DIGEST);
        assert_eq!(isolated_layout_recipe_digest(&legacy_layout_recipe_bytes(source)),LEGACY_LAYOUT_DIGEST);
        let normalized=std::str::from_utf8(source).unwrap().replace("\r\n","\n");
        let crlf=normalized.replace("\n","\r\n");
        assert_eq!(isolated_layout_recipe_digest(&legacy_layout_recipe_bytes(crlf.as_bytes())),LEGACY_LAYOUT_DIGEST);
        let mut changed=source.to_vec();
        changed.extend_from_slice(b"\n// any other layout change remains hashed\n");
        assert_eq!(legacy_layout_recipe_bytes(&changed).as_ref(),changed.as_slice());
        assert_ne!(isolated_layout_recipe_digest(&changed),LEGACY_LAYOUT_DIGEST);
        assert_eq!(unreserved_layout_recipe_bytes(&changed).as_ref(),changed.as_slice());
    }
}


// E244 strengthened the pre-placement validation and added a regression
// without changing valid geometry. Keep the 7a705be1 recipe identity for that
// exact non-geometric patch only. Future changes to these exact snippets or
// any other bytes are still hashed as ordinary potentially physical changes.
const E244_PLACEMENT_BEFORE: &str = r#"pub fn place_village(
    layout: &ForestLayout,
    terrain: &ForestTerrain,
    id: VillageId,
) -> Result<VillageBuildings, String> {
    if layout.seed() != terrain.seed()
        || layout.radius_m().to_bits() != terrain.radius_m().to_bits()
    {
        return Err("village profile mismatch".into());
    }
"#;

const E244_PLACEMENT_AFTER: &str = r#"pub fn place_village(
    layout: &ForestLayout,
    terrain: &ForestTerrain,
    id: VillageId,
) -> Result<VillageBuildings, String> {
    if !layout.matches_terrain(terrain) {
        return Err("village profile mismatch".into());
    }
"#;

const E244_VALIDATION_TEST: &str = r#"    #[test]
    fn village_rejects_moisture_only_profile_change() {
        let terrain = ForestTerrain::new(42, 2000.).unwrap();
        let layout = ForestLayout::new(&terrain, ForestLayoutSettings::default()).unwrap();
        let anchor = layout.villages().iter().find(|v| v.is_homebase).unwrap();
        let mut settings = terrain.settings();
        settings.moisture_wavelength_m *= 1.1;
        let foreign = ForestTerrain::with_settings(42, 2000., settings).unwrap();

        // The previous seed/radius and anchor-height checks cannot detect
        // this change to the water and ecology contract.
        assert_eq!(
            terrain.sample(anchor.direction).unwrap().ground_position(),
            foreign.sample(anchor.direction).unwrap().ground_position()
        );
        assert!(!layout.matches_terrain(&foreign));
        assert_eq!(
            place_village(&layout, &foreign, anchor.id).unwrap_err(),
            "village profile mismatch"
        );
    }

"#;

// Exact V2 module re-export and marker-gated placement dispatch. V1/legacy
// still execute their old body. Never ignore arbitrary new placement code:
// accept only these exact full source versions and verify the recovered bytes.
const PLACEMENT_V1_SOURCE_DIGEST:[u8;32]=[0x4f,0x24,0x93,0xb9,0x61,0x90,0x57,0xf7,0x1a,0xe6,0x22,0x76,0xc6,0x94,0x15,0x4d,0xa1,0xb8,0x66,0x90,0x8d,0x3e,0xf1,0xd2,0x7c,0xbe,0x2c,0x5c,0x48,0xdb,0xe7,0xce];
const PLACEMENT_V2_EXPORT_DIGEST:[u8;32]=[0x67,0xd6,0x3a,0xce,0xf3,0x16,0x9c,0x6f,0x5c,0x61,0xdd,0x69,0x9c,0x21,0x65,0x82,0x4d,0xbd,0xb6,0x51,0xdd,0x49,0xe3,0x30,0xf2,0x53,0xa9,0x40,0x57,0xab,0x70,0x03];
const PLACEMENT_V2_DISPATCH_DIGEST:[u8;32]=[0x61,0x3b,0xe0,0x8d,0xc5,0xe7,0x8e,0x81,0xf6,0x0c,0x67,0xa4,0x55,0x90,0x08,0xc3,0x3b,0xe4,0x43,0xe1,0x62,0xa5,0x38,0xae,0x20,0x43,0x31,0xbd,0xba,0xca,0xfb,0xaf];
const PLACEMENT_V2_EXPORT:&str=r#"// Separate explicitly selected new-world recipe. The frozen v1 placement
// function and all of its current save/replica consumers remain unchanged.
#[path = "world_design/village_layout.rs"]
mod village_layout;
pub use village_layout::{
    place_village_v2, VillageArchetype, VillageDecorAnchor, VillageDecorKind,
    VillageLayoutV2, VillagePlaza, VILLAGE_LAYOUT_V2_VERSION,
};

"#;
const PLACEMENT_V2_DISPATCH:&str=r#"    if terrain.selected_planet_recipe().is_some_and(|r| r.version()==2) {
        return place_village_v2(layout,terrain,id).map(|p|p.buildings);
    }
"#;
fn selected_v1_placement_bytes(source:&[u8])->Cow<'_,[u8]>{
    let name=b"settlement-placement";
    let digest=isolated_source_recipe_digest(name,source);
    if digest!=PLACEMENT_V2_EXPORT_DIGEST&&digest!=PLACEMENT_V2_DISPATCH_DIGEST{return Cow::Borrowed(source);}
    let Ok(text)=std::str::from_utf8(source)else{return Cow::Borrowed(source);};
    let normalized=text.replace("\r\n","\n");
    if normalized.matches(PLACEMENT_V2_EXPORT).count()!=1{return Cow::Borrowed(source);}
    let mut old=normalized.replacen(PLACEMENT_V2_EXPORT,"",1);
    if digest==PLACEMENT_V2_DISPATCH_DIGEST{
        if old.matches(PLACEMENT_V2_DISPATCH).count()!=1{return Cow::Borrowed(source);}
        old=old.replacen(PLACEMENT_V2_DISPATCH,"",1);
    }
    if isolated_source_recipe_digest(name,old.as_bytes())!=PLACEMENT_V1_SOURCE_DIGEST{return Cow::Borrowed(source);}
    Cow::Owned(old.into_bytes())
}
fn compiled_v1_placement_recipe()->&'static [u8]{
    static RECIPE:OnceLock<Cow<'static,[u8]>>=OnceLock::new();
    RECIPE.get_or_init(||selected_v1_placement_bytes(include_bytes!("preview_world_placements.rs"))).as_ref()
}

fn settlement_recipe_bytes(source: &[u8]) -> Cow<'_, [u8]> {
    let Ok(text) = std::str::from_utf8(source) else {
        return Cow::Borrowed(source);
    };
    let normalized = text.replace("\r\n", "\n");
    if normalized.matches(E244_PLACEMENT_AFTER).count() != 1
        || normalized.matches(E244_VALIDATION_TEST).count() != 1
    {
        // Never best-effort strip arbitrary guards, comments or test code.
        // Recipe::recipe still applies its existing CRLF normalization.
        return Cow::Borrowed(source);
    }
    Cow::Owned(
        normalized
            .replacen(E244_PLACEMENT_AFTER, E244_PLACEMENT_BEFORE, 1)
            .replacen(E244_VALIDATION_TEST, "", 1)
            .into_bytes(),
    )
}

#[cfg(test)]
mod settlement_recipe_tests {
    use super::*;

    fn digest(source: &[u8]) -> [u8; 32] {
        let mut h = Recipe::new();
        h.recipe(b"settlement-placement", &settlement_recipe_bytes(&selected_v1_placement_bytes(source)));
        h.finish()
    }

    #[test]
    fn exact_curated_extension_preserves_v1_placement_bytes_only(){
        let source=include_bytes!("preview_world_placements.rs");
        let name=b"settlement-placement";
        let raw=isolated_source_recipe_digest(name,source);
        assert!(raw==PLACEMENT_V2_EXPORT_DIGEST||raw==PLACEMENT_V2_DISPATCH_DIGEST);
        assert_eq!(isolated_source_recipe_digest(name,&selected_v1_placement_bytes(source)),PLACEMENT_V1_SOURCE_DIGEST);
        let crlf=std::str::from_utf8(source).unwrap().replace("\r\n","\n").replace("\n","\r\n");
        assert_eq!(isolated_source_recipe_digest(name,&selected_v1_placement_bytes(crlf.as_bytes())),PLACEMENT_V1_SOURCE_DIGEST);
        let mut changed=source.to_vec();changed.extend_from_slice(b"\n// any other placement change remains hashed\n");
        assert_eq!(selected_v1_placement_bytes(&changed).as_ref(),changed.as_slice());
    }
    #[test]
    fn exact_e244_validation_patch_preserves_old_placement_recipe() {
        // Settlement-placement-only Recipe digest of exact Git blob
        // 7a705be1:src/forest_planet/preview_world_placements.rs.
        let expected = [
            0x0d, 0xbb, 0xe4, 0xf4, 0x0a, 0x05, 0x6f, 0xe0,
            0xba, 0xd9, 0x33, 0xbf, 0x61, 0x93, 0xcf, 0xeb,
            0xc7, 0x7a, 0xf8, 0xf8, 0xfe, 0xd3, 0x2d, 0xe9,
            0x7c, 0xa7, 0x98, 0x79, 0xbf, 0xf9, 0x26, 0x9c,
        ];
        let source = include_bytes!("preview_world_placements.rs");
        assert_eq!(digest(source), expected);

        let mut changed = source.to_vec();
        changed.extend_from_slice(b"\n// any other recipe change stays hashed\n");
        assert_ne!(digest(&changed), expected);

        let changed_test = std::str::from_utf8(source).unwrap().replace(
            "settings.moisture_wavelength_m *= 1.1;",
            "settings.moisture_wavelength_m *= 1.2;",
        );
        assert_ne!(digest(changed_test.as_bytes()), expected);
    }
}

/// Freeze the actual physical layout and fine mask recipe, independent of
/// movement and presentation. Existing `FrozenLayoutSettings` names originate
/// in the tangent patch preview: in this domain-separated global profile its
/// origin/extent are the deterministic home anchor and clearing radius, **not**
/// the extent of the save. The snapshot is a complete sparse sphere.
/// Compare exact generated world IDs and geometry in addition to frozen settings.
/// Changes to physical recipe deliberately reject old incompatible saves; no
/// silent migration. This does not claim cross-platform float determinism beyond
/// the existing terrain/layout sampler contract.
pub fn global_save_profile(
    terrain: &ForestTerrain,
    layout: &ForestLayout,
    nominal_frost_thickness_m: f64,
) -> Result<GlobalSaveProfile, String> {
    global_save_profile_inner(terrain, layout, nominal_frost_thickness_m, PlanetSizeProfile::from_terrain(terrain)?)
}
/// Explicit E289 identity, even when Medium geometry matches the historical
/// default. The recipe records the selected preset/version, exact radius and
/// exact frost raster; the compact snapshot carries the latter in full.
pub fn global_save_profile_for_size(
    terrain: &ForestTerrain,
    layout: &ForestLayout,
    nominal_frost_thickness_m: f64,
    size: PlanetSizeProfile,
) -> Result<GlobalSaveProfile, String> {
    global_save_profile_inner(terrain, layout, nominal_frost_thickness_m, Some(size))
}
fn global_save_profile_inner(
    terrain: &ForestTerrain,
    layout: &ForestLayout,
    nominal_frost_thickness_m: f64,
    selected_size: Option<PlanetSizeProfile>,
) -> Result<GlobalSaveProfile, String> {
    let settings = layout.settings();
    if selected_size != PlanetSizeProfile::from_terrain(terrain)? {
        return Err("actual terrain marker differs from selected planet recipe".into());
    }
    if let Some(size) = selected_size {
        if !size.matches_geometry(terrain.radius_m(), size.face_resolution())
            || settings != size.layout_settings() {
            return Err("globe layout/terrain does not match the explicitly selected Planetengröße".into());
        }
    }
    settings
        .validate(terrain.radius_m())
        .map_err(|e| format!("invalid globe layout: {e}"))?;
    // Checking only seed/radius and village support positions misses, for
    // example, a changed moisture field or normal probe at identical heights.
    // Use the layout's exact frozen sampler contract before hashing anything.
    // This is validation only: valid profiles retain all existing digest inputs.
    if !layout.matches_terrain(terrain) {
        return Err("globe layout/terrain frozen profile mismatch".into());
    }
    let mut homes = layout.villages().iter().filter(|v| v.is_homebase);
    let home = homes.next().ok_or("global layout has no home anchor")?;
    if homes.next().is_some() {
        return Err("global layout has multiple home anchors".into());
    }
    let mut h = Recipe::new();
    if let Some(size) = selected_size {
        if size.version()==planet_size::CURATED_PLANET_SIZE_PROFILE_VERSION{
            h.add(b"ForestSurfaceV1/whole-sphere/layout-profile-sized-curated-v2\0");
        }else{
            h.add(b"ForestSurfaceV1/whole-sphere/layout-profile-sized-v1\0");
        }
        h.u64(size.version().into());
        h.recipe(b"planet-size", size.size().key().as_bytes());
        h.u64(size.compact_snapshot_version().into());
        h.u64(crate::terrain::biome::BIOME_RECIPE_VERSION.into());
        h.u64(crate::terrain::SELECTED_TERRAIN_RELIEF_VERSION.into());
        h.recipe(b"biome-recipe", include_bytes!("biome.rs"));
        let terrain_bytes=if size.version()==planet_size::PLANET_SIZE_PROFILE_VERSION {
            compiled_selected_v1_terrain_recipe()
        }else{include_bytes!("terrain.rs").as_slice()};
        h.recipe(b"selected-terrain-relief", terrain_bytes);
    } else {
        // Exact old hash input/order (including FINE_FACE_RESOLUTION below).
        h.add(b"ForestSurfaceV1/whole-sphere/layout-profile-v1\0");
    }
    h.u64(FOREST_LAYOUT_VERSION.into());
    h.u64(selected_size.map_or(FINE_FACE_RESOLUTION, PlanetSizeProfile::face_resolution).into());
    h.u64(FINE_FROST_VERSION.into());
    h.u64(terrain.seed());
    h.f64(terrain.radius_m());
    h.u64(settings.graph_face_side.into());
    h.u64(settings.village_count.into());
    h.u64(settings.additional_links.into());
    h.u64(settings.vegetation_subdivisions.into());
    for value in [
        settings.village_min_spacing_m,
        settings.settlement_radius_m,
        settings.settlement_max_slope_deg,
        settings.settlement_max_relief_m,
        settings.road_half_width_m,
        settings.trail_half_width_m,
        settings.max_road_grade_deg,
        settings.max_road_surface_slope_deg,
        settings.route_sample_step_m,
        settings.shoreline_margin_m,
    ] {
        h.f64(value);
    }
    let reserved=layout.normal_homebase_exclusions();
    if selected_size.is_some_and(|size|size.version()==planet_size::CURATED_PLANET_SIZE_PROFILE_VERSION){
        // A curated homebase is physical world identity even when it excludes
        // zero vegetation slots. Pin full current layout and construction bytes
        // in that new recipe domain; never project to historical V1.
        h.recipe(b"layout",include_bytes!("layout.rs"));
        h.add(b"normal-homebase-construction-v2\0");
        h.add(compiled_homebase_recipe_digest(true));
        h.u64(reserved.len() as u64);
        for id in reserved{h.u64(id.0);}
    }else if !reserved.is_empty(){
        // New Normal worlds pin their actual deterministic construction
        // reservation. Neither a raw foreign layout nor different reserved
        // slots can authenticate against this immutable identity.
        h.recipe(b"layout",include_bytes!("layout.rs"));
        h.add(b"normal-homebase-construction-v1\0");
        h.add(compiled_homebase_recipe_digest(false));
        h.u64(reserved.len() as u64);
        for id in reserved{h.u64(id.0);}
    }else if selected_size.is_some(){
        h.recipe(b"layout",compiled_unreserved_layout_recipe());
    }else{
        h.recipe(b"layout",compiled_legacy_layout_recipe());
    }
    if selected_size.is_some_and(|size|size.version()==planet_size::CURATED_PLANET_SIZE_PROFILE_VERSION){
        // Explicit new domain: pin actual full V2 source including the separate
        // placement module. Never project V2 back to the V1 geometry recipe.
        h.recipe(b"settlement-placement",include_bytes!("preview_world_placements.rs"));
        h.recipe(b"curated-village-layout-v2",village_import_projection::physical());
        // These modules own stable authored detail poses, slot IDs and
        // collision support. A physical V2 source change is a new identity.
        h.recipe(b"curated-village-decor-v2",include_bytes!("world_design/village_decor.rs"));
        h.recipe(b"curated-village-support-v2",include_bytes!("world_design/village_support.rs"));
        // These are actual physical station contact/terrain-support sources,
        // not cosmetic recipes. Include the verified adaptive foundation plan
        // and original-contact geometry even before a station is purchased.
        h.recipe(b"curated-station-contact-v2",include_bytes!("preview_station_contact.rs"));
        h.recipe(b"curated-station-foundations-v2",include_bytes!("world_design/station_foundations.rs"));
    }else{
        h.recipe(b"settlement-placement",&settlement_recipe_bytes(compiled_v1_placement_recipe()));
    }
    h.recipe(
        b"cabin-physical-data",
        include_bytes!("preview_building_data.rs"),
    );
    if selected_size.is_some_and(|size|size.version()==planet_size::CURATED_PLANET_SIZE_PROFILE_VERSION){
        h.recipe(b"building-support",include_bytes!("preview_world_support.rs"));
    }else if selected_size.is_some(){
        h.recipe(b"building-support",compiled_selected_v1_support_recipe());
    }else{
        h.recipe(b"building-support",compiled_legacy_support_recipe());
    }
    // Canonically order the generated records by actual stable IDs rather than
    // renderer iteration order. Checking the authored ground anchors catches a
    // foreign layout built over different terrain even with a matching seed.
    let mut villages: Vec<_> = layout.villages().iter().collect();
    villages.sort_unstable_by_key(|v| v.id);
    if villages.windows(2).any(|p| p[0].id == p[1].id) {
        return Err("duplicate globe village ID".into());
    }
    h.u64(villages.len() as u64);
    for v in villages {
        let s = terrain
            .sample(v.direction)
            .ok_or("invalid globe village support")?;
        if s.water != WaterKind::Dry || s.ground_position().distance(v.ground_position) > 1e-8 {
            return Err("globe layout uses different terrain/settings at authored village".into());
        }
        h.u64(v.id.0.into());
        h.u64(v.node.0.into());
        h.u64(u64::from(v.is_homebase));
        h.vec3(v.direction);
        h.vec3(v.ground_position);
        h.vec3(v.access_heading);
        h.f64(v.clearing_radius_m);
        h.f64(v.sampled_max_slope_deg);
        h.f64(v.sampled_relief_m);
    }
    let mut roads: Vec<_> = layout.roads().iter().collect();
    roads.sort_unstable_by_key(|r| r.id);
    if roads.windows(2).any(|p| p[0].id == p[1].id) {
        return Err("duplicate globe road ID".into());
    }
    h.u64(roads.len() as u64);
    for r in roads {
        h.u64(r.id.0);
        h.u64(r.from.0.into());
        h.u64(r.to.0.into());
        h.u64(match r.kind {
            RoadKind::CountryLane => 1,
            RoadKind::Footpath => 2,
        });
        h.vec3(r.start);
        h.vec3(r.end);
        h.f64(r.half_width_m);
        h.f64(r.length_m);
        h.f64(r.sampled_max_grade_deg);
        h.f64(r.sampled_max_surface_slope_deg);
        h.f64(r.sampled_min_elevation_m);
    }
    let identity = ForestWorldIdentity {
        seed: terrain.seed(),
        radius_m: terrain.radius_m(),
        terrain_version: FOREST_TERRAIN_VERSION,
        terrain: terrain.settings().into(),
        layout: FrozenLayoutSettings {
            version: FOREST_LAYOUT_VERSION,
            layout_seed: layout.seed(),
            recipe_digest: h.finish(),
            origin_direction: home.direction.to_array(),
            patch_half_extent_m: home.clearing_radius_m,
        },
        nominal_frost_thickness_m,
    };
    identity.validate()?;
    Ok(GlobalSaveProfile { identity, selected_size })
}

fn money_matches(a: f64, b: f64) -> bool {
    a.is_finite()
        && b.is_finite()
        && (a - b).abs() <= (a.abs().max(b.abs()) * 64. * f64::EPSILON).max(1e-10)
}
fn area_matches(a: f64, b: f64) -> bool {
    a.is_finite()
        && b.is_finite()
        && a >= 0.
        && b >= 0.
        && (a - b).abs() <= (a.abs().max(b.abs()) * 2e-12).clamp(1e-10, 1e-4)
}
fn validate_frost(profile: &GlobalSaveProfile, frost: &FrostSurface) -> Result<(), String> {
    if !profile.matches_frost_geometry(frost) {
        return Err("whole-globe save requires its exact fine reference sphere".into());
    }
    Ok(())
}

/// Capture exactly the already-paid authoritative mask and wallet from the
/// same host tick. No `record_area`, purchase, thaw replay or secondary balance.
/// The actual current economy has no story payout ledger; progression is None
/// until it is genuinely bound, never inferred from visible thaw.
pub fn capture_global(profile:&GlobalSaveProfile,frost:&FrostSurface,economy:&ForestEconomy)->Result<ForestSave,String>{
    capture_global_for_extended(profile,frost,economy,false)
}
/// The already selected frozen extended capability, not the mere presence
/// of new tool definitions, is the permission to persist actual configured
/// owned tools. Direct-only configured saves retain their old exact V1.
pub(crate) fn capture_global_for_extended(profile:&GlobalSaveProfile,frost:&FrostSurface,economy:&ForestEconomy,
    configured_heat:bool)->Result<ForestSave,String>{
    if economy.configured_heat_enabled()!=configured_heat||configured_heat&&economy.sandbox(){
        return Err("globe wallet does not match explicit configured authority".into());
    }
    if profile.requires_compact_frost() {
        return Err("selected Planetengröße requires explicit compact checkpoint capture".into());
    }
    validate_frost(profile, frost)?;
    if !area_matches(economy.area(), frost.thawed_area_m2()) {
        return Err("globe wallet paid area differs from authoritative thaw".into());
    }
    let(wallet,catalog)=capture_wallet_metadata(economy,configured_heat)?;
    ForestSave::capture_for_catalog(profile.identity.clone(),frost,wallet,None,catalog)
}
/// The exact existing typed wallet metadata, independent of how the actual
/// caller stores FrostSurface. No synthetic legacy save or second balance.
pub(crate) fn capture_wallet_metadata(economy:&ForestEconomy,configured_heat:bool)->Result<(ForestWallet,ForestWalletCatalog),String>{
    if economy.configured_heat_enabled()!=configured_heat||configured_heat&&economy.sandbox(){
        return Err("globe wallet does not match explicit configured authority".into());
    }
    let (starting_balance,money_per_m2,spent)=economy.persistence_terms();
    let owned_tools:Vec<_>=economy.tools().iter().enumerate().filter(|(i,_)|economy.is_owned(*i)).map(|(_,t)|t.id.clone()).collect();
    let catalog=ForestWalletCatalog::for_owned_tools(&owned_tools,configured_heat)?;
    let mut wallet = ForestWallet {
        tool_catalog_version:catalog.version(),
        sandbox: economy.sandbox(),
        starting_balance,
        spent,
        money_per_m2,
        paid_area_m2: economy.area(),
        balance: economy.balance(),
        owned_tools,
        selected_tool: economy.selected().id.clone(),
    };
    wallet.canonicalize_ownership_order();
    Ok((wallet,catalog))
}

/// Detached replacement for the caller's authoritative state. Install all
/// fields together only after success, then invalidate visible snow/dirty caches
/// from the entire loaded mask (not an invented thaw delta). Desktop caller
/// must clear held input, cached receipt/heat/audio and start a fresh session
/// unless restoring the actual matching replica frontier separately.
pub struct LoadedGlobal {
    pub frost: FrostSurface,
    pub economy: ForestEconomy,
    pub paid_area_m2: f64,
}

/// The validated, detached frost and empty economy used by both restore
/// paths. This does not authorize an external debit or publish any state.
pub(crate) struct PreparedGlobalRestore {
    pub(crate) frost: FrostSurface,
    pub(crate) economy: ForestEconomy,
    pub(crate) owned: Vec<usize>,
    pub(crate) selected: usize,
    configured_heat:bool,
}

impl PreparedGlobalRestore {
    pub(crate) fn finish(
        self,
        profile: &GlobalSaveProfile,
        snapshot: &ForestSave,
    ) -> Result<LoadedGlobal, String> {
        let w = &snapshot.wallet;
        if !money_matches(self.economy.balance(), w.balance)
            || capture_global_for_extended(profile,&self.frost,&self.economy,self.configured_heat)? != *snapshot
        {
            return Err("globe economy direct restore failed exact snapshot recapture check".into());
        }
        Ok(LoadedGlobal {
            frost: self.frost,
            economy: self.economy,
            paid_area_m2: w.paid_area_m2,
        })
    }
}

/// Validate the same world, fine raster and immutable wallet/catalog terms as
/// the original restore, without restoring purchases yet.
pub(crate) fn prepare_global_restore(
    profile: &GlobalSaveProfile,
    snapshot: &ForestSave,
    asset_root: &Path,
    sandbox: bool,
) -> Result<PreparedGlobalRestore, String> {
    prepare_global_restore_inner(profile,snapshot,asset_root,sandbox,false)
}
/// Only explicit schema-3 restore after the caller selected frozen capability.
/// Legacy tool-only save loaders always use the old locked catalog.
pub(crate) fn prepare_global_restore_for_extended(
    profile:&GlobalSaveProfile,snapshot:&ForestSave,asset_root:&Path,configured_heat:bool,
)->Result<PreparedGlobalRestore,String>{
    prepare_global_restore_inner(profile,snapshot,asset_root,false,configured_heat)
}
fn prepare_global_restore_inner(
    profile:&GlobalSaveProfile,snapshot:&ForestSave,asset_root:&Path,sandbox:bool,configured_heat:bool,
)->Result<PreparedGlobalRestore,String>{
    if configured_heat&&sandbox{return Err("configured wallet restore requires actual normal authority".into());}
    let catalog=ForestWalletCatalog::validate_wallet(&snapshot.wallet,configured_heat)?;
    snapshot.validate_for_world_catalog(profile.identity(),catalog)?;
    if profile.requires_compact_frost() || snapshot.frost.version != FINE_FROST_VERSION
        || snapshot.frost.face_resolution != profile.face_resolution()
    {
        return Err("globe save has an incompatible frost profile".into());
    }
    if snapshot.progression.is_some() {
        return Err("globe preview cannot restore progression before its live economy receipt ledger is bound".into());
    }
    let frost=snapshot.restore_frost_for_catalog(catalog)?;
    validate_frost(profile,&frost)?;
    let w = &snapshot.wallet;
    if w.sandbox != sandbox {
        return Err("globe save sandbox/normal role mismatch".into());
    }
    if !area_matches(w.paid_area_m2, frost.thawed_area_m2()) {
        return Err("globe save paid area differs from thaw ledger".into());
    }
    let economy = if configured_heat {ForestEconomy::load_for_extended(asset_root,true)?}
        else {ForestEconomy::load(asset_root,sandbox)?};
    prepare_wallet_indices(frost,economy,w,configured_heat)
}

/// Selected compact checkpoint already decoded the sole detached actual
/// frost and freshly loaded the real immutable wallet configuration. Reuse
/// the legacy catalog/terms/index validation without an empty legacy mask.
pub(crate) fn prepare_compact_global_wallet(
    profile:&GlobalSaveProfile,frost:FrostSurface,wallet:&ForestWallet,
    economy:ForestEconomy,configured_heat:bool,
)->Result<PreparedGlobalRestore,String>{
    if !frost.is_compact()||economy.sandbox()||wallet.sandbox{
        return Err("compact checkpoint requires selected Normal compact authority".into());
    }
    validate_frost(profile,&frost)?;
    let catalog=ForestWalletCatalog::validate_wallet(wallet,configured_heat)?;
    let measured=frost.thawed_area_m2();
    wallet.validate_catalog(measured,0.,catalog)?;
    if !area_matches(wallet.paid_area_m2,measured){
        return Err("compact wallet paid area differs from physical frost".into());
    }
    prepare_wallet_indices(frost,economy,wallet,configured_heat)
}
fn prepare_wallet_indices(
    frost:FrostSurface,economy:ForestEconomy,w:&ForestWallet,configured_heat:bool,
)->Result<PreparedGlobalRestore,String>{
    if economy.configured_heat_enabled()!=configured_heat{return Err("actual restore configured catalogue mismatch".into());}
    let (start, rate, _) = economy.persistence_terms();
    if start.to_bits() != w.starting_balance.to_bits() || rate.to_bits() != w.money_per_m2.to_bits()
    {
        return Err(
            "globe save frozen starting money/area rate differs from current balancing.toml".into(),
        );
    }
    let mut owned = Vec::with_capacity(w.owned_tools.len());
    for id in &w.owned_tools {
        let i = economy
            .tools()
            .iter()
            .position(|t| t.id == *id)
            .ok_or_else(|| format!("unknown globe tool {id}"))?;
        owned.push(i);
    }
    let selected = economy
        .tools()
        .iter()
        .position(|t| t.id == w.selected_tool)
        .ok_or("unknown selected globe tool")?;
    Ok(PreparedGlobalRestore {
        frost,
        economy,
        owned,
        selected,
        configured_heat,
    })
}

/// Restore from the same existing envelope, including an independently
/// captured host snapshot. The caller does not mutate live resources until all
/// validation succeeds. No session frontier is invented from the wallet save.
pub fn restore_global_snapshot(
    profile: &GlobalSaveProfile,
    snapshot: &ForestSave,
    asset_root: &Path,
    sandbox: bool,
) -> Result<LoadedGlobal, String> {
    let mut prepared = prepare_global_restore(profile, snapshot, asset_root, sandbox)?;
    let w = &snapshot.wallet;
    // Unchanged tool-only hook: no external costs are admitted by this path.
    prepared.economy.restore_persisted_state(
        w.paid_area_m2,
        w.spent,
        &prepared.owned,
        prepared.selected,
    )?;
    prepared.finish(profile, snapshot)
}

fn explicit_path(path: &Path) -> Result<(), String> {
    if !path
        .extension()
        .and_then(|s| s.to_str())
        .is_some_and(|s| s.eq_ignore_ascii_case(GLOBAL_SAVE_EXTENSION))
    {
        return Err(format!(
            "global save requires explicit separate .{GLOBAL_SAVE_EXTENSION} file"
        ));
    }
    Ok(())
}

/// Persist an existing slot only monotonically; old mixed-cell geometry cannot
/// become more frozen, terrain identity/role cannot change, already-owned items
/// and spent receipts cannot be rolled back. New game: choose a different slot.
/// The underlying codec validates bytes and publishes atomically with the
/// existing single-host writer contract; never delete the prior file first.
fn validate_successor(old: &ForestSave, new: &ForestSave) -> Result<(), String> {
    old.validate_for_world(&new.world)?;
    if old.progression.is_some()
        || old.frost.version != new.frost.version
        || old.frost.face_resolution != new.frost.face_resolution
        || old.wallet.sandbox != new.wallet.sandbox
        || old.wallet.starting_balance.to_bits() != new.wallet.starting_balance.to_bits()
        || old.wallet.money_per_m2.to_bits() != new.wallet.money_per_m2.to_bits()
    {
        return Err(
            "existing globe slot has incompatible authority/role/accounting profile".into(),
        );
    }
    if (new.wallet.paid_area_m2 < old.wallet.paid_area_m2
        && !area_matches(new.wallet.paid_area_m2, old.wallet.paid_area_m2))
        || (new.wallet.spent < old.wallet.spent
            && !money_matches(new.wallet.spent, old.wallet.spent))
        || old
            .wallet
            .owned_tools
            .iter()
            .any(|id| new.wallet.owned_tools.binary_search(id).is_err())
    {
        return Err("refusing to roll back globe paid area/spending/ownership".into());
    }
    for tile in &old.frost.tiles {
        let i = new
            .frost
            .tiles
            .binary_search_by_key(&tile.key, |t| t.key)
            .map_err(|_| "refusing to re-freeze a previously stored globe tile")?;
        match (&tile.state, &new.frost.tiles[i].state) {
            (_, FrostTileState::Clear) => {}
            (FrostTileState::Mixed(a), FrostTileState::Mixed(b))
                if a.len() == b.len() && a.iter().zip(b).all(|(a, b)| b <= a) => {}
            _ => return Err("refusing to re-freeze previously saved globe frost cells".into()),
        }
    }
    Ok(())
}

pub fn save_global(
    path: &Path,
    profile: &GlobalSaveProfile,
    frost: &FrostSurface,
    economy: &ForestEconomy,
) -> Result<(), String> {
    explicit_path(path)?;
    let snapshot = capture_global(profile, frost, economy)?;
    match fs::symlink_metadata(path) {
        Ok(m) => {
            if !m.file_type().is_file() || m.file_type().is_symlink() {
                return Err("refusing nonregular globe save destination".into());
            }
            validate_successor(&save::read_save(path)?, &snapshot)?;
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("{}: {e}", path.display())),
    }
    save::write_atomic(path, &snapshot)
}
pub fn load_global(
    path: &Path,
    profile: &GlobalSaveProfile,
    asset_root: &Path,
    sandbox: bool,
) -> Result<LoadedGlobal, String> {
    explicit_path(path)?;
    let m = fs::symlink_metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if !m.file_type().is_file() || m.file_type().is_symlink() {
        return Err("refusing nonregular globe save source".into());
    }
    restore_global_snapshot(profile, &save::read_save(path)?, asset_root, sandbox)
}

/// Pose intentionally isn't in FORESTV1. Restart at the same caller-owned
/// deterministic home/trail spawn, not a serialized camera or position. The
/// immutable layout and runtime nominal frost must match the saved profile;
/// terrain/support reject non-walkable spawn. A same-epoch network reconnect
/// can instead retain its trusted authority-issued pose after validation.
pub fn restart_global_runtime(
    profile: &GlobalSaveProfile,
    terrain: &ForestTerrain,
    layout: &ForestLayout,
    support: &WorldSupport,
    direction: DVec3,
    heading: DVec3,
    pitch: f64,
    settings: MovementSettings,
) -> Result<GlobalGameplayRuntime, String> {
    if profile.rebuild(terrain, layout)? != *profile {
        return Err("globe restart terrain/layout does not match save profile".into());
    }
    if !direction.is_finite() || (direction.length_squared() - 1.).abs() > 1e-8 {
        return Err("globe restart requires a finite unit spawn direction".into());
    }
    let home = DVec3::from_array(profile.identity.layout.origin_direction);
    let distance = terrain.radius_m() * home.dot(direction).clamp(-1., 1.).acos();
    if distance > profile.identity.layout.patch_half_extent_m {
        return Err("globe restart spawn is outside the actual home clearing".into());
    }
    GlobalGameplayRuntime::new(
        terrain,
        support,
        direction,
        heading,
        pitch,
        settings,
        profile.identity.nominal_frost_thickness_m,
    )
}

#[cfg(test)]
mod size_recipe_tests {
    use super::*;
    #[test]
    fn real_reserved_slot_changes_world_identity_without_changing_raw_recipe() {
        let t=ForestTerrain::new(42,2000.).unwrap();
        let settings=crate::layout::ForestLayoutSettings::default();
        let mut layout=ForestLayout::new(&t,settings).unwrap();
        let unreserved=global_save_profile(&t,&layout,0.15).unwrap();
        let raw=(0..layout.coarse_cell_count()).find_map(|i|{
            let cell=crate::layout::NodeId(i as u32);
            let rows=layout.vegetation_for_cell(&t,cell);
            rows.first().map(|anchor|(cell,anchor.id))
        }).expect("actual raw forest slot");
        layout.set_normal_homebase_exclusions(std::iter::once(raw.1).collect()).unwrap();
        assert!(layout.vegetation_for_cell(&t,raw.0).iter().all(|v|v.id!=raw.1));
        let reserved=global_save_profile(&t,&layout,0.15).unwrap();
        assert_ne!(reserved.identity(),unreserved.identity());
        assert_eq!(reserved.rebuild(&t,&layout).unwrap(),reserved);
        let rebuilt_raw=ForestLayout::new(&t,settings).unwrap();
        assert_eq!(global_save_profile(&t,&rebuilt_raw,0.15).unwrap(),unreserved);
        assert_ne!(reserved.rebuild(&t,&rebuilt_raw).unwrap(),reserved);
    }
    #[test]
    fn curated_profile_is_a_distinct_immutable_world_not_v1_migration(){
        let profiles=planet_size::PlanetSizeProfiles::from_toml(include_str!("../../assets/balancing.toml")).unwrap();
        let v1=profiles.get(planet_size::PlanetSize::Small);
        let v2=v1.with_curated_layout();
        let old_t=v1.terrain(42).unwrap();
        let new_t=v2.terrain(42).unwrap();
        let old_layout=ForestLayout::new(&old_t,v1.layout_settings()).unwrap();
        let mut new_layout=ForestLayout::new(&new_t,v2.layout_settings()).unwrap();
        let old=global_save_profile_for_size(&old_t,&old_layout,0.15,v1).unwrap();
        let new=global_save_profile_for_size(&new_t,&new_layout,0.15,v2).unwrap();
        assert_eq!(old.face_resolution(),new.face_resolution());
        assert_ne!(old.identity(),new.identity());
        assert_eq!(old.rebuild(&old.recreate_terrain().unwrap(),&old_layout).unwrap(),old);
        assert_eq!(new.rebuild(&new.recreate_terrain().unwrap(),&new_layout).unwrap(),new);
        assert!(old.rebuild(&new_t,&new_layout).is_err());
        assert!(new.rebuild(&old_t,&old_layout).is_err());
        assert!(global_save_profile_for_size(&old_t,&old_layout,0.15,v2).is_err());
        assert!(global_save_profile_for_size(&new_t,&new_layout,0.15,v1).is_err());
        assert_eq!(old.identity().layout.origin_direction,new.identity().layout.origin_direction);
        // Same geometry can authenticate neither the other V2 placement IDs
        // nor its economy and object frost ledger; actual world identity wins.
        assert_eq!(old.selected_size(),Some(v1));
        assert_eq!(new.selected_size(),Some(v2));
        assert!(new_layout.normal_homebase_exclusions().is_empty());
        let raw=(0..new_layout.coarse_cell_count()).find_map(|i|new_layout.vegetation_for_cell(&new_t,crate::layout::NodeId(i as u32)).first().map(|anchor|anchor.id)).expect("actual raw curated forest slot");
        new_layout.set_normal_homebase_exclusions(std::iter::once(raw).collect()).unwrap();
        let reserved=global_save_profile_for_size(&new_t,&new_layout,0.15,v2).unwrap();
        assert_ne!(reserved.identity(),new.identity());
        assert_eq!(reserved.rebuild(&reserved.recreate_terrain().unwrap(),&new_layout).unwrap(),reserved);
    }
    #[test]
    fn matching_medium_geometry_is_not_an_implicit_save_migration() {
        let profiles=planet_size::PlanetSizeProfiles::from_toml(include_str!("../../assets/balancing.toml")).unwrap();
        let size=profiles.get(planet_size::PlanetSize::Medium);
        let terrain=ForestTerrain::new(42,size.radius_m()).unwrap();
        let layout=ForestLayout::new(&terrain,size.layout_settings()).unwrap();
        let old=global_save_profile(&terrain,&layout,0.15).unwrap();
        let selected= size.terrain(42).unwrap();
        let selected_layout=ForestLayout::new(&selected,size.layout_settings()).unwrap();
        let chosen=global_save_profile_for_size(&selected,&selected_layout,0.15,size).unwrap();
        assert_eq!(old.face_resolution(),chosen.face_resolution());
        assert_ne!(old.identity(),chosen.identity());
        assert_eq!(old.rebuild(&terrain,&layout).unwrap(),old);
        assert_eq!(chosen.rebuild(&selected,&selected_layout).unwrap(),chosen);
        assert_eq!(global_save_profile(&selected,&selected_layout,0.15).unwrap(),chosen);
        assert_eq!(chosen.rebuild(&chosen.recreate_terrain().unwrap(),&selected_layout).unwrap(),chosen);
        assert!(chosen.rebuild(&terrain,&layout).is_err());
        assert!(old.rebuild(&selected,&selected_layout).is_err());
        assert!(old.selected_size().is_none());
        assert_eq!(chosen.selected_size(),Some(size));
        assert!(chosen.new_frost(false).is_err());
        assert!(chosen.matches_frost_geometry(&chosen.new_frost(true).unwrap()));
        assert!(!chosen.matches_frost_geometry(&old.new_frost(false).unwrap()));
        let small=profiles.get(planet_size::PlanetSize::Small);
        assert!(global_save_profile_for_size(&terrain,&layout,0.15,small).is_err());
    }
}

#[path = "world_design/homebase_recipe_bytes.rs"] mod homebase_recipe_bytes;

#[path = "world_design/village_import_projection.rs"] mod village_import_projection;
