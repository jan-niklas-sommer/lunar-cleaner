//! E244 dynamic settlement collision/support. Transform and stairs here are
//! the single placement contract for rendering and movement; never separately
//! reorient a GLB from the WorldBuilding's heading inside the renderer.
use crate::layout::{ForestLayout, VillageId};
use crate::preview_world_placements::{PlacementId, VillageBuildings, WorldBuilding};
use crate::terrain::{ForestTerrain, ForestTerrainSettings, WaterKind};
use bevy::math::{DVec2, DVec3};
#[path = "preview_building_data.rs"]
mod building_data;
use building_data::{BoxData, CABIN_DATA, CabinData};
pub(crate) use building_data::DoorData;
#[path="global_door_state.rs"]
mod door_state;
pub(crate) use door_state::{NativeDoorWorld,NativeDoorKey,NativeDoorState,NativeDoorGroup,PreparedNativeDoorToggle};
use std::collections::BTreeMap;
#[path = "global_homebase.rs"]
mod global_homebase;
pub use global_homebase::{GlobalHomebase,NormalHomebasePlan,NormalStationYard,NormalWorkshopSide,NormalHangarSide,
    HOMEBASE_MODEL_PATH,NORMAL_HOMEBASE_RECIPE_VERSION,NORMAL_HOMEBASE_MODEL_GIT_BLOB,NORMAL_HOMEBASE_MODEL_FNV64,NORMAL_HOMEBASE_MODEL_BYTES};
#[path="preview_station_contact.rs"]
mod station_contact;
use station_contact::BoundStationPhysicalSupport;
pub(crate) use station_contact::{NormalStationWing,StationContactSolid,StationPhysicalGeometry};
// V2_STATION_FOUNDATION_BEGIN
pub(crate) use station_contact::{FoundationReference,StationFoundationPlan,FoundationPart,FoundationArt,WorkshopRampWarp,probe_foundation_site};
// V2_STATION_FOUNDATION_END
#[path="preview_vehicle_contact.rs"]
mod vehicle_contact;
pub(crate) use vehicle_contact::{VehicleContactBox,VehicleContactRead,VehicleContactStatus,NormalBaseVehicleSurface,
    BASE_SURFACE_PRIMITIVES,BASE_SURFACE_VERTICES,BASE_SURFACE_TRIANGLES,BASE_STATIC_SURFACE_TRIANGLES,BASE_DOOR_SURFACE_TRIANGLES};
use std::sync::Arc;
// V2_DETAIL_SUPPORT_BEGIN
#[path="world_design/village_support.rs"]
mod village_support;
pub(crate) use village_support::{VillageDetailInput,VillageDetailModel,VerifiedVillageDetailSource,SupportedVillageDetail};
// V2_DETAIL_SUPPORT_END

