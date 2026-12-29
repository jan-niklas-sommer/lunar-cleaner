//! Read-only vehicle envelope against selected original Homebase/station.
//! No terrain sample, new body, separate collider state or paid-stage owner.
use super::{BuildingFrame,DoorData,HOMEBASE_MODEL_PATH,NORMAL_HOMEBASE_MODEL_FNV64,NativeDoorKey};
use super::global_homebase::native_base_door_sources;
use bevy::math::{DVec3,Vec3};
#[path="triangle_surface_collision.rs"]
mod surface;
use surface::{Geometry,OrientedBox,SurfaceSweepStatus,Triangle};

// Neutral model/body metric OBB DTO. It deliberately does not depend on the
// native Fleet/tree modules or require another declaration in CPU examples.
#[derive(Clone,Copy,Debug)]
pub(crate) struct VehicleContactBox {pub center:DVec3,pub axes:[DVec3;3],pub half:DVec3}
impl VehicleContactBox {
    pub(crate) fn valid(self)->bool{
        let [x,y,z]=self.axes;
        self.center.is_finite()&&self.half.is_finite()&&self.half.min_element()>0.&&self.half.max_element()<=128.
            &&self.axes.iter().all(|v|v.is_finite()&&(v.length_squared()-1.).abs()<=1e-8)
            &&x.dot(y).abs()<=1e-8&&x.dot(z).abs()<=1e-8&&y.dot(z).abs()<=1e-8
    }
    pub(super) fn model(self,frame:BuildingFrame)->Option<Self>{
        if !self.valid()||!frame.origin.is_finite(){return None;}
        let project=|v:DVec3|DVec3::new(v.dot(frame.right),v.dot(frame.up),v.dot(frame.back));
        let local=Self{center:frame.to_local(self.center),axes:self.axes.map(project),half:self.half};
        // Both actual orthonormal frames are required, not one guessed yaw.
        let f=Self{center:frame.origin,axes:[frame.right,frame.up,frame.back],half:DVec3::ONE};
        (f.valid()&&local.valid()).then_some(local)
    }
    fn bounds(self)->(DVec3,DVec3){
        let e=self.axes[0].abs()*self.half.x+self.axes[1].abs()*self.half.y+self.axes[2].abs()*self.half.z;
        (self.center-e,self.center+e)
    }
    fn separated_aabb(self,min:DVec3,max:DVec3)->bool{
        let (lo,hi)=self.bounds();
        (lo-max).max_element()>SAT_EPS||(min-hi).max_element()>SAT_EPS
    }
}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) enum VehicleContactStatus {Clear,Blocked,Unavailable,Invalid,BudgetExceeded}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) struct VehicleContactRead {
    pub status:VehicleContactStatus,pub visited_nodes:usize,pub tested_triangles:usize,pub interval_tests:usize,
}
impl VehicleContactRead {
    pub(super) fn new(status:VehicleContactStatus)->Self{Self{status,visited_nodes:0,tested_triangles:0,interval_tests:0}}
    pub(super) fn remaining(self,initial:[usize;3])->[usize;3]{[
        initial[0].saturating_sub(self.visited_nodes),initial[1].saturating_sub(self.tested_triangles),
        initial[2].saturating_sub(self.interval_tests)]}
    pub(super) fn add(&mut self,other:Self){
        self.visited_nodes=self.visited_nodes.saturating_add(other.visited_nodes);
        self.tested_triangles=self.tested_triangles.saturating_add(other.tested_triangles);
        self.interval_tests=self.interval_tests.saturating_add(other.interval_tests);
        if self.status==VehicleContactStatus::Clear{self.status=other.status;}
    }
}
const SAT_EPS:f64=0.00001; // numeric, not a fictional structural thickness

