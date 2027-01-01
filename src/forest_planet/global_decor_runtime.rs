//! E244 native orchestration for stable decor, exact building support and road
//! residency. No world/terrain/art ownership: the joined road renderer remains
//! a caller, and the same body-space layout supplies all resident identities.
use crate::global_decor_render::{
    DecorBaseSlot, DecorBodyPose, DecorCurrentLod, DecorFrostSlot, DecorIdentity, DecorMaterials, DecorPresence, DecorScene, DecorStepGeometry, DecorStepVisual,
    GlobalDecorRender, nonroad_delta,
};
use crate::global_decor_stream::{
    DecorAnchor, DecorDelta, DecorId, DecorResident, DecorSettings, GlobalDecorStream, SPLIT_NEAR_OBSERVER_M,
};
use crate::layout::{ForestLayout, ForestLayoutSettings, RoadSegment, VegetationAnchor, VegetationKind, VillageId};
use crate::preview_global_layout::{LocalLayout, PatchBasis, PatchBounds, project_patch};
use crate::preview_streaming_mesh::LocalFrame;
use crate::preview_world_support::{AridRockSupport,BuildingFrame,WorldSupport,MAX_ARID_ROCK_SUPPORT};
use crate::terrain::{ForestTerrain, ForestTerrainSettings,SelectedPlanetRecipe};
use bevy::{math::DVec3, prelude::*};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::path::{Path,PathBuf};

// Source lists have already been validated as disjoint. Carry their actual
// origin instead of re-searching the entire LOD delta for each stone.
fn arid_contact_changes(delta: &DecorDelta) -> impl Iterator<Item=(&VegetationAnchor, bool)> {
    delta.added.iter().map(|r| (r, false))
        .chain(delta.lod_changed.iter().map(|r| (r, true)))
        .filter_map(|(r, changed)| match &r.anchor {
            DecorAnchor::Vegetation(a) if a.kind == VegetationKind::AridRock => Some((a, changed)),
            _ => None,
        })
}

/// E290 authored sandstone contact outline was measured from these exact
/// meshes. Separate bank, never widening the historical original tree bank.
/// Native publication must prove the actual selected renderer paths.
#[derive(Resource)]
pub(crate) struct VerifiedAridRockBank{root:PathBuf}
impl VerifiedAridRockBank{
    const ORIGINALS:[(u64,u64);3]=[(47416,0xe552724afc919a97),(17332,0x3da3c6c7a41f9936),(7988,0x838fe64896ae5d8b)];
    pub(crate) fn verify(root:&Path)->Result<Self,String>{
        let root=root.canonicalize().map_err(|_|"selected sandstone root unavailable")?;
        if !root.is_dir(){return Err("selected sandstone root is not a directory".into());}
        let bank=Self{root};
        if !bank.current(){return Err("selected original sandstone LOD bank does not match contact geometry".into());}
        Ok(bank)
    }
    pub(crate) fn current(&self)->bool{
        Self::ORIGINALS.iter().enumerate().all(|(lod,&(length,expected))|{
            let path=self.root.join(format!("forest/desert/sandstone_arch_lod{lod}.glb"));
            if path.canonicalize().ok().as_ref()!=Some(&path)||!std::fs::symlink_metadata(&path).is_ok_and(|m|m.is_file()&&!m.file_type().is_symlink()){return false;}
            let Ok(file)=std::fs::File::open(&path)else{return false;};
            if !file.metadata().is_ok_and(|m|m.is_file()&&m.len()==length){return false;}
            let mut bytes=Vec::with_capacity(length as usize);
            if file.take(length+1).read_to_end(&mut bytes).is_err()||bytes.len()!=length as usize{return false;}
            bytes.into_iter().fold(0xcbf29ce484222325_u64,|h,b|(h^u64::from(b)).wrapping_mul(0x100000001b3))==expected
        })
    }
}


#[derive(Clone, Copy, Debug, PartialEq)]
struct Profile {
    seed: u64,
    radius: u64,
    layout: ForestLayoutSettings,
    terrain: ForestTerrainSettings,
    selected_recipe:Option<SelectedPlanetRecipe>,
}
impl Profile {
    fn new(layout: &ForestLayout, terrain: &ForestTerrain) -> Option<Self> {
        layout.matches_terrain(terrain).then(|| Self {
            seed: layout.seed(),
            radius: layout.radius_m().to_bits(),
            layout: layout.settings(),
            terrain: terrain.settings(),
            selected_recipe:terrain.selected_planet_recipe(),
        })
    }
}
/// Stable body-space chart and revision keys for the existing joined road and
/// habitat painter. A render origin shift or model LOD replacement never
/// changes these. Consumer advances its own applied revision only after the
/// new mesh/material is ready; old joined mesh can stay visible on failure.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DecorPresentationKey {
    pub anchor: DVec3,
    pub half_width_m: f64,
    pub road_revision: u64,
    pub habitat_revision: u64,
}
/// Exact projected subset of the published selection. No duplicate world
/// generator or road meshes: caller keeps its established material/mesh owner.
pub struct DecorPresentationPatch {
    pub key: DecorPresentationKey,
    pub layout: LocalLayout,
    pub frame: LocalFrame,
}
/// Two local presentation charts, one actual scene/support/anchor owner.
/// Both charts can contain the same stable road ID near an overlapping seam;
/// native caller must put their road meshes on separate view-exclusive
/// layers, or otherwise prove a single nonoverlapping joined geometry.
pub(crate) struct DecorPresentationBundle{
    pub primary:DecorPresentationPatch,
    pub peer:Option<DecorPresentationPatch>,
}
/// Explicit local split publisher installed from the ACTUAL current complete
/// terrain stage/publish. No ordinary LAN/legacy caller can get a second
/// observer merely by a camera existing. The native producer revalidates the
/// immutable layout and accepted body/frame before constructing this source.
#[derive(Resource,Clone,Copy)]
pub(crate) struct SplitDecorObservers{
    profile:Profile,primary:DVec3,peer:DVec3,frame:LocalFrame,
}
impl SplitDecorObservers{
    pub(crate) fn from_published(layout:&ForestLayout,terrain:&ForestTerrain,primary:DVec3,peer:DVec3,frame:LocalFrame)->Result<Self,String>{
        let profile=Profile::new(layout,terrain).ok_or("foreign split decor world")?;
        let unit=|v:DVec3|v.try_normalize().filter(|v|v.is_finite()).ok_or("invalid published split observer");
        Ok(Self{profile,primary:unit(primary)?,peer:unit(peer)?,frame})
    }
    fn current_peer(self,profile:Profile,primary:DVec3,frame:LocalFrame)->Option<DVec3>{
        let primary=primary.try_normalize().filter(|v|v.is_finite())?;
        (self.profile==profile&&self.frame==frame&&self.primary.distance_squared(primary)<1e-20).then_some(self.peer)
    }
}
/// A published selection transition, not a second model or simulation owner.
/// Road changes refer to whole E244 arc IDs; caller rebuilds its joined mesh
/// only when `road_set_changed()` is true. Rebase is handled independently.
#[derive(Clone, Debug, Default)]
pub struct DecorRuntimeTick {
    pub delta: DecorDelta,
    pub activated_scenes: usize,
    pub resident_roots: usize,
    pub pending_scenes: usize,
    pub visible_roots: usize,
    pub presentation: Option<DecorPresentationKey>,
    /// Rebuild the caller's joined road mesh only on this actual revision.
    pub road_patch_changed: bool,
    /// Re-stamp the caller's existing habitat material on this revision.
    pub habitat_patch_changed: bool,
    /// A failed transaction was retried before evaluating any new selection.
    pub retried: bool,
}
impl DecorRuntimeTick {
    pub fn road_set_changed(&self) -> bool {
        self.delta
            .added
            .iter()
            .any(|r| matches!(r.id(), DecorId::Road(_)))
            || self
                .delta
                .removed
                .iter()
                .any(|id| matches!(id, DecorId::Road(_)))
    }
    pub fn road_lod_changed(&self) -> bool {
        self.delta
            .lod_changed
            .iter()
            .any(|r| matches!(r.id(), DecorId::Road(_)))
    }
}