// Same existing preview walking envelope and stair geometry contract.
const BODY_RADIUS: f64 = 0.30;
const BODY_HEIGHT: f64 = 1.74;
const LOW_STEP: f64 = 0.20;
const MAX_STEP: f64 = 0.23;
const RISER: f64 = 0.18;
const TREAD: f64 = 0.43;
const CLEARANCE: f64 = 0.03;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BuildingFrame {
    pub origin: DVec3,
    pub right: DVec3,
    pub up: DVec3,
    /// Local +Z points away from the authored front (-Z).
    pub back: DVec3,
}
impl BuildingFrame {
    pub fn to_body(self, local: DVec3) -> DVec3 {
        self.origin + self.right * local.x + self.up * local.y + self.back * local.z
    }
    pub fn to_local(self, body: DVec3) -> DVec3 {
        let d = body - self.origin;
        DVec3::new(d.dot(self.right), d.dot(self.up), d.dot(self.back))
    }
    /// Radial ray intersection with horizontal authored model plane.
    fn ray_plane(self, dir: DVec3, y: f64) -> Option<(f64, DVec2)> {
        let w = dir.dot(self.up);
        if w <= 0. {
            return None;
        }
        let r = (self.origin.dot(self.up) + y) / w;
        if r <= 0. || !r.is_finite() {
            return None;
        }
        let p = self.to_local(dir * r);
        Some((r, DVec2::new(p.x, p.z)))
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ApproachStep {
    /// Exact model-local x_min/max,y_min/max,z_min/max; render as cuboid at
    /// `(min+max)/2` with building frame orientation (same as collision).
    pub bounds: [f64; 6],
}
#[derive(Clone, Debug)]
pub struct SupportedBuilding {
    pub id: PlacementId,
    pub model: &'static str,
    pub frame: BuildingFrame,
    pub approach: Vec<ApproachStep>,
    pub route: Vec<DVec3>,
    data: &'static CabinData,
    broad_radius: f64,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DoorOpening {
    pub name: &'static str,
    pub degrees: f32,
}

fn bounds(b: &BoxData) -> [f64; 6] {
    b.bounds.map(f64::from)
}
/// A conservative authored room envelope for E252's optional local diffuse
/// fill only. Does not create shelter, collision, floor access or a second
/// geometry source. Names of front/side walls differ in the rotated weaver
/// and baker assets: determine their inside edge from the actual slab axis.
fn authored_cabin_fill_bounds(data:&CabinData)->Option<[f64;6]> {
    if !data.targets.iter().any(|(name,_)|*name=="Kaminplatz"){return None;}
    let mut floors=data.boxes.iter().filter(|b|b.name=="Boden");
    let floor=bounds(floors.next()?);
    if floors.next().is_some()||floor.iter().any(|x|!x.is_finite()){return None;}
    let center_x=(floor[0]+floor[1])*0.5;
    let center_z=(floor[4]+floor[5])*0.5;
    let (mut left,mut right,mut front,mut back,mut top)=(None::<f64>,None::<f64>,None::<f64>,None::<f64>,None::<f64>);
    for b in data.boxes.iter().filter(|b|b.name.starts_with("Wand_")) {
        let a=bounds(b);let dx=a[1]-a[0];let dz=a[5]-a[4];
        if a.iter().any(|x|!x.is_finite())||dx<=0.||dz<=0.||a[2]>floor[3]||a[3]<=floor[3]{return None;}
        top=Some(top.map_or(a[3],|v|v.min(a[3])));
        if dx<=0.6&&dx<dz {
            if a[1]<center_x{left=Some(left.map_or(a[1],|v|v.max(a[1])));}
            else if a[0]>center_x{right=Some(right.map_or(a[0],|v|v.min(a[0])));}
            else{return None;}
        }else if dz<=0.6&&dz<dx {
            if a[5]<center_z{front=Some(front.map_or(a[5],|v|v.max(a[5])));}
            else if a[4]>center_z{back=Some(back.map_or(a[4],|v|v.min(a[4])));}
            else{return None;}
        }else{return None;}
    }
    // Never bridge a porch/wing or exceed actual floor/inner wall bounds.
    // Keep a small margin entirely on the interior side; the probe's own
    // zero-radiance edge adds a further smooth, non-leaking border.
    let result=[floor[0].max(left?)+0.03,floor[1].min(right?)-0.03,
        floor[3],top?-0.10,floor[4].max(front?)+0.03,floor[5].min(back?)-0.03];
    let spans=[result[1]-result[0],result[3]-result[2],result[5]-result[4]];
    spans.iter().all(|v|v.is_finite()&&(0.8..=12.).contains(v)).then_some(result)
}
fn is_support(b: &BoxData) -> bool {
    b.name == "Boden"
        || b.name == "Fluegel_Boden"
        || b.name.starts_with("Veranda")
        || b.name.starts_with("Stufe")
        || b.name == "Kamin_Vorplatte"
}
fn in_rect(p: DVec2, a: [f64; 6]) -> bool {
    p.x >= a[0] - 0.001 && p.x <= a[1] + 0.001 && p.y >= a[4] - 0.001 && p.y <= a[5] + 0.001
}
fn circle_rect(p: DVec2, x0: f64, x1: f64, z0: f64, z1: f64, r: f64) -> bool {
    let dx = (x0 - p.x).max(p.x - x1).max(0.);
    let dz = (z0 - p.y).max(p.y - z1).max(0.);
    dx * dx + dz * dz < r * r
}
fn door_blocks(d: &DoorData, p: DVec2, foot: f64) -> bool {
    door_state::blocks_angle(d,p,foot,f64::from(d.open_degrees),BODY_HEIGHT,BODY_RADIUS,LOW_STEP,0.)
}
fn door_blocks_closed(d:&DoorData,p:DVec2,foot:f64,closed:bool)->bool{
    if !closed{return door_blocks(d,p,foot);}
    door_state::blocks_angle(d,p,foot,f64::from(d.closed_degrees),BODY_HEIGHT,BODY_RADIUS,LOW_STEP,0.)
}
fn entry_footprint(data: &CabinData) -> [f64; 6] {
    if let Some(step) = data.boxes.iter().find(|b| b.name == "Stufe") {
        return bounds(step);
    }
    let f = bounds(
        data.boxes
            .iter()
            .find(|b| b.name == "Boden")
            .expect("authored ground floor"),
    );
    let half = if data.doors.len() == 2 { 1.38 } else { 0.56 };
    [-half, half, f[2], f[3], f[4], f[5]]
}

/// Earth height along the building's vertical line, not sampled atop a snow
/// layer. Iterate a few times to recover exact x/z on curved earth.
fn earth_local(terrain: &ForestTerrain, frame: BuildingFrame, x: f64, z: f64) -> Option<f64> {
    let radial = frame.origin.dot(frame.up);
    let mut y = 0.;
    for _ in 0..5 {
        let direction = frame.to_body(DVec3::new(x, y, z)).try_normalize()?;
        let radius = terrain.ground_radius_m(direction)?;
        let r = radius * radius - x * x - z * z;
        if r <= 0. {
            return None;
        }
        y = r.sqrt() - radial;
    }
    Some(y)
}
impl SupportedBuilding {
    pub fn new(terrain: &ForestTerrain, building: &WorldBuilding) -> Result<Self, String> {
        if building.id.seed != terrain.seed() {
            return Err("foreign building seed".into());
        }
        if !building.ground_position.is_finite()
            || !building.foundation_relief_m.is_finite()
            || building.foundation_relief_m < 0.
            || building.entry_directions.len() < 2
            || building.entry_directions.iter().any(|d| {
                !d.is_finite()
                    || (d.length_squared() - 1.).abs() > 1e-8
                    || terrain.sample(*d).is_none_or(|s| s.water != WaterKind::Dry)
            })
        {
            return Err("malformed or wet building entry/foundation".into());
        }
        let data = CABIN_DATA
            .iter()
            .find(|c| c.model == building.model)
            .ok_or("unknown authored building")?;
        let up = building
            .direction
            .try_normalize()
            .ok_or("invalid building direction")?;
        let back = (-building.front_heading + up * building.front_heading.dot(up))
            .try_normalize()
            .ok_or("invalid heading")?;
        let right = up.cross(back).try_normalize().ok_or("invalid body frame")?;
        let mut frame = BuildingFrame {
            origin: terrain.ground_position(up).ok_or("missing earth sample")?,
            right,
            up,
            back,
        };
        if frame.origin.distance(building.ground_position) > 1e-6 {
            return Err("building earth profile mismatch".into());
        }
        // Sample actual authored floor/veranda/stair footprints. Raise only the
        // model root, never earth, until every tested support is above ground.
        let mut lift: f64 = 0.;
        for b in data.boxes.iter().filter(|b| is_support(b)) {
            let a = bounds(b);
            let nx = ((a[1] - a[0]) * 2.).ceil().max(1.) as usize;
            let nz = ((a[5] - a[4]) * 2.).ceil().max(1.) as usize;
            for i in 0..=nx {
                for j in 0..=nz {
                    let x = a[0] + (a[1] - a[0]) * i as f64 / nx as f64;
                    let z = a[4] + (a[5] - a[4]) * j as f64 / nz as f64;
                    lift = lift.max(
                        earth_local(terrain, frame, x, z).ok_or("missing footprint earth")? - a[3]
                            + CLEARANCE,
                    );
                }
            }
        }
        frame.origin += up * lift;
        let e = entry_footprint(data);
        let center = (e[0] + e[1]) * 0.5;
        let (mut front, mut top) = (e[4], e[3]);
        let mut approach = Vec::new();
        for _ in 0..20 {
            let ground =
                earth_local(terrain, frame, center, front - 0.085).ok_or("missing entry earth")?;
            if top - ground <= MAX_STEP {
                break;
            }
            let new_top = top - RISER;
            let new_front = front - TREAD;
            let mut bottom = f64::INFINITY;
            for x in [e[0], center, e[1]] {
                for z in [new_front, (new_front + front) * 0.5, front] {
                    bottom =
                        bottom.min(earth_local(terrain, frame, x, z).ok_or("missing step earth")?);
                }
            }
            if new_top < bottom + 0.02 {
                break;
            }
            approach.push(ApproachStep {
                bounds: [
                    e[0],
                    e[1],
                    (bottom - 0.06).min(new_top - 0.12),
                    new_top,
                    new_front,
                    front,
                ],
            });
            front = new_front;
            top = new_top;
        }
        let inside = data
            .targets
            .iter()
            .find(|(n, _)| matches!(*n, "hinter_Haustuer" | "Tenne" | "innen"))
            .map(|(_, xyz)| DVec2::new(xyz[0] as f64, xyz[2] as f64))
            .unwrap_or(DVec2::ZERO);
        // Start on the road and reach outside via the stable placement entry,
        // then use the exact authored stair centre and actual interior target.
        let mut route = building
            .entry_directions
            .iter()
            .rev()
            .copied()
            .collect::<Vec<_>>();
        route.extend(
            [
                DVec2::new(center, front - 0.42),
                DVec2::new(center, e[4]),
                inside,
            ]
            .into_iter()
            .map(|p| frame.to_body(DVec3::new(p.x, 0., p.y)).normalize()),
        );
        let broad_radius = building
            .footprint
            .min
            .abs()
            .max(building.footprint.max.abs())
            .length()
            .max(DVec2::new(e[0].abs().max(e[1].abs()), front.abs()).length())
            + BODY_RADIUS
            + 1.;
        Ok(Self {
            id: building.id,
            model: building.model,
            frame,
            approach,
            route,
            data,
            broad_radius,
        })
    }
    /// Immutable local x0,x1,y0,y1,z0,z1 of an actual authored cabin core.
    /// A positive E264 live roof witness remains required independently.
    pub fn cabin_interior_fill_bounds(&self)->Option<[f64;6]> {
        authored_cabin_fill_bounds(self.data)
    }
    pub fn door_openings(&self) -> impl Iterator<Item = DoorOpening> + '_ {
        self.data.doors.iter().map(|d| DoorOpening {
            name: d.name,
            degrees: d.open_degrees,
        })
    }
    fn nearby(&self, dir: DVec3) -> bool {
        // Conservative chart broad phase; never crosses the opposite face.
        self.frame
            .ray_plane(dir, 0.)
            .is_some_and(|(_, p)| p.length_squared() <= self.broad_radius.powi(2))
    }
    pub fn support_radius(&self, dir: DVec3) -> Option<f64> {
        let dir = dir.try_normalize()?;
        if !self.nearby(dir) {
            return None;
        }
        self.data
            .boxes
            .iter()
            .filter(|b| is_support(b))
            .map(bounds)
            .chain(self.approach.iter().map(|s| s.bounds))
            .filter_map(|b| {
                let (r, p) = self.frame.ray_plane(dir, b[3])?;
                in_rect(p, b).then_some(r)
            })
            .reduce(f64::max)
    }
    /// `foot_body` is the actual supported radial point (same as terrain or
    /// floor query below). Testing body height avoids snap-to-roof collisions.
    pub fn blocked(&self, foot_body: DVec3) -> bool {self.blocked_with_doors(foot_body,false)}
    fn blocked_with_doors(&self,foot_body:DVec3,closed:bool)->bool{
        let Some(dir) = foot_body.try_normalize() else {
            return true;
        };
        if !self.nearby(dir) {
            return false;
        }
        let q = self.frame.to_local(foot_body);
        let p = DVec2::new(q.x, q.z);
        let foot = q.y;
        self.data.boxes.iter().any(|b| {
            let a = bounds(b);
            !is_support(b)
                && a[2] < foot + BODY_HEIGHT
                && a[3] > foot + LOW_STEP
                && circle_rect(p, a[0], a[1], a[4], a[5], BODY_RADIUS)
        }) || self.data.cylinders.iter().any(|c| {
            let [x, z, r, y0, y1] = c.bounds.map(f64::from);
            y0 < foot + BODY_HEIGHT
                && y1 > foot + LOW_STEP
                && p.distance_squared(DVec2::new(x, z)) < (r + BODY_RADIUS).powi(2)
        }) || self.data.doors.iter().any(|d| door_blocks_closed(d,p,foot,closed))
    }
}

/// Conservative scene-candidate classification for cosmetic weather only.
/// Being inside the authored floor/walls is NOT a roof or closed-door proof.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WeatherSupportSite {
    Exterior,
    InteriorCandidate { id:PlacementId, frame:BuildingFrame, roof_min_y:f64 },
    Uncertain,
}
/// Auxiliary original structure only. Unlike a visible roof witness, a
/// geometry candidate proves neither cover nor payment or a closed room.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) enum OriginalShelterKind{NormalBase,StationWing(NormalStationWing)}
#[derive(Clone,Copy,Debug,PartialEq)]
pub(crate) struct OriginalShelterCandidate{
    pub kind:OriginalShelterKind,pub frame:BuildingFrame,
    pub source_path:&'static str,pub source_fnv64:u64,
    /// Original roof-height band at this exact local eye projection; native
    /// must still intersect a current actual visible original roof triangle.
    pub roof_min_y:f64,pub roof_max_y:f64,
    /// Conservative partial optical attenuation ceiling, never sealed.
    pub coverage_cap:f32,
}
// E290_SUPPORT_EXTENSION_BEGIN
/// Bounded, immutable contact outline of BOTH original sandstone piers and
/// their continuous crown. Derived from clipped triangles of all three
/// source GLBs, not from a guessed broad bounding box across the opening.
/// Y-slices conservatively enclose the curved strata in the authored frame.
/// Source identity is independently verified by the native decor publisher.
const ARID_ROCK_BOXES:[([f64;3],[f64;3]);24]=[
    ([-1.84,-0.33,-0.50],[-0.89,0.11,0.39]),([0.92,-0.33,-0.45],[1.84,0.11,0.50]),
    ([-1.83,0.09,-0.50],[-0.84,0.46,0.40]),([0.84,0.09,-0.48],[1.84,0.46,0.49]),
    ([-1.77,0.44,-0.49],[-0.81,0.81,0.41]),([0.72,0.44,-0.49],[1.82,0.81,0.45]),
    ([-1.65,0.79,-0.46],[-0.69,1.11,0.41]),([0.64,0.79,-0.49],[1.78,1.11,0.38]),
    ([-1.49,1.09,-0.41],[-0.60,1.36,0.41]),([0.59,1.09,-0.49],[1.69,1.36,0.35]),
    ([-1.37,1.34,-0.36],[-0.47,1.56,0.39]),([0.53,1.34,-0.46],[1.57,1.56,0.34]),
    ([-1.26,1.54,-0.32],[-0.35,1.71,0.38]),([0.45,1.54,-0.43],[1.44,1.71,0.35]),
    ([-1.18,1.69,-0.29],[-0.13,1.86,0.38]),([0.24,1.69,-0.40],[1.36,1.86,0.34]),
    ([-1.07,1.84,-0.26],[0.01,2.01,0.39]),([-0.01,1.84,-0.37],[1.27,2.01,0.35]),
    ([-0.95,1.99,-0.24],[0.01,2.16,0.39]),([-0.01,1.99,-0.34],[1.12,2.16,0.38]),
    ([-0.78,2.14,-0.22],[0.01,2.31,0.40]),([-0.01,2.14,-0.30],[0.97,2.31,0.40]),
    ([-0.55,2.29,-0.18],[0.01,2.47,0.35]),([-0.01,2.29,-0.20],[0.66,2.47,0.35]),
];
pub(crate) const MAX_ARID_ROCK_SUPPORT:usize=64;
#[derive(Clone,Copy,Debug,PartialEq)]
pub(crate) struct AridRockSupport{frame:BuildingFrame,scale:f64}
impl AridRockSupport{
    pub(crate) fn from_original_pose(terrain:&ForestTerrain,frame:BuildingFrame,scale:f64)->Result<Self,String>{
        let dir=frame.origin.try_normalize().ok_or("invalid original arch origin")?;
        if terrain.selected_planet_recipe().is_none()||!scale.is_finite()||!(0.65..=f64::from(0.9_f32)).contains(&scale)
            ||!(VehicleContactBox{center:frame.origin,axes:[frame.right,frame.up,frame.back],half:DVec3::ONE}).valid()
            ||dir.distance(frame.up)>1e-8||terrain.ground_position(dir).is_none_or(|p|p.distance(frame.origin)>1e-6){
            return Err("foreign original selected sandstone pose".into());
        }
        // Both actual flared, capped and buried feet must touch dry earth.
        // Fail closed on a malformed anchor, never manufacture a floating
        // foundation or fill the gap between the two separate piers.
        for side in [-1.,1.] {for x in [1.20,1.45,1.65] {for z in [-0.30,0.,0.30] {
            let (x,z)=(side*x*scale,z*scale);
            let d=frame.to_body(DVec3::new(x,0.,z)).try_normalize().ok_or("invalid arch foot point")?;
            if terrain.sample(d).is_none_or(|s|s.water!=WaterKind::Dry)
                ||earth_local(terrain,frame,x,z).is_none_or(|h|h< -0.30*scale||h>0.23*scale){
                return Err("original sandstone foot is not embedded on dry terrain".into());
            }
        }}}
        Ok(Self{frame,scale})
    }
    fn boxes(&self)->impl Iterator<Item=(DVec3,DVec3)>+'_{
        ARID_ROCK_BOXES.iter().map(|(a,b)|(DVec3::from_array(*a)*self.scale,DVec3::from_array(*b)*self.scale))
    }
    fn blocks_foot(&self,from:DVec3,to:DVec3,height:f64)->bool{
        if !from.is_finite()||!to.is_finite()||!height.is_finite()||height<=0.{return true;}
        let (a,b)=(self.frame.to_local(from),self.frame.to_local(to));
        let pad=BODY_RADIUS+height*from.normalize_or_zero().cross(self.frame.up).length()
            .max(to.normalize_or_zero().cross(self.frame.up).length())+0.01;
        if a.x.min(b.x)>1.84*self.scale+pad||a.x.max(b.x)< -1.84*self.scale-pad
            ||a.z.min(b.z)>0.50*self.scale+pad||a.z.max(b.z)< -0.50*self.scale-pad
            ||a.y.min(b.y)>=2.47*self.scale||a.y.max(b.y)+height< -0.33*self.scale{return false;}
        self.boxes().any(|(lo,hi)|arch_swept_capsule(a,b,lo,hi,pad,height))
    }
    fn floor_below(&self,dir:DVec3,cap:f64)->Option<f64>{
        // Only individual measured contact strata, never a floor across
        // the opening. The same chosen top is also the collision boundary.
        self.boxes().filter_map(|(lo,hi)|{
            let (rad,p)=self.frame.ray_plane(dir,hi.y)?;
            (rad<=cap&&p.x>=lo.x+0.025&&p.x<=hi.x-0.025&&p.y>=lo.z+0.025&&p.y<=hi.z-0.025).then_some(rad)
        }).max_by(f64::total_cmp)
    }
    fn vehicle_box(&self,query:VehicleContactBox,remaining:usize)->VehicleContactRead{
        use VehicleContactStatus as S;
        let Some(local)=query.model(self.frame)else{return VehicleContactRead::new(S::Invalid);};
        let e=local.axes[0].abs()*local.half.x+local.axes[1].abs()*local.half.y+local.axes[2].abs()*local.half.z;
        let low=DVec3::new(-1.84,-0.33,-0.50)*self.scale;
        let high=DVec3::new(1.84,2.47,0.50)*self.scale;
        if (local.center-e-high).max_element()>0.||(low-local.center-e).max_element()>0.{return VehicleContactRead::new(S::Clear);}
        let mut read=VehicleContactRead::new(S::Clear);
        for (lo,hi) in self.boxes(){
            read.add(vehicle_contact::wedge_box(local,lo,hi,[lo.y;2],[hi.y;2],remaining.saturating_sub(read.interval_tests)));
            if read.status!=S::Clear{break;}
        }
        read
    }
}
/// Continuous circular horizontal foot sweep through a single measured
/// bounded stratum. Exact piecewise quadratic nearest-rectangle distance;
/// vertical overlap is clipped before checking the swept x/z distance.
fn arch_swept_capsule(a:DVec3,b:DVec3,lo:DVec3,hi:DVec3,radius:f64,height:f64)->bool{
    let d=b-a;
    let (mut t0,mut t1)=(0.0_f64,1.0_f64);
    let ymin=lo.y-height+0.001;let ymax=hi.y-0.001;
    if d.y.abs()<1e-12 {if !(ymin<a.y&&a.y<ymax){return false;}}
    else{
        let t=(ymin-a.y)/d.y;let u=(ymax-a.y)/d.y;
        t0=t0.max(t.min(u));t1=t1.min(t.max(u));
        if t0>=t1{return false;}
    }
    let mut cuts=[0.;6];cuts[0]=t0;cuts[1]=t1;let mut n=2;
    for (p,v,mn,mx) in [(a.x,d.x,lo.x,hi.x),(a.z,d.z,lo.z,hi.z)]{
        if v.abs()>1e-12{for edge in [mn,mx]{let t=(edge-p)/v;if t>t0&&t<t1{cuts[n]=t;n+=1;}}}
    }
    cuts[..n].sort_by(f64::total_cmp);
    for w in cuts[..n].windows(2){
        let t=(w[0]+w[1])*0.5;let p=a+d*t;
        let x=if p.x<lo.x{(a.x-lo.x,d.x)}else if p.x>hi.x{(a.x-hi.x,d.x)}else{(0.,0.)};
        let z=if p.z<lo.z{(a.z-lo.z,d.z)}else if p.z>hi.z{(a.z-hi.z,d.z)}else{(0.,0.)};
        let rate=x.1*x.1+z.1*z.1;
        let t=if rate>0.{(-(x.0*x.1+z.0*z.1)/rate).clamp(w[0],w[1])}else{w[0]};
        if (x.0+x.1*t).powi(2)+(z.0+z.1*t).powi(2)<=radius*radius{return true;}
    }
    false
}
// E290_SUPPORT_EXTENSION_END
#[derive(Default)]
pub struct WorldSupport {
    villages: BTreeMap<VillageId, Vec<SupportedBuilding>>,
    profile: Option<(u64, u64, ForestTerrainSettings)>,
    homebase: Option<GlobalHomebase>,
    normal_homebase: bool, // explicit selected real scene, never the Complete sandbox
    station_supports:[Option<BoundStationPhysicalSupport>;2], // actual original paid-wing contacts only
    normal_base_vehicle:Option<Arc<NormalBaseVehicleSurface>>, // one actual loaded structural source, shared across mirrors
    // Actual selected native Solo only; one state, preserved by move across
    // same-world support mirrors. Legacy/remote worlds retain fixed-open.
    native_doors:Option<NativeDoorState>,
// V2_DETAIL_SUPPORT_BEGIN
    village_details:BTreeMap<VillageId,Vec<SupportedVillageDetail>>,
// V2_DETAIL_SUPPORT_END
// E290_SUPPORT_EXTENSION_BEGIN
    // Immutable published selected residents; the compatibility mirror
    // receives this exact Arc, not a second selection/geometry owner.
    arid_rocks:Arc<BTreeMap<u64,AridRockSupport>>,
// E290_SUPPORT_EXTENSION_END
}
/// A fully validated, exclusive, prepared physical support publication.
/// Holding the mutable actual WorldSupport prevents reordering/duplicate
/// insertion after preflight. Drop does not change anything; publish is a
/// single infallible move after the canonical actual station debit. The
/// native scene still must preflight actual roots, neutral moving geometry,
/// terrain fit and all current occupancy before creating its paid permit.
pub(crate) struct PreparedNormalStationSupport<'a>{owner:&'a mut WorldSupport,index:usize,value:BoundStationPhysicalSupport}
impl PreparedNormalStationSupport<'_>{
    pub(crate) fn publish(self){self.owner.station_supports[self.index]=Some(self.value);}
}
impl WorldSupport {
// V2_DETAIL_SUPPORT_BEGIN
    /// Admit only an exact already-resident V2 village, with its approved
    /// part source/pose transaction. Existing building loads remain unchanged.
    pub(crate) fn load_v2_village_details(&mut self,terrain:&ForestTerrain,layout:&ForestLayout,village:&crate::preview_world_placements::VillageLayoutV2,parts:&[VillageDetailInput])->Result<(),String>{
        if terrain.selected_planet_recipe().is_none_or(|r|r.version()!=2)||!layout.matches_terrain(terrain)||self.profile!=Some((terrain.seed(),terrain.radius_m().to_bits(),terrain.settings()))||
            !layout.villages().iter().any(|a|a.id==village.buildings.village){
            return Err("foreign resident detail world".into());
        }
        let current=self.villages.get(&village.buildings.village).ok_or("missing resident village buildings")?;
        if current.len()!=village.buildings.buildings.len()||village.buildings.buildings.iter().any(|b|!current.iter().any(|c|c.id==b.id&&c.model==b.model)){
            return Err("detail support requires matching resident V2 buildings".into());
        }
        // Verify authentic current canonical V2 anchor recipe; no caller may
        // supply a newly positioned fake anchor or role.
        let canonical=crate::preview_world_placements::place_village_v2(layout,terrain,village.buildings.village)?;
        if canonical.decor_anchors!=village.decor_anchors||canonical.buildings!=village.buildings{
            return Err("foreign V2 detail layout".into());
        }
        let prepared=village_support::prepare_details(terrain,village,parts)?;
        self.village_details.insert(village.buildings.village,prepared);Ok(())
    }
    pub(crate) fn village_detail_support(&self,id:VillageId)->Option<&[SupportedVillageDetail]>{self.village_details.get(&id).map(Vec::as_slice)}
    fn details_block_foot(&self,from:DVec3,to:DVec3,height:f64,step:f64)->bool{
        self.village_details.values().flatten().any(|p|p.blocks_foot(from,to,height,step))
    }
    fn detail_floors(&self,dir:DVec3,cap:f64)->impl Iterator<Item=f64>+'_{
        self.village_details.values().flatten().filter_map(move |p|p.floor_below(dir,cap))
    }
    fn details_vehicle_box(&self,query:VehicleContactBox,remaining:usize)->VehicleContactRead{
        use VehicleContactStatus as S;
        let mut out=VehicleContactRead::new(S::Clear);
        for p in self.village_details.values().flatten(){
            out.add(p.vehicle_box(query,remaining.saturating_sub(out.interval_tests)));
            if out.status!=S::Clear{break;}
        }
        out
    }
