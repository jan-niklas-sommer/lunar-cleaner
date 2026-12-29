//! E277 one selected native Solo door state, using the existing exact
//! authored metre hinges/leaves and body support. No legacy AtomicU32,
//! independent scene map, save migration or local/remote command guessing.
use super::{BuildingFrame,DoorData,PlacementId,circle_rect};
use bevy::math::{DVec2,DVec3};
use std::collections::BTreeSet;

const MAX_CLOSED:usize=160;
const MAX_TURN_STEPS:usize=256;
const ROT_SPACE_M:f64=0.02;
const REACH_M:f64=2.15;
/// The only initially approved native village hinge for the visual binding:
/// all three original paired Frost headers have no door geometry. Other
/// authored models retain their previous fixed-open contract.
pub(super) const NATIVE_DOOR_CABIN:&str="villages/haeuser/huette_foerster";

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) struct NativeDoorWorld{pub seed:u64,pub epoch:u64,pub profile:u64}
impl NativeDoorWorld {pub(super) fn valid(self)->bool{self.epoch!=0&&self.profile!=0}}
#[derive(Clone,Copy,Debug,Eq,Ord,PartialEq,PartialOrd)]
pub(crate) enum NativeDoorKey{Cabin(PlacementId),BaseFront,BaseBedroom}
/// This single stable set lives exclusively in the actual WorldSupport.
/// Moved across same-world support rebuilds, reset to authored open on an
/// explicit new/restored lifetime. No separate renderer or legacy state.
pub(crate) struct NativeDoorState {
    world:NativeDoorWorld,revision:u64,closed:BTreeSet<NativeDoorKey>,
}
impl NativeDoorState{
    pub(super) fn new(world:NativeDoorWorld)->Option<Self>{
        world.valid().then(||Self{world,revision:0,closed:BTreeSet::new()})
    }
    pub(crate) fn world(&self)->NativeDoorWorld{self.world}
    pub(crate) fn revision(&self)->u64{self.revision}
    pub(crate) fn is_closed(&self,key:NativeDoorKey)->bool{self.closed.contains(&key)}
    pub(crate) fn closed_keys(&self)->impl Iterator<Item=NativeDoorKey>+'_ {self.closed.iter().copied()}
    pub(super) fn next(&self,key:NativeDoorKey)->Option<u64>{
        if !self.is_closed(key)&&self.closed.len()>=MAX_CLOSED{return None;}
        self.revision.checked_add(1)
    }
    pub(super) fn commit(&mut self,key:NativeDoorKey,revision:u64){
        // Prepared under the same exclusive support borrow. This cannot
        // reject after native original mesh publication.
        if !self.closed.remove(&key){self.closed.insert(key);}
        self.revision=revision;
    }
}
/// Real authored geometry and current world state, not permission to move
/// a GLB. The native caller must separately prove actual original hinge
/// visibility/identity, other occupied vehicle envelope and the action.
#[derive(Clone,Copy,Debug)]
pub(crate) struct NativeDoorGroup{
    pub world:NativeDoorWorld,pub revision:u64,pub key:NativeDoorKey,pub frame:BuildingFrame,
    pub model:&'static str,pub leaves:&'static [DoorData],pub closed:bool,
}
impl NativeDoorGroup {
    pub(crate) fn angle(&self,leaf:&DoorData)->f64{
        f64::from(if self.closed{leaf.closed_degrees}else{leaf.open_degrees})
    }
    pub(crate) fn target_angle(&self,leaf:&DoorData)->f64{
        f64::from(if self.closed{leaf.open_degrees}else{leaf.closed_degrees})
    }
    pub(super) fn same(self,other:Self)->bool{
        self.world==other.world&&self.revision==other.revision&&self.key==other.key&&self.frame==other.frame
            &&self.model==other.model&&std::ptr::eq(self.leaves,other.leaves)&&self.closed==other.closed
    }
    pub(super) fn pick_distance(self,foot:DVec3,eye:DVec3,forward:DVec3)->Option<f64>{
        let p=self.frame.to_local(foot);let eye_local=self.frame.to_local(eye);
        let forward=forward.try_normalize()?;
        if !p.is_finite()||!eye_local.is_finite()||!forward.is_finite(){return None;}
        let mut best=f64::INFINITY;
        for leaf in self.leaves{
            if !valid_leaf(leaf){return None;}
            let [x,y,z]=leaf.hinge.map(f64::from);
            if DVec2::new(p.x-x,p.z-z).length()>REACH_M+tip_radius(leaf)||p.y<y-1.0||p.y>y+2.7{continue;}
            let a=self.angle(leaf).to_radians();
            let middle=(f64::from(leaf.leaf[0])+f64::from(leaf.leaf[1]))*0.5;
            let depth=(f64::from(leaf.depth[0])+f64::from(leaf.depth[1]))*0.5;
            let h=y+(f64::from(leaf.leaf[2])+f64::from(leaf.leaf[3]))*0.5;
            let center=self.frame.to_body(DVec3::new(x+a.cos()*middle+a.sin()*depth,h,z-a.sin()*middle+a.cos()*depth));
            let offset=center-eye;let distance=offset.length();
            if !distance.is_finite()||distance<=0.01||distance>REACH_M||offset.dot(forward)<distance*0.20{continue;}
            best=best.min(distance);
        }best.is_finite().then_some(best)
    }
    /// Conservative complete swept leaf during atomic open/close. Actual
    /// accepted body, not terrain projection or a guessed camera capsule.
    pub(crate) fn blocks_toggle_body(self,foot:DVec3,height_m:f64,radius_m:f64)->bool{
        if !valid_body(height_m,radius_m)||!foot.is_finite(){return true;}
        let q=self.frame.to_local(foot);
        if !q.is_finite()||self.leaves.is_empty(){return true;}
        self.leaves.iter().any(|d|turn_blocked(d,q,height_m,radius_m))
    }
    pub(super) fn blocks_movement(self,from:DVec3,to:DVec3,height:f64,radius:f64,step:f64)->bool{
        let a=self.frame.to_local(from);let b=self.frame.to_local(to);
        self.leaves.iter().any(|d|move_blocked(d,self.angle(d),a,b,height,radius,step))
    }
}
fn valid_body(height:f64,radius:f64)->bool{
    height.is_finite()&&(0.5..=3.).contains(&height)&&radius.is_finite()&&(0.15..=0.60).contains(&radius)
}
fn valid_leaf(d:&DoorData)->bool{
    d.hinge.iter().chain(d.leaf.iter()).chain(d.depth.iter()).all(|v|v.is_finite())
        &&d.open_degrees.is_finite()&&d.closed_degrees.is_finite()
        &&d.leaf[0]<d.leaf[1]&&d.leaf[2]<d.leaf[3]&&d.depth[0]<d.depth[1]
        &&(d.open_degrees-d.closed_degrees).abs()<=180.&&tip_radius(d)<=3.
}
fn tip_radius(d:&DoorData)->f64{
    f64::from(d.leaf[0].abs().max(d.leaf[1].abs())).hypot(f64::from(d.depth[0].abs().max(d.depth[1].abs())))
}
/// Shared existing exact circle-vs-rotated original leaf rectangle. Legacy
/// callers retain their original height/radius/step and authored open angle.
pub(super) fn blocks_angle(d:&DoorData,p:DVec2,foot:f64,angle:f64,height:f64,radius:f64,step:f64,vertical_margin:f64)->bool{
    let h0=f64::from(d.hinge[1]+d.leaf[2]);
    let h1=f64::from(d.hinge[1]+d.leaf[3]);
    if h0>=foot+height+vertical_margin||h1<=foot+step-vertical_margin{return false;}
    let p=p-DVec2::new(f64::from(d.hinge[0]),f64::from(d.hinge[2]));
    let (sin,cos)=angle.to_radians().sin_cos();
    let q=DVec2::new(cos*p.x-sin*p.y,sin*p.x+cos*p.y);
    circle_rect(q,f64::from(d.leaf[0]),f64::from(d.leaf[1]),f64::from(d.depth[0]),f64::from(d.depth[1]),radius)
}
fn turn_blocked(d:&DoorData,q:DVec3,height:f64,radius:f64)->bool{
    if !valid_leaf(d){return true;}
    let turn=f64::from(d.open_degrees-d.closed_degrees);
    let extent=turn.to_radians().abs()*tip_radius(d);
    let steps=(extent/ROT_SPACE_M).ceil().max(1.)as usize;
    if steps>MAX_TURN_STEPS{return true;}
    // Every unsampled corner along the entire angular sweep is at most
    // ROT_SPACE_M from a sampled leaf. Expanded circle covers the interval.
    (0..=steps).any(|i|blocks_angle(d,DVec2::new(q.x,q.z),q.y,
        f64::from(d.closed_degrees)+turn*i as f64/steps as f64,height,radius+ROT_SPACE_M,0.,0.))
}
fn point_segment_distance2(p:DVec2,a:DVec2,b:DVec2)->f64{
    let d=b-a;let n=d.length_squared();
    let t=if n>0.{((p-a).dot(d)/n).clamp(0.,1.)}else{0.};
    p.distance_squared(a+d*t)
}
fn segment_rect_distance2(a:DVec2,b:DVec2,lo:DVec2,hi:DVec2)->f64{
    let mut t0=0.0f64;let mut t1=1.0f64;let d=b-a;let mut hits=true;
    for axis in 0..2{
        if d[axis]==0.{
            if a[axis]<lo[axis]||a[axis]>hi[axis]{hits=false;break;}
        }else{
            let u=(lo[axis]-a[axis])/d[axis];let v=(hi[axis]-a[axis])/d[axis];
            t0=t0.max(u.min(v));t1=t1.min(u.max(v));
            if t0>t1{hits=false;break;}
        }
    }
    if hits{return 0.;}
    // For two disjoint planar segments their nearest points are captured
    // by an endpoint (including parallel edges). A rectangle adds its four
    // corners plus the two path endpoints. No padded invisible door wall.
    let mut best=a.distance_squared(a.clamp(lo,hi)).min(b.distance_squared(b.clamp(lo,hi)));
    for p in [lo,DVec2::new(lo.x,hi.y),hi,DVec2::new(hi.x,lo.y)]{
        best=best.min(point_segment_distance2(p,a,b));
    }best
}
fn move_blocked(d:&DoorData,angle:f64,a:DVec3,b:DVec3,height:f64,radius:f64,step:f64)->bool{
    if !a.is_finite()||!b.is_finite()||!valid_leaf(d)||!valid_body(height,radius)||!step.is_finite()||step<0.{return true;}
    let hinge=DVec2::new(f64::from(d.hinge[0]),f64::from(d.hinge[2]));
    let a2=DVec2::new(a.x,a.z);let b2=DVec2::new(b.x,b.z);
    let reach=tip_radius(d)+radius;
    if point_segment_distance2(hinge,a2,b2)>reach*reach{return false;}
    let h0=f64::from(d.hinge[1]+d.leaf[2]);let h1=f64::from(d.hinge[1]+d.leaf[3]);
    if h0>=a.y.max(b.y)+height||h1<=a.y.min(b.y)+step{return false;}
    // Clip the actual body path to the exact vertical overlap interval.
    // Then solve continuous rounded rectangle contact at fixed actual angle.
    // Unlike angular toggle preflight, movement needs no sample inflation.
    let dy=b.y-a.y;
    let (t0,t1)=if dy==0.{(0.,1.)}else{
        let enter=(h0-height-a.y)/dy;let exit=(h1-step-a.y)/dy;
        (enter.min(exit).max(0.),enter.max(exit).min(1.))
    };
    if t1<=t0{return false;}
    let (sin,cos)=angle.to_radians().sin_cos();
    let local=|v:DVec2|{let p=v-hinge;DVec2::new(cos*p.x-sin*p.y,sin*p.x+cos*p.y)};
    let start=local(a2.lerp(b2,t0));let end=local(a2.lerp(b2,t1));
    let lo=DVec2::new(f64::from(d.leaf[0]),f64::from(d.depth[0]));
    let hi=DVec2::new(f64::from(d.leaf[1]),f64::from(d.depth[1]));
    segment_rect_distance2(start,end,lo,hi)<radius*radius
}
/// Exclusive publication reserved after a current authored group choice and
/// a complete body sweep, while actual WorldSupport remains borrowed. Native
/// must publish only after its complete original scene/vehicle preflight.
pub(crate) struct PreparedNativeDoorToggle<'a>{state:&'a mut NativeDoorState,group:NativeDoorGroup,next:u64}
impl<'a> PreparedNativeDoorToggle<'a>{
    pub(super) fn new(state:&'a mut NativeDoorState,group:NativeDoorGroup,next:u64)->Self{Self{state,group,next}}
    pub(crate) fn group(&self)->NativeDoorGroup{self.group}
    pub(crate) fn publish(self){self.state.commit(self.group.key,self.next);}
}