/// Exclusive ECS caller adapter. The published anchor map changes only after
/// collision and entity-root deltas succeed. The stream may have computed one
/// pending transition on failure, but it is never exposed to movement/render;
/// retry exactly that transition before computing another. This preserves
/// hysteresis/identity without a second layout generation or replay of removals.
/// Exact subset of published ordinary non-road roots without an active LOD.
/// This is only an index of the renderer's logical DecorPresence, not ECS
/// visibility, asset readiness or a second lifetime/LOD owner. Both the
/// published map and private renderer change in the same exclusive owner.
/// Roads belong to the separate chart presenter; optional detail-only render
/// records are not ordinary published residents and cannot certify them.
#[derive(Default)]
struct UnreadyDecorRoots {
    directions: BTreeMap<DecorId, DVec3>,
}

impl UnreadyDecorRoots {
    fn publish_delta(
        &mut self,
        delta: &DecorDelta,
        mut visible: impl FnMut(DecorId) -> bool,
    ) {
        for id in &delta.removed {
            self.directions.remove(id);
        }
        for row in delta.added.iter().chain(&delta.lod_changed) {
            let anchor = match &row.anchor {
                DecorAnchor::Vegetation(a) => a.direction,
                DecorAnchor::Building(a) => a.direction,
                DecorAnchor::Road(_) => continue,
            };
            let id = row.id();
            // The renderer retains the previous active LOD while a replacement
            // loads. A pending replacement alone must never block that root.
            if visible(id) {
                self.directions.remove(&id);
            } else {
                self.directions.insert(id, anchor);
            }
        }
    }

    fn confirm_activation(
        &mut self,
        activated: usize,
        mut visible: impl FnMut(DecorId) -> bool,
    ) {
        // Activation is the sole ordinary record mutation outside a published
        // delta and can only increase logical readiness. Hidden/rejected
        // pair(s) remain indexed. With zero activations, do not inspect roots.
        if activated != 0 {
            self.directions.retain(|id, _| !visible(*id));
        }
    }

    fn ready_within(&self, observer: DVec3, radius_m: f64, planet_radius: f64) -> bool {
        // Same exact arc, strict comparison and ID order as the old predicate,
        // but only for roots without an active LOD. In steady state this is
        // empty; fully ready roots never consume an atan2 or a map lookup.
        self.directions.values().all(|&anchor| {
            observer.cross(anchor).length().atan2(observer.dot(anchor)) * planet_radius > radius_m
        })
    }
}