// V2_DETAIL_SUPPORT_END
// E290_SUPPORT_EXTENSION_BEGIN
    pub(crate) fn arid_rock_support(&self)->&BTreeMap<u64,AridRockSupport>{&self.arid_rocks}
    pub(crate) fn publish_arid_rock_support(&mut self,rows:BTreeMap<u64,AridRockSupport>){
        debug_assert!(rows.len()<=MAX_ARID_ROCK_SUPPORT);
        self.arid_rocks=Arc::new(rows);
    }
    pub(crate) fn mirror_arid_rock_support(&mut self,source:&Self){self.arid_rocks=Arc::clone(&source.arid_rocks);}
    fn arid_blocks_foot(&self,from:DVec3,to:DVec3,height:f64)->bool{
        self.arid_rocks.values().any(|r|r.blocks_foot(from,to,height))
    }
    fn arid_vehicle_box(&self,query:VehicleContactBox,remaining:usize)->VehicleContactRead{
        use VehicleContactStatus as S;
        let mut out=VehicleContactRead::new(S::Clear);
        for r in self.arid_rocks.values(){
            out.add(r.vehicle_box(query,remaining.saturating_sub(out.interval_tests)));
            if out.status!=S::Clear{break;}
        }
        out
    }
// E290_SUPPORT_EXTENSION_END
    /// Explicit new/restored selected Solo lifetime: authored open baseline.
    /// The caller must establish the actual selected native identity/role.
    /// Existing save bytes, legacy views and remote owners remain untouched.
    pub(crate) fn begin_native_doors(&mut self,world:NativeDoorWorld)->Result<(),String>{
        if self.native_doors.is_some()||self.profile.is_some_and(|p|p.0!=world.seed){return Err("duplicate lifetime or foreign selected native door terrain seed".into());}
        let state=NativeDoorState::new(world).ok_or("invalid selected native door lifetime")?;
        self.native_doors=Some(state);Ok(())
    }
    /// Move (never copy) the sole closed-door set across the existing
    /// same-world resident support rebuild. Validate before taking from the
    /// old support, so a failed mirror never destroys the actual door state.
    pub(crate) fn transfer_native_doors_from(&mut self,previous:&mut WorldSupport,world:NativeDoorWorld)->Result<(),String>{
        if self.native_doors.is_some()||previous.native_doors.as_ref().is_none_or(|s|s.world()!=world)
            ||self.profile.is_some_and(|p|p.0!=world.seed)||previous.profile.is_some_and(|p|p.0!=world.seed){
            return Err("foreign or duplicate native door state".into());
        }
        self.native_doors=previous.native_doors.take();Ok(())
    }
    /// Only actual selected-session teardown (all door art hidden/removed)
    /// or explicit same-tick proven original rest restoration may clear it.
    pub(crate) fn clear_native_doors(&mut self){self.native_doors=None;}
    pub(crate) fn native_doors(&self)->Option<&NativeDoorState>{self.native_doors.as_ref()}
    /// Exact current supported authored group. No door is fabricated for an
    /// unselected base or an unsupported original village/Frost pair.
    pub(crate) fn native_door_group(&self,key:NativeDoorKey)->Option<NativeDoorGroup>{
        let state=self.native_doors.as_ref()?;let world=state.world();
        let (frame,model,leaves)=match key{
            NativeDoorKey::Cabin(id)=>{
                if id.seed!=world.seed{return None;}
                let b=self.buildings().find(|b|b.id==id&&b.model==door_state::NATIVE_DOOR_CABIN)?;
                (b.frame,b.model,b.data.doors)
            }
            NativeDoorKey::BaseFront|NativeDoorKey::BaseBedroom=>{
                if !self.normal_homebase{return None;}
                let h=self.homebase.as_ref()?;if h.seed!=world.seed{return None;}
                (h.frame,HOMEBASE_MODEL_PATH,h.native_door_leaves(key==NativeDoorKey::BaseBedroom))
            }
        };
        if leaves.is_empty(){return None;}
        Some(NativeDoorGroup{world,revision:state.revision(),key,frame,model,leaves,closed:state.is_closed(key)})
    }
    fn native_door_groups(&self)->impl Iterator<Item=NativeDoorGroup>+'_{
        let state=self.native_doors.as_ref();
        // One already resident support pass, not an N-by-N ID lookup.
        self.buildings().filter_map(move |b|{
            let state=state?;let world=state.world();
            if b.id.seed!=world.seed||b.model!=door_state::NATIVE_DOOR_CABIN||b.data.doors.is_empty(){return None;}
            let key=NativeDoorKey::Cabin(b.id);
            Some(NativeDoorGroup{world,revision:state.revision(),key,frame:b.frame,model:b.model,
                leaves:b.data.doors,closed:state.is_closed(key)})
        }).chain([NativeDoorKey::BaseFront,NativeDoorKey::BaseBedroom].into_iter().filter_map(|key|self.native_door_group(key)))
    }
    /// Near current confirmed own foot/eye/orientation only. The native
    /// owner must still prove the real visible hinge and safe ray/vehicle.
    pub(crate) fn pick_native_door(&self,world:NativeDoorWorld,foot:DVec3,eye:DVec3,forward:DVec3)->Option<NativeDoorGroup>{
        if self.native_doors.as_ref()?.world()!=world{return None;}
        self.native_door_groups().filter_map(|group|group.pick_distance(foot,eye,forward).map(|d|(d,group)))
            .min_by(|(a,ga),(b,gb)|a.total_cmp(b).then(ga.key.cmp(&gb.key))).map(|(_,group)|group)
    }
    /// No state change until the native prepared original scene publication.
    /// Exact unchanged revision/identity/group and whole door spin clear of
    /// the actual body are mandatory. The caller separately admits the real
    /// visible geometry, current input and parked vehicle envelope.
    pub(crate) fn prepare_native_door_toggle(&mut self,group:NativeDoorGroup,foot:DVec3,eye:DVec3,forward:DVec3,height:f64,radius:f64)
        ->Result<PreparedNativeDoorToggle<'_>,String>{
        let current=self.pick_native_door(group.world,foot,eye,forward).ok_or("actual nearby native authored door group unavailable")?;
        if !current.same(group)||current.blocks_toggle_body(foot,height,radius){
            return Err("native door changed or actual body obstructs full swing".into());
        }
        if matches!(current.key,NativeDoorKey::BaseFront|NativeDoorKey::BaseBedroom)
            &&self.normal_base_vehicle.as_ref().is_some_and(|g|!g.doors_partitioned()){
            return Err("actual original Base vehicle geometry still contains immutable open doors".into());
        }
        let state=self.native_doors.as_mut().ok_or("actual native door lifetime unavailable")?;
        let next=state.next(group.key).ok_or("native door closed-state/revision budget reached")?;
        Ok(PreparedNativeDoorToggle::new(state,current,next))
    }
    pub fn install_homebase(
        &mut self,
        terrain: &ForestTerrain,
        home: &GlobalHomebase,
    ) -> Result<(), String> {
        if !home.matches(terrain)||self.normal_homebase||self.station_supports.iter().any(Option::is_some) {
            return Err("foreign showcase homebase".into());
        }
        self.homebase = Some(home.clone());
        Ok(())
    }
    /// Same original authored solid basement/deck/ramp support. The native
    /// caller may install it only after the actual original root is loaded,
    /// visible and its real mesh contact tags have been certified. No normal
    /// support entry is synthesized before that scene is present.
    pub fn install_normal_homebase(&mut self,terrain:&ForestTerrain,layout:&ForestLayout,plan:&NormalHomebasePlan)->Result<(),String>{
        if !plan.matches(terrain,layout)||self.homebase.as_ref().is_some_and(|h|!self.normal_homebase||h!=plan.base())
            ||self.station_supports.iter().flatten().any(|s|!s.matches_plan(plan)){
            return Err("foreign or duplicate selected normal Homebase support".into());
        }
        if self.homebase.is_none(){self.homebase=Some(plan.base().clone());}
        self.normal_homebase=true;Ok(())
    }
    pub fn clear_normal_homebase(&mut self,plan:&NormalHomebasePlan)->Result<(),String>{
        if !self.normal_homebase{return Ok(());}
        if self.homebase.as_ref()!=Some(plan.base())||self.station_supports.iter().flatten().any(|s|!s.matches_plan(plan)){
            return Err("cannot clear a foreign selected normal Homebase/station".into());
        }
        self.station_supports=[None,None];self.normal_base_vehicle=None;self.homebase=None;self.normal_homebase=false;Ok(())
    }
    /// Real selected original COL geometry only, after the actual source
    /// importer has proved closed measured meshes and actual physical
    /// terrain/scene fit. This is a geometry slot, NOT a paid-stage flag.
    /// The actual native authorized transaction later owns the only guard
    /// and releases it after its existing shared wallet/ledger commits.
    pub(crate) fn prepare_normal_station_support<'a>(&'a mut self,terrain:&ForestTerrain,layout:&ForestLayout,
        plan:&NormalHomebasePlan,geometry:StationPhysicalGeometry)->Result<PreparedNormalStationSupport<'a>,String>{
        let index=geometry.wing().index();
