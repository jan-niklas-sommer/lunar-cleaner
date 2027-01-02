//! E248 region-accounting adapter. No new frost authority: consumes the exact
//! accepted E243 scalar changes, using the pre-change values recorded by host.
//! E244 village IDs and reference-sphere caps are stable, disjoint ownership
//! by nearest eligible village (ID tie-break); everything else is Outside.
//!
//! Integer rounding is cumulative per disjoint bucket, NOT per cell/brush.
//! Planet units are the exact sum of those bucket units. The physical-to-unit
//! remainder normally <1 mm² per bucket (<2 mm² while the final unit is
//! reserved until the last scalar step is removed). Summing separately rounded bucket capacities is
//! deliberate: rounding the global sum independently can force a previously
//! paid outside/region unit to move or disappear when another bucket crosses
//! an integer boundary. Ownership, credited units and paid rewards never regress.
use crate::layout::{FOREST_LAYOUT_VERSION, ForestLayout};
use crate::progression::{
    AreaUnits, ConfirmedThawReceipt, ProgressWorldId, VillageRegion, VillageThawDelta,
};
use crate::thaw::{BeforeTiles, FULL_FROST, FrostCell, FrostFace, FrostSurface, FrostTileState, ThawDelta, TileAreaTerms};
use bevy::math::DVec3;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