#[derive(Resource)]
pub struct GlobalDecorRuntime {
    profile: Profile,
    settings: DecorSettings,
    stream: GlobalDecorStream,
    render: GlobalDecorRender,
    support: WorldSupport,
    published: BTreeMap<DecorId, DecorResident>,
    unready: UnreadyDecorRoots,
    villages: BTreeSet<VillageId>,
    pending: Option<DecorDelta>,
    applied_direction: Option<DVec3>,
    applied_peer_direction: Option<DVec3>,
    presentation: Option<DecorPresentationKey>,
    peer_presentation:Option<DecorPresentationKey>,
    peer_road_revision:u64,
    peer_habitat_revision:u64,
}
/// Complete source prefix AND a geodesic disk wholly contained in the
/// inscribed circle of the actual gnomonic presentation square. No truncation
/// at a chart boundary, and equality is deliberately never certified.
fn covered_view_disk(reach:f64,offset:f64,cover:f64,chart_offset:f64,chart_half:f64,radius:f64)->bool{
    [reach,offset,cover,chart_offset,chart_half,radius].into_iter().all(f64::is_finite)
        &&reach>=0.&&offset>=0.&&cover>0.&&chart_offset>=0.&&chart_half>0.&&radius>0.
        &&reach+offset<cover && reach+chart_offset<radius*(chart_half/radius).atan()
}
impl GlobalDecorRuntime {
    pub fn new(
        layout: &ForestLayout,
        terrain: &ForestTerrain,
        settings: DecorSettings,
    ) -> Result<Self, String> {
        Ok(Self {
            profile: Profile::new(layout, terrain).ok_or("decor runtime profile mismatch")?,
            settings,
            stream: GlobalDecorStream::new(layout, terrain, settings)?,
            render: GlobalDecorRender::default(),
            support: WorldSupport::default(),
            published: BTreeMap::new(),
            unready: UnreadyDecorRoots::default(),
            villages: BTreeSet::new(),
            pending: None,
            applied_direction: None,
            applied_peer_direction: None,
            presentation: None,
            peer_presentation:None,peer_road_revision:0,peer_habitat_revision:0,
        })
    }
    pub fn support(&self) -> &WorldSupport {
        &self.support
    }
    pub fn root(&self, id: DecorId) -> Option<Entity> {
        self.render.root(id)
    }
    pub fn frost_slot(&self, id: DecorId) -> Option<Entity> {
        self.render.frost_slot(id)
    }
    pub fn presence(&self, id: DecorId) -> Option<DecorPresence> {
        self.render.presence(id)
    }
    pub fn visible_roots(&self) -> usize {
        self.render.visible_count()
    }
    pub fn presentation_key(&self) -> Option<DecorPresentationKey> {
        self.presentation
    }
    pub(crate) fn peer_presentation_key(&self)->Option<DecorPresentationKey>{self.peer_presentation}
    /// Gate movement/heat near initial asynchronously loading authored solids.
    /// Old visible LOD remains valid during a pending replacement. Caller
    /// chooses radius including reach/body/authoring bounds (e.g. 20m plus tool
    /// reach), never guesses visibility from a logical resident alone.
    pub fn ready_within(&self, observer: DVec3, radius_m: f64) -> bool {
        let Some(observer) = observer.try_normalize().filter(|d| d.is_finite()) else {
            return false;
        };
        if self.applied_direction.is_none()
            || self.pending.is_some()
            || !radius_m.is_finite()
            || radius_m < 0.
        {
            return false;
        }
        let planet_radius = f64::from_bits(self.profile.radius);
        let selected = self.applied_direction.expect("checked published observer");
        if observer
            .cross(selected)
            .length()
            .atan2(observer.dot(selected))
            * planet_radius
            > self.settings.refresh_distance_m + 1e-8
        {
            return false;
        }
        if self.applied_peer_direction.is_some(){
            let (Some(cover),Some(chart))=(self.stream.primary_cover_at_selection_m(),self.presentation)else{return false;};
            let arc=|a:DVec3,b:DVec3|a.cross(b).length().atan2(a.dot(b))*planet_radius;
            if !covered_view_disk(radius_m,arc(observer,selected),cover,arc(observer,chart.anchor),chart.half_width_m,planet_radius){return false;}
        }
        self.visible_roots_within(observer,radius_m,planet_radius)
    }
    fn visible_roots_within(&self,observer:DVec3,radius_m:f64,planet_radius:f64)->bool{
        self.unready.ready_within(observer, radius_m, planet_radius)
    }
    /// Real shared bounded cover: either the published two-observer union,
    /// OR the existing single primary chart if P2's entire requested region
    /// fits strictly inside its actual complete ranked prefix and chart disk.
    /// This fallback does not claim independent decor selection/LOD. No
    /// missing union proof, over-budget region or far separation is authorized.
    /// Caller additionally proves actual acknowledged terrain/road/habitat,
    /// frost publication, authoritative movement/tree/heat contact.
    pub(crate) fn ready_within_split(&self,world:&World,primary:DVec3,peer:DVec3,radius_m:f64)->bool{
        let (Some(a),Some(b))=(primary.try_normalize().filter(|v|v.is_finite()),peer.try_normalize().filter(|v|v.is_finite()))else{return false;};
        let Some(sa)=self.applied_direction else{return false;};
        let r=f64::from_bits(self.profile.radius);
        let arc=|x:DVec3,y:DVec3|x.cross(y).length().atan2(x.dot(y))*r;
        let da=arc(a,sa);
        if self.pending.is_some() || self.stream.last_direction()!=Some(sa)
            ||self.stream.last_peer_direction()!=self.applied_peer_direction
            ||!radius_m.is_finite()||radius_m<0.
            ||da>self.settings.refresh_distance_m+1e-8{return false;}
        let (cover,offset)=if let Some(sb)=self.applied_peer_direction{
            let db=arc(b,sb);
            if db>self.settings.refresh_distance_m+1e-8{return false;}
            if arc(a,b)>SPLIT_NEAR_OBSERVER_M&&self.peer_presentation.is_none(){return false;}
            (self.stream.split_cover_at_selection_m(),db)
        }else{
            // Physically conservative triangle-inequality prefix about the
            // actual primary selection, NOT a second fake resident disk.
            if arc(a,b)>SPLIT_NEAR_OBSERVER_M{return false;}
            (self.stream.primary_cover_at_selection_m(),arc(b,sa))
        };
        let (Some(cover),Some(chart))=(cover,self.peer_presentation.or(self.presentation))else{return false;};
        if !covered_view_disk(radius_m,offset,cover,arc(b,chart.anchor),chart.half_width_m,r){return false;}
        let Some(spawner)=world.get_resource::<bevy::world_serialization::WorldInstanceSpawner>()else{return false;};
        let Some(server)=world.get_resource::<AssetServer>()else{return false;};
        let visible=|e:Entity|world.get::<Visibility>(e).is_some_and(|v|*v!=Visibility::Hidden)
            &&!world.get::<InheritedVisibility>(e).is_some_and(|v|!v.get());
        self.published.values().all(|row|{
            let anchor=match &row.anchor{
                DecorAnchor::Vegetation(a)=>a.direction,
                DecorAnchor::Building(a)=>a.direction,
                DecorAnchor::Road(_)=>return true, // actual external chart acknowledged by caller
            };
            if arc(b,anchor)>radius_m{return true;}
            let id=row.id();let Some(p)=self.render.presence(id)else{return false;};
            let (Some(lod),Some(main))=(p.visible,p.active_main)else{return false;};
            let actual_scene=|e:Entity,frost:bool|{
                let Some(slot)=world.get::<ChildOf>(e).map(ChildOf::parent)else{return false;};
                let owned_slot=if frost{world.get::<DecorFrostSlot>(slot).is_some_and(|s|s.0==id)}
                    else{world.get::<DecorBaseSlot>(slot).is_some_and(|s|s.0==id)};
                owned_slot&&world.get::<ChildOf>(slot).is_some_and(|parent|parent.parent()==p.root)
                    &&visible(slot)&&visible(e)
                    &&world.get::<DecorScene>(e).is_some_and(|s|s.id==id&&s.lod==lod&&s.frost==frost)
                    &&world.get::<WorldAssetRoot>(e).is_some_and(|h|server.is_loaded_with_dependencies(h.0.id()))
                    &&world.get::<bevy::world_serialization::WorldInstance>(e).is_some_and(|i|spawner.instance_is_ready(**i))
            };
            world.get::<DecorIdentity>(p.root).is_some_and(|p|p.0==id)
                &&world.get::<DecorCurrentLod>(p.root).is_some_and(|p|p.0==lod)&&visible(p.root)
                &&actual_scene(main,false)
                &&(!matches!(&row.anchor,DecorAnchor::Building(_))||p.active_frost.is_some_and(|e|actual_scene(e,true)))
        })
    }
    /// Produce the one real joined-road and habitat patch for current published
    /// IDs. The chart remains anchored through LOD swaps and small travel;
    /// old world-space mesh needs only a transform rebase between revisions.
    pub fn project_presentation(
        &self,layout:&ForestLayout,terrain:&ForestTerrain,
    )->Result<Option<DecorPresentationPatch>,String>{
        // Never allow an old one-chart caller to silently acknowledge half a
        // genuinely split publication. Native E292 calls the bundle API.
        if self.peer_presentation.is_some(){return Err("actual split decor requires the complete two-chart presenter".into());}
        Ok(self.project_presentation_bundle(layout,terrain)?.map(|p|p.primary))
    }
    pub(crate) fn project_presentation_bundle(&self,layout:&ForestLayout,terrain:&ForestTerrain)
        ->Result<Option<DecorPresentationBundle>,String>{
        self.verify_profile(layout,terrain)?;
        let Some(key)=self.presentation else{return Ok(None);};
        let primary=self.project_chart(layout,terrain,key)?;
        let peer=self.peer_presentation.map(|key|self.project_chart(layout,terrain,key)).transpose()?;
        let charts=std::iter::once(&primary).chain(peer.as_ref());
        let mut plants=BTreeSet::new();let mut roads=BTreeSet::new();let mut villages=BTreeSet::new();
        for p in charts{
            plants.extend(p.layout.vegetation.iter().map(|v|v.anchor.id));
            roads.extend(p.layout.roads.iter().map(|r|r.id));
            villages.extend(p.layout.villages.iter().map(|v|v.anchor.id));
        }
        let expected_plants=self.published.values().filter_map(|r|match r.id(){DecorId::Vegetation(id)=>Some(id),_=>None}).collect::<BTreeSet<_>>();
        let expected_roads=self.roads().map(|r|r.id).collect::<BTreeSet<_>>();
        if plants!=expected_plants||roads!=expected_roads||villages!=self.villages{
            return Err(format!("decor presentation bundle missing published anchors: plants {}/{}, roads {}/{}, villages {}/{}",
                plants.len(),expected_plants.len(),roads.len(),expected_roads.len(),villages.len(),self.villages.len()));
        }
        Ok(Some(DecorPresentationBundle{primary,peer}))
    }
    fn project_chart(&self,layout:&ForestLayout,terrain:&ForestTerrain,key:DecorPresentationKey)->Result<DecorPresentationPatch,String>{
        let basis=PatchBasis::new(key.anchor,layout.radius_m()).ok_or("invalid decor presentation anchor")?;
        let bounds=PatchBounds::symmetric(key.half_width_m).ok_or("invalid decor presentation bounds")?;
        let mut local=project_patch(layout,terrain,basis,bounds)?;
        if !local.matches_layout(layout){return Err("foreign decor presentation layout".into());}
        local.vegetation.retain(|v|self.published.contains_key(&DecorId::Vegetation(v.anchor.id)));
        local.roads.retain(|r|self.published.contains_key(&DecorId::Road(r.id)));
        local.villages.retain(|v|self.villages.contains(&v.anchor.id));
        let body=terrain.ground_position(key.anchor).ok_or("decor presentation ground")?;
        let frame=LocalFrame::from_radial(body,key.anchor).map_err(str::to_owned)?;
        Ok(DecorPresentationPatch{key,layout:local,frame})
    }
    fn update_presentation(&mut self, observer: DVec3, delta: &DecorDelta) -> (bool, bool) {
        let radius = f64::from_bits(self.profile.radius);
        // Near observers retain the established single chart with both exit
        // disks covered. Remote observers get two bounded local charts;
        // never project one world-spanning rectangle or tangent horizon.
        let separation=self.applied_peer_direction.map_or(0.,|p|observer.cross(p).length().atan2(observer.dot(p))*radius);
        let separate=self.applied_peer_direction.filter(|_|separation>SPLIT_NEAR_OBSERVER_M);
        let extent=if self.applied_peer_direction.is_some()&&separate.is_none(){
            let exit=[self.settings.vegetation.exit_m,self.settings.roads.exit_m,self.settings.villages.exit_m]
                .into_iter().fold(0.,f64::max);
            radius*((exit+self.settings.presentation_margin_m()+SPLIT_NEAR_OBSERVER_M)/radius).tan()+0.001
        }else{self.settings.presentation_extent_m(radius)};
        let recenter = self.presentation.is_none_or(|p| {
            p.half_width_m.to_bits()!=extent.to_bits() || p.anchor
                .cross(observer)
                .length()
                .atan2(p.anchor.dot(observer))
                * radius
                > self.settings.presentation_margin_m()
        });
        let road = recenter
            || delta
                .added
                .iter()
                .any(|r| matches!(r.id(), DecorId::Road(_)))
            || delta
                .removed
                .iter()
                .any(|id| matches!(id, DecorId::Road(_)));
        let habitat = recenter
            || delta
                .added
                .iter()
                .any(|r| !matches!(r.id(), DecorId::Road(_)))
            || delta
                .removed
                .iter()
                .any(|id| !matches!(id, DecorId::Road(_)));
        let previous = self.presentation.unwrap_or(DecorPresentationKey {
            anchor: observer,
            half_width_m: extent,
            road_revision: 0,
            habitat_revision: 0,
        });
        self.presentation = Some(DecorPresentationKey {
            anchor: if recenter { observer } else { previous.anchor },
            half_width_m: extent,
            road_revision: previous.road_revision.saturating_add(u64::from(road)),
            habitat_revision: previous.habitat_revision.saturating_add(u64::from(habitat)),
        });
        if let Some(peer)=separate{
            let extent=self.settings.presentation_extent_m(radius);
            let recenter=self.peer_presentation.is_none_or(|p|p.half_width_m.to_bits()!=extent.to_bits()
                ||p.anchor.cross(peer).length().atan2(p.anchor.dot(peer))*radius>self.settings.presentation_margin_m());
            // Shared ID-set changes may affect either chart; conservative
            // revisions never acknowledge stale geometry. Stable movements
            // and LOD-only replacements do not rebuild either chart.
            let road=recenter||delta.added.iter().any(|r|matches!(r.id(),DecorId::Road(_)))||delta.removed.iter().any(|id|matches!(id,DecorId::Road(_)));
            let habitat=recenter||delta.added.iter().any(|r|!matches!(r.id(),DecorId::Road(_)))||delta.removed.iter().any(|id|!matches!(id,DecorId::Road(_)));
            self.peer_road_revision=self.peer_road_revision.saturating_add(u64::from(road));
            self.peer_habitat_revision=self.peer_habitat_revision.saturating_add(u64::from(habitat));
            let anchor=if recenter{peer}else{self.peer_presentation.expect("existing peer chart").anchor};
            self.peer_presentation=Some(DecorPresentationKey{anchor,half_width_m:extent,road_revision:self.peer_road_revision,habitat_revision:self.peer_habitat_revision});
        }else if self.peer_presentation.take().is_some(){
            // Preserve a monotonically different generation across leave/rejoin.
            self.peer_road_revision=self.peer_road_revision.saturating_add(1);
            self.peer_habitat_revision=self.peer_habitat_revision.saturating_add(1);
        }
        (road, habitat)
    }
    /// Same committed rows as residents(), keyed without a whole-scene scan.
    pub(crate) fn published_resident(&self,id:DecorId)->Option<&DecorResident>{
        self.published.get(&id)
    }
    /// Read-only current selection distances for presentation prefetch priority.
    /// Not permission to alter the stream or the unconditional contact prefix.
    pub(crate) fn vegetation_lod_band(&self)->crate::global_decor_stream::DecorBand{
        self.settings.vegetation
    }
    pub fn residents(&self) -> impl Iterator<Item = &DecorResident> {
        self.published.values()
    }
    pub fn roads(&self) -> impl Iterator<Item = &RoadSegment> {
        self.published.values().filter_map(|r| match &r.anchor {
            DecorAnchor::Road(a) => Some(a),
            _ => None,
        })
    }
    pub fn villages(&self) -> impl Iterator<Item = VillageId> + '_ {
        self.villages.iter().copied()
    }
    /// Same existing woody obstacle category as the native global preview.
    pub fn woody_directions(&self) -> impl Iterator<Item = DVec3> + '_ {
        self.published.values().filter_map(|r| match &r.anchor {
            DecorAnchor::Vegetation(a)
                if matches!(
                    a.kind,
                    VegetationKind::Conifer | VegetationKind::Broadleaf | VegetationKind::Birch
                ) =>
            {
                Some(a.direction)
            }
            _ => None,
        })
    }
    pub fn selection_direction(&self) -> Option<DVec3> {
        self.applied_direction
    }
    pub(crate) fn selection_peer_direction(&self)->Option<DVec3>{self.applied_peer_direction}
    /// Real published selection completeness and the unconditional requested
    /// LOD0 prefix around this actual observer. Publication and actual visible
    /// LOD0 instance readiness remain separate obligations. Existing ranking,
    /// hysteresis and old movement stay unchanged.
    pub fn owner_tree_lod0_cover_m(&self,observer:DVec3)->Option<f64>{
        if self.pending.is_some()||self.stream.last_direction()!=self.applied_direction{return None;}
        let selected=self.applied_direction?;
        let observer=observer.try_normalize().filter(|v|v.is_finite())?;
        let offset=selected.cross(observer).length().atan2(selected.dot(observer))*f64::from_bits(self.profile.radius);
        if !offset.is_finite()||offset>self.settings.refresh_distance_m+1e-8{return None;}
        let selected_cover=self.stream.vegetation_cover_at_selection_m()?;
        let lod=self.settings.vegetation.lod0_m-self.settings.vegetation.lod_hysteresis_m;
        let cover=(selected_cover.min(lod)-offset).max(0.);
        (cover>0.).then_some(cover)
    }
    /// P2's independently selected LOD0 original-tree source prefix. The
    /// caller still validates actual current scene instances, physical actor
    /// body, collision/heat contacts and chart publication, as for primary.
    pub(crate) fn peer_tree_lod0_cover_m(&self,observer:DVec3)->Option<f64>{
        if self.pending.is_some()||self.stream.last_peer_direction()!=self.applied_peer_direction{return None;}
        let selected=self.applied_peer_direction?;
        let observer=observer.try_normalize().filter(|v|v.is_finite())?;
        let offset=selected.cross(observer).length().atan2(selected.dot(observer))*f64::from_bits(self.profile.radius);
        if !offset.is_finite()||offset>self.settings.refresh_distance_m+1e-8{return None;}
        let selected_cover=self.stream.peer_vegetation_cover_at_selection_m()?;
        let lod=self.settings.vegetation.lod0_m-self.settings.vegetation.lod_hysteresis_m;
        let cover=(selected_cover.min(lod)-offset).max(0.);
        (cover>0.).then_some(cover)
    }
    pub fn has_pending_transaction(&self) -> bool {
        self.pending.is_some()
    }
    pub fn pending_scenes(&self) -> usize {
        self.render.pending_count()
    }
    pub fn resident_roots(&self) -> usize {
        self.render.active_count()
    }
    fn verify_profile(&self, layout: &ForestLayout, terrain: &ForestTerrain) -> Result<(), String> {
        if Profile::new(layout, terrain) != Some(self.profile) {
            Err("foreign decor runtime profile".into())
        } else {
            Ok(())
        }
    }
    /// Drop every owned entity (including loading LOD worlds), reset collision,
    /// selection history and roads. Caller must drop its joined road mesh too.
    pub fn reset(
        &mut self,
        world: &mut World,
        layout: &ForestLayout,
        terrain: &ForestTerrain,
    ) -> Result<(), String> {
        self.verify_profile(layout, terrain)?;
        let next = Self::new(layout, terrain, self.settings)?;
        self.render.clear(world);
        *self = next;
        Ok(())
    }
    /// Exclusive main-world tick. Only one bounded transition can be committed
    /// per call (caps in DecorSettings); no async jobs or full-world decor scan.
    /// Even when movement falls below refresh threshold, rebase and ready-scene
    /// activation still execute. Call every frame after the current player frame
    /// is established; caller may use `World::resource_scope` for ownership.
    pub fn tick(
        &mut self,
        world: &mut World,
        layout: &ForestLayout,
        terrain: &ForestTerrain,
        body_direction: DVec3,
        frame: LocalFrame,
        materials: &DecorMaterials,
    ) -> Result<DecorRuntimeTick, String> {
        self.tick_with(
            world,
            layout,
            terrain,
            body_direction,
            frame,
            materials,
            |_, g| Ok(DecorStepVisual::unit_cube(materials.cube.clone(), g)),
            |_, _, _| true,
        )
    }
    /// Integration path: use the existing authored step mesh factory and a
    /// read-only gate after caller prepares hidden real instance materials,
    /// snow caps and contact tags. This is the only selection/scene owner.
    pub fn tick_with(
        &mut self,
        world: &mut World,
        layout: &ForestLayout,
        terrain: &ForestTerrain,
        body_direction: DVec3,
        frame: LocalFrame,
        materials: &DecorMaterials,
        step: impl FnMut(&mut World, DecorStepGeometry) -> Result<DecorStepVisual, String>,
        visual_gate: impl Fn(&World, Entity, &DecorScene) -> bool,
    ) -> Result<DecorRuntimeTick, String> {
        let peer=world.get_resource::<SplitDecorObservers>().copied()
            .and_then(|token|token.current_peer(self.profile,body_direction,frame));
        self.tick_with_observers(world,layout,terrain,body_direction,peer,frame,materials,step,visual_gate)
    }
    /// Exact same scene/collision owner; explicit pair gets a bounded union
    /// and independent charts. Failed publication retains original roots and
    /// exposes neither the new selection nor its collision as ready.
    pub(crate) fn tick_with_observers(
        &mut self,world:&mut World,layout:&ForestLayout,terrain:&ForestTerrain,
        body_direction:DVec3,peer_direction:Option<DVec3>,frame:LocalFrame,
        materials:&DecorMaterials,
        mut step:impl FnMut(&mut World,DecorStepGeometry)->Result<DecorStepVisual,String>,
        visual_gate:impl Fn(&World,Entity,&DecorScene)->bool,
    )->Result<DecorRuntimeTick,String>{
        self.verify_profile(layout, terrain)?;
        body_direction.try_normalize().filter(|v|v.is_finite()).ok_or("invalid decor observer")?;
        if let Some(peer)=peer_direction{peer.try_normalize().filter(|v|v.is_finite()).ok_or("invalid peer decor observer")?;}
        let retried = self.pending.is_some();
        if self.pending.is_none() {
            let delta = self.stream.update_observers(layout, terrain, body_direction,peer_direction)?;
            if !delta.is_empty() {
                self.pending = Some(delta);
            } else {
                self.applied_direction = self.stream.last_direction();
                    self.applied_peer_direction = self.stream.last_peer_direction();
            }
        }
        let mut published = DecorDelta::default();
        if let Some(delta) = self.pending.take() {
            match self.publish(world, layout, terrain, frame, materials, &delta, &mut step) {
                Ok(()) => {
                    published = delta;
                    self.applied_direction = self.stream.last_direction();
                    self.applied_peer_direction = self.stream.last_peer_direction();
                }
                Err(error) => {
                    self.pending = Some(delta);
                    // Existing published roots still follow the real render
                    // frame while the failed logical/support change waits.
                    self.render.rebase(world, frame);
                    return Err(error);
                }
            }
        }
        self.render.rebase(world, frame);
        let activated_scenes = self.render.activate_ready_with(world, visual_gate);
        // Confirm only actual successful renderer activations. Rebase cannot
        // change record readiness. Split's separate live ECS proof is untouched.
        let render = &self.render;
        self.unready.confirm_activation(activated_scenes, |id| {
            render.presence(id).is_some_and(|p| p.visible.is_some())
        });
        // Presentation revisions only follow successfully published state.
        let (road_patch_changed, habitat_patch_changed) = self.update_presentation(
            self.applied_direction.expect("successful selection"),
            &published,
        );
        Ok(DecorRuntimeTick {
            delta: published,
            activated_scenes,
            resident_roots: self.render.active_count(),
            pending_scenes: self.render.pending_count(),
            visible_roots: self.render.visible_count(),
            presentation: self.presentation,
            road_patch_changed,
            habitat_patch_changed,
            retried,
        })
    }
    fn publish(
        &mut self,
        world: &mut World,
        layout: &ForestLayout,
        terrain: &ForestTerrain,
        frame: LocalFrame,
        materials: &DecorMaterials,
        delta: &DecorDelta,
        step: &mut impl FnMut(&mut World, DecorStepGeometry) -> Result<DecorStepVisual, String>,
    ) -> Result<(), String> {
        // Preflight logical diff independently of graphics. New village support
        // is installed temporarily and rolled back on any recoverable error;
        // previous support remains until all new roots can be published.
        for r in delta.added.iter().chain(&delta.lod_changed) {
            if let DecorAnchor::Road(a) = &r.anchor
                && layout.road_by_id(a.id) != Some(a)
            {
                return Err("foreign stable decor road".into());
            }
        }
        let mut ids = BTreeSet::new();
        for id in &delta.removed {
            if !ids.insert(*id) || !self.published.contains_key(id) {
                return Err("invalid published decor removal".into());
            }
        }
        for r in &delta.added {
            if !ids.insert(r.id()) || self.published.contains_key(&r.id()) {
                return Err("duplicate published decor".into());
            }
        }
        for r in &delta.lod_changed {
            if !ids.insert(r.id())
                || self
                    .published
                    .get(&r.id())
                    .is_none_or(|old| old.anchor != r.anchor || old.lod == r.lod)
            {
                return Err("invalid published LOD change".into());
            }
        }
        let mut village_ids = BTreeSet::new();
        for id in &delta.unloaded_villages {
            if !village_ids.insert(*id)
                || !self.villages.contains(id)
                || self.support.village(*id).is_none()
            {
                return Err("invalid village unload".into());
            }
        }
        for v in &delta.loaded_villages {
            if !village_ids.insert(v.village)
                || self.villages.contains(&v.village)
                || self.support.village(v.village).is_some()
            {
                return Err("duplicate village load".into());
            }
        }
        // Selected arch contact is staged from the exact same immutable
        // resident/pose as the renderer. Failed scene publication rolls back
        // naturally: neither collider nor resident is published early.
        let mut changes=arid_contact_changes(delta).peekable();
        let adding=changes.peek().is_some();
        let arch_delta=adding ||delta.removed.iter().any(|id|matches!(id,DecorId::Vegetation(v) if self.support.arid_rock_support().contains_key(&v.0)));
        let staged_arch=if arch_delta{
            if terrain.selected_planet_recipe().is_none(){return Err("legacy decor cannot publish selected sandstone support".into());}
            if adding&&!world.get_resource::<VerifiedAridRockBank>().is_some_and(VerifiedAridRockBank::current){
                return Err("verified original sandstone contact source unavailable".into());
            }
            let mut next=self.support.arid_rock_support().clone();
            for id in &delta.removed{if let DecorId::Vegetation(v)=id{next.remove(&v.0);}}
            for (anchor, was_lod_change) in changes {
                let pose=DecorBodyPose::plant(anchor,terrain)?;
                let contact=AridRockSupport::from_original_pose(terrain,BuildingFrame{origin:pose.origin,
                    right:pose.x,up:pose.y,back:pose.z},f64::from(pose.scale.x))?;
                if was_lod_change {
                    if next.get(&anchor.id.0)!=Some(&contact){return Err("selected sandstone LOD changed physical anchor".into());}
                }else if next.insert(anchor.id.0,contact).is_some(){return Err("duplicate selected sandstone support".into());}
            }
            if next.len()>MAX_ARID_ROCK_SUPPORT{return Err("selected sandstone resident collision budget exceeded".into());}
            Some(next)
        }else{None};
        let render_delta = nonroad_delta(delta);
        let mut staged = Vec::new();
        for v in &delta.loaded_villages {
            if let Err(e) = self.support.load_for_layout(terrain, layout, v) {
                for id in staged {
                    self.support.unload(id);
                }
                return Err(e);
            }
            staged.push(v.village);
        }
        // Joined roads are owned by caller; never allocate individual road
        // render meshes here. Only exact building GLB/frost/stairs and approved
        // nature roots flow through GlobalDecorRender.
        if !render_delta.is_empty() {
            if let Err(e) = self.render.apply_with_step(
                world,
                &render_delta,
                &self.support,
                terrain,
                frame,
                materials,
                step,
                |_, _, _| Err("roads are caller-owned".into()),
            ) {
                for id in staged {
                    self.support.unload(id);
                }
                return Err(e);
            }
        }
        // Infallible publication after renderer preflight and support staging;
        // exclusive World access means no observer/player sees intermediate
        // support residency while this function is running.
        for id in &delta.unloaded_villages {
            self.support.unload(*id);
            self.villages.remove(id);
        }
        self.villages.extend(staged);
        if let Some(rocks)=staged_arch{self.support.publish_arid_rock_support(rocks);}
        for id in &delta.removed {
            self.published.remove(id);
        }
        for p in delta.added.iter().chain(&delta.lod_changed) {
            self.published.insert(p.id(), p.clone());
        }
        // All fallible preflight/renderer operations have succeeded: update
        // readiness from exactly the committed ordinary resident IDs. Failed
        // transactions retain the previous published set and retry unchanged.
        let render = &self.render;
        self.unready.publish_delta(delta, |id| {
            render.presence(id).is_some_and(|p| p.visible.is_some())
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{global_decor_render::DecorIdentity, global_decor_stream::DecorBand};
    use bevy::{asset::AssetPlugin, world_serialization::WorldSerializationPlugin};
    fn settings() -> DecorSettings {
        let band = DecorBand {
            enter_m: 120.,
            exit_m: 140.,
            lod0_m: 30.,
            lod1_m: 70.,
            lod_hysteresis_m: 5.,
            max_resident: 40,
        };
        DecorSettings {
            vegetation: band,
            roads: DecorBand {
                max_resident: 10,
                ..band
            },
            villages: DecorBand {
                max_resident: 1,
                ..band
            },
            refresh_distance_m: 1.,
        }
    }
    #[test]
    fn mixed_sandstone_delta_keeps_order_and_lod_proof_branch() {
        use crate::{global_decor_stream::DecorLod, layout::VegetationId};
        let plant = |id, kind, lod| DecorResident { anchor: DecorAnchor::Vegetation(VegetationAnchor {
            id: VegetationId(id), direction: DVec3::Y, ground_position: DVec3::Y * 2000.,
            kind, yaw_radians: 0., scale_hint: 1.,
        }), lod };
        let delta = DecorDelta {
            added: vec![plant(4, VegetationKind::Meadow, DecorLod::Lod0),
                        plant(9, VegetationKind::AridRock, DecorLod::Lod1)],
            lod_changed: vec![plant(2, VegetationKind::AridRock, DecorLod::Lod2),
                              plant(1, VegetationKind::Conifer, DecorLod::Lod0),
                              plant(7, VegetationKind::AridRock, DecorLod::Lod0)],
            ..Default::default()
        };
        let mut changes = arid_contact_changes(&delta).peekable();
        assert_eq!(changes.peek().map(|(a, changed)| (a.id.0, *changed)), Some((9, false)));
        assert_eq!(changes.map(|(a, changed)| (a.id.0, changed)).collect::<Vec<_>>(),
                   vec![(9, false), (2, true), (7, true)]);
        assert!(arid_contact_changes(&DecorDelta::default()).next().is_none());
    }

    #[test]
    fn shared_primary_chart_requires_entire_peer_region_and_complete_prefix(){
        for r in [1000_f64,2000.,6250.]{
            let half= r*(50./r).tan();
            assert!(covered_view_disk(24.,10.,40.,15.,half,r));
            // First omitted anchor or exceeded chart edge: a real near peer
            // is not ready merely because the center itself is visible.
            assert!(!covered_view_disk(24.,10.,34.,15.,half,r));
            assert!(!covered_view_disk(24.,10.,40.,27.,half,r));
            assert!(!covered_view_disk(f64::NAN,0.,40.,0.,half,r));
        }
    }
    #[test]
    fn unready_ordinary_subset_tracks_partial_activation_and_lod_replacement() {
        use crate::{global_decor_stream::DecorLod, layout::{NodeId, RoadId, RoadKind, VegetationId}};
        let plant = |id, direction, lod| DecorResident {
            anchor: DecorAnchor::Vegetation(VegetationAnchor {
                id: VegetationId(id), direction, ground_position: direction * 2000.,
                kind: VegetationKind::Meadow, yaw_radians: 0., scale_hint: 1.,
            }),
            lod,
        };
        let direction = DVec3::Y;
        let a = plant(1, direction, DecorLod::Lod0);
        let b = plant(2, DVec3::X, DecorLod::Lod1);
        let road = DecorResident {
            anchor: DecorAnchor::Road(RoadSegment {
                id: RoadId(3), from: NodeId(3), to: NodeId(4),
                start: DVec3::Y, end: DVec3::X, kind: RoadKind::CountryLane,
                half_width_m: 2., length_m: 100., sampled_max_grade_deg: 0.,
                sampled_max_surface_slope_deg: 0., sampled_min_elevation_m: 0.,
            }),
            lod: DecorLod::Lod0,
        };
        let mut index = UnreadyDecorRoots::default();
        let delta = DecorDelta { added: vec![a.clone(), b.clone(), road], ..Default::default() };
        index.publish_delta(&delta, |id| {
            assert!(matches!(id, DecorId::Vegetation(_)), "roads are caller-owned");
            false
        });
        assert_eq!(index.directions.len(), 2);
        // Keep exact strict radius equality; a pending root on the boundary
        // blocks, while a radius immediately below it does not.
        let equatorial = direction.cross(DVec3::X).length().atan2(direction.dot(DVec3::X)) * 2000.;
        assert!(!index.ready_within(direction, 0., 2000.));
        index.confirm_activation(0, |_| panic!("no activation, no visible lookup"));
        index.confirm_activation(1, |id| id == a.id());
        assert_eq!(index.directions.keys().copied().collect::<Vec<_>>(), vec![b.id()]);
        assert!(index.ready_within(direction, equatorial.next_down(), 2000.));
        assert!(!index.ready_within(direction, equatorial, 2000.));
        // Active old LOD remains ready during a new pending replacement,
        // while a never-activated second root must still fail closed.
        let replacements = DecorDelta {
            lod_changed: vec![
                plant(1, direction, DecorLod::Lod1),
                plant(2, DVec3::X, DecorLod::Lod2),
            ],
            ..Default::default()
        };
        index.publish_delta(&replacements, |id| id == a.id());
        assert_eq!(index.directions.keys().copied().collect::<Vec<_>>(), vec![b.id()]);
        index.confirm_activation(1, |_| true);
        assert!(index.directions.is_empty());
        assert!(index.ready_within(direction, equatorial, 2000.));

        // Unload and later revisit: old readiness cannot certify a new root
        // with that exact same logical ID, nor can a departed ID block travel.
        index.publish_delta(&DecorDelta { removed: vec![b.id()], ..Default::default() }, |_| false);
        index.publish_delta(&DecorDelta { added: vec![b.clone()], ..Default::default() }, |_| false);
        assert!(!index.ready_within(DVec3::X, 0., 2000.));
        index.publish_delta(&DecorDelta { removed: vec![b.id()], ..Default::default() }, |_| false);
        assert!(index.ready_within(DVec3::X, 0., 2000.));
    }

    /// Independent reference: the exact pre-index predicate and complete
    /// authoritative published membership, including roads in the old map.
    fn assert_unready_matches_original(runtime: &GlobalDecorRuntime) {
        let expected = runtime.published.values().filter_map(|row| {
            let anchor = match &row.anchor {
                DecorAnchor::Vegetation(a) => a.direction,
                DecorAnchor::Building(a) => a.direction,
                DecorAnchor::Road(_) => return None,
            };
            (!runtime.render.presence(row.id()).is_some_and(|p| p.visible.is_some()))
                .then_some((row.id(), anchor))
        }).collect::<BTreeMap<_, _>>();
        assert_eq!(runtime.unready.directions, expected);
        let radius = f64::from_bits(runtime.profile.radius);
        for observer in [DVec3::X, -DVec3::Y,
            runtime.applied_direction.unwrap_or(DVec3::Z)] {
            for reach in [0., 1., 12., 50., radius * std::f64::consts::PI] {
                let original = runtime.published.values().all(|r| {
                    let anchor = match &r.anchor {
                        DecorAnchor::Vegetation(a) => a.direction,
                        DecorAnchor::Building(a) => a.direction,
                        DecorAnchor::Road(_) => return true,
                    };
                    observer.cross(anchor).length().atan2(observer.dot(anchor)) * radius > reach
                        || runtime.render.presence(r.id()).is_some_and(|p| p.visible.is_some())
                });
                assert_eq!(runtime.visible_roots_within(observer, reach, radius), original);
            }
        }
    }

    #[test]
    fn actual_ecs_runtime_atomic_retry_rebase_unload_revisit() {
        let terrain = ForestTerrain::new(42, 2000.).unwrap();
        let layout = ForestLayout::new(&terrain, ForestLayoutSettings::default()).unwrap();
        let home = layout.villages().iter().find(|v| v.is_homebase).unwrap();
        let dir = home.direction;
        let frame = LocalFrame::from_radial(home.ground_position, dir).unwrap();
        let mats = DecorMaterials {
            cube: Handle::default(),
            step: Handle::default(),
        };
        let mut runtime = GlobalDecorRuntime::new(&layout, &terrain, settings()).unwrap();
        let mut app = App::new();
        // Missing AssetServer is a recoverable renderer preflight error. World
        // collision and published selection must remain unchanged, then the
        // original computed transition must be retried exactly once.
        assert!(
            runtime
                .tick(app.world_mut(), &layout, &terrain, dir, frame, &mats)
                .is_err()
        );
        assert!(runtime.has_pending_transaction());
        assert_eq!(runtime.support().buildings().count(), 0);
        assert_eq!(runtime.residents().count(), 0);
        assert_eq!(runtime.resident_roots(), 0);
        assert_unready_matches_original(&runtime);
        app.add_plugins((
            MinimalPlugins,
            AssetPlugin::default(),
            WorldSerializationPlugin,
        ));
        let first = runtime
            .tick(app.world_mut(), &layout, &terrain, dir, frame, &mats)
            .unwrap();
        assert!(first.retried && first.road_set_changed());
        assert!(!runtime.has_pending_transaction());
        assert_eq!(runtime.villages().collect::<Vec<_>>(), vec![home.id]);
        assert_eq!(runtime.support().buildings().count(), 4);
        assert_eq!(runtime.resident_roots(), 44);
        assert!(runtime.roads().count() > 0);
        assert_unready_matches_original(&runtime);
        let root_map = runtime
            .residents()
            .filter_map(|r| runtime.root(r.id()).map(|e| (r.id(), e)))
            .collect::<BTreeMap<_, _>>();
        let building = runtime.support().buildings().next().unwrap().id;
        let cabin_id = DecorId::Building(building);
        let frost = runtime.frost_slot(cabin_id).unwrap();
        let root = runtime.root(cabin_id).unwrap();
        assert!(
            runtime
                .roads()
                .all(|r| runtime.root(DecorId::Road(r.id)).is_none())
        );
        let old_pos = app.world().get::<Transform>(root).unwrap().translation;
        let frame2 = frame
            .with_origin(home.ground_position + home.access_heading * 10.)
            .unwrap();
        let rebase = runtime
            .tick(app.world_mut(), &layout, &terrain, dir, frame2, &mats)
            .unwrap();
        assert!(rebase.delta.is_empty());
        assert_unready_matches_original(&runtime);
        assert_eq!(runtime.frost_slot(cabin_id), Some(frost));
        assert_eq!(runtime.root(cabin_id), Some(root));
        assert!(
            app.world()
                .get::<Transform>(root)
                .unwrap()
                .translation
                .distance(old_pos)
                > 9.9
        );
        let far = -dir;
        let far_frame =
            LocalFrame::from_radial(terrain.ground_position(far).unwrap(), far).unwrap();
        let changed = runtime
            .tick(app.world_mut(), &layout, &terrain, far, far_frame, &mats)
            .unwrap();
        assert!(changed.delta.unloaded_villages.contains(&home.id));
        assert_unready_matches_original(&runtime);
        assert!(runtime.support().village(home.id).is_none());
        assert!(app.world().get_entity(root).is_err());
        assert!(app.world().get_entity(frost).is_err());
        let back = runtime
            .tick(app.world_mut(), &layout, &terrain, dir, frame, &mats)
            .unwrap();
        assert!(
            back.delta
                .loaded_villages
                .iter()
                .any(|v| v.village == home.id)
        );
        assert_eq!(runtime.support().buildings().count(), 4);
        let revisited = runtime
            .residents()
            .filter_map(|r| runtime.root(r.id()).map(|e| (r.id(), e)))
            .collect::<BTreeMap<_, _>>();
        assert_eq!(
            root_map.keys().collect::<Vec<_>>(),
            revisited.keys().collect::<Vec<_>>()
        );
        assert!(
            root_map
                .values()
                .all(|e| app.world().get_entity(*e).is_err())
        );
        assert!(runtime.resident_roots() <= 44);
        assert_unready_matches_original(&runtime);
        runtime.reset(app.world_mut(), &layout, &terrain).unwrap();
        assert_eq!(runtime.support().buildings().count(), 0);
        assert_eq!(runtime.residents().count(), 0);
        assert_eq!(runtime.pending_scenes(), 0);
        assert_unready_matches_original(&runtime);
        assert_eq!(
            app.world_mut()
                .query_filtered::<Entity, With<DecorIdentity>>()
                .iter(app.world())
                .count(),
            0
        );
        println!(
            "DECOR_RUNTIME_OK atomic retry, 44 resident roots, joined roads separate, revisit IDs stable, reset roots=0"
        );
    }
}