// V2_STATION_FOUNDATION_BEGIN
        if geometry.adaptive_foundation().is_some()&&terrain.selected_planet_recipe().is_none_or(|r|r.version()!=2){
            return Err("adaptive station foundation requires selected V2 terrain".into());
        }
// V2_STATION_FOUNDATION_END
        if !self.normal_homebase||self.homebase.as_ref()!=Some(plan.base())||!plan.matches(terrain,layout)
            ||self.station_supports.iter().flatten().any(|s|!s.matches_plan(plan))
            ||self.station_supports[index].is_some()||index==1&&self.station_supports[0].is_none()
            ||index==0&&self.station_supports[1].is_some(){
            return Err("foreign, duplicate or out-of-order actual station support".into());
        }
        let value=BoundStationPhysicalSupport::new(plan,geometry)?;
        Ok(PreparedNormalStationSupport{owner:self,index,value})
    }
    pub(crate) fn normal_station_support_matches(&self,plan:&NormalHomebasePlan,wing:NormalStationWing,path:&str,fnv64:u64)->bool{
// V2_STATION_FOUNDATION_BEGIN
        // A path/FNV-only query cannot certify a newly adapted V2 physical
        // witness. Legacy callers continue to admit only original support.
        if self.station_supports[wing.index()].as_ref().is_some_and(|s|!s.matches_foundation_witness(None)){return false;}
// V2_STATION_FOUNDATION_END
        self.normal_homebase&&self.homebase.as_ref()==Some(plan.base())
            &&self.station_supports[wing.index()].as_ref().is_some_and(|s|s.matches_plan(plan)&&s.matches_source(path,fnv64))
    }