/// Exact convex occupied solid in one original model frame. A section at
/// either authored z-end is [-x,+x] by [bottom,top]. Its actual two sloped
/// planes are affine, so the resulting eight-corner convex body is exact
/// for the already validated COL cuboid/wedge. Containment also blocks.
/// No AABB standing in for a slope/open bay and no foot-step exception.
pub(super) fn wedge_box(query:VehicleContactBox,min:DVec3,max:DVec3,bottom:[f64;2],top:[f64;2],remaining:usize)->VehicleContactRead{
    use VehicleContactStatus as S;
    if !query.valid()||!min.is_finite()||!max.is_finite()||!min.cmplt(max).all()
        ||!bottom.into_iter().chain(top).all(f64::is_finite)||bottom[0]>=top[0]||bottom[1]>=top[1]
        ||(min.y-bottom[0].min(bottom[1])).abs()>1e-7||(max.y-top[0].max(top[1])).abs()>1e-7{
        return VehicleContactRead::new(S::Invalid);
    }
    let mut read=VehicleContactRead::new(S::Clear);
    if remaining==0{read.status=S::BudgetExceeded;return read;}
    read.interval_tests=1; // cheap actual convex AABB rejection is bounded too
    if query.separated_aabb(min,max){return read;}
    let points=[DVec3::new(min.x,bottom[0],min.z),DVec3::new(max.x,bottom[0],min.z),
        DVec3::new(min.x,top[0],min.z),DVec3::new(max.x,top[0],min.z),
        DVec3::new(min.x,bottom[1],max.z),DVec3::new(max.x,bottom[1],max.z),
        DVec3::new(min.x,top[1],max.z),DVec3::new(max.x,top[1],max.z)];
    let dz=max.z-min.z;let db=bottom[1]-bottom[0];let dt=top[1]-top[0];
    // All unique face/edge directions of the exact convex prism. Including
    // both surfaces handles nonparallel ramp thickness too. Convex SAT
    // needs both face sets and all independent edge cross products.
    let edges=[DVec3::X,DVec3::Y,DVec3::new(0.,db,dz),DVec3::new(0.,dt,dz)];
    let faces=[DVec3::X,DVec3::Z,DVec3::new(0.,dz,-db),DVec3::new(0.,dz,-dt)];
    let mut axes=[DVec3::ZERO;19];axes[..3].copy_from_slice(&query.axes);axes[3..7].copy_from_slice(&faces);
    for (i,a) in query.axes.into_iter().enumerate(){for (j,e) in edges.into_iter().enumerate(){axes[7+i*4+j]=a.cross(e);}}
    for axis in axes{
        if read.interval_tests>=remaining{read.status=S::BudgetExceeded;return read;}
        read.interval_tests+=1;
        let magnitude=axis.length();if !magnitude.is_finite(){read.status=S::Invalid;return read;}
        // A degenerate/dependent axis carries no separating information;
        // skipping a near-zero one is conservative, not a false clear.
        if magnitude<=1e-12{continue;}
        let n=axis/magnitude;
        let radius=query.half.x*n.dot(query.axes[0]).abs()+query.half.y*n.dot(query.axes[1]).abs()+query.half.z*n.dot(query.axes[2]).abs();
        let mut lo=f64::INFINITY;let mut hi=f64::NEG_INFINITY;
        for p in points {let v=(p-query.center).dot(n);lo=lo.min(v);hi=hi.max(v);}
        if !radius.is_finite()||!lo.is_finite()||!hi.is_finite(){read.status=S::Invalid;return read;}
        if lo>radius+SAT_EPS||hi< -radius-SAT_EPS{return read;}
    }
    // Hull already encloses the swept physical parts. Tangency within the
    // numeric tolerance is a conservative block. A future real vehicle
    // floor-contact owner may separately validate its own support; today's
    // terrain-only Fleet cannot claim an elevated ramp as its riding surface.
    read.status=S::Blocked;read
}