pub const REGION_ACCOUNTING_VERSION: u16 = 1;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
pub enum RegionOwner {
    Outside,
    Village(u32),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RegionTerritory {
    pub id: u32,
    pub direction: DVec3,
    /// Total reference-sphere geodesic reach from this E244 village anchor.
    pub radius_m: f64,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RegionCapacity {
    pub owner: RegionOwner,
    pub area_m2: f64,
    pub units: AreaUnits,
    pub cell_count: u64,
}
impl RegionCapacity {
    pub fn scalar_steps(self) -> u64 {
        self.cell_count * u64::from(FULL_FROST)
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Sum {
    value: f64,
    correction: f64,
}
impl Sum {
    fn add(&mut self, value: f64) {
        let y = value - self.correction;
        let t = self.value + y;
        self.correction = (t - self.value) - y;
        self.value = t;
    }
}
#[derive(Clone, Copy, Debug)]
struct Anchor {
    id: u32,
    dir: DVec3,
    chord: f64,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum BlockOwner {
    Uniform(RegionOwner),
    Mixed,
}
#[derive(Clone, Copy, Debug, Default)]
struct Measure {
    sum: Sum,
    cells: u64,
}

/// Large-world exact region measurement: retain only potentially intersecting
/// anchors as a subdivision descends. Reuse bounded scratch per level instead
/// of allocating a candidate Vec for each cell or scanning every village at
/// every boundary. Medium's historical traversal/reduction order is untouched.
struct RegionMeasureScratch {
    all: Vec<usize>,
    levels: Vec<Vec<usize>>,
}

// Bounded, immutable broad phase, built from the *validated* partition, never
// a second monetary ledger. Every cube face uses its own exact projected
// square; the chord bound works across seams and poles. No per-frost-cell map.
#[derive(Clone, Debug)]
enum RegionPage {
    Uniform(RegionOwner),
    Boundary(Box<[usize]>),
    All, // degenerate overlapping world: bounded index memory, exact fallback
}
#[derive(Clone, Debug)]
struct RegionDirectory { side:u32, span:u32, pages:Vec<RegionPage> }
impl RegionDirectory {
    fn build(p:&RegionPartition)->Self {
        let side=p.resolution.min(16);
        let span=p.resolution/side;
        let mut pages=Vec::with_capacity((6*side*side) as usize);
        for face in FrostFace::ALL {
            for y in 0..side { for x in 0..side {
                let middle=p.center(face,x*span,y*span,span);
                let bound=2f64.sqrt()*f64::from(span)/f64::from(p.resolution);
                let owner=p.classify(middle,span,bound,p.anchors.iter());
                pages.push(match owner {
                    BlockOwner::Uniform(owner)=>RegionPage::Uniform(owner),
                    BlockOwner::Mixed=>{
                        // A looser epsilon than the exact tile proof: dropping a
                        // possible winner is forbidden, an extra test is cheap.
                        let ids:Vec<_>=p.anchors.iter().enumerate()
                            .filter(|(_,a)|middle.distance(a.dir)-bound <= a.chord+1e-12)
                            .map(|(i,_)|i).take(25).collect();
                        if ids.len()>24 {RegionPage::All} else {RegionPage::Boundary(ids.into_boxed_slice())}
                    }
                });
            }}
        }
        Self{side,span,pages}
    }
    fn page(&self,face:FrostFace,x:u32,y:u32,size:u32)->Option<&RegionPage>{
        // All callers pass valid dyadic squares; guard crossing for future callers.
        if size==0 || size>self.span || x%self.span+size>self.span || y%self.span+size>self.span {return None;}
        self.pages.get(((face as u32*self.side+y/self.span)*self.side+x/self.span) as usize)
    }
}

#[derive(Clone, Debug)]
pub struct RegionPartition {
    world: ProgressWorldId,
    radius_m: f64,
    resolution: u32,
    requires_compact: bool,
    anchors: Vec<Anchor>,
    directory: Option<std::sync::Arc<RegionDirectory>>,
    capacities: BTreeMap<RegionOwner, RegionCapacity>,
    planet_units: AreaUnits,
}
#[derive(Clone, Debug, PartialEq)]
pub enum RegionError {
    InvalidPartition(&'static str),
    ForeignSurface,
    InvalidDelta(&'static str),
    MissingPrevious(FrostCell),
    ScalarIncrease(FrostCell),
    AreaMismatch { canonical: f64, partitioned: f64 },
    ChangedCountMismatch { canonical: u64, partitioned: u64 },
    ForeignPartition,
    InvalidSequence,
    SourceGap { expected: u64, received: u64 },
    SourceConflict,
    CapacityExceeded(RegionOwner),
    InvalidSnapshot(&'static str),
}
impl fmt::Display for RegionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for RegionError {}

fn unit(d: DVec3) -> Option<DVec3> {
    if !d.is_finite() {
        return None;
    }
    let max = d.abs().max_element();
    (max > 0.).then(|| (d / max).normalize())
}
/// Read the scalar of a checked tile-local coordinate. Frozen omission and
/// Clear remain semantically identical to the canonical FrostSurface lookup.
fn tile_scalar(state: Option<&FrostTileState>, index: usize) -> u8 {
    match state {
        None => FULL_FROST,
        Some(FrostTileState::Clear) => 0,
        Some(FrostTileState::Mixed(values)) => values[index],
    }
}
fn units(area: f64) -> Result<AreaUnits, RegionError> {
    AreaUnits::from_cumulative_m2_floor(area)
        .map_err(|_| RegionError::InvalidPartition("area not representable"))
}
fn close_area(a: f64, b: f64) -> bool {
    // The full untouched tile shortcut sums one exact quadrilateral rather
    // than ~256 tiny quadrilaterals; tolerate f64 reduction order, not a
    // materially different area receipt. At fine resolution use additionally
    // the canonical cell count error bound below when validating a delta.
    (a - b).abs() <= 2e-8 + a.abs().max(b.abs()) * 1e-10
}
fn hash_word(hash: &mut u64, word: u64) {
    for b in word.to_le_bytes() {
        *hash ^= u64::from(b);
        *hash = hash.wrapping_mul(0x100000001b3);
    }
}
impl RegionPartition {
    /// Includes every E244 anchor, including Homebase; callers may explicitly
    /// use `from_territories` for a profile where selected anchors are omitted.
    /// `extra_m` is frozen generation/balance config, not an animation radius.
    pub fn from_layout(
        layout: &ForestLayout,
        surface: &FrostSurface,
        extra_m: f64,
    ) -> Result<Self, RegionError> {
        if !extra_m.is_finite()
            || extra_m < 0.
            || layout.radius_m().to_bits() != surface.radius_m().to_bits()
        {
            return Err(RegionError::InvalidPartition(
                "layout radius or extra region reach",
            ));
        }
        let territories = layout
            .villages()
            .iter()
            .map(|v| RegionTerritory {
                id: v.id.0,
                direction: v.direction,
                radius_m: v.clearing_radius_m + extra_m,
            })
            .collect();
        let selected=layout.selected_planet_recipe();
        if selected.is_some_and(|r| r.face_resolution()!=surface.face_resolution() || !surface.is_compact()) {
            return Err(RegionError::ForeignSurface);
        }
        let mut partition=Self::from_territories(layout.seed(), FOREST_LAYOUT_VERSION, surface, territories)?;
        if let Some(recipe)=selected {
            partition.requires_compact=true;
            // Old region identities are unchanged. Explicit selected worlds
            // have their own compact size/biome provenance even at Medium.
            for word in [0x4532_3839_5245_474eu64,u64::from(recipe.size_id),u64::from(recipe.version),
                u64::from(recipe.face_resolution),u64::from(recipe.biome_version),u64::from(recipe.graph_face_side),
                u64::from(recipe.village_count),u64::from(recipe.additional_links),u64::from(recipe.vegetation_subdivisions)] {
                hash_word(&mut partition.world.layout_fingerprint,word);
            }
        }
        Ok(partition)
    }
    pub fn from_territories(
        seed: u64,
        version: u32,
        surface: &FrostSurface,
        mut territories: Vec<RegionTerritory>,
    ) -> Result<Self, RegionError> {
        let radius_m = surface.radius_m();
        let resolution = surface.face_resolution();
        if version == 0 || territories.is_empty() {
            return Err(RegionError::InvalidPartition(
                "missing identity/territories",
            ));
        }
        territories.sort_by_key(|t| t.id);
        let mut anchors = Vec::with_capacity(territories.len());
        let mut hash = 0xcbf29ce484222325u64;
        for word in [
            u64::from(REGION_ACCOUNTING_VERSION),
            seed,
            u64::from(version),
            radius_m.to_bits(),
            u64::from(resolution),
            territories.len() as u64,
        ] {
            hash_word(&mut hash, word);
        }
        let mut previous = None;
        for t in territories {
            if previous == Some(t.id)
                || !t.radius_m.is_finite()
                || t.radius_m <= 0.
                || t.radius_m > std::f64::consts::PI * radius_m
            {
                return Err(RegionError::InvalidPartition(
                    "duplicate ID or invalid radius",
                ));
            }
            previous = Some(t.id);
            let dir = unit(t.direction)
                .ok_or(RegionError::InvalidPartition("invalid anchor direction"))?;
            let chord = 2. * (t.radius_m / radius_m * 0.5).sin();
            hash_word(&mut hash, u64::from(t.id));
            for v in dir.to_array() {
                hash_word(&mut hash, v.to_bits());
            }
            hash_word(&mut hash, t.radius_m.to_bits());
            anchors.push(Anchor {
                id: t.id,
                dir,
                chord,
            });
        }
        let world = ProgressWorldId {
            seed,
            layout_version: version,
            layout_fingerprint: hash,
        };
        let mut p = Self {
            world,
            radius_m,
            resolution,
            requires_compact:false,
            directory:None,
            anchors,
            capacities: BTreeMap::new(),
            planet_units: AreaUnits::ZERO,
        };
        let mut measures = BTreeMap::<RegionOwner, Measure>::new();
        measures.insert(RegionOwner::Outside, Measure::default());
        for a in &p.anchors {
            measures.insert(RegionOwner::Village(a.id), Measure::default());
        }
        // Quadtree cap proof: aggregate full uniform regions analytically. No
        // fine planetary grid allocation or scan; only ambiguous boundaries split.
        let mut scratch = p.measure_scratch();
        for face in FrostFace::ALL {
            p.measure_block(face, 0, 0, resolution, &mut measures, scratch.as_mut());
        }
        let count = measures.values().map(|m| m.cells).sum::<u64>();
        let canonical = 6 * u64::from(resolution) * u64::from(resolution);
        if count != canonical {
            return Err(RegionError::InvalidPartition("lost or duplicate cells"));
        }
        let mut area = Sum::default();
        for m in measures.values() {
            area.add(m.sum.value);
        }
        if !close_area(area.value, surface.total_area_m2()) {
            return Err(RegionError::AreaMismatch {
                canonical: surface.total_area_m2(),
                partitioned: area.value,
            });
        }
        // Complement of exact disjoint region sums gives canonical total area;
        // independently measured Outside is checked above and its cell count
        // remains exact. This merely removes floating reduction-order residue.
        let mut village_sum = Sum::default();
        for (owner, m) in &measures {
            if matches!(owner, RegionOwner::Village(_)) {
                village_sum.add(m.sum.value);
            }
        }
        for (owner, m) in measures {
            let area_m2 = if owner == RegionOwner::Outside {
                (surface.total_area_m2() - village_sum.value).max(0.)
            } else {
                m.sum.value
            };
            let capacity = RegionCapacity {
                owner,
                area_m2,
                units: units(area_m2)?,
                cell_count: m.cells,
            };
            if matches!(owner, RegionOwner::Village(_))
                && (capacity.cell_count == 0 || capacity.units == AreaUnits::ZERO)
            {
                return Err(RegionError::InvalidPartition(
                    "empty or sub-unit village territory",
                ));
            }
            if capacity.cell_count > 0 && capacity.units == AreaUnits::ZERO {
                return Err(RegionError::InvalidPartition("nonempty sub-unit territory"));
            }
            if capacity.cell_count == 0 && capacity.units != AreaUnits::ZERO {
                return Err(RegionError::InvalidPartition("empty region area"));
            }
            p.planet_units = AreaUnits(
                p.planet_units
                    .0
                    .checked_add(capacity.units.0)
                    .ok_or(RegionError::InvalidPartition("planet units overflow"))?,
            );
            p.capacities.insert(owner, capacity);
        }
        // Capacity accumulation above keeps its historic traversal and sum order.
        p.directory=Some(std::sync::Arc::new(RegionDirectory::build(&p)));
        Ok(p)
    }
    pub fn world(&self) -> ProgressWorldId {
        self.world
    }
    pub fn planet_total_units(&self) -> AreaUnits {
        self.planet_units
    }
    pub fn capacities(&self) -> impl Iterator<Item = RegionCapacity> + '_ {
        self.capacities.values().copied()
    }
    pub fn village_regions(&self) -> Vec<VillageRegion> {
        self.capacities
            .values()
            .filter_map(|c| match c.owner {
                RegionOwner::Village(id) => Some(VillageRegion {
                    id,
                    total_area: c.units,
                }),
                RegionOwner::Outside => None,
            })
            .collect()
    }
    pub fn capacity(&self, owner: RegionOwner) -> Option<RegionCapacity> {
        self.capacities.get(&owner).copied()
    }
    fn profile_matches(&self, surface: &FrostSurface) -> bool {
        self.radius_m.to_bits() == surface.radius_m().to_bits()
            && self.resolution == surface.face_resolution()
            && (!self.requires_compact || surface.is_compact())
    }
    fn grid_uv(&self, x: f64) -> f64 {
        -1. + 2. * x / f64::from(self.resolution)
    }
    fn center(&self, face: FrostFace, x: u32, y: u32, size: u32) -> DVec3 {
        face.direction(
            self.grid_uv(f64::from(x) + f64::from(size) * 0.5),
            self.grid_uv(f64::from(y) + f64::from(size) * 0.5),
        )
    }
    pub fn owner_at(&self, dir: DVec3) -> Option<RegionOwner> {
        let q = unit(dir)?;
        // For continuous queries, only use pages proved over the entire
        // square, not the special single-cell proof (valid only at its centre).
        let Some(d)=self.directory.as_ref().filter(|d|d.span>1) else{return Some(self.owner_unit(q));};
        let m=q.abs(); // Canonical dominant chart: X > Y > Z on ties.
        let (face,u,v)=if m.x>=m.y && m.x>=m.z {
            if q.x>=0. {(FrostFace::PosX,-q.z/m.x,q.y/m.x)} else {(FrostFace::NegX,q.z/m.x,q.y/m.x)}
        } else if m.y>=m.z {
            if q.y>=0. {(FrostFace::PosY,q.x/m.y,-q.z/m.y)} else {(FrostFace::NegY,q.x/m.y,q.z/m.y)}
        } else if q.z>=0. {(FrostFace::PosZ,q.x/m.z,q.y/m.z)} else {(FrostFace::NegZ,-q.x/m.z,q.y/m.z)};
        let axis=|v:f64|(((v+1.)*0.5*f64::from(d.side)) as u32).min(d.side-1);
        let page=&d.pages[((face as u32*d.side+axis(v))*d.side+axis(u)) as usize];
        Some(match page {
            RegionPage::Uniform(owner)=>*owner,
            RegionPage::Boundary(ids)=>Self::owner_among(q,ids.iter().map(|&i|&self.anchors[i])),
            RegionPage::All=>self.owner_unit(q),
        })
    }
    fn owner_unit(&self, q: DVec3) -> RegionOwner {
        Self::owner_among(q,self.anchors.iter())
    }
    fn owner_among<'a>(q:DVec3, anchors:impl Iterator<Item=&'a Anchor>)->RegionOwner {
        anchors.filter_map(|a| {
                let d = q.distance(a.dir);
                (d <= a.chord).then_some((d, a.id))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)))
            .map_or(RegionOwner::Outside, |(_, id)| RegionOwner::Village(id))
    }
    pub fn owner_cell(&self, cell: FrostCell) -> Option<RegionOwner> {
        if cell.x>=self.resolution || cell.y>=self.resolution{return None;}
        Some(match self.directory.as_ref().and_then(|d|d.page(cell.face,cell.x,cell.y,1)){
            Some(RegionPage::Uniform(owner))=>*owner,
            Some(RegionPage::Boundary(ids))=>Self::owner_among(self.center(cell.face,cell.x,cell.y,1),
                ids.iter().map(|&i|&self.anchors[i])),
            _=>self.owner_unit(self.center(cell.face,cell.x,cell.y,1)),
        })
    }
    fn block_owner(&self, face: FrostFace, x: u32, y: u32, size: u32) -> BlockOwner {
        let page=self.directory.as_ref().and_then(|d|d.page(face,x,y,size));
        if let Some(RegionPage::Uniform(owner))=page { return BlockOwner::Uniform(*owner); }
        let middle=self.center(face,x,y,size);
        let bound=2f64.sqrt()*f64::from(size)/f64::from(self.resolution);
        match page {
            Some(RegionPage::Boundary(ids))=>self.classify(middle,size,bound,ids.iter().map(|&i|&self.anchors[i])),
            _=>self.classify(middle,size,bound,self.anchors.iter()),
        }
    }
    fn classify<'a>(&self,middle:DVec3,size:u32,bound:f64,anchors:impl Iterator<Item=&'a Anchor>+Clone)->BlockOwner {
        if size==1 {return BlockOwner::Uniform(Self::owner_among(middle,anchors));}
        let mut nearest = None::<(&Anchor, f64)>;
        for a in anchors.clone() {
            let d = middle.distance(a.dir);
            if d - bound > a.chord + 1e-14 {
                continue;
            }
            if nearest.is_none_or(|(b, bd)| d.total_cmp(&bd).then_with(|| a.id.cmp(&b.id)).is_lt())
            {
                nearest = Some((a, d));
            }
        }
        let Some((best, d)) = nearest else {
            return BlockOwner::Uniform(RegionOwner::Outside);
        };
        if d + bound >= best.chord - 1e-14 {
            return BlockOwner::Mixed;
        }
        // Every point in the block must both lie inside the best cap AND be
        // strictly nearer than any other possibly eligible cap. Ambiguous
        // shared edges subdivide to canonical cell centres; exact ties by ID.
        for a in anchors {
            if a.id == best.id {
                continue;
            }
            let other = middle.distance(a.dir);
            if other - bound > a.chord + 1e-14 {
                continue;
            }
            if a.dir == best.dir && best.id < a.id {
                continue;
            }
            if d + bound >= other - bound - 1e-14 {
                return BlockOwner::Mixed;
            }
        }
        BlockOwner::Uniform(RegionOwner::Village(best.id))
    }
    /// The same exact projected-cube quadrilateral solid angle used by E243;
    /// only for aggregating static region capacity (not a thaw receipt).
    fn square_area(&self, x: u32, y: u32, size: u32) -> f64 {
        let u0 = self.grid_uv(f64::from(x));
        let u1 = self.grid_uv(f64::from(x + size));
        let v0 = self.grid_uv(f64::from(y));
        let v1 = self.grid_uv(f64::from(y + size));
        let f = |u: f64, v: f64| (u * v).atan2((1. + u * u + v * v).sqrt());
        (f(u1, v1) - f(u0, v1) - f(u1, v0) + f(u0, v0)) * self.radius_m * self.radius_m
    }
    fn measure_scratch(&self) -> Option<RegionMeasureScratch> {
        (self.resolution > crate::thaw::FINE_FACE_RESOLUTION).then(|| RegionMeasureScratch {
            all: (0..self.anchors.len()).collect(),
            levels: (0..=self.resolution.trailing_zeros())
                .map(|_| Vec::with_capacity(self.anchors.len())).collect(),
        })
    }
    fn measure_block(
        &self, face: FrostFace, x: u32, y: u32, size: u32,
        measures: &mut BTreeMap<RegionOwner, Measure>, scratch: Option<&mut RegionMeasureScratch>,
    ) {
        match scratch {
            Some(s) => self.measure_block_wide(face, x, y, size, measures, &s.all, &mut s.levels),
            None => self.measure_block_legacy(face, x, y, size, measures),
        }
    }
    fn measure_block_legacy(
        &self,
        face: FrostFace,
        x: u32,
        y: u32,
        size: u32,
        measures: &mut BTreeMap<RegionOwner, Measure>,
    ) {
        match self.block_owner(face, x, y, size) {
            BlockOwner::Uniform(owner) => {
                let m = measures.get_mut(&owner).unwrap();
                m.sum.add(self.square_area(x, y, size));
                m.cells += u64::from(size) * u64::from(size);
            }
            BlockOwner::Mixed => {
                let n = size / 2;
                for (dx, dy) in [(0, 0), (n, 0), (0, n), (n, n)] {
                    self.measure_block_legacy(face, x + dx, y + dy, n, measures);
                }
            }
        }
    }

    /// Same canonical cap/tie-break definition, filtering only anchors proven
    /// geometrically absent from the whole parent square. Conservative bounds
    /// are unchanged; there is no coarser accounting or changed area credit.
    fn measure_block_wide(
        &self, face: FrostFace, x: u32, y: u32, size: u32,
        measures: &mut BTreeMap<RegionOwner, Measure>, candidates: &[usize],
        scratch: &mut [Vec<usize>],
    ) {
        let middle = self.center(face, x, y, size);
        let bound = 2f64.sqrt() * f64::from(size) / f64::from(self.resolution);
        let (here, children) = scratch.split_first_mut().expect("bounded cube depth");
        here.clear();
        let mut nearest = None::<(&Anchor, f64)>;
        for &idx in candidates {
            let a = &self.anchors[idx];
            let d = middle.distance(a.dir);
            let possible = if size == 1 { d <= a.chord } else { d - bound <= a.chord + 1e-14 };
            if !possible { continue; }
            here.push(idx);
            if nearest.is_none_or(|(b, bd)| d.total_cmp(&bd).then_with(|| a.id.cmp(&b.id)).is_lt()) {
                nearest = Some((a, d));
            }
        }
        let owner = match nearest {
            None => Some(RegionOwner::Outside),
            Some((best, _)) if size == 1 => Some(RegionOwner::Village(best.id)),
            Some((best, d)) => {
                let uniform = d + bound < best.chord - 1e-14
                    && !here.iter().any(|&i| {
                        let a = &self.anchors[i];
                        a.id != best.id && !(a.dir == best.dir && best.id < a.id)
                            && d + bound >= middle.distance(a.dir) - bound - 1e-14
                    });
                uniform.then_some(RegionOwner::Village(best.id))
            }
        };
        if let Some(owner) = owner {
            let m = measures.get_mut(&owner).expect("validated owner");
            m.sum.add(self.square_area(x, y, size));
            m.cells += u64::from(size) * u64::from(size);
        } else {
            let n = size / 2;
            for (dx, dy) in [(0, 0), (n, 0), (0, n), (n, n)] {
                self.measure_block_wide(face, x+dx, y+dy, n, measures, here, children);
            }
        }
    }

    /// Read-only physical checkpoint projection of the selected compact
    /// authoritative mask. Full Morton-aligned squares use the exact same
    /// cube-region proof as static capacity; ambiguous boundaries recurse
    /// only until their canonical owner is unambiguous. Mixed leaves use
    /// their actual nonzero scalar steps. No synthetic source receipt,
    /// mutable RegionAccumulator, replay, payout or legacy leaf expansion.
    pub fn project_compact_regions(
        &self, surface: &FrostSurface,
    ) -> Result<CompactRegionProjection, RegionError> {
        if !self.profile_matches(surface) || !surface.is_compact() {
            return Err(RegionError::ForeignSurface);
        }
        let edge=surface.tile_edge();
        let storage=surface.compact_storage().ok_or(RegionError::ForeignSurface)?;
        let mut measures: BTreeMap<_,_> = self.capacities.keys()
            .map(|&owner|(owner,Measure::default())).collect();
        let mut clear_cells=0u64;
        let mut scratch = self.measure_scratch();
        for square in surface.compact_clear_squares().ok_or(RegionError::ForeignSurface)? {
            let size=square.span.checked_mul(edge)
                .ok_or(RegionError::InvalidSnapshot("compact clear square size"))?;
            let x=square.x.checked_mul(edge)
                .ok_or(RegionError::InvalidSnapshot("compact clear square coordinate"))?;
            let y=square.y.checked_mul(edge)
                .ok_or(RegionError::InvalidSnapshot("compact clear square coordinate"))?;
            if !size.is_power_of_two() || x%size!=0 || y%size!=0
                || x.checked_add(size).is_none_or(|v|v>self.resolution)
                || y.checked_add(size).is_none_or(|v|v>self.resolution)
            {
                return Err(RegionError::InvalidSnapshot("compact clear square shape"));
            }
            clear_cells=clear_cells.checked_add(u64::from(size)*u64::from(size))
                .ok_or(RegionError::InvalidSnapshot("compact clear cell count"))?;
            self.measure_block(square.face,x,y,size,&mut measures,scratch.as_mut());
        }
        let expected_clear=storage.clear_tiles.checked_mul(u64::from(edge)*u64::from(edge))
            .ok_or(RegionError::InvalidSnapshot("compact clear cell count"))?;
        let measured_clear=measures.values().try_fold(0u64,|sum,m|sum.checked_add(m.cells))
            .ok_or(RegionError::InvalidSnapshot("compact measured clear cell count"))?;
        if clear_cells!=expected_clear || measured_clear!=expected_clear {
            return Err(RegionError::InvalidSnapshot("compact clear square coverage differs"));
        }
        let mut rows: BTreeMap<_,_> = measures.into_iter().map(|(owner,m)|
            (owner,BucketProgress{sum:m.sum,scalar_steps:m.cells*u64::from(FULL_FROST),credited:AreaUnits::ZERO})
        ).collect();
        let mut changed=clear_cells;
        let mut mixed_tiles=0usize;
        for (key,values) in surface.compact_mixed_rows().ok_or(RegionError::ForeignSurface)? {
            mixed_tiles=mixed_tiles.checked_add(1)
                .ok_or(RegionError::InvalidSnapshot("compact mixed count"))?;
            let side=self.resolution/edge;
            if key.x>=side||key.y>=side||values.len()!=(edge*edge)as usize
                ||values.iter().all(|&f|f==0)||values.iter().all(|&f|f==FULL_FROST)
            {
                return Err(RegionError::InvalidSnapshot("compact mixed leaf shape"));
            }
            let x0=key.x*edge;let y0=key.y*edge;
            let block=self.block_owner(key.face,x0,y0,edge);
            for y in 0..edge{
                for x in 0..edge{
                    let steps=FULL_FROST-values[(y*edge+x)as usize];
                    if steps==0{continue;}
                    let cell=FrostCell{face:key.face,x:x0+x,y:y0+y};
                    let owner=match block{
                        BlockOwner::Uniform(owner)=>owner,
                        BlockOwner::Mixed=>self.owner_cell(cell).ok_or(RegionError::ForeignSurface)?,
                    };
                    let area=surface.cell_area_m2(cell).ok_or(RegionError::ForeignSurface)?
                        *f64::from(steps)/f64::from(FULL_FROST);
                    let row=rows.get_mut(&owner).ok_or(RegionError::ForeignPartition)?;
                    row.sum.add(area);
                    row.scalar_steps=row.scalar_steps.checked_add(u64::from(steps))
                        .ok_or(RegionError::CapacityExceeded(owner))?;
                    changed=changed.checked_add(1)
                        .ok_or(RegionError::InvalidSnapshot("compact changed cell count"))?;
                }
            }
        }
        if mixed_tiles!=storage.mixed_tiles {
            return Err(RegionError::InvalidSnapshot("compact mixed count differs"));
        }
        let mut physical=Sum::default();let mut total_units=0u64;
        let mut result=BTreeMap::new();
        for (owner,p) in rows{
            let cap=self.capacity(owner).ok_or(RegionError::ForeignPartition)?;
            // Identical actual completion/final-unit rule as paid ledger,
            // applied purely to physical state, never to a source sequence.
            let credited=credited_for(cap,p)?;
            physical.add(p.sum.value);
            total_units=total_units.checked_add(credited.0)
                .ok_or(RegionError::InvalidSnapshot("compact credited units overflow"))?;
            result.insert(owner,CompactRegionMeasure{owner,area_m2:p.sum.value,
                scalar_steps:p.scalar_steps,credited});
        }
        let canonical=surface.thawed_area_m2();
        if !canonical.is_finite()||canonical<0.||!physical.value.is_finite()
            ||(canonical==0.)!=(changed==0)||!close_area(canonical,physical.value)
            ||total_units>self.planet_units.0
        {
            return Err(RegionError::AreaMismatch{canonical,partitioned:physical.value});
        }
        Ok(CompactRegionProjection{world:self.world,canonical_area_m2:canonical,changed_cells:changed,
            total_credited:AreaUnits(total_units),rows:result})
    }

    /// Authority delta lacks old scalar values. The host must provide exact
    /// pre-mutation values of all cells in changed tiles (snapshot or a future
    /// E243 callback hook); never reconstruct them from billboards/melt FX.
    /// `after` must be the authoritative result of this very receipt, not a
    /// later state or a guest merge. No mutation or new thaw occurs here.
    pub fn partition_delta(
        &self,
        after: &FrostSurface,
        delta: &ThawDelta,
        previous_frost: impl FnMut(FrostCell) -> Option<u8>,
    ) -> Result<RegionalDelta, RegionError> {
        // Arbitrary previous-scalar callbacks have no tile provenance: keep
        // their exact original per-cell validation and summation order.
        self.partition_delta_inner(after, delta, previous_frost, None)
    }

    /// Same accepted delta with the actual paired E243 before witness. Only
    /// pristine whole tiles in a uniform region can be aggregated without
    /// reconstructing all their scalar cells. There is no public flag that
    /// lets a generic callback claim this stronger provenance.
    pub(crate) fn partition_delta_with_before(
        &self,
        after: &FrostSurface,
        delta: &ThawDelta,
        before: &BeforeTiles,
    ) -> Result<RegionalDelta, RegionError> {
        if before.face_resolution() != self.resolution {
            return Err(RegionError::ForeignSurface);
        }
        if before.len() != delta.changed_tiles.len() {
            return Err(RegionError::InvalidDelta("changed tiles differ from paired before witness"));
        }
        self.partition_delta_inner(after, delta, |c| before.frost_cell(c), Some(before))
    }

    fn partition_delta_inner(
        &self,
        after: &FrostSurface,
        delta: &ThawDelta,
        mut previous_frost: impl FnMut(FrostCell) -> Option<u8>,
        paired_before: Option<&BeforeTiles>,
    ) -> Result<RegionalDelta, RegionError> {
        if !self.profile_matches(after)
            || delta.radius_m.to_bits() != self.radius_m.to_bits()
            || delta.face_resolution != self.resolution
        {
            return Err(RegionError::ForeignSurface);
        }
        if !delta.newly_thawed_m2.is_finite() || delta.newly_thawed_m2 < 0. {
            return Err(RegionError::InvalidDelta("invalid canonical receipt area"));
        }
        let edge = after.tile_edge();
        let tile_limit = self.resolution / edge;
        let mut totals = BTreeMap::<RegionOwner, (Sum, u64)>::new();
        let mut changed = 0u64;
        let mut seen = BTreeSet::new();
        for tile in &delta.changed_tiles {
            if tile.key.x >= tile_limit || tile.key.y >= tile_limit || !seen.insert(tile.key) {
                return Err(RegionError::InvalidDelta(
                    "invalid or duplicate changed tile",
                ));
            }
            if let FrostTileState::Mixed(v) = &tile.state {
                if v.len() != (edge * edge) as usize {
                    return Err(RegionError::InvalidDelta("invalid mixed tile length"));
                }
            }
            let x0 = tile.key.x * edge;
            let y0 = tile.key.y * edge;
            let block = self.block_owner(tile.key.face, x0, y0, edge);
            // A whole checked tile lookup is exactly the same post-state
            // witness as frost_cell, without redoing the Morton/map query
            // and local-index calculation up to edge*edge times.
            let actual_tile = after.tile_state(tile.key)
                .ok_or(RegionError::InvalidDelta("not canonical post-receipt tile"))?;
            let paired_tile=paired_before.and_then(|before|before.tile_state(tile.key));
            // Both sides are actual owner-supplied tile evidence, not a
            // guessed uniform scalar or a first-cell sample. All cells share
            // this analytically proven region, and E243 already uses the
            // exact spherical quadrilateral area for pristine full tiles.
            if let BlockOwner::Uniform(owner) = block
                && matches!(&tile.state, FrostTileState::Clear)
                && matches!(paired_tile,Some(None))
                && matches!(actual_tile, Some(FrostTileState::Clear))
            {
                let cells = u64::from(edge) * u64::from(edge);
                let amount = after.tile_area_m2(tile.key)
                    .filter(|v| v.is_finite() && *v > 0.)
                    .ok_or(RegionError::InvalidDelta("invalid canonical full tile area"))?;
                changed += cells;
                let entry = totals.entry(owner).or_default();
                entry.0.add(amount);
                entry.1 += cells * u64::from(FULL_FROST);
                continue;
            }
            // Mixed preimages, boundaries, or noncanonical/missing evidence
            // still go through the same full scalar checks in the same order.
            // For a uniform region, carry its existing compensated sum AND
            // correction across this tile and add each changed cell directly.
            // This changes only the number of ordered-map accesses; a per-tile
            // subtotal would alter the historic floating reduction order.
            let mut uniform_total = match block {
                BlockOwner::Uniform(owner) => totals.get(&owner).copied(),
                BlockOwner::Mixed => None,
            };
            let changed_before = changed;
            // Same exact four corner terms and arithmetic as cell_area_m2,
            // shared only within this checked tile. Generic callbacks keep
            // their historical independent cell reads and area calculation.
            let mut area_terms=paired_before.map(|_|TileAreaTerms::new(tile.key,edge));
            for y in 0..edge {
                for x in 0..edge {
                    let c = FrostCell {
                        face: tile.key.face,
                        x: x0 + x,
                        y: y0 + y,
                    };
                    let index = (y * edge + x) as usize;
                    let next = tile_scalar(Some(&tile.state), index);
                    if tile_scalar(actual_tile, index) != next {
                        return Err(RegionError::InvalidDelta("not canonical post-receipt tile"));
                    }
                    // Preserve per-cell postimage check before predecessor
                    // validation, including missing-tile rejection. Paired
                    // preimages borrow the actual private tile once; generic
                    // callbacks retain exactly one invocation per live cell.
                    let old = if paired_before.is_some(){
                        paired_tile.map(|state|tile_scalar(state,index))
                    }else{previous_frost(c)}.ok_or(RegionError::MissingPrevious(c))?;
                    if old < next {
                        return Err(RegionError::ScalarIncrease(c));
                    }
                    let steps = old - next;
                    if steps == 0 {
                        continue;
                    }
                    changed += 1;
                    let owner = match block {
                        BlockOwner::Uniform(r) => r,
                        BlockOwner::Mixed => self.owner_cell(c).unwrap(),
                    };
                    let cell_area=if let Some(terms)=area_terms.as_mut(){
                        // Tile key, resolution and y/x index were checked.
                        terms.cell_area(after,c)
                    }else{after.cell_area_m2(c).ok_or(RegionError::InvalidDelta("invalid canonical cell"))?};
                    let amount=cell_area*f64::from(steps)/f64::from(FULL_FROST);
                    let entry = match block {
                        BlockOwner::Uniform(_) => uniform_total.get_or_insert_with(Default::default),
                        BlockOwner::Mixed => totals.entry(owner).or_default(),
                    };
                    entry.0.add(amount);
                    entry.1 += u64::from(steps);
                }
            }
            if let BlockOwner::Uniform(owner) = block
                && changed != changed_before
            {
                totals.insert(owner, uniform_total.expect("changed uniform tile"));
            }
        }
        if changed != delta.changed_cells {
            return Err(RegionError::ChangedCountMismatch {
                canonical: delta.changed_cells,
                partitioned: changed,
            });
        }
        let mut sum = Sum::default();
        for (m, _) in totals.values() {
            sum.add(m.value);
        }
        // Cell areas are exact E243 floating quadrilaterals; full-tile shortcut
        // differs by roundoff. Bound accumulated cancellation by number of
        // changed cells and radius²*machine epsilon (not a percent allowance).
        let epsilon = changed as f64 * self.radius_m * self.radius_m * f64::EPSILON * 8.;
        if !close_area(sum.value, delta.newly_thawed_m2)
            && (sum.value - delta.newly_thawed_m2).abs() > epsilon
        {
            return Err(RegionError::AreaMismatch {
                canonical: delta.newly_thawed_m2,
                partitioned: sum.value,
            });
        }
        // A forged zero receipt cannot claim changed cells even if the numeric
        // epsilon is comparable to an extremely tiny cell area.
        if (changed == 0) != (delta.newly_thawed_m2 == 0.) {
            return Err(RegionError::InvalidDelta("empty receipt/count mismatch"));
        }
        Ok(RegionalDelta {
            world: self.world,
            canonical_area_m2: delta.newly_thawed_m2,
            changed_cells: changed,
            buckets: totals
                .into_iter()
                .map(|(owner, (sum, scalar_steps))| BucketDelta {
                    owner,
                    area_m2: sum.value,
                    scalar_steps,
                })
                .collect(),
        })
    }
    pub fn partition_between(
        &self,
        before: &FrostSurface,
        after: &FrostSurface,
        delta: &ThawDelta,
    ) -> Result<RegionalDelta, RegionError> {
        if !self.profile_matches(before) {
            return Err(RegionError::ForeignSurface);
        }
        self.partition_delta(after, delta, |c| before.frost_cell(c))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
struct BucketDelta {
    owner: RegionOwner,
    area_m2: f64,
    scalar_steps: u64,
}
/// Constructed only from E243 authority comparison above. The accumulator
/// does not accept a guessed village or a rendering-derived area.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RegionalDelta {
    world: ProgressWorldId,
    canonical_area_m2: f64,
    changed_cells: u64,
    buckets: Vec<BucketDelta>,
}
impl RegionalDelta {
    pub fn canonical_area_m2(&self) -> f64 {
        self.canonical_area_m2
    }
    pub fn changed_cells(&self) -> u64 {
        self.changed_cells
    }
    pub fn regional_areas(&self) -> impl Iterator<Item = (RegionOwner, f64, u64)> + '_ {
        self.buckets
            .iter()
            .map(|b| (b.owner, b.area_m2, b.scalar_steps))
    }
}

/// Immutable physical result, independent of any receipt or paid source
/// frontier. It can only be obtained from the validated compact FrostSurface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CompactRegionMeasure {
    pub owner: RegionOwner,
    pub area_m2: f64,
    pub scalar_steps: u64,
    pub credited: AreaUnits,
}
#[derive(Clone, Debug)]
pub struct CompactRegionProjection {
    world: ProgressWorldId,
    canonical_area_m2: f64,
    changed_cells: u64,
    total_credited: AreaUnits,
    rows: BTreeMap<RegionOwner,CompactRegionMeasure>,
}
impl CompactRegionProjection {
    pub fn world(&self)->ProgressWorldId{self.world}
    pub fn canonical_area_m2(&self)->f64{self.canonical_area_m2}
    pub fn changed_cells(&self)->u64{self.changed_cells}
    pub fn credited_units(&self)->AreaUnits{self.total_credited}
    pub fn region(&self,owner:RegionOwner)->Option<CompactRegionMeasure>{self.rows.get(&owner).copied()}
    pub fn rows(&self)->impl Iterator<Item=CompactRegionMeasure>+'_ {self.rows.values().copied()}
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
struct BucketProgress {
    sum: Sum,
    scalar_steps: u64,
    credited: AreaUnits,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RegionAccumulatorSnapshot {
    version: u16,
    world: ProgressWorldId,
    last_source_sequence: u64,
    last_progression_sequence: u64,
    last_delta: Option<RegionalDelta>,
    rows: Vec<(RegionOwner, BucketProgress)>,
}
impl RegionAccumulatorSnapshot {
    /// Compare detached saved paid buckets with the actual physical compact
    /// projection. Scalar counts are exact; a single square-mm credited
    /// rounding unit is tolerated as in old checkpoint regional proof.
    /// No source receipt or mutable accumulator is created here.
    pub fn validate_compact_projection(&self,physical:&CompactRegionProjection)->Result<(),RegionError>{
        if self.version!=REGION_ACCOUNTING_VERSION||self.world!=physical.world()
            ||self.rows.len()!=physical.rows().count(){
            return Err(RegionError::ForeignPartition);
        }
        let mut previous=None;
        for &(owner,row) in &self.rows{
            if previous.is_some_and(|p|p>=owner){return Err(RegionError::InvalidSnapshot("noncanonical compact saved regions"));}
            previous=Some(owner);
            let actual=physical.region(owner).ok_or(RegionError::ForeignPartition)?;
            if row.scalar_steps!=actual.scalar_steps
                ||!row.sum.value.is_finite()||row.sum.value<0.
                ||row.credited.0.abs_diff(actual.credited.0)>1
                ||!close_area(row.sum.value,actual.area_m2)
            {
                return Err(RegionError::InvalidSnapshot("compact physical region differs from paid snapshot"));
            }
        }
        Ok(())
    }
    /// Read-only saved regional frontier monotonicity for compact checkpoint
    /// replacement, after both snapshots passed actual physical projection.
    /// Identical scalar mask means exact cumulative physical/remainder bits
    /// and progression frontier across any subsequent zero-area commands.
    pub fn validate_compact_successor(&self,next:&Self,same_mask:bool)->Result<(),RegionError>{
        if self.version!=next.version||self.world!=next.world||self.rows.len()!=next.rows.len()
            ||self.last_source_sequence>next.last_source_sequence
            ||self.last_progression_sequence>next.last_progression_sequence
            ||self.last_source_sequence==next.last_source_sequence&&self!=next
            ||same_mask&&self.last_progression_sequence!=next.last_progression_sequence
        {
            return Err(RegionError::InvalidSnapshot("compact saved regional frontier rollback"));
        }
        for (&(owner,before),&(actual,after)) in self.rows.iter().zip(&next.rows){
            if owner!=actual||before.scalar_steps>after.scalar_steps||before.credited.0>after.credited.0
                ||same_mask&&(before.scalar_steps!=after.scalar_steps||before.credited!=after.credited
                    ||before.sum.value.to_bits()!=after.sum.value.to_bits()
                    ||before.sum.correction.to_bits()!=after.sum.correction.to_bits())
            {
                return Err(RegionError::InvalidSnapshot("compact saved regional state regressed or changed on zero area"));
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct RegionApplyOutcome {
    pub replay: bool,
    pub progression_receipt: Option<ConfirmedThawReceipt>,
}
/// Host-only income accounting. No per-cell frost state stored here; capacity
/// and remaining scalar count prevent a tiny rounded-away sliver from winning.
/// Source sequence is contiguous starting at one, including empty accepted
/// commands if using E249 host command sequences. Alternatively the host can
/// assign a separate contiguous source receipt sequence for positive mutations.
#[derive(Clone)]
pub struct RegionAccumulator {
    partition: std::sync::Arc<RegionPartition>,
    progress: BTreeMap<RegionOwner, BucketProgress>,
    last_source_sequence: u64,
    last_progression_sequence: u64,
    last_delta: Option<RegionalDelta>,
}
fn credited_for(cap: RegionCapacity, p: BucketProgress) -> Result<AreaUnits, RegionError> {
    if p.scalar_steps > cap.scalar_steps()
        || !p.sum.value.is_finite()
        || !p.sum.correction.is_finite()
        || p.sum.value < 0.
    {
        return Err(RegionError::CapacityExceeded(cap.owner));
    }
    if (p.scalar_steps == 0) != (p.sum.value == 0.)
        || p.sum.correction.abs() > (p.sum.value.abs() * f64::EPSILON * 4.).max(1e-15)
    {
        return Err(RegionError::CapacityExceeded(cap.owner));
    }
    if p.scalar_steps == cap.scalar_steps() {
        if !close_area(p.sum.value, cap.area_m2) {
            return Err(RegionError::CapacityExceeded(cap.owner));
        }
        return Ok(cap.units);
    }
    if p.sum.value > cap.area_m2 && !close_area(p.sum.value, cap.area_m2) {
        return Err(RegionError::CapacityExceeded(cap.owner));
    }
    // Do not complete a nonempty bucket while any canonical scalar is still
    // frozen, even when residual physical area is below one integer unit.
    Ok(AreaUnits(
        units(p.sum.value.min(cap.area_m2))?
            .0
            .min(cap.units.0.saturating_sub(1)),
    ))
}
impl RegionAccumulator {
    pub fn new(partition: RegionPartition) -> Self {
        let progress = partition
            .capacities
            .keys()
            .map(|&r| (r, BucketProgress::default()))
            .collect();
        Self {
            partition:std::sync::Arc::new(partition),
            progress,
            last_source_sequence: 0,
            last_progression_sequence: 0,
            last_delta: None,
        }
    }
    pub fn partition(&self) -> &RegionPartition {
        &self.partition
    }
    pub fn last_source_sequence(&self) -> u64 {
        self.last_source_sequence
    }
    /// A previously saved cell-summed last receipt can differ by roundoff
    /// from a tile-aggregated receipt. Only the exact stored original may
    /// replay; the paired witness adapter can re-run the old calculation.
    pub(crate) fn matches_latest_delta(&self, sequence: u64, delta: &RegionalDelta) -> bool {
        sequence == self.last_source_sequence && self.last_delta.as_ref() == Some(delta)
    }
    pub fn last_progression_sequence(&self) -> u64 {
        self.last_progression_sequence
    }
    pub fn credited_units(&self) -> AreaUnits {
        AreaUnits(self.progress.values().map(|p| p.credited.0).sum())
    }
    pub fn region_credited(&self, owner: RegionOwner) -> Option<AreaUnits> {
        self.progress.get(&owner).map(|p| p.credited)
    }
    fn validate_delta(&self, delta: &RegionalDelta) -> Result<(), RegionError> {
        if delta.world != self.partition.world {
            return Err(RegionError::ForeignPartition);
        }
        if !delta.canonical_area_m2.is_finite()
            || delta.canonical_area_m2 < 0.
            || (delta.changed_cells == 0) != (delta.canonical_area_m2 == 0.)
        {
            return Err(RegionError::InvalidDelta("invalid source receipt"));
        }
        let mut prior = None;
        let mut sum = Sum::default();
        let mut steps = 0u128;
        for b in &delta.buckets {
            if prior.is_some_and(|p| p >= b.owner)
                || b.scalar_steps == 0
                || !b.area_m2.is_finite()
                || b.area_m2 <= 0.
                || self.partition.capacity(b.owner).is_none()
            {
                return Err(RegionError::InvalidDelta("invalid regional rows"));
            }
            prior = Some(b.owner);
            sum.add(b.area_m2);
            steps += u128::from(b.scalar_steps);
        }
        if steps < u128::from(delta.changed_cells)
            || steps > u128::from(delta.changed_cells) * u128::from(FULL_FROST)
        {
            return Err(RegionError::InvalidDelta("regional scalar count mismatch"));
        }
        let epsilon = delta.changed_cells as f64
            * self.partition.radius_m
            * self.partition.radius_m
            * f64::EPSILON
            * 8.;
        if !close_area(sum.value, delta.canonical_area_m2)
            && (sum.value - delta.canonical_area_m2).abs() > epsilon
        {
            return Err(RegionError::AreaMismatch {
                canonical: delta.canonical_area_m2,
                partitioned: sum.value,
            });
        }
        Ok(())
    }
    pub fn apply(
        &mut self,
        sequence: u64,
        delta: RegionalDelta,
    ) -> Result<RegionApplyOutcome, RegionError> {
        self.validate_delta(&delta)?;
        if sequence == 0 {
            return Err(RegionError::InvalidSequence);
        }
        if sequence <= self.last_source_sequence {
            if sequence == self.last_source_sequence && self.last_delta.as_ref() != Some(&delta) {
                return Err(RegionError::SourceConflict);
            }
            return Ok(RegionApplyOutcome {
                replay: true,
                progression_receipt: None,
            });
        }
        let expected = self
            .last_source_sequence
            .checked_add(1)
            .ok_or(RegionError::InvalidSequence)?;
        if sequence != expected {
            return Err(RegionError::SourceGap {
                expected,
                received: sequence,
            });
        }
        let mut updated = Vec::with_capacity(delta.buckets.len());
        let mut world_units = 0u64;
        let mut villages = Vec::new();
        let mut previous = None;
        for b in &delta.buckets {
            if previous.is_some_and(|p| p >= b.owner)
                || b.scalar_steps == 0
                || !b.area_m2.is_finite()
                || b.area_m2 <= 0.
            {
                return Err(RegionError::InvalidDelta("invalid regional rows"));
            }
            previous = Some(b.owner);
            let cap = self
                .partition
                .capacity(b.owner)
                .ok_or(RegionError::InvalidDelta("unknown region"))?;
            let mut next = self.progress[&b.owner];
            next.scalar_steps = next
                .scalar_steps
                .checked_add(b.scalar_steps)
                .ok_or(RegionError::CapacityExceeded(b.owner))?;
            next.sum.add(b.area_m2);
            let credited = credited_for(cap, next)?;
            let add = credited
                .0
                .checked_sub(next.credited.0)
                .ok_or(RegionError::CapacityExceeded(b.owner))?;
            next.credited = credited;
            world_units = world_units
                .checked_add(add)
                .ok_or(RegionError::InvalidDelta("world receipt overflow"))?;
            if let RegionOwner::Village(id) = b.owner {
                if add > 0 {
                    villages.push(VillageThawDelta {
                        id,
                        newly_thawed: AreaUnits(add),
                    });
                }
            }
            updated.push((b.owner, next));
        }
        let seq = if world_units > 0 {
            self.last_progression_sequence
                .checked_add(1)
                .ok_or(RegionError::InvalidSequence)?
        } else {
            self.last_progression_sequence
        };
        for (owner, p) in updated {
            self.progress.insert(owner, p);
        }
        self.last_source_sequence = sequence;
        self.last_progression_sequence = seq;
        self.last_delta = Some(delta);
        let progression_receipt = (world_units > 0).then(|| ConfirmedThawReceipt {
            world: self.partition.world,
            sequence: seq,
            newly_thawed: AreaUnits(world_units),
            villages,
        });
        Ok(RegionApplyOutcome {
            replay: false,
            progression_receipt,
        })
    }
    pub fn snapshot(&self) -> RegionAccumulatorSnapshot {
        RegionAccumulatorSnapshot {
            version: REGION_ACCOUNTING_VERSION,
            world: self.partition.world,
            last_source_sequence: self.last_source_sequence,
            last_progression_sequence: self.last_progression_sequence,
            last_delta: self.last_delta.clone(),
            rows: self
                .progress
                .iter()
                .map(|(&owner, &p)| (owner, p))
                .collect(),
        }
    }
    pub fn restore(
        partition: RegionPartition,
        snapshot: RegionAccumulatorSnapshot,
    ) -> Result<Self, RegionError> {
        if snapshot.version != REGION_ACCOUNTING_VERSION || snapshot.world != partition.world {
            return Err(RegionError::ForeignPartition);
        }
        if snapshot.last_progression_sequence > snapshot.last_source_sequence
            || snapshot.rows.len() != partition.capacities.len()
            || (snapshot.last_source_sequence == 0) != snapshot.last_delta.is_none()
        {
            return Err(RegionError::InvalidSnapshot(
                "receipt frontier or row count",
            ));
        }
        let mut state = Self::new(partition);
        let mut prior = None;
        for (owner, p) in snapshot.rows {
            if prior.is_some_and(|o| o >= owner) {
                return Err(RegionError::InvalidSnapshot("noncanonical regional rows"));
            }
            prior = Some(owner);
            let cap = state
                .partition
                .capacity(owner)
                .ok_or(RegionError::InvalidSnapshot("unknown region"))?;
            if credited_for(cap, p)? != p.credited {
                return Err(RegionError::InvalidSnapshot("invalid credited area"));
            }
            state.progress.insert(owner, p);
        }
        if state.credited_units().0 < snapshot.last_progression_sequence
            || (state.credited_units().0 == 0) != (snapshot.last_progression_sequence == 0)
        {
            return Err(RegionError::InvalidSnapshot("progression units/frontier"));
        }
        if let Some(ref d) = snapshot.last_delta {
            state.validate_delta(d)?;
            for b in &d.buckets {
                let p = state
                    .progress
                    .get(&b.owner)
                    .ok_or(RegionError::InvalidSnapshot("unknown latest delta region"))?;
                if b.scalar_steps > p.scalar_steps
                    || !b.area_m2.is_finite()
                    || b.area_m2 <= 0.
                    || b.area_m2 > p.sum.value && !close_area(b.area_m2, p.sum.value)
                {
                    return Err(RegionError::InvalidSnapshot(
                        "latest delta exceeds cumulative region",
                    ));
                }
            }
        } else if state.progress.values().any(|p| p.scalar_steps != 0) {
            return Err(RegionError::InvalidSnapshot(
                "progress without source receipt",
            ));
        }
        state.last_source_sequence = snapshot.last_source_sequence;
        state.last_progression_sequence = snapshot.last_progression_sequence;
        state.last_delta = snapshot.last_delta;
        Ok(state)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::ForestLayoutSettings;
    use crate::progression::{Progression, ProgressionConfig, VillageMilestone, VillageStatus};
    use crate::terrain::ForestTerrain;

    fn caps(radius: f64) -> Vec<RegionTerritory> {
        vec![
            RegionTerritory {
                id: 22,
                direction: DVec3::new(1., 0.06, 1.),
                radius_m: radius * 0.52,
            },
            RegionTerritory {
                id: 4,
                direction: DVec3::new(1., -0.18, 0.82),
                radius_m: radius * 0.46,
            },
            RegionTerritory {
                id: 8,
                direction: DVec3::Y,
                radius_m: radius * 0.33,
            },
        ]
    }
    fn config(p: &RegionPartition) -> ProgressionConfig {
        ProgressionConfig {
            world: p.world(),
            planet_total_area: p.planet_total_units(),
            villages: p.village_regions(),
            village_milestones: vec![
                VillageMilestone {
                    id: 10,
                    threshold_ppm: 500_000,
                    status: VillageStatus::LightsOn,
                    reward: 2,
                },
                VillageMilestone {
                    id: 11,
                    threshold_ppm: 1_000_000,
                    status: VillageStatus::Restored,
                    reward: 5,
                },
            ],
            planet_completion_reward: 10,
        }
    }
    #[test]
    fn compact_projection_exact_mixed_and_cleared_boundaries() {
        let radius=20.;
        let mut surface=FrostSurface::new_compact(radius,32).unwrap();
        let partition=RegionPartition::from_territories(42,1,&surface,caps(radius)).unwrap();
        let empty=partition.project_compact_regions(&surface).unwrap();
        assert_eq!(empty.credited_units(),AreaUnits::ZERO);
        assert_eq!(empty.rows().count(),partition.capacities().count());
        let mut actual=RegionAccumulator::new(partition.clone());
        for (i,(dir,reach,amount)) in [
            (DVec3::new(1.,0.06,1.),2.5,51),
            (DVec3::Y,15.,255),
            (DVec3::new(1.,-0.18,0.82),4.,127),
        ].into_iter().enumerate(){
            let(delta,before)=surface.apply_disc_with_before(dir,reach,amount).unwrap();
            let receipt=partition.partition_delta_with_before(&surface,&delta,&before).unwrap();
            actual.apply(i as u64+1,receipt).unwrap();
        }
        let projection=partition.project_compact_regions(&surface).unwrap();
        let saved=actual.snapshot();
        assert!(saved.validate_compact_projection(&projection).is_ok());
        let mut wrong=saved.clone();
        let row=wrong.rows.iter_mut().find(|(_,p)|p.scalar_steps>0).unwrap();
        row.1.scalar_steps-=1;
        assert!(wrong.validate_compact_projection(&projection).is_err());
        assert_eq!(projection.world(),partition.world());
        let mut brute:BTreeMap<_,_>=partition.capacities()
            .map(|cap|(cap.owner,BucketProgress::default())).collect();
        let mut changed=0u64;
        for face in FrostFace::ALL{for y in 0..32{for x in 0..32{
            let c=FrostCell{face,x,y};let steps=FULL_FROST-surface.frost_cell(c).unwrap();
            if steps==0{continue;}
            changed+=1;
            let row=brute.get_mut(&partition.owner_cell(c).unwrap()).unwrap();
            row.scalar_steps+=u64::from(steps);
            row.sum.add(surface.cell_area_m2(c).unwrap()*f64::from(steps)/f64::from(FULL_FROST));
        }}}
        assert_eq!(projection.changed_cells(),changed);
        for cap in partition.capacities(){
            let real=projection.region(cap.owner).unwrap();
            let expected=brute[&cap.owner];
            assert_eq!(real.scalar_steps,expected.scalar_steps);
            assert!(close_area(real.area_m2,expected.sum.value));
            assert!(real.credited.0.abs_diff(credited_for(cap,expected).unwrap().0)<=1);
        }
        assert!(close_area(projection.canonical_area_m2(),surface.thawed_area_m2()));
        assert!(partition.project_compact_regions(&FrostSurface::new(radius,32).unwrap()).is_err());
    }
    #[test]
    fn compact_full_fine_projection_analytic_without_full_grid_scan(){
        use crate::thaw::{COMPACT_FROST_SNAPSHOT_VERSION,CompactFrostLimits,CompactFrostSnapshot,
            ClearRun,FINE_FACE_RESOLUTION};
        let radius=2000.;let res=FINE_FACE_RESOLUTION;let side=res/16;
        let surface=FrostSurface::from_compact_snapshot(CompactFrostSnapshot{
            version:COMPACT_FROST_SNAPSHOT_VERSION,radius_m:radius,face_resolution:res,
            clear_runs:FrostFace::ALL.map(|face|ClearRun{face,start_morton:0,end_morton_exclusive:u64::from(side)*u64::from(side)}).to_vec(),
            mixed_tiles:Vec::new(),
        },CompactFrostLimits{clear_runs:6,mixed_tiles:0,mixed_bytes:0}).unwrap();
        // Real tiny region forces only a narrow canonical boundary split
        // at fine resolution; the other planetary squares remain analytic.
        let partition=RegionPartition::from_territories(42,1,&surface,vec![RegionTerritory{
            id:1,direction:DVec3::X,radius_m:0.1
        }]).unwrap();
        let projection=partition.project_compact_regions(&surface).unwrap();
        assert_eq!(projection.changed_cells(),6*u64::from(res)*u64::from(res));
        assert_eq!(projection.credited_units(),partition.planet_total_units());
        for cap in partition.capacities(){
            let row=projection.region(cap.owner).unwrap();
            assert_eq!(row.scalar_steps,cap.scalar_steps());
            assert_eq!(row.credited,cap.units);
            assert!(close_area(row.area_m2,cap.area_m2));
        }
        assert!(close_area(projection.canonical_area_m2(),surface.total_area_m2()));
    }

    #[test]
    fn wide_sparse_full_projection_matches_real_region_capacity_and_units() {
        use crate::thaw::{compact_frost_snapshot_version,CompactFrostLimits,CompactFrostSnapshot,ClearRun,LARGE_FACE_RESOLUTION};
        let radius=6250.; let res=LARGE_FACE_RESOLUTION; let side=res/16;
        let surface=FrostSurface::from_compact_snapshot(CompactFrostSnapshot{
            version:compact_frost_snapshot_version(res),radius_m:radius,face_resolution:res,
            clear_runs:FrostFace::ALL.map(|face| ClearRun{face,start_morton:0,end_morton_exclusive:u64::from(side)*u64::from(side)}).to_vec(),
            mixed_tiles:Vec::new(),
        },CompactFrostLimits{clear_runs:6,mixed_tiles:0,mixed_bytes:0}).unwrap();
        let territories=vec![RegionTerritory{id:1,direction:DVec3::new(1.,1.,0.),radius_m:0.1},
            RegionTerritory{id:2,direction:DVec3::new(1.,1.,0.00002),radius_m:0.1},
            RegionTerritory{id:3,direction:DVec3::NEG_Z,radius_m:0.1}];
        let partition=RegionPartition::from_territories(42,1,&surface,territories).unwrap();
        let projection=partition.project_compact_regions(&surface).unwrap();
        assert_eq!(projection.changed_cells(),6*u64::from(res)*u64::from(res));
        assert_eq!(projection.credited_units(),partition.planet_total_units());
        for cap in partition.capacities() {
            let row=projection.region(cap.owner).unwrap();
            assert_eq!(row.scalar_steps,cap.scalar_steps());
            assert_eq!(row.credited,cap.units);
            assert!(close_area(row.area_m2,cap.area_m2));
        }
        assert!(close_area(projection.canonical_area_m2(),surface.total_area_m2()));
    }

    #[test]
    fn overlapping_seam_cap_partition_matches_brute_cell_ownership() {
        let frost = FrostSurface::new(2000., 64).unwrap();
        let p = RegionPartition::from_territories(42, 1, &frost, caps(2000.)).unwrap();
        let mut direct=p.clone();direct.directory=None;
        for face in FrostFace::ALL {
            for size in [1,2,4,8,16,32,64] {
                for y in (0..64).step_by(size as usize) { for x in (0..64).step_by(size as usize) {
                    assert_eq!(p.block_owner(face,x,y,size),direct.block_owner(face,x,y,size));
                }}
            }
        }
        let mut reversed = caps(2000.);
        reversed.reverse();
        let same = RegionPartition::from_territories(42, 1, &frost, reversed).unwrap();
        assert_eq!(p.world(), same.world());
        assert_eq!(
            p.capacities().collect::<Vec<_>>(),
            same.capacities().collect::<Vec<_>>()
        );
        let mut counts = BTreeMap::<RegionOwner, u64>::new();
        let mut areas = BTreeMap::<RegionOwner, Sum>::new();
        for face in FrostFace::ALL {
            for y in 0..64 {
                for x in 0..64 {
                    let cell = FrostCell { face, x, y };
                    let owner = p.owner_cell(cell).unwrap();
                    // Independent all-anchor oracle: the directory classifies
                    // ownership only, never supplies physical area or payment.
                    assert_eq!(owner,p.owner_unit(p.center(face,x,y,1)));
                    assert_eq!(p.owner_at(frost.cell_direction(cell).unwrap()), Some(owner));
                    *counts.entry(owner).or_default() += 1;
                    areas
                        .entry(owner)
                        .or_default()
                        .add(frost.cell_area_m2(cell).unwrap());
                }
            }
        }
        for c in p.capacities() {
            assert_eq!(c.cell_count, counts[&c.owner]);
            assert!(close_area(c.area_m2, areas[&c.owner].value));
        }
        assert_eq!(counts.values().sum::<u64>(), 6 * 64 * 64);
        assert_eq!(
            p.planet_total_units().0,
            p.capacities().map(|c| c.units.0).sum::<u64>()
        );
        let raw = units(frost.total_area_m2()).unwrap();
        assert!(raw.0 >= p.planet_total_units().0 && raw.0 - p.planet_total_units().0 <= 4);
        println!(
            "REGION_BRUTE_OK cells={} buckets={} units={}",
            6 * 64 * 64,
            p.capacities().count(),
            p.planet_total_units().0
        );
    }
    #[test]
    fn real_host_budget_overlap_replay_and_snapshot_conserve_units() {
        let mut frost = FrostSurface::new(2000., 262144).unwrap();
        let anchors = vec![
            RegionTerritory {
                id: 9,
                direction: DVec3::new(1., 0., 0.0001),
                radius_m: 1.6,
            },
            RegionTerritory {
                id: 2,
                direction: DVec3::new(1., 0., -0.0001),
                radius_m: 1.6,
            },
        ];
        let p = RegionPartition::from_territories(42, 1, &frost, anchors).unwrap();
        let mut progression = Progression::new(config(&p)).unwrap();
        let mut acc = RegionAccumulator::new(p.clone());
        let mut physical = 0f64;
        for seq in 1..=4 {
            let before = frost.clone();
            let delta = frost
                .apply_budgeted_disc(
                    DVec3::new(1., 0., if seq % 2 == 0 { 0.00005 } else { -0.00005 }),
                    0.35,
                    0.06,
                )
                .unwrap();
            let local = p.partition_between(&before, &frost, &delta).unwrap();
            assert!(close_area(
                local.regional_areas().map(|(_, a, _)| a).sum(),
                delta.newly_thawed_m2
            ));
            physical += delta.newly_thawed_m2;
            let outcome = acc.apply(seq, local.clone()).unwrap();
            if let Some(receipt) = outcome.progression_receipt {
                assert_eq!(
                    progression.apply(receipt).unwrap().disposition,
                    crate::progression::ReceiptDisposition::Applied
                );
            }
            assert!(acc.apply(seq, local).unwrap().replay);
            assert_eq!(progression.planet_thawed(), acc.credited_units());
        }
        let raw = units(physical).unwrap();
        assert!(raw.0.abs_diff(acc.credited_units().0) <= 3);
        let bytes = postcard::to_stdvec(&acc.snapshot()).unwrap();
        let restored =
            RegionAccumulator::restore(p, postcard::from_bytes(&bytes).unwrap()).unwrap();
        assert_eq!(postcard::to_stdvec(&restored.snapshot()).unwrap(), bytes);
        assert_eq!(restored.credited_units(), acc.credited_units());
        println!(
            "REGION_FINE_RECEIPT_OK physical={physical:.9} units={} regions={} replay=true",
            acc.credited_units().0,
            acc.partition().village_regions().len()
        );
    }
    #[test]
    fn full_planet_clear_shortcut_exact_completion_including_outside() {
        let mut frost = FrostSurface::new(20., 32).unwrap();
        let p = RegionPartition::from_territories(42, 1, &frost, caps(20.)).unwrap();
        let mut acc = RegionAccumulator::new(p.clone());
        let mut progression = Progression::new(config(&p)).unwrap();
        let before = frost.clone();
        let first = frost
            .apply_disc(DVec3::new(1., 0., 1.), 1.8, FULL_FROST)
            .unwrap();
        let delta = p.partition_between(&before, &frost, &first).unwrap();
        if let Some(r) = acc.apply(1, delta).unwrap().progression_receipt {
            progression.apply(r).unwrap();
        }
        assert!(!progression.planet_restored());
        let before = frost.clone();
        let last = frost
            .apply_disc(DVec3::X, std::f64::consts::PI * 20., FULL_FROST)
            .unwrap();
        let delta = p.partition_between(&before, &frost, &last).unwrap();
        let r = acc.apply(2, delta).unwrap().progression_receipt.unwrap();
        let outcome = progression.apply(r).unwrap();
        assert!(outcome.planet_restored_now);
        assert_eq!(progression.planet_thawed(), p.planet_total_units());
        for c in p.capacities() {
            assert_eq!(acc.region_credited(c.owner), Some(c.units));
        }
        println!(
            "REGION_FULL_PLANET_OK total_units={} outside_units={}",
            p.planet_total_units().0,
            p.capacity(RegionOwner::Outside).unwrap().units.0
        );
    }
    #[test]
    fn paired_pristine_uniform_tiles_match_cell_partition_and_require_real_witness() {
        let mut frost = FrostSurface::new(20., 32).unwrap();
        let p = RegionPartition::from_territories(42, 1, &frost, caps(20.)).unwrap();
        // Ensure the next real receipt contains both pristine and mixed old
        // tiles, as well as chart/region boundaries. No fabricated delta.
        let (first, earlier_before) = frost
            .apply_budgeted_disc_with_before(DVec3::NEG_Y, 2., 1.)
            .unwrap();
        assert!(first.newly_thawed_m2 > 0.);
        let old = frost.clone();
        let (delta, before) = frost.apply_budgeted_disc_with_before(
            DVec3::X, std::f64::consts::PI * 20., old.total_area_m2() + 1.,
        ).unwrap();
        let edge = frost.tile_edge();
        let fast_keys: BTreeSet<_> = delta.changed_tiles.iter().filter(|t| {
            matches!(&t.state, FrostTileState::Clear)
                && before.was_pristine_tile(t.key) == Some(true)
                && frost.tile_is_clear(t.key) == Some(true)
                && matches!(p.block_owner(t.key.face, t.key.x * edge, t.key.y * edge, edge),
                            BlockOwner::Uniform(_))
        }).map(|t| t.key).collect();
        assert!(!fast_keys.is_empty());
        assert!(delta.changed_tiles.iter().any(|t| before.was_pristine_tile(t.key) == Some(false)));
        assert!(delta.changed_tiles.iter().any(|t| matches!(
            p.block_owner(t.key.face, t.key.x * edge, t.key.y * edge, edge), BlockOwner::Mixed
        )));
        let fast = p.partition_delta_with_before(&frost, &delta, &before).unwrap();
        // The paired implementation must not query an arbitrary per-cell
        // callback at all. Uniform full tiles still use the existing exact
        // aggregate; every other tile reads the genuine borrowed preimage.
        let checked = p.partition_delta_inner(&frost, &delta, |_| {
            panic!("paired path must not use a generic scalar callback")
        }, Some(&before)).unwrap();
        assert_eq!(fast, checked);
        let slow = p.partition_between(&old, &frost, &delta).unwrap();
        assert_eq!(fast.changed_cells(), delta.changed_cells);
        assert_eq!(fast.changed_cells(), slow.changed_cells());
        assert_eq!(fast.buckets.len(), slow.buckets.len());
        for (a, b) in fast.regional_areas().zip(slow.regional_areas()) {
            assert_eq!((a.0, a.2), (b.0, b.2));
            assert!(close_area(a.1, b.1));
        }
        assert!(p.partition_delta_with_before(&old, &delta, &before).is_err());
        assert!(p.partition_delta_with_before(&frost, &delta, &earlier_before).is_err());
        let mut wrong = delta.clone();
        wrong.changed_cells += 1;
        assert!(matches!(p.partition_delta_with_before(&frost, &wrong, &before),
            Err(RegionError::ChangedCountMismatch { .. })));
    }
    #[test]
    fn tile_local_post_reads_keep_legacy_receipt_and_bucket_bits() {
        for compact in [false, true] {
            let mut frost = if compact { FrostSurface::new_compact(20., 32).unwrap() }
                else { FrostSurface::new(20., 32).unwrap() };
            let partition = RegionPartition::from_territories(42, 1, &frost, caps(20.)).unwrap();
            let mut paired_ledger = RegionAccumulator::new(partition.clone());
            let mut callback_ledger = RegionAccumulator::new(partition.clone());
            // Seam + overlapping mixed preimages, and distant uniform tiles.
            // Partial scalar steps cannot enter the whole-pristine-clear shortcut.
            for (i,(direction, radius, scalar)) in [
                (DVec3::new(1.,0.06,1.), 3., 37),
                (DVec3::new(1.,0.07,1.), 3.5, 59),
                (DVec3::NEG_Y, 2., 17),
                (DVec3::NEG_Y, 2.5, 13),
            ].into_iter().enumerate() {
                let prior = frost.clone();
                let (delta,before) = frost.apply_disc_with_before(direction,radius,scalar).unwrap();
                assert!(delta.changed_cells > 0);
                assert!(delta.changed_tiles.iter().all(|tile| matches!(&tile.state, FrostTileState::Mixed(_))));
                let paired = partition.partition_delta_with_before(&frost,&delta,&before).unwrap();
                let mut generic_reads=0usize;
                let generic=partition.partition_delta(&frost,&delta,|cell|{
                    generic_reads+=1;prior.frost_cell(cell)
                }).unwrap();
                assert_eq!(generic_reads,delta.changed_tiles.len()*frost.tile_edge().pow(2) as usize);
                assert_eq!(generic,partition.partition_between(&prior,&frost,&delta).unwrap());
                // Independent pre-optimization loop: one canonical cell read,
                // one compensated sum/map entry per changed cell, in wire
                // tile order then y/x order. It does not call either adapter.
                let edge=frost.tile_edge();
                let mut legacy = BTreeMap::<RegionOwner,(Sum,u64)>::new();
                for tile in &delta.changed_tiles {
                    let x0=tile.key.x*edge; let y0=tile.key.y*edge;
                    let block=partition.block_owner(tile.key.face,x0,y0,edge);
                    for y in 0..edge { for x in 0..edge {
                        let c=FrostCell{face:tile.key.face,x:x0+x,y:y0+y};
                        let steps=prior.frost_cell(c).unwrap()-frost.frost_cell(c).unwrap();
                        if steps==0 {continue;}
                        let owner=match block{
                            BlockOwner::Uniform(owner)=>owner,
                            BlockOwner::Mixed=>partition.owner_cell(c).unwrap(),
                        };
                        let entry=legacy.entry(owner).or_default();
                        entry.0.add(frost.cell_area_m2(c).unwrap()*f64::from(steps)/f64::from(FULL_FROST));
                        entry.1+=u64::from(steps);
                    }}
                }
                let legacy_buckets:Vec<_>=legacy.into_iter()
                    .map(|(owner,(sum,scalar_steps))|BucketDelta{owner,area_m2:sum.value,scalar_steps}).collect();
                // Serialization checks exact IEEE bits, not an area tolerance.
                assert_eq!(postcard::to_stdvec(&paired.buckets).unwrap(),postcard::to_stdvec(&legacy_buckets).unwrap());
                assert_eq!(postcard::to_stdvec(&paired).unwrap(),postcard::to_stdvec(&generic).unwrap());
                paired_ledger.apply(i as u64+1,paired).unwrap();
                callback_ledger.apply(i as u64+1,generic).unwrap();
                assert_eq!(postcard::to_stdvec(&paired_ledger.snapshot()).unwrap(),
                    postcard::to_stdvec(&callback_ledger.snapshot()).unwrap());
            }
        }
    }

    #[test]
    fn paired_wrong_same_size_preimage_stays_missing_not_pristine() {
        for compact in [false,true] {
            let mut frost=if compact{FrostSurface::new_compact(20.,32).unwrap()}
                else{FrostSurface::new(20.,32).unwrap()};
            let p=RegionPartition::from_territories(42,1,&frost,caps(20.)).unwrap();
            // Opposite faces with identical geometry have equal counts, but
            // a real witness for one receipt cannot witness the other.
            let (left,left_before)=frost.apply_disc_with_before(DVec3::X,3.,37).unwrap();
            let (right,right_before)=frost.apply_disc_with_before(DVec3::NEG_X,3.,37).unwrap();
            assert!(left.changed_cells>0&&right.changed_cells>0);
            assert_eq!(left_before.len(),right_before.len());
            assert!(p.partition_delta_with_before(&frost,&left,&left_before).is_ok());
            assert!(p.partition_delta_with_before(&frost,&right,&right_before).is_ok());
            assert!(matches!(p.partition_delta_with_before(&frost,&left,&right_before),
                Err(RegionError::MissingPrevious(_))));
            let first=left.changed_tiles[0].key;
            assert!(matches!(left_before.tile_state(first),Some(None)));
            assert!(right_before.tile_state(first).is_none());
            // A genuine repeat on the same face has a mixed old tile and its
            // borrowed state must exactly reproduce existing scalar reads.
            let (repeat,repeat_before)=frost.apply_disc_with_before(DVec3::X,3.,17).unwrap();
            let edge=frost.tile_edge();
            assert!(repeat.changed_tiles.iter().any(|tile|matches!(repeat_before.tile_state(tile.key),Some(Some(FrostTileState::Mixed(_))))));
            for tile in &repeat.changed_tiles {
                let state=repeat_before.tile_state(tile.key).unwrap();
                for y in 0..edge {for x in 0..edge {
                    let cell=FrostCell{face:tile.key.face,x:tile.key.x*edge+x,y:tile.key.y*edge+y};
                    assert_eq!(repeat_before.frost_cell(cell),Some(tile_scalar(state,(y*edge+x) as usize)));
                }}
            }
        }
    }
    #[test]
    fn subunit_receipts_carry_residual_and_save_exactly() {
        let mut frost = FrostSurface::new(0.025, 8).unwrap();
        let p = RegionPartition::from_territories(7, 1, &frost, caps(0.025)).unwrap();
        let mut acc = RegionAccumulator::new(p.clone());
        let mut batch = RegionAccumulator::new(p.clone());
        let start = frost.clone();
        let center = frost
            .cell_direction(frost.cell_at(DVec3::new(1., 0., 1.)).unwrap())
            .unwrap();
        let mut empty = 0;
        for seq in 1..=18 {
            let before = frost.clone();
            let d = frost.apply_disc(center, 0.00001, 1).unwrap();
            let local = p.partition_between(&before, &frost, &d).unwrap();
            if acc.apply(seq, local).unwrap().progression_receipt.is_none() {
                empty += 1;
            }
        }
        let serialized = postcard::to_stdvec(&acc.snapshot()).unwrap();
        let saved =
            RegionAccumulator::restore(p.clone(), postcard::from_bytes(&serialized).unwrap())
                .unwrap();
        assert_eq!(saved.snapshot(), acc.snapshot());
        let mut together = start.clone();
        let d = together.apply_disc(center, 0.00001, 18).unwrap();
        batch
            .apply(1, p.partition_between(&start, &together, &d).unwrap())
            .unwrap();
        assert_eq!(acc.credited_units(), batch.credited_units());
        assert!(empty > 0 && acc.credited_units().0 > 0);
        println!(
            "REGION_ROUNDING_OK source_receipts=18 subunit_noops={empty} units={}",
            acc.credited_units().0
        );
    }
    #[test]
    fn invalid_source_receipt_is_not_reclassified_or_paid_twice() {
        let mut frost = FrostSurface::new(20., 32).unwrap();
        let p = RegionPartition::from_territories(42, 1, &frost, caps(20.)).unwrap();
        let before = frost.clone();
        let delta = frost.apply_disc(DVec3::X, 1., 1).unwrap();
        assert!(matches!(
            p.partition_delta(&frost, &delta, |_| None),
            Err(RegionError::MissingPrevious(_))
        ));
        let mut wrong = delta.clone();
        wrong.changed_cells += 1;
        assert!(matches!(
            p.partition_between(&before, &frost, &wrong),
            Err(RegionError::ChangedCountMismatch { .. })
        ));
        let local = p.partition_between(&before, &frost, &delta).unwrap();
        let mut acc = RegionAccumulator::new(p);
        assert_eq!(
            acc.apply(2, local.clone()),
            Err(RegionError::SourceGap {
                expected: 1,
                received: 2
            })
        );
        acc.apply(1, local.clone()).unwrap();
        let snapshot = acc.snapshot();
        assert!(acc.apply(1, local.clone()).unwrap().replay);
        assert_eq!(snapshot, acc.snapshot());
        let mut wrong = local;
        wrong.canonical_area_m2 *= 2.;
        assert!(acc.apply(1, wrong).is_err());
        assert_eq!(snapshot, acc.snapshot());
    }
    #[test]
    fn actual_e244_seed42_village_ids_and_fine_mask_capacities() {
        let earth = ForestTerrain::new(42, 2000.).unwrap();
        let layout = ForestLayout::new(&earth, ForestLayoutSettings::default()).unwrap();
        let frost = FrostSurface::new(2000., 262144).unwrap();
        let p = RegionPartition::from_layout(&layout, &frost, 0.).unwrap();
        assert_eq!(p.village_regions().len(), layout.villages().len());
        for v in layout.villages() {
            assert_eq!(p.owner_at(v.direction), Some(RegionOwner::Village(v.id.0)));
            assert_eq!(
                p.owner_cell(frost.cell_at(v.direction).unwrap()),
                Some(RegionOwner::Village(v.id.0))
            );
            assert!(p.capacity(RegionOwner::Village(v.id.0)).unwrap().area_m2 > 0.);
        }
        assert_eq!(
            p.capacities().map(|c| c.cell_count).sum::<u64>(),
            6u64 * 262144 * 262144
        );
        println!(
            "REGION_E244_LAYOUT_OK seed={} villages={} cells={}",
            layout.seed(),
            layout.villages().len(),
            6u64 * 262144 * 262144
        );
    }
}