// V2_STATION_FOUNDATION_BEGIN
    pub(crate) fn normal_station_support_matches_with_foundation(&self,plan:&NormalHomebasePlan,wing:NormalStationWing,path:&str,fnv64:u64,witness:Option<&[u8]>)->bool{
        self.normal_homebase&&self.homebase.as_ref()==Some(plan.base())
            &&self.station_supports[wing.index()].as_ref().is_some_and(|s|s.matches_plan(plan)&&s.matches_source(path,fnv64)&&s.matches_foundation_witness(witness))
    }
// V2_STATION_FOUNDATION_END
    /// Install only the actual selected original source already verified by
    /// the live native Base scene owner. Mirror replacement can share the
    /// SAME immutable Arc; ordinary foot/legacy profiles never build it.
    pub(crate) fn install_normal_base_vehicle_surface(&mut self,plan:&NormalHomebasePlan,surface:&Arc<NormalBaseVehicleSurface>)->Result<(),String>{
        if !self.normal_homebase||self.homebase.as_ref()!=Some(plan.base())
            ||self.station_supports.iter().flatten().any(|s|!s.matches_plan(plan))
            ||self.normal_base_vehicle.as_ref().is_some_and(|s|!Arc::ptr_eq(s,surface)){
            return Err("foreign or duplicate actual normal Base structural source".into());
        }
        if self.normal_base_vehicle.is_none(){self.normal_base_vehicle=Some(surface.clone());}Ok(())
    }
    /// Explicit paid-stage consumer supplies the actual verified selected
    /// plan and exact canonical count (0/1/2), not a guessed stage or price.
    /// Live source/pose readiness remains with the existing scene owners.
    pub(crate) fn normal_vehicle_support_ready(&self,plan:&NormalHomebasePlan,expected_paid_wings:usize)->bool{
        self.normal_homebase&&self.homebase.as_ref()==Some(plan.base())&&self.normal_base_vehicle.is_some()
            &&expected_paid_wings<=2&&self.station_supports.iter().enumerate().all(|(i,s)|{
                if i<expected_paid_wings{s.as_ref().is_some_and(|s|s.matches_plan(plan))}else{s.is_none()}
            })
    }
    /// Copy only the exact existing bounded immutable paid original contact
    /// geometry into the same selected canonical peer union. No resident
    /// village, dynamic door, Frost, stage or payment authority is copied.
    /// Both source and destination must own the same real selected Base.
    pub(crate) fn mirror_normal_station_from(&mut self,source:&WorldSupport,plan:&NormalHomebasePlan,paid_wings:usize)->Result<(),String>{
        if !source.normal_vehicle_support_ready(plan,paid_wings)||source.native_doors.is_some()||self.native_doors.is_some()
            ||!self.normal_homebase||self.homebase.as_ref()!=Some(plan.base())
            ||self.station_supports.iter().flatten().any(|r|!r.matches_plan(plan)){
            return Err("foreign actual combined peer Station support mirror".into());
        }
        self.station_supports=source.station_supports.clone();
        self.normal_base_vehicle=source.normal_base_vehicle.clone();Ok(())
    }
    /// Cold/fresh placement only: broad original surface envelope proves
    /// definite exterior. An overlap is not a collision; a surface-only
    /// structural aggregate cannot prove interior occupancy for a teleport.
    /// Actual parked chassis occupancy before a Base toggle. Conservative
    /// original continuous sweep bound only; this cannot grant a toggle or
    /// represent a motion collider. Missing/nonpartitioned real source denies.
    pub(crate) fn native_base_door_vehicle_sweep_clear(&self,group:NativeDoorGroup,query:VehicleContactBox)->Option<bool>{
        let current=self.native_door_group(group.key)?;
        if !current.same(group)||!self.normal_homebase{return None;}
        self.normal_base_vehicle.as_ref()?.door_sweep_clear(self.homebase.as_ref()?.frame,query,group.key)
    }
    pub(crate) fn normal_base_vehicle_exterior(&self,query:VehicleContactBox)->Option<bool>{
// V2_DETAIL_SUPPORT_BEGIN
        if !self.village_details.is_empty(){
            match self.details_vehicle_box(query,65_536).status{
                VehicleContactStatus::Clear=>{},VehicleContactStatus::Blocked=>return Some(false),_=>return None,
            }
        }
// V2_DETAIL_SUPPORT_END
        if !self.normal_homebase{return None;}
// E290_SUPPORT_EXTENSION_BEGIN
        if !self.arid_rocks.is_empty(){
            match self.arid_vehicle_box(query,65_536).status{
                VehicleContactStatus::Clear=>{},
                VehicleContactStatus::Blocked=>return Some(false),
                _=>return None,
            }
        }
// E290_SUPPORT_EXTENSION_END
        self.normal_base_vehicle.as_ref()?.exterior(self.homebase.as_ref()?.frame,query)
    }
    /// Existing accepted owner already encloses one continuous real chassis
    /// substep. Query actual normal Base static mesh and installed closed paid
    /// wing COLs/neutral parts in their shared authored chart. Does not sample
    /// terrain/foot support. The caller shares its real frame work budget and
    /// must first validate exact paid support/readiness and prior clear pose.
    pub(crate) fn normal_vehicle_box(&self,query:VehicleContactBox,remaining:[usize;3])->VehicleContactRead{
        use VehicleContactStatus as S;
        if !query.valid(){return VehicleContactRead::new(S::Invalid);}
        if !self.normal_homebase||self.station_supports[1].is_some()&&self.station_supports[0].is_none(){return VehicleContactRead::new(S::Unavailable);}
        let (Some(base),Some(geometry))=(self.homebase.as_ref(),self.normal_base_vehicle.as_ref())else{return VehicleContactRead::new(S::Unavailable);};
        let closed=match self.native_doors.as_ref(){
            Some(state) if state.world().seed==base.seed=>[state.is_closed(NativeDoorKey::BaseFront),state.is_closed(NativeDoorKey::BaseBedroom)],
            Some(_)=>return VehicleContactRead::new(S::Unavailable),
            None=>[false,false],
        };
// E290_SUPPORT_EXTENSION_BEGIN
        let full_remaining=remaining;
        let arch=self.arid_vehicle_box(query,remaining[2]);
        if arch.status!=S::Clear{return arch;}
        let remaining=arch.remaining(remaining);
// E290_SUPPORT_EXTENSION_END
        let mut result=geometry.box_surface_with_doors(base.frame,query,remaining,closed);
// E290_SUPPORT_EXTENSION_BEGIN
        let remaining=full_remaining;
        let mut result={let mut combined=arch;combined.add(result);combined};
// E290_SUPPORT_EXTENSION_END
// V2_DETAIL_SUPPORT_BEGIN
        if result.status==S::Clear&&!self.village_details.is_empty(){
            result.add(self.details_vehicle_box(query,result.remaining(remaining)[2]));
        }
// V2_DETAIL_SUPPORT_END
        if result.status!=S::Clear{return result;}
        for station in self.station_supports.iter().flatten(){
            result.add(station.vehicle_box(query,result.remaining(remaining)[2]));
            if result.status!=S::Clear{return result;}
        }
        result
    }
    /// Native-facing resolver when the frozen layout is available: resolve
    /// the stable village, Earth profile and actual road ID before activating
    /// support. A rejected request leaves any previous resident village intact.
    pub fn load_for_layout(
        &mut self,
        terrain: &ForestTerrain,
        layout: &ForestLayout,
        village: &VillageBuildings,
    ) -> Result<(), String> {
        if !layout.matches_terrain(terrain)
            || village.seed != layout.seed()
            || !layout.villages().iter().any(|v| v.id == village.village)
        {
            return Err("foreign world layout for village support".into());
        }
        for b in &village.buildings {
            let terminus = *b.entry_directions.last().ok_or("missing entry route")?;
            if layout
                .road_proximity(b.road, terminus)
                .is_none_or(|p| p.centerline_distance_m > p.half_width_m + 0.02)
            {
                return Err(
                    "village entry route is not attached to its persistent spherical road".into(),
                );
            }
        }
        self.load(terrain, village)
    }
    /// Idempotent deterministic replacement. Error leaves prior village intact.
    pub fn load(
        &mut self,
        terrain: &ForestTerrain,
        village: &VillageBuildings,
    ) -> Result<(), String> {
        let profile = (
            terrain.seed(),
            terrain.radius_m().to_bits(),
            terrain.settings(),
        );
        if self.profile.is_some_and(|p| p != profile)
            || village.seed != terrain.seed()
            || village
                .buildings
                .iter()
                .any(|b| b.id.village != village.village)
        {
            return Err("foreign village".into());
        }
        let mut buildings = village
            .buildings
            .iter()
            .map(|b| SupportedBuilding::new(terrain, b))
            .collect::<Result<Vec<_>, _>>()?;
        buildings.sort_by_key(|b| b.id);
        if buildings.windows(2).any(|w| w[0].id == w[1].id) {
            return Err("duplicate building ID".into());
        }
        self.villages.insert(village.village, buildings);
// V2_DETAIL_SUPPORT_BEGIN
        self.village_details.remove(&village.village);
// V2_DETAIL_SUPPORT_END
        self.profile = Some(profile);
        Ok(())
    }
    pub fn unload(&mut self, id: VillageId) -> bool {
// V2_DETAIL_SUPPORT_BEGIN
        self.village_details.remove(&id);
// V2_DETAIL_SUPPORT_END
        self.villages.remove(&id).is_some()
    }
    pub fn buildings(&self) -> impl Iterator<Item = &SupportedBuilding> {
        self.villages.values().flatten()
    }
    /// Existing authored collision/support only. Excludes remote buildings
    /// without assuming that a resident building makes the whole valley indoors.
    /// An actual active roof triangle is required by the weather presenter.
    pub fn weather_support_site(&self,eye_body:DVec3)->WeatherSupportSite {
        let Some(direction)=eye_body.try_normalize().filter(|d|d.is_finite()) else {return WeatherSupportSite::Uncertain;};
        // Historical Complete showcase keeps its previous conservative
        // unknown weather contract. A real selected normal Homebase may
        // only withhold exposure classification in its physical volume.
        // Unrelated terrain and ordinary cabin queries keep their existing
        // real exterior/InteriorCandidate path. A base roof is not inferred.
        if self.homebase.as_ref().is_some_and(|h|!self.normal_homebase||h.contains_normal_body_envelope(eye_body))
            ||self.station_supports.iter().flatten().any(|s|s.near_roof(eye_body)){
            return WeatherSupportSite::Uncertain;
        }
        let mut result=WeatherSupportSite::Exterior;
        for b in self.buildings().filter(|b|b.nearby(direction)) {
            let q=b.frame.to_local(eye_body);
            let Some(floor)=b.data.boxes.iter().find(|x|x.name=="Boden").map(bounds) else{return WeatherSupportSite::Uncertain;};
            // Fixed authored wall plates, not an inferred room size from a GLB name.
            let wall_top=b.data.boxes.iter().filter(|x|x.name.starts_with("Wand_")).map(|x|bounds(x)[3]).reduce(f64::min);
            let Some(top)=wall_top else{return WeatherSupportSite::Uncertain;};
            // E246 wall envelopes are 0.44m or less; 0.65m conservative inset
            // also avoids claiming shelter on the threshold/open portal.
            let inside=q.x>floor[0]+0.65&&q.x<floor[1]-0.65&&q.z>floor[4]+0.65&&q.z<floor[5]-0.65
                &&q.y>floor[3]+0.15&&q.y<top-0.10;
            if inside {
                if matches!(result,WeatherSupportSite::InteriorCandidate{..}) {return WeatherSupportSite::Uncertain;}
                result=WeatherSupportSite::InteriorCandidate{id:b.id,frame:b.frame,roof_min_y:top-0.15};
            } else if matches!(result,WeatherSupportSite::Exterior) {result=WeatherSupportSite::Uncertain;}
        }
        result
    }
    /// Auxiliary candidate for the selected normal original base and already
    /// installed original station solids ONLY. The existing Exterior/Uncertain
    /// contract above remains unchanged until the native roof presenter can
    /// positively prove current visible source/ownership/roof geometry. No
    /// uninstalled planned wing, historical Complete base or ambiguous overlap.
    pub(crate) fn original_shelter_candidate(&self,eye_body:DVec3)->Option<OriginalShelterCandidate>{
        if !self.normal_homebase||!eye_body.is_finite()||eye_body.try_normalize().is_none(){return None;}
        let base=self.homebase.as_ref()?;
        let mut candidate=base.original_weather_roof_band(eye_body).map(|(roof_min_y,roof_max_y)|OriginalShelterCandidate{
            kind:OriginalShelterKind::NormalBase,frame:base.frame,source_path:HOMEBASE_MODEL_PATH,
            source_fnv64:NORMAL_HOMEBASE_MODEL_FNV64,roof_min_y,roof_max_y,coverage_cap:0.85,
        });
        for wing in self.station_supports.iter().flatten(){
            // Installed physical support is a candidate, not another paid
            // station flag. Native must additionally read the actual owner.
            if let Some(next)=wing.original_shelter_candidate(eye_body){
                if next.frame!=base.frame||candidate.is_some(){return None;}
                candidate=Some(next);
            }
        }
        candidate
    }
    pub fn village(&self, id: VillageId) -> Option<&[SupportedBuilding]> {
        self.villages.get(&id).map(Vec::as_slice)
    }
    pub fn support_radius(&self, terrain: &ForestTerrain, dir: DVec3) -> Option<f64> {
        if self.profile.is_some_and(|p| {
            p != (
                terrain.seed(),
                terrain.radius_m().to_bits(),
                terrain.settings(),
            )
        }) {
            return None;
        }
        let ground = terrain.ground_radius_m(dir)?;
        Some(
            self.buildings()
                .filter_map(|b| b.support_radius(dir))
                .chain(self.homebase.as_ref().and_then(|h| h.support_radius(dir)))
                .fold(ground, f64::max),
        )
    }
    /// Layer-aware movement query. Existing terrain/village/base support
    /// remains exact; only real selected paid deck/ramp enters the cap.
    /// Do not change old spawn/vehicle/industry terrain-only query semantics.
    /// From under an elevated deck, earth remains the highest accessible
    /// floor. From above it, falling/stepping contacts that actual surface.
    pub(crate) fn support_radius_for_foot(&self,terrain:&ForestTerrain,dir:DVec3,foot_radius:f64,max_step_m:f64)->Option<f64>{
        let old=self.support_radius(terrain,dir)?;
// V2_DETAIL_SUPPORT_BEGIN
        if !self.village_details.is_empty(){
            if !foot_radius.is_finite()||foot_radius<=0.||!max_step_m.is_finite()||max_step_m<0.{return None;}
            let cap=foot_radius+max_step_m.min(0.35);
            return Some(self.station_supports.iter().flatten().filter_map(|s|s.floor_below(dir,foot_radius,max_step_m))
                .chain(self.arid_rocks.values().filter_map(|r|r.floor_below(dir,cap)))
                .chain(self.detail_floors(dir,cap)).fold(old,f64::max));
        }
// V2_DETAIL_SUPPORT_END
// E290_SUPPORT_EXTENSION_BEGIN
        if !self.arid_rocks.is_empty(){
            if !foot_radius.is_finite()||foot_radius<=0.||!max_step_m.is_finite()||max_step_m<0.{return None;}
            let cap=foot_radius+max_step_m.min(0.35);
            return Some(self.station_supports.iter().flatten().filter_map(|s|s.floor_below(dir,foot_radius,max_step_m))
                .chain(self.arid_rocks.values().filter_map(|r|r.floor_below(dir,cap))).fold(old,f64::max));
        }
// E290_SUPPORT_EXTENSION_END
        if self.station_supports.iter().all(Option::is_none){return Some(old);}
        if !foot_radius.is_finite()||foot_radius<=0.||!max_step_m.is_finite()||max_step_m<0.{return None;}
        Some(self.station_supports.iter().flatten().filter_map(|s|s.floor_below(dir,foot_radius,max_step_m)).fold(old,f64::max))
    }
    fn blocked_existing(&self,foot_body:DVec3)->bool{
        !foot_body.is_finite()
            ||foot_body.length_squared()<=0.
            ||self.buildings().any(|b|{
                let closed=b.model==door_state::NATIVE_DOOR_CABIN&&self.native_doors.as_ref()
                    .is_some_and(|s|s.world().seed==b.id.seed&&s.is_closed(NativeDoorKey::Cabin(b.id)));
                b.blocked_with_doors(foot_body,closed)
            })
            ||self.homebase.as_ref().is_some_and(|h|{
                let doors=self.native_doors.as_ref().filter(|s|self.normal_homebase&&s.world().seed==h.seed);
                (!self.normal_homebase||h.contains_normal_body_envelope(foot_body))
                    &&h.blocked_with_doors(foot_body,doors.is_some_and(|s|s.is_closed(NativeDoorKey::BaseFront)),
                        doors.is_some_and(|s|s.is_closed(NativeDoorKey::BaseBedroom)))
            })
    }
    pub fn blocked(&self,foot_body:DVec3)->bool{
        self.blocked_existing(foot_body)||self.station_blocks_body(foot_body,BODY_HEIGHT)
    }
    pub(crate) fn station_blocks_body(&self,foot:DVec3,height_m:f64)->bool{
// V2_DETAIL_SUPPORT_BEGIN
        if self.details_block_foot(foot,foot,height_m,0.){return true;}
// V2_DETAIL_SUPPORT_END
// E290_SUPPORT_EXTENSION_BEGIN
        if self.arid_blocks_foot(foot,foot,height_m){return true;}
// E290_SUPPORT_EXTENSION_END
        self.station_supports.iter().flatten().any(|s|s.blocks_sweep(foot,foot,BODY_RADIUS,height_m,0.))
    }
    /// Preserve the existing endpoint cabin/base checks and standing
    /// authored envelope. For a selected paid station alone, also check
    /// the actual body height and exact segment from previous accepted
    /// foot to candidate foot. Grounded caller supplies its real step cap;
    /// airborne movement always passes zero. No extra terrain queries.
    pub(crate) fn movement_blocked(&self,from:DVec3,to:DVec3,height_m:f64,max_step_m:f64)->bool{
// V2_DETAIL_SUPPORT_BEGIN
        if self.details_block_foot(from,to,height_m,max_step_m){return true;}
// V2_DETAIL_SUPPORT_END
// E290_SUPPORT_EXTENSION_BEGIN
        if self.arid_blocks_foot(from,to,height_m){return true;}
// E290_SUPPORT_EXTENSION_END
        self.blocked_existing(to)||self.station_supports.iter().flatten()
            .any(|s|s.blocks_sweep(from,to,BODY_RADIUS,height_m,max_step_m))
            // The one selected normal Solo door state supplies the complete
            // actual body movement sweep; all older fixed-open routes keep
            // their existing endpoint behavior.
            ||self.native_doors.is_some()&&self.native_door_groups().any(|g|
                g.blocks_movement(from,to,height_m,BODY_RADIUS,max_step_m))
    }
    pub fn walkable_ground(&self, terrain: &ForestTerrain, dir: DVec3) -> Option<DVec3> {
        let dir = dir.try_normalize()?;
        if terrain.sample(dir)?.water != WaterKind::Dry {
            return None;
        }
        let foot = dir * self.support_radius(terrain, dir)?;
        (!self.blocked(foot)).then_some(foot)
    }
}
// E290_SUPPORT_EXTENSION_BEGIN
#[cfg(test)]
mod arid_support_tests{
    use super::*;
    #[test]
    fn original_arch_two_piers_and_crown_preserve_the_real_opening(){
        let frame=BuildingFrame{origin:DVec3::Y*2000.,up:DVec3::Y,right:DVec3::X,back:DVec3::Z};
        let arch=AridRockSupport{frame,scale:f64::from(0.9_f32)};
        let sweep=|x,h|arch.blocks_foot(frame.to_body(DVec3::new(x,0.,-2.)),frame.to_body(DVec3::new(x,0.,2.)),h);
        assert!(sweep(-1.25,0.65)&&sweep(1.25,0.65)); // actual two piers
        assert!(!sweep(0.,0.65)); // crouched physical opening
        assert!(sweep(0.,1.74)); // crown genuinely blocks upright head
        let body=|x|VehicleContactBox{center:frame.to_body(DVec3::new(x,0.6,0.)),axes:[DVec3::X,DVec3::Y,DVec3::Z],half:DVec3::splat(0.22)};
        assert_eq!(arch.vehicle_box(body(0.),512).status,VehicleContactStatus::Clear);
        assert_eq!(arch.vehicle_box(body(1.25),512).status,VehicleContactStatus::Blocked);
    }
}
// E290_SUPPORT_EXTENSION_END
#[cfg(test)]
mod tests {
    #[test]
    fn original_cabin_fill_bounds_use_actual_wall_axis_and_never_ancillary_buildings(){
        let mut count=0;
        for data in super::CABIN_DATA {
            let answer=super::authored_cabin_fill_bounds(data);
            let hearth=data.targets.iter().find(|(name,_)|*name=="Kaminplatz");
            if let Some((_,target))=hearth {
                let a=answer.expect("original cabin actual interior core");count+=1;
                assert!(f64::from(target[0])>a[0]&&f64::from(target[0])<a[1]);
                assert!(f64::from(target[2])>a[4]&&f64::from(target[2])<a[5]);
                if data.model.ends_with("huette_weber"){
                    assert!((a[0]-(-3.05)).abs()<1e-5&&(a[1]-3.05).abs()<1e-5);
                    assert!((a[4]-(-2.05)).abs()<1e-5&&(a[5]-2.05).abs()<1e-5);
                }
            }else{assert!(answer.is_none());}
        }
        assert_eq!(count,6);
    }
    use super::*;
    use crate::{
        layout::{ForestLayout, ForestLayoutSettings},
        preview_world_placements::place_village,
    };
    #[test]
    fn actual_global_support_and_entry_routes() {
        let mut count = 0;
        let mut failures = Vec::new();
        let mut max_step: f64 = 0.;
        for seed in [42, 95, 237] {
            let terrain = ForestTerrain::new(seed, 2000.).unwrap();
            let layout = ForestLayout::new(&terrain, ForestLayoutSettings::default()).unwrap();
            for anchor in layout.villages() {
                let v = place_village(&layout, &terrain, anchor.id).unwrap();
                assert_eq!(v.homes, 3);
                assert!(v.outbuilding);
                let mut world = WorldSupport::default();
                world.load_for_layout(&terrain, &layout, &v).unwrap();
                let stable = world
                    .village(anchor.id)
                    .unwrap()
                    .iter()
                    .map(|b| (b.id, b.frame, b.approach.clone()))
                    .collect::<Vec<_>>();
                if anchor.is_homebase {
                    let mut malformed = v.clone();
                    malformed.buildings[0].road = crate::layout::RoadId(u64::MAX);
                    assert!(
                        world
                            .load_for_layout(&terrain, &layout, &malformed)
                            .is_err()
                    );
                    malformed = v.clone();
                    malformed.buildings[0].ground_position = DVec3::splat(f64::NAN);
                    assert!(
                        world
                            .load_for_layout(&terrain, &layout, &malformed)
                            .is_err()
                    );
                    let mut foreign_settings = terrain.settings();
                    foreign_settings.moisture_wavelength_m *= 1.1;
                    let foreign =
                        ForestTerrain::with_settings(seed, 2000., foreign_settings).unwrap();
                    assert!(world.load_for_layout(&foreign, &layout, &v).is_err());
                    assert_eq!(
                        world
                            .village(anchor.id)
                            .unwrap()
                            .iter()
                            .map(|b| (b.id, b.frame, b.approach.clone()))
                            .collect::<Vec<_>>(),
                        stable
                    );
                }
                // Every actual authored entry joins its own persistent road ID,
                // even at a junction where multiple capsules overlap.
                for b in &v.buildings {
                    let q = *b.entry_directions.last().unwrap();
                    let road = layout.road_proximity(b.road, q).unwrap();
                    assert!(road.centerline_distance_m <= road.half_width_m + 0.02);
                }
                for b in world.buildings() {
                    count += 1;
                    assert!((b.frame.right.cross(b.frame.up) - b.frame.back).length() < 1e-10);
                    let p = DVec3::new(1.2, 0.3, -1.7);
                    assert!(b.frame.to_local(b.frame.to_body(p)).distance(p) < 1e-10);
                    assert!(b.door_openings().count() > 0);
                    let wall = b
                        .data
                        .boxes
                        .iter()
                        .find(|w| w.name.starts_with("Wand"))
                        .unwrap();
                    let w = bounds(wall);
                    let foot =
                        b.frame
                            .to_body(DVec3::new((w[0] + w[1]) * 0.5, w[2], (w[4] + w[5]) * 0.5));
                    assert!(b.blocked(foot));
                    for support in b.data.boxes.iter().filter(|b| is_support(b)) {
                        let a = bounds(support);
                        for x in [a[0], (a[0] + a[1]) * 0.5, a[1]] {
                            for z in [a[4], (a[4] + a[5]) * 0.5, a[5]] {
                                let d = b.frame.to_body(DVec3::new(x, a[3], z)).normalize();
                                let r = b.support_radius(d).unwrap();
                                assert!(
                                    r >= terrain.ground_radius_m(d).unwrap() - 1e-6,
                                    "floor below ground {}",
                                    b.model
                                );
                            }
                        }
                    }
                    let last = *b.route.last().unwrap();
                    assert!(
                        world.walkable_ground(&terrain, last).is_some(),
                        "interior {}",
                        b.model
                    );
                    // Validate stable road→entry and interior by sampling the
                    // route densely enough to catch door leaf/frame clipping.
                    for pair in b.route.windows(2) {
                        let n = (pair[0].distance(pair[1]) * 2000. / 0.05).ceil().max(1.) as usize;
                        let mut prev: Option<f64> = None;
                        for i in 0..=n {
                            let d = pair[0].lerp(pair[1], i as f64 / n as f64).normalize();
                            let Some(foot) = world.walkable_ground(&terrain, d) else {
                                failures.push((
                                    seed,
                                    b.id,
                                    b.model,
                                    "blocked",
                                    b.frame.to_local(d * terrain.ground_radius_m(d).unwrap()),
                                ));
                                break;
                            };
                            if let Some(old) = prev {
                                let step: f64 = (foot.length() - old).abs();
                                max_step = max_step.max(step);
                                // The actual spherical player uses 0.25m steps.
                                if step > 0.25 + 1e-8 {
                                    failures.push((
                                        seed,
                                        b.id,
                                        b.model,
                                        "step",
                                        b.frame.to_local(foot),
                                    ));
                                    break;
                                }
                            }
                            prev = Some(foot.length());
                        }
                    }
                }
                assert!(world.unload(anchor.id));
                assert_eq!(world.buildings().count(), 0);
                world.load_for_layout(&terrain, &layout, &v).unwrap();
                assert_eq!(
                    world
                        .village(anchor.id)
                        .unwrap()
                        .iter()
                        .map(|b| (b.id, b.frame, b.approach.clone()))
                        .collect::<Vec<_>>(),
                    stable
                );
            }
        }
        println!("WORLD_SUPPORT placements={count} max_step={max_step:.6} failures={failures:?}");
        assert!(failures.is_empty());
    }
}