// Exact structural original GLB headers: Ground(41), Dach(13), seven doors
// (28), Weltkugel + Achse(5). This inventory is not a collider override.
// Hidden COL_Lavatopf is separately verified as one closed 24v/36i box.
pub(crate) const BASE_SURFACE_PRIMITIVES:usize=87;
pub(crate) const BASE_SURFACE_VERTICES:usize=207_031;
pub(crate) const BASE_SURFACE_TRIANGLES:usize=196_232;
// Actual Mesh5, Mesh6 and Mesh156, four primitives of each original hinge:
// 3,576 indices per door. All other measured source triangles stay static.
pub(crate) const BASE_DOOR_SURFACE_TRIANGLES:usize=1_192;
pub(crate) const BASE_STATIC_SURFACE_TRIANGLES:usize=BASE_SURFACE_TRIANGLES-3*BASE_DOOR_SURFACE_TRIANGLES;
const POT_MIN:DVec3=DVec3::new(3.8599999,2.79999995,-6.80000019);
const POT_MAX:DVec3=DVec3::new(5.03999996,3.75,-5.65999985);
fn rotate_y(v:DVec3,angle:f64)->DVec3{
    let (sin,cos)=angle.sin_cos();DVec3::new(cos*v.x+sin*v.z,v.y,-sin*v.x+cos*v.z)
}
/// Actual immutable OPEN original leaf vertices. The same geometry is
/// reused in either pose by transforming the moving vehicle query, never
/// by rebuilding or leaving open-pose triangles in the static aggregate.
struct BaseDoorSurface{
    geometry:Geometry,hinge:DVec3,closed_delta_rad:f64,sweep_min:DVec3,sweep_max:DVec3,
}
impl BaseDoorSurface{
    fn model_query(&self,q:VehicleContactBox,closed:bool)->Option<VehicleContactBox>{
        if !q.valid(){return None;}
        if !closed{return Some(q);}
        // Open triangles were measured in authored Base model coordinates;
        // rotate the ACTUAL current chassis center and axes by the inverse
        // physical hinge delta, exactly once. Half extents stay unchanged.
        let inverse=-self.closed_delta_rad;
        let model=VehicleContactBox{center:self.hinge+rotate_y(q.center-self.hinge,inverse),
            axes:q.axes.map(|a|rotate_y(a,inverse)),half:q.half};
        model.valid().then_some(model)
    }
}
/// Exact conservative continuous AABB of the original source vertices
/// around the actual hinge, from authored open to closed. x/z extrema for
/// each vertex occur at quarter-turn critical angles or interval endpoints.
/// Used only as broad exterior/parked-occupancy rejection, never as the
/// actual moving door collider.
fn door_sweep_bounds(triangles:&[[Vec3;3]],hinge:DVec3,delta:f64)->Option<(DVec3,DVec3)>{
    if !hinge.is_finite()||!delta.is_finite()||delta.abs()>std::f64::consts::PI{return None;}
    let (start,end)=(delta.min(0.),delta.max(0.));
    let mut low=DVec3::splat(f64::INFINITY);let mut high=DVec3::splat(f64::NEG_INFINITY);
    for p in triangles.iter().flatten(){
        if !p.is_finite()||p.abs().max_element()>100.{return None;}
        let v=p.as_dvec3()-hinge;
        let mut include=|a:f64|{
            let point=hinge+rotate_y(v,a);low=low.min(point);high=high.max(point);
        };
        include(start);include(end);
        let phase=v.z.atan2(v.x);
        for k in -4..=4{
            let critical=phase+f64::from(k)*std::f64::consts::FRAC_PI_2;
            if critical>=start&&critical<=end{include(critical);}
        }
    }
    (low.is_finite()&&high.is_finite()&&low.cmplt(high).all()).then_some((low,high))
}
/// Independent actual source check: the existing DoorData records the real
/// original leaf POSITION extents (including handles). Reject a same-size
/// but swapped Front/Bedroom row or a wrong neutral transform before the
/// two immutable BVH constructors can classify it as a valid door.
fn door_source_extent(triangles:&[[Vec3;3]],data:&DoorData,hinge:DVec3)->bool{
    let open=f64::from(data.open_degrees).to_radians();
    let mut low=DVec3::splat(f64::INFINITY);let mut high=DVec3::splat(f64::NEG_INFINITY);
    for p in triangles.iter().flatten(){
        if !p.is_finite(){return false;}
        let local=rotate_y(p.as_dvec3()-hinge,-open);
        low=low.min(local);high=high.max(local);
    }
    let expected_low=DVec3::new(f64::from(data.leaf[0]),f64::from(data.leaf[2]),f64::from(data.depth[0]));
    let expected_high=DVec3::new(f64::from(data.leaf[1]),f64::from(data.leaf[3]),f64::from(data.depth[1]));
    low.is_finite()&&high.is_finite()&&low.cmplt(high).all()
        &&(low-expected_low).abs().max_element()<=0.015&&(high-expected_high).abs().max_element()<=0.015
}
fn original_geometry(triangles:Vec<[Vec3;3]>,zero:&mut usize)->Result<Geometry,String>{
    let mut actual=Vec::with_capacity(triangles.len());
    for p in triangles{
        if p.iter().any(|v|!v.is_finite()||v.abs().max_element()>100.){return Err("invalid original Base source vertex".into());}
        if let Some(t)=Triangle::new_surface(p){actual.push(t);}else{*zero+=1;}
    }
    if actual.is_empty(){return Err("actual Base structural surface absent".into());}
    Geometry::new(actual).ok_or("actual Base structural BVH absent".into())
}
fn surface_box(geometry:&Geometry,q:VehicleContactBox,remaining:[usize;3])->VehicleContactRead{
    use VehicleContactStatus as S;
    let read=geometry.box_surface(OrientedBox{center:q.center,axes:q.axes,half:q.half},remaining);
    let status=match read.status{SurfaceSweepStatus::Clear=>S::Clear,
        SurfaceSweepStatus::Contact|SurfaceSweepStatus::ConservativeBlocked=>S::Blocked,
        SurfaceSweepStatus::BudgetExceeded=>S::BudgetExceeded,SurfaceSweepStatus::Invalid=>S::Invalid};
    VehicleContactRead{status,visited_nodes:read.visited_nodes,tested_triangles:read.tested_triangles,interval_tests:read.interval_tests}
}
/// Immutable single original near-base structural mesh witness. Actual
/// loaded-source and visible-current native checks are required at creation
/// and every publication. The triangle aggregate is a surface, not an
/// invented closed volume. A cold placement must separately prove exterior;
/// later movement must enclose the actual prior collision-clear trajectory.
pub(crate) struct NormalBaseVehicleSurface {
    geometry:Geometry,doors:Option<[BaseDoorSurface;3]>,pot_min:DVec3,pot_max:DVec3,low:DVec3,high:DVec3,
    pub source_triangles:usize,pub zero_area_triangles:usize,
}
impl NormalBaseVehicleSurface {
    /// Call only from the actual original byte/path/instance verifier. Exact
    /// structural inventory and independently measured closed pot are required.
    /// Triangles are actual model-local imported transformed vertices, not
    /// generated proxies or merged bounding-box corners.
    pub(crate) fn from_verified_original(path:&str,fnv64:u64,primitives:usize,vertices:usize,
        triangles:Vec<[Vec3;3]>,pot_min:DVec3,pot_max:DVec3)->Result<Self,String>{
        if path!=HOMEBASE_MODEL_PATH||fnv64!=NORMAL_HOMEBASE_MODEL_FNV64||primitives!=BASE_SURFACE_PRIMITIVES
            ||vertices!=BASE_SURFACE_VERTICES||triangles.len()!=BASE_SURFACE_TRIANGLES
            ||!pot_min.is_finite()||!pot_max.is_finite()||!pot_min.cmplt(pot_max).all()
            ||pot_min.distance(POT_MIN)>0.002||pot_max.distance(POT_MAX)>0.002{return Err("foreign or incomplete original Base structural inventory".into());}
        let mut actual=Vec::with_capacity(triangles.len());let mut zero=0usize;
        for p in triangles{
            if p.iter().any(|v|!v.is_finite()||v.abs().max_element()>100.){return Err("invalid original Base source vertex".into());}
            // Same HD actual surface constructor: no legacy small-area
            // cutoff. Truly degenerate triangles render no occupied surface.
            if let Some(t)=Triangle::new_surface(p){actual.push(t);}else{zero+=1;}
        }
        if actual.is_empty(){return Err("actual Base structural surface absent".into());}
        let geometry=Geometry::new(actual).ok_or("actual Base structural BVH absent")?;
        let bounds=geometry.actual_bounds();let low=bounds.min.as_dvec3().min(pot_min);let high=bounds.max.as_dvec3().max(pot_max);
        if !low.is_finite()||!high.is_finite()||!low.cmplt(high).all(){return Err("invalid measured Base structural bounds".into());}
        Ok(Self{geometry,doors:None,pot_min,pot_max,low,high,source_triangles:BASE_SURFACE_TRIANGLES,zero_area_triangles:zero})
    }
    /// Actual original extractor must independently partition the measured
    /// Mesh5/6/156 rows and certify the unchanged complete original inventory.
    /// Input triangles are the loaded OPEN source in Base-model metres:
    /// static + three proven door sources, never authored proxy geometry.
    pub(crate) fn from_verified_original_partitioned(path:&str,fnv64:u64,primitives:usize,vertices:usize,
        static_triangles:Vec<[Vec3;3]>,door_triangles:[Vec<[Vec3;3]>;3],pot_min:DVec3,pot_max:DVec3)->Result<Self,String>{
        if path!=HOMEBASE_MODEL_PATH||fnv64!=NORMAL_HOMEBASE_MODEL_FNV64||primitives!=BASE_SURFACE_PRIMITIVES
            ||vertices!=BASE_SURFACE_VERTICES||static_triangles.len()!=BASE_STATIC_SURFACE_TRIANGLES
            ||door_triangles.iter().any(|v|v.len()!=BASE_DOOR_SURFACE_TRIANGLES)
            ||static_triangles.len()+door_triangles.iter().map(Vec::len).sum::<usize>()!=BASE_SURFACE_TRIANGLES
            ||!pot_min.is_finite()||!pot_max.is_finite()||!pot_min.cmplt(pot_max).all()
            ||pot_min.distance(POT_MIN)>0.002||pot_max.distance(POT_MAX)>0.002{
            return Err("foreign or incomplete partitioned original Base structural inventory".into());
        }
        let sources=native_base_door_sources();
        if sources.len()!=3||sources[0].name!="Haustuer_0"||sources[1].name!="Haustuer_1"||sources[2].name!="Schlafzimmertuer"{
            return Err("partitioned Base actual authored hinge order changed".into());
        }
        let mut zero=0usize;
        let geometry=original_geometry(static_triangles,&mut zero)?;
        let bounds=geometry.actual_bounds();
        let mut low=bounds.min.as_dvec3().min(pot_min);let mut high=bounds.max.as_dvec3().max(pot_max);
        let mut doors=Vec::with_capacity(3);
        for (triangles,data) in door_triangles.into_iter().zip(sources){
            let hinge=DVec3::from_array(data.hinge.map(f64::from));
            let closed_delta_rad=(f64::from(data.closed_degrees)-f64::from(data.open_degrees)).to_radians();
            if !door_source_extent(&triangles,data,hinge){return Err("actual Base door original local extents/hinge row differ".into());}
            let(sweep_min,sweep_max)=door_sweep_bounds(&triangles,hinge,closed_delta_rad)
                .ok_or("invalid actual original Base door continuous sweep bounds")?;
            let geometry=original_geometry(triangles,&mut zero)?;
            low=low.min(sweep_min);high=high.max(sweep_max);
            doors.push(BaseDoorSurface{geometry,hinge,closed_delta_rad,sweep_min,sweep_max});
        }
        let doors:[BaseDoorSurface;3]=doors.try_into().map_err(|_|"actual original Base door partition count changed")?;
        if !low.is_finite()||!high.is_finite()||!low.cmplt(high).all(){return Err("invalid partitioned Base actual structural bounds".into());}
        Ok(Self{geometry,doors:Some(doors),pot_min,pot_max,low,high,source_triangles:BASE_SURFACE_TRIANGLES,zero_area_triangles:zero})
    }
    pub(super) fn doors_partitioned(&self)->bool{self.doors.is_some()}
    /// Conservative parked actual OBB occupancy across a moving leaf's
    /// full real continuous sweep bound. If not separated, deny the action
    /// (not a movement collision). This avoids trapping a known chassis.
    pub(super) fn door_sweep_clear(&self,frame:BuildingFrame,query:VehicleContactBox,key:NativeDoorKey)->Option<bool>{
        let q=query.model(frame)?;let doors=self.doors.as_ref()?;
        let selected=match key{NativeDoorKey::BaseFront=>&doors[..2],NativeDoorKey::BaseBedroom=>&doors[2..],_=>return None};
        Some(selected.iter().all(|d|q.separated_aabb(d.sweep_min,d.sweep_max)))
    }
    pub(super) fn exterior(&self,frame:BuildingFrame,query:VehicleContactBox)->Option<bool>{
        Some(query.model(frame)?.separated_aabb(self.low,self.high))
    }
    pub(super) fn box_surface(&self,frame:BuildingFrame,query:VehicleContactBox,remaining:[usize;3])->VehicleContactRead{
        self.box_surface_with_doors(frame,query,remaining,[false,false])
    }
    pub(super) fn box_surface_with_doors(&self,frame:BuildingFrame,query:VehicleContactBox,
        remaining:[usize;3],closed:[bool;2])->VehicleContactRead{
        use VehicleContactStatus as S;
        // A historical aggregate physically contains the original OPEN
        // triangles. It must not pretend to support a different leaf pose.
        if self.doors.is_none()&&closed.into_iter().any(|c|c){return VehicleContactRead::new(S::Unavailable);}
        let Some(q)=query.model(frame)else{return VehicleContactRead::new(S::Invalid);};
        if remaining[2]==0{return VehicleContactRead::new(S::BudgetExceeded);}
        let mut out=VehicleContactRead::new(S::Clear);out.interval_tests=1;
        if q.separated_aabb(self.low,self.high){return out;}
        // Closed real authored pot catches fully contained hulls as well as
        // surface intersections; it is not the whole Base or a guessed box.
        out.add(wedge_box(q,self.pot_min,self.pot_max,[self.pot_min.y;2],[self.pot_max.y;2],out.remaining(remaining)[2]));
        if out.status!=S::Clear{return out;}
        out.add(surface_box(&self.geometry,q,out.remaining(remaining)));
        if out.status!=S::Clear{return out;}
        if let Some(doors)=&self.doors{
            for(i,d)in doors.iter().enumerate(){
                // Same actual frame budget across static geometry + pot +
                // three independent exact source door trees, then wings.
                let Some(model)=d.model_query(q,closed[if i<2{0}else{1}])else{
                    out.add(VehicleContactRead::new(S::Invalid));return out;
                };
                out.add(surface_box(&d.geometry,model,out.remaining(remaining)));
                if out.status!=S::Clear{return out;}
            }
        }
        out
    }
}

#[cfg(test)]
mod vehicle_contact_tests {
    use super::*;
    fn box_at(center:DVec3,half:DVec3)->VehicleContactBox{VehicleContactBox{center,half,axes:[DVec3::X,DVec3::Y,DVec3::Z]}}
    #[test]
    fn exact_ramp_not_aggregate_aabb_and_contains_hull(){
        let min=DVec3::new(-1.,0.,-2.);let max=DVec3::new(1.,2.,2.);
        let low_toe=box_at(DVec3::new(0.,1.4,-1.7),DVec3::splat(0.1));
        let inside=box_at(DVec3::new(0.,0.8,1.4),DVec3::splat(0.1));
        assert_eq!(wedge_box(low_toe,min,max,[0.,0.],[0.2,2.],64).status,VehicleContactStatus::Clear);
        assert_eq!(wedge_box(inside,min,max,[0.,0.],[0.2,2.],64).status,VehicleContactStatus::Blocked);
        assert_eq!(wedge_box(inside,min,max,[0.,0.],[0.2,2.],1).status,VehicleContactStatus::BudgetExceeded);
    }
    #[test]
    fn actual_roof_clear_below_and_oriented_thin_post(){
        let min=DVec3::new(-2.,3.,-4.);let max=DVec3::new(2.,3.2,4.);
        assert_eq!(wedge_box(box_at(DVec3::new(0.,1.5,0.),DVec3::ONE),min,max,[3.;2],[3.2;2],64).status,VehicleContactStatus::Clear);
        assert_eq!(wedge_box(box_at(DVec3::new(0.,3.1,0.),DVec3::splat(0.05)),min,max,[3.;2],[3.2;2],64).status,VehicleContactStatus::Blocked);
        let n=0.5_f64.sqrt();let angled=VehicleContactBox{center:DVec3::new(0.8,1.,0.8),axes:[DVec3::new(n,0.,n),DVec3::Y,DVec3::new(-n,0.,n)],half:DVec3::new(0.3,0.2,1.2)};
        let p0=DVec3::new(-0.1,0.,-0.1);let p1=DVec3::new(0.1,2.,0.1);
        assert_eq!(wedge_box(angled,p0,p1,[0.;2],[2.;2],64).status,VehicleContactStatus::Clear);
    }
}
