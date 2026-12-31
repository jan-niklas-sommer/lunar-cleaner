//! E267 real field-service access. This is the existing seeded dry home-road
//! service point, NOT a registered authored workshop/hangar or a new economy.
use super::*;
use crate::{layout::RoadId,global_supply::{ConsumerId,ServiceNeed,ServiceRequest},
    global_world_time::ConfirmedWorldFrame,replica::WorldIdentity,
    native_owner_trees::{BodyTreeBox,OwnerTreeFootRead,OwnerTreeVehicleSweep}};

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) enum FieldService {
    Ready, Unavailable, Loading, NoHomeRoad, Outside, Wet, Blocked, Airborne, Moving, NoPad, Full, Funds,
}
impl FieldService {
    pub(crate) fn label(self)->&'static str { match self {
        Self::Ready=>"Feldservice bereit", Self::Unavailable=>"Fahrzeuge nicht verfuegbar",
        Self::Loading=>"Serviceplatz wird geladen", Self::NoHomeRoad=>"Kein bestaetigter Basisweg",
        Self::Outside=>"Zur Basis zurueckkehren", Self::Wet=>"Nur auf trockenem Boden",
        Self::Blocked=>"Serviceplatz versperrt", Self::Airborne=>"Erst landen",
        Self::Moving=>"Erst anhalten", Self::NoPad=>"Kein freier Stellplatz fuer diese Klasse",
        Self::Full=>"Akku voll", Self::Funds=>"Guthaben reicht nicht",
    }}
}
/// A missing current HD proof is loading, not physical clearance or a
/// fabricated collision. Conservative actual hull/wood overlap is blocked.
pub(super) fn wood_service(result:OwnerTreeFootRead)->Result<(),FieldService>{
    match result {OwnerTreeFootRead::Clear=>Ok(()),
        OwnerTreeFootRead::Contact|OwnerTreeFootRead::ConservativeBlocked=>Err(FieldService::Blocked),
        OwnerTreeFootRead::Unavailable|OwnerTreeFootRead::Invalid|OwnerTreeFootRead::BudgetExceeded=>Err(FieldService::Loading)}
}
/// A real native authored-station capability requires loaded exact anchors,
/// actual collision/door/berth proof and authority. Not supplied by a road
/// radius or by the historical showcase model. No fabricated ready variant.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) enum AuthoredGarageAvailability { NoRegisteredStation }

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) enum TierAvailability { Owned, Buy, Predecessor, Funds, Unavailable }
#[derive(Clone,Copy,Debug)]
pub(crate) struct FleetTierRead {
    pub ownership:TierAvailability,
    pub battery_kwh:f64,
    pub capacity_kwh:f64,
    pub price:f64,
}
#[derive(Clone,Copy,Debug)]
pub(crate) struct FleetAvailability {
    pub field:FieldService,
    pub selected_pad:FieldService,
    pub authored:AuthoredGarageAvailability,
    pub tiers:[FleetTierRead;5],
    pub selected:usize,
    pub energy_free_players:bool,
    pub charge_available:bool,
    pub charge_reason:FieldService,
    pub balance:f64,
}

/// Outward-rounded resting mesh bounds (metres), measured from POSITION
/// accessor min/max transformed along the scene tree of every actual LOD of
/// the five authored `assets/models/waldflotte/{front,ufo}` model families.
/// x is right; negative GLB z is forward. Do not use heat width, wheel base
/// or bumper width as the wing span / UFO footprint. Re-measure on art swaps.
#[derive(Clone,Copy)]
struct Envelope { half_x:f64, front:f64, rear:f64, bottom:f64,top:f64 }
const ENVELOPES:[Envelope;5]=[
    Envelope{half_x:1.21,front:2.57,rear:2.55,bottom:-0.01,top:2.85},
    Envelope{half_x:5.50,front:3.54,rear:4.96,bottom:0.,top:3.07},
    Envelope{half_x:1.43,front:3.32,rear:3.10,bottom:-0.01,top:4.97},
    Envelope{half_x:2.64,front:3.94,rear:4.05,bottom:-0.39,top:4.41},
    Envelope{half_x:5.21,front:5.21,rear:5.21,bottom:0.,top:3.75},
];
/// An exact access endpoint from a real selected V2 NormalHomebasePlan.
/// No arbitrary service-position override and no new Station ownership.
#[derive(Clone,Copy)]
pub(super) struct SelectedStationAccess{
    pub(super) historical:(DVec3,DVec3),pub(super) home:DVec3,pub(super) heading:DVec3,
    road:crate::layout::RoadSegment,recipe:crate::terrain::SelectedPlanetRecipe,seed:u64,radius_bits:u64,
}
impl SelectedStationAccess{
    pub(super) fn verified(terrain:&crate::terrain::ForestTerrain,layout:&crate::layout::ForestLayout,
        plan:&crate::preview_world_support::NormalHomebasePlan,historical_home:DVec3,historical_heading:DVec3)->Result<Self,String>{
        let recipe=terrain.selected_planet_recipe().filter(|r|r.version()==global_save_adapter::planet_size::CURATED_PLANET_SIZE_PROFILE_VERSION)
            .ok_or("relocated station access requires an actual curated V2 terrain recipe")?;
        if !plan.matches_spawn(terrain,layout,historical_home)||layout.selected_planet_recipe()!=Some(recipe)
            ||!historical_heading.is_normalized()||historical_home.dot(historical_heading).abs()>1e-6{
            return Err("foreign curated station plan or frozen original spawn".into());
        }
        let point=*plan.access_ground().last().ok_or("verified curated station road access endpoint missing")?;
        let home=point.try_normalize().ok_or("invalid curated station road access endpoint")?;
        let road=*layout.road_by_id(plan.access_road()).ok_or("actual curated station access road missing")?;
        let sample=terrain.sample(home).ok_or("actual curated access terrain missing")?;
        if sample.water!=terrain::WaterKind::Dry||terrain.ground_position(home).is_none_or(|ground|ground.distance(point)>0.06)
            ||layout.road_proximity(road.id,home).is_none_or(|p|p.centerline_distance_m>p.half_width_m){
            return Err("curated station access endpoint is not actual dry connected road terrain".into());
        }
        // Use the canonical road's actual tangent, rather than the possibly
        // transverse access path toward the cabin, for bounded board-pad
        // trials along that very same road. No pad/clearance assumed here.
        let heading=selected_road_heading(road.start,road.end,home).ok_or("invalid actual curated access road heading")?;
        Ok(Self{historical:(historical_home,historical_heading),home,heading,road,recipe,seed:terrain.seed(),radius_bits:terrain.radius_m().to_bits()})
    }
    fn current_road(&self,world:&WorldView)->Option<RoadId>{
        if world.terrain.selected_planet_recipe()!=Some(self.recipe)||world.layout.selected_planet_recipe()!=Some(self.recipe)
            ||world.terrain.seed()!=self.seed||world.terrain.radius_m().to_bits()!=self.radius_bits
            ||!world.layout.matches_terrain(&world.terrain)||world.layout.road_by_id(self.road.id)!=Some(&self.road)
            ||world.layout.road_proximity(self.road.id,self.home).is_none_or(|p|p.centerline_distance_m>p.half_width_m){return None;}
        Some(self.road.id)
    }
}
fn selected_road_heading(start:DVec3,end:DVec3,home:DVec3)->Option<DVec3>{
    if !start.is_normalized()||!end.is_normalized()||!home.is_normalized(){return None;}
    let heading=start.cross(end).cross(home).try_normalize()?;
    (heading.is_normalized()&&home.dot(heading).abs()<=1e-6).then_some(heading)
}
const EDGE:f64=0.55; // existing foot/tree clearance, not extra vehicle physics
const STOP_EPS:f64=0.01;
/// Native decor owner must certify this actual local radius while Fleet is
/// attached, before setting WorldView.center. The global decor budget is
/// NOT an equivalent readiness certificate.
pub(crate) const FIELD_SERVICE_READY_RADIUS_M:f64=40.;
#[derive(Clone,Copy,Debug)]
pub(super) struct FieldPad {
    pub direction:DVec3,
    pub heading:DVec3,
    road:RoadId,
    seed:u64,
    tier:usize,
}

fn at(q:DVec3,h:DVec3,x:f64,z:f64)->DVec3 {
    step_dir(step_dir(q,h,z),h.cross(q),x)
}
fn field_point(world:&WorldView,q:DVec3,grade:f64)->Result<(),FieldService> {
    let t=world.terrain.sample(q).ok_or(FieldService::Blocked)?;
    if t.water!=terrain::WaterKind::Dry {return Err(FieldService::Wet);}
    if t.slope_radians().tan()>grade {return Err(FieldService::Blocked);}
    let foot=world.support.walkable_ground(&world.terrain,q).ok_or(FieldService::Blocked)?;
    // Field service is on real terrain; a raised floor/roof/ramp must not be
    // mislabeled as an authored serviced berth just because it is walkable.
    if (foot.length()-t.ground_radius_m).abs()>0.06{return Err(FieldService::Blocked);}
    Ok(())
}
fn footprint(world:&WorldView,q:DVec3,h:DVec3,i:usize,grade:f64,legacy_trees:bool)->Result<(),FieldService> {
    let e=ENVELOPES.get(i).ok_or(FieldService::NoPad)?;
    let right=h.cross(q);
    // Full tier-dependent rectangle against actual resident woody instances,
    // not the bumper clearance used for ordinary low-speed driving.
    if legacy_trees&&world.woody.iter().any(|tree| {
        let d=*tree-q;
        let x=d.dot(right)*world.terrain.radius_m();
        let z=d.dot(h)*world.terrain.radius_m();
        q.dot(*tree)>0. && x.abs()<e.half_x+EDGE && z>-e.rear-EDGE && z<e.front+EDGE
    }) {return Err(FieldService::Blocked);}
    // Bounded conservative support/obstruction sampling. This is not a
    // collision certificate for animated door sweeps, wings or entire GLB.
    // Reject water or raised/support-blocked points including both corners.
    for x in [-e.half_x,0.,e.half_x] {
        for z in [-e.rear,0.,e.front] {field_point(world,at(q,h,x,z),grade)?;}
    }
    Ok(())
}

// Conservative cylinder enclosing a physical sub-box of the original
// chassis in its actual mechanical pose. Radius is horizontal, not heat
// width; vertical half is separate. Include radial curvature of its corners.
fn body_cell(pose:drive::MechanicalPose,center:DVec3,half:DVec3,pad:f64)->Option<(DVec3,f64,f64)>{
    let point=pose.origin+pose.right*center.x+pose.up*center.y+pose.forward*center.z;
    let n=point.try_normalize()?;let mut horizontal=0_f64;let mut vertical=0_f64;
    for x in [-half.x,half.x]{for y in [-half.y,half.y]{for z in [-half.z,half.z]{
        let d=pose.right*x+pose.up*y+pose.forward*z;
        let radial=d.dot(n);horizontal=horizontal.max((d-n*radial).length());vertical=vertical.max(radial.abs());
    }}}
    let radius=point.length();let r=half.length()+pad;
    if radius<=r||!horizontal.is_finite()||!vertical.is_finite(){return None;}
    let curvature=r*r/(2.*(radius-r));
    Some((point,horizontal+pad+curvature,vertical+pad+curvature))
}
// Actual authored yaw and pitch pivot centres and enclosing radii from
// all six Unimog/Hovercraft GLB headers, shared with the existing paid body
// path. No heating swath dimensions enter either physical query.
fn moving_head_bounds(i:usize)->&'static [(f64,f64,f64)]{
    match i{2=>&[(3.27,1.15,1.52),(4.45,1.15,1.17)],
        HOVER=>&[(2.85,1.65,1.36),(3.97,1.65,1.33)],_=>&[]}
}
/// Actual all-LOD front-wheel POSITION extrema under the existing joints
/// full X spin and +/-0.42-rad steering. Unlike the historic resting bound,
/// these low pivot enclosures cover the original visible steered wheels.
fn steered_wheel_bounds(i:usize)->Option<(f64,f64,f64,DVec3)>{
    match i{
        0=>Some((0.93,0.48,1.42,DVec3::new(0.340,0.483,0.507))),
        2=>Some((1.22,0.70,1.55,DVec3::new(0.463,0.705,0.731))),
        _=>None,
    }
}
fn envelope_overlap(pose:drive::MechanicalPose,i:usize,pad:f64,blocked:&dyn Fn(DVec3,f64,f64)->bool)->bool{
    // A real turret can swing outside the resting hull, bound each actual
    // pivot independently to avoid an artificial body down to the road.
    for &(y,z,r)in moving_head_bounds(i){
        let point=pose.origin+pose.up*y+pose.forward*z;
        let d=r+pad+0.005;
        if !point.is_finite()||blocked(point,d,d){return true;}
    }
    let Some(e)=ENVELOPES.get(i)else{return true;};
    let center=DVec3::new(0.,(e.top+e.bottom)*0.5,(e.front-e.rear)*0.5);
    let half=DVec3::new(e.half_x,(e.top-e.bottom)*0.5,(e.front+e.rear)*0.5);
    let cell=|c,h|body_cell(pose,c,h,pad).is_none_or(|(q,r,y)|blocked(q,r,y));
    if !cell(center,half){return false;} // one cheap broad test for empty road
    // At most eighteen small conservative cylinders, only near an actual
    // paid obstacle. Preserve body length/wing span and height independently;
    // do not treat the heating swath as a collider. Ignore square corners
    // outside the actual circular saucer footprint.
    let tile=half/DVec3::new(3.,2.,3.);
    for ix in 0..3{for iy in 0..2{for iz in 0..3{
        let c=center+tile*DVec3::new(2.*ix as f64-2.,2.*iy as f64-1.,2.*iz as f64-2.);
        if i==UFO&&(c.x.abs()-tile.x).max(0.).hypot((c.z.abs()-tile.z).max(0.))>e.half_x {continue;}
        if cell(c,tile){return true;}
    }}}
    false
}
// Typed geometry only, for the explicit HD route. A swept box is an
// enclosure of the real measured GLB hull between two actual owner candidate
// mechanical poses. It is not a second interpolated movement or collider
// attached to the scene. The native tree reader tests real woody triangles.
fn swept_wood_box(from:drive::MechanicalPose,to:drive::MechanicalPose,
    local_center:DVec3,local_half:DVec3,art_pad:f64)->Result<BodyTreeBox,String>{
    let a=[from.right,from.up,from.forward];let b=[to.right,to.up,to.forward];
    let frame_valid=|origin:DVec3,axes:[DVec3;3]|{
        origin.is_finite()&&origin.length_squared()>0.&&(BodyTreeBox{center:origin,axes,half:DVec3::ONE}).valid()
            &&axes[0].cross(axes[1]).dot(axes[2])<=-1.+1e-8
    };
    if !frame_valid(from.origin,a)||!frame_valid(to.origin,b)||!local_center.is_finite()||!local_half.is_finite()
        ||local_half.min_element()<=0.||!art_pad.is_finite()||!(0. ..=2.).contains(&art_pad)
        ||from.origin.distance(to.origin)>8.{return Err("invalid or overlong actual mechanical hull substep".into());}
    let trace=a[0].dot(b[0])+a[1].dot(b[1])+a[2].dot(b[2]);
    let angle=((trace-1.)*0.5).clamp(-1.,1.).acos();
    // Normal Fleet integrates short substeps. Reject gross discontinuities
    // rather than asserting an arbitrary unobserved rotation is collision free.
    if !angle.is_finite()||angle>std::f64::consts::FRAC_PI_2{return Err("unproved actual mechanical hull rotation".into());}
    let (r0,r1)=(from.origin.length(),to.origin.length());
    let u=from.origin/r0;let v=to.origin/r1;
    let theta=u.cross(v).length().atan2(u.dot(v));
    // Enclose the continuous minor-arc radial transition between actual
    // owner samples and the shortest rigid orientation transition. The
    // endpoint corner hull alone omits the rotational sagitta; include that,
    // radial/angular chord deviation, and the known real art displacement.
    let curve=r0.max(r1)*theta*theta/8.+(r1-r0).abs()*(theta*0.5).sin()*0.5;
    let rotation=(local_center.abs()+local_half).length()*(1.-(angle*0.5).cos());
    let pad=curve+rotation+art_pad+0.03;
    if !pad.is_finite()||pad>8.{return Err("unproved mechanical hull sweep margin".into());}
    let in_a=|p:DVec3|{let d=p-from.origin;DVec3::new(d.dot(a[0]),d.dot(a[1]),d.dot(a[2]))};
    let mut lo=DVec3::splat(f64::INFINITY);let mut hi=DVec3::splat(f64::NEG_INFINITY);
    for x in [-local_half.x,local_half.x]{for y in [-local_half.y,local_half.y]{for z in [-local_half.z,local_half.z]{
        let c=local_center+DVec3::new(x,y,z);
        let old=c;let next=in_a(to.origin+b[0]*c.x+b[1]*c.y+b[2]*c.z);
        lo=lo.min(old).min(next);hi=hi.max(old).max(next);
    }}}
    let center=(lo+hi)*0.5;
    let result=BodyTreeBox{center:from.origin+a[0]*center.x+a[1]*center.y+a[2]*center.z,
        axes:a,half:(hi-lo)*0.5+DVec3::splat(pad)};
    result.valid().then_some(result).ok_or_else(||"invalid swept original vehicle enclosure".into())
}

/// Actual selected paid mechanical hull, copied once from the current real
/// terrain/frost pose for reverse collision checks. No independent vehicle.
#[derive(Clone,Copy)]
pub(crate) struct FleetBodyRead{pose:drive::MechanicalPose,tier:usize,pad:f64,hd_wood:bool,wheel_travel:f64}
fn vehicle_art_pad(i:usize,altitude:f64,clearance:f64)->f64{
    if i==PLANE&&altitude>clearance{let e=ENVELOPES[i];2.*e.half_x.hypot(e.top)*0.09_f64.sin()}
    else if i==UFO{0.22}else{0.}
}
impl FleetBodyRead{
    /// Geometry-only counterpart of the same selected original hull. Native
    /// must first validate the exact authenticated current V17 wire/profile
    /// and original model bank. This read never creates a Guest Fleet or
    /// grants movement, seat, heat, Garage or payment authority.
    pub(crate) fn from_confirmed_hd_wire(rig:crate::transport::FleetRigPose,profiles:&FleetProfiles)->Result<Self,String>{
        let i=rig.tier.index();let p=profiles.tiers.get(i).ok_or("actual remote original tier missing")?;
        let origin=DVec3::from_array(rig.origin_body);let forward=DVec3::from_array(rig.forward);let up=DVec3::from_array(rig.up);
        if rig.generation==0||crate::transport::FleetTier::from_profile_id(&p.id)!=Some(rig.tier)
            ||!origin.is_finite()||origin.length_squared()<=1.||!forward.is_normalized()||!up.is_normalized()
            ||forward.dot(up).abs()>1e-6||up.dot(origin.normalize())<=0.
            ||!rig.altitude_m.is_finite()||!(0. ..=profiles.road_suspension(i).map_or(p.max_altitude_m,|c|c.max_hop_m)).contains(&rig.altitude_m){
            return Err("invalid confirmed remote original mechanical basis".into());}
        let right=forward.cross(up).try_normalize().ok_or("actual remote chassis right basis missing")?;
        Ok(Self{pose:drive::MechanicalPose{origin,forward,up,right},tier:i,pad:0.03+if i==PLANE&&profiles.cessna_flight().is_some(){0.}else{vehicle_art_pad(i,rig.altitude_m,profiles.clearance_m)},hd_wood:true,wheel_travel:profiles.road_suspension(i).map_or(0.,|c|c.travel_m)})
    }

    /// Same actual stationary combined original hull and articulation bound
    /// already owned by FleetBodyRead. Door operations consume these exact
    /// body-space OBBs only; no pose, wallet, collision or drive mutation.
    pub(crate) fn native_door_boxes(&self)->Option<Vec<crate::preview_world_support::VehicleContactBox>>{
        use crate::preview_world_support::VehicleContactBox;
        if !self.pad.is_finite()||self.pad<0.{return None;}
        let axes=[self.pose.right,self.pose.up,self.pose.forward];
        let make=|c:DVec3,h:DVec3|->Option<VehicleContactBox>{
            let b=VehicleContactBox{center:self.pose.origin+axes[0]*c.x+axes[1]*c.y+axes[2]*c.z,
                axes,half:h+DVec3::splat(self.pad)};
            b.valid().then_some(b)
        };
        let e=ENVELOPES.get(self.tier)?;
        let mut boxes=vec![make(DVec3::new(0.,(e.top+e.bottom)*0.5,(e.front-e.rear)*0.5),
            DVec3::new(e.half_x,(e.top-e.bottom)*0.5,(e.front+e.rear)*0.5))?];
        for &(y,z,r) in moving_head_bounds(self.tier){boxes.push(make(DVec3::new(0.,y,z),DVec3::splat(r+0.005))?);}
        if let Some((x,y,z,half))=steered_wheel_bounds(self.tier){
            for side in [-1.,1.]{boxes.push(make(DVec3::new(side*x,y,z),half+DVec3::Y*self.wheel_travel)?);
                if self.wheel_travel>0.{boxes.push(make(DVec3::new(side*x,y,-z),half+DVec3::Y*self.wheel_travel)?);}}
        }
        Some(boxes)
    }


    /// Conservative swept radial foot capsule in the exact stationary
    /// mechanical vehicle basis. A local box is tighter at a door/side exit
    /// than the historic broad radial cylinders. Uses the same original hull
    /// + actual articulated/steered positions, not a second chassis model.
    pub(crate) fn blocks_hd_foot_sweep(&self,from:DVec3,to:DVec3,height_m:f64,radius_m:f64,curve_margin_m:f64)->bool{
        if !self.hd_wood||!height_m.is_finite()||!radius_m.is_finite()||radius_m<=0.||height_m<2.*radius_m
            ||!curve_margin_m.is_finite()||!(0. ..=0.002).contains(&curve_margin_m){return true;}
        let local=|v:DVec3|{let v=v-self.pose.origin;DVec3::new(v.dot(self.pose.right),v.dot(self.pose.up),v.dot(self.pose.forward))};
        let mut lo=DVec3::splat(f64::INFINITY);let mut hi=DVec3::splat(f64::NEG_INFINITY);
        for foot in [from,to]{
            let Some(up)=foot.try_normalize()else{return true;};
            for d in [radius_m,height_m-radius_m]{let p=local(foot+up*d);if !p.is_finite(){return true;}lo=lo.min(p);hi=hi.max(p);}
        }
        let inflate=DVec3::splat(radius_m+curve_margin_m+self.pad);lo-=inflate;hi+=inflate;
        let blocks=|center:DVec3,half:DVec3|lo.cmple(center+half).all()&&hi.cmpge(center-half).all();
        let Some(e)=ENVELOPES.get(self.tier)else{return true;};
        let c=DVec3::new(0.,(e.top+e.bottom)*0.5,(e.front-e.rear)*0.5);
        let h=DVec3::new(e.half_x,(e.top-e.bottom)*0.5,(e.front+e.rear)*0.5);
        if blocks(c,h){return true;}
        for &(y,z,r)in moving_head_bounds(self.tier){if blocks(DVec3::new(0.,y,z),DVec3::splat(r+0.005)){return true;}}
        if let Some((x,y,z,half))=steered_wheel_bounds(self.tier){for side in [-1.,1.]{
            if blocks(DVec3::new(side*x,y,z),half+DVec3::Y*self.wheel_travel)||self.wheel_travel>0.&&blocks(DVec3::new(side*x,y,-z),half+DVec3::Y*self.wheel_travel){return true;}
        }}
        false
    }
    pub(crate) fn blocks_body(&self,point:DVec3,r:f64,y:f64)->bool{
        let Some(q)=point.try_normalize()else{return true;};
        if !r.is_finite()||r<0.||!y.is_finite()||y<0.{return true;}
        let blocked=|center:DVec3,a:f64,h:f64|arc(center.normalize(),q)<=a+r&&(center.length()-point.length()).abs()<=h+y;
        if envelope_overlap(self.pose,self.tier,self.pad,&blocked){return true;}
        // Selected HD inverse foot/paid body includes the same actual low
        // steered wheel envelope. Old parked/paid ledger paths stay unchanged.
        if self.hd_wood{
            if let Some((x,y,z,half))=steered_wheel_bounds(self.tier){for side in [-1.,1.]{
                let touches=|z|body_cell(self.pose,DVec3::new(side*x,y,z),half+DVec3::Y*self.wheel_travel,self.pad).is_none_or(|(c,a,h)|blocked(c,a,h));
                    if touches(z)||self.wheel_travel>0.&&touches(-z){return true;}
            }}
        }
        false
    }
}
/// One local actual selected parked fleet demand. Private original battery
/// and pose cannot be substituted by a UI/guest or a later changed vehicle.
pub(crate) struct FleetStorageDemand{
    pub(super) world:WorldIdentity,pub(super) frame:ConfirmedWorldFrame,pub(super) tier:usize,
    pub(super) ground:DVec3,pub(super) heading:DVec3,pub(super) before:f64,pub(super) capacity:f64,
    request:ServiceRequest,
}
impl FleetStorageDemand{
    pub(crate) fn request(&self)->ServiceRequest{self.request}
    pub(crate) fn matches(&self,world:WorldIdentity,frame:ConfirmedWorldFrame)->bool{self.world==world&&self.frame==frame}
}
impl Fleet {
    // Maximum displacement from the exact original art offsets. Mechanical
    // pose remains unchanged; a visible wing or bobbing saucer cannot clip
    // a paid model merely because the angle/phase is cosmetic.
    fn art_collision_pad(&self,i:usize,altitude:f64)->f64{
        if self.arcade_aircraft(i){0.}else{vehicle_art_pad(i,altitude,self.profiles.clearance_m)}
    }
    /// One actual prospective mechanic substep/standstill from an explicit
    /// unified HD movement owner. No old tree probes or profile activation
    /// here. The original resting hull, articulated metal and actual art
    /// offsets are covered, not heat width or a fictitious bumper collider.
    pub(crate) fn wood_sweep(&self,world:&WorldView,frost:&FrostSurface,i:usize,
        from:(DVec3,DVec3,f64),to:(DVec3,DVec3,f64))->Result<OwnerTreeVehicleSweep,String>{
        let p=self.profiles.tiers.get(i).ok_or("unknown actual vehicle profile")?;
        let valid=|(q,h,a):(DVec3,DVec3,f64)|q.is_normalized()&&h.is_normalized()&&q.dot(h).abs()<=1e-8
            &&a.is_finite()&&(0. ..=self.profiles.road_suspension(i).map_or(p.max_altitude_m,|c|c.max_hop_m)).contains(&a)&&world.terrain.sample(q).is_some();
        if !self.unified||!valid(from)||!valid(to)||world.terrain.radius_m().to_bits()!=frost.radius_m().to_bits(){
            return Err("foreign or invalid actual selected vehicle hull".into());
        }
        let a=self.body_at(world,frost,i,from.0,from.1,from.2);
        let b=self.body_at(world,frost,i,to.0,to.1,to.2);
        let art_pad=self.art_collision_pad(i,from.2).max(self.art_collision_pad(i,to.2));
        Self::wood_between(i,a,b,art_pad,self.profiles.road_suspension(i).map_or(0.,|c|c.travel_m))
    }
    fn wood_between(i:usize,a:drive::MechanicalPose,b:drive::MechanicalPose,art_pad:f64,wheel_travel:f64)->Result<OwnerTreeVehicleSweep,String>{
        let e=*ENVELOPES.get(i).ok_or("unknown actual vehicle hull tier")?;
        let center=DVec3::new(0.,(e.top+e.bottom)*0.5,(e.front-e.rear)*0.5);
        let half=DVec3::new(e.half_x,(e.top-e.bottom)*0.5,(e.front+e.rear)*0.5);
        let broad=swept_wood_box(a,b,center,half+DVec3::Y*wheel_travel,art_pad)?;
        // Same conservative original shape partition as the existing paid
        // collision; subdivision tightens the rotation envelope without
        // introducing additional colliders or losing any resting mesh region.
        let tile=half/DVec3::new(3.,2.,3.);let mut body_cells=Vec::with_capacity(18);
        for ix in 0..3{for iy in 0..2{for iz in 0..3{
            let c=center+tile*DVec3::new(2.*ix as f64-2.,2.*iy as f64-1.,2.*iz as f64-2.);
            if i==UFO&&(c.x.abs()-tile.x).max(0.).hypot((c.z.abs()-tile.z).max(0.))>e.half_x{continue;}
            // Rear wheel jounce/droop lies inside these two outer lower
            // hull cells; keep the existing 18-cell/4-appendage work budget.
            let extra=if ix!=1&&iy==0&&iz==0{DVec3::Y*wheel_travel}else{DVec3::ZERO};
            body_cells.push(swept_wood_box(a,b,c,tile+extra,art_pad)?);
        }}}
        let mut appendages=Vec::with_capacity(4);
        for &(y,z,r)in moving_head_bounds(i){
            appendages.push(swept_wood_box(a,b,DVec3::new(0.,y,z),DVec3::splat(r),art_pad+0.005)?);
        }
        // Actual all-LOD front-wheel POSITION extrema under the existing
        // joints.rs full X spin and +/-0.42-rad steering. The measured wheel
        // envelope can extend beyond resting x (G 1.268m, Unimog 1.681m).
        // Cover only those two actual low wheel pivots, not fake wider roofs.
        if let Some((x,y,z,half))=steered_wheel_bounds(i){for side in [-1.,1.]{
            appendages.push(swept_wood_box(a,b,DVec3::new(side*x,y,z),half+DVec3::Y*wheel_travel,art_pad)?);
        }}
        // The actual Cessna/Hover propeller and UFO halo complete rotation
        // extents remain inside their original measured whole body boxes.
        OwnerTreeVehicleSweep::new(broad,body_cells,appendages)
    }
    /// One actual prospective selected HD candidate. The historical branch
    /// does not build/query any hull; only its own old collision path remains.
    pub(crate) fn wood_motion_status(&self,world:&WorldView,frost:&FrostSurface,offered:FleetWoodMode<'_>,i:usize,
        from:(DVec3,DVec3,f64),to:(DVec3,DVec3,f64))->OwnerTreeFootRead {
        match self.resolve_wood_mode(offered){
            FleetWoodMode::Legacy=>OwnerTreeFootRead::Clear,
            FleetWoodMode::Unavailable=>OwnerTreeFootRead::Unavailable,
            FleetWoodMode::Verified{read,..}=>{
                if !read.vehicle_ready(i){return OwnerTreeFootRead::Unavailable;}
                match self.wood_sweep(world,frost,i,from,to){
                    Ok(hull)=>read.sweep_hull(&hull),Err(_)=>OwnerTreeFootRead::Invalid,
                }
            },
        }
    }
    pub(crate) fn wood_pose_status(&self,world:&WorldView,frost:&FrostSurface,wood:FleetWoodMode<'_>,i:usize,
        pose:(DVec3,DVec3,f64))->OwnerTreeFootRead{self.wood_motion_status(world,frost,wood,i,pose,pose)}
    /// Only actual new pad placement/recall (or a future detached pose
    /// restore). The current V5 garage restore restores ownership/battery,
    /// not any chassis pose, so the first board already uses this gate.
    /// A surface-only original Base cannot prove a teleported hull is out
    /// of its solids from one intersecting-surface test alone. Normal warm
    /// stationary, reboard, charge and flight/motion keep the existing read.
    pub(crate) fn cold_wood_pose_status(&self,world:&WorldView,frost:&FrostSurface,offered:FleetWoodMode<'_>,i:usize,
        pose:(DVec3,DVec3,f64))->OwnerTreeFootRead{
        use OwnerTreeFootRead as R;
        match self.resolve_wood_mode(offered){
            FleetWoodMode::Legacy=>R::Clear,
            FleetWoodMode::Unavailable=>R::Unavailable,
            FleetWoodMode::Verified{read,..}=>{
                if !read.vehicle_ready(i){return R::Unavailable;}
                let Ok(hull)=self.wood_sweep(world,frost,i,pose,pose)else{return R::Invalid;};
                // First preserve actual readiness/collision/budget results.
                // A definite cold exterior failure after a clear read is an
                // unproved placement, not contact or perpetual loading.
                let result=read.sweep_hull(&hull);
                if result==R::Clear&&!read.cold_hull_ready(&hull){R::ConservativeBlocked}else{result}
            }
        }
    }
    pub(crate) fn selected_wood_pose_status(&self,world:&WorldView,frost:&FrostSurface,wood:FleetWoodMode<'_>)->OwnerTreeFootRead{
        let Some((i,q,h,a))=self.wood_pose_key()else{return OwnerTreeFootRead::Unavailable;};
        self.wood_pose_status(world,frost,wood,i,(q,h,a))
    }
    pub(super) fn paid_clear(&self,world:&WorldView,frost:&FrostSurface,paid:Option<&dyn FleetPaidRead>,i:usize,q:DVec3,h:DVec3,a:f64,pad:f64)->bool{
        let Some(paid)=paid.filter(|_|self.unified)else{return true;};
        if self.profiles.tiers.get(i).is_none(){return false;}
        if !q.is_normalized()||!h.is_normalized()||!a.is_finite()||a<0.{return false;}
        let pose=self.body_at(world,frost,i,q,h,a);
        let pad=pad+self.art_collision_pad(i,a);
        let blocked=|point,r,y|paid.blocks_body(point,r,y);
        if envelope_overlap(pose,i,pad,&blocked){return false;}
        if self.hd_wood_world.is_some(){
            if let Some((x,y,z,half))=steered_wheel_bounds(i){for side in [-1.,1.]{
                let travel=self.profiles.road_suspension(i).map_or(0.,|c|c.travel_m);
                let hits=|z|body_cell(pose,DVec3::new(side*x,y,z),half+DVec3::Y*travel,pad).is_none_or(|(c,r,y)|blocked(c,r,y));
                if hits(z)||travel>0.&&hits(-z){return false;}
            }}
        }
        true
    }
    /// A bounded sweep using the existing real chassis pose, not a second
    /// simulation. Half-sample spacing pads each interval to avoid tunnelling
    /// through a paid row during fast translation, turning or descent.
    pub(super) fn paid_sweep_clear(&self,world:&WorldView,frost:&FrostSurface,paid:Option<&dyn FleetPaidRead>,i:usize,
        from:(DVec3,DVec3,f64),to:(DVec3,DVec3,f64))->bool{
        if !self.unified||paid.is_none(){return true;}
        let e=ENVELOPES[i];let hull=e.half_x.hypot(e.front.max(e.rear)).hypot(e.top-e.bottom);
        let travel=arc(from.0,to.0)+(from.2-to.2).abs()+from.1.angle_between(to.1).abs()*hull;
        if !travel.is_finite(){return false;}
        let count=(travel/0.30).ceil().max(1.);
        if count>48.{return false;} // fail closed; no unbounded substep loop
        let pad=travel/(count*2.)+0.03;
        for j in 0..count as usize{
            let t=(j as f64+0.5)/count;
            let Some(q)=from.0.lerp(to.0,t).try_normalize()else{return false;};
            let h=tangent(from.1.lerp(to.1,t),q);
            let a=from.2+(to.2-from.2)*t;
            if !self.paid_clear(world,frost,paid,i,q,h,a,pad){return false;}
        }
        self.paid_clear(world,frost,paid,i,to.0,to.1,to.2,0.03)
    }
    /// Full old -> new mechanical chassis hull and wheel travel are checked
    /// before the owner can commit even a stationary landing or pitch change.
    pub(super) fn checked_road_sweep(&self,paid:Option<&dyn FleetPaidRead>,offered:FleetWoodMode<'_>,i:usize,
        a:drive::MechanicalPose,b:drive::MechanicalPose,wheel_travel:f64)->Result<(),FieldService>{
        if let Some(paid)=paid{
            let e=ENVELOPES.get(i).ok_or(FieldService::Blocked)?;
            let angle=((a.forward.dot(b.forward)+a.up.dot(b.up)+a.right.dot(b.right)-1.)*0.5).clamp(-1.,1.).acos();
            let radius=e.half_x.hypot(e.front.max(e.rear)).hypot(e.top.abs().max(e.bottom.abs())+wheel_travel);
            let d=a.origin.distance(b.origin)+angle*radius;
            if !d.is_finite()||d>8.{return Err(FieldService::Blocked);}
            // Either endpoint is at most half a substep away. Padding both
            // extrema by half the actual rotational + positional arc covers
            // the entire sweep including rotation while standing still.
            let pad=0.03+0.5*d;
            let block=|point,r,y|paid.blocks_body(point,r,y);
            for pose in [a,b]{
                if envelope_overlap(pose,i,pad,&block){return Err(FieldService::Blocked);}
                if let Some((x,y,z,half))=steered_wheel_bounds(i){for side in [-1.,1.]{for end in [-z,z]{
                    if body_cell(pose,DVec3::new(side*x,y,end),half+DVec3::Y*wheel_travel,pad)
                        .is_none_or(|(pt,r,y)|block(pt,r,y)){return Err(FieldService::Blocked);}
                }}}
            }
        }
        match self.resolve_wood_mode(offered){
            FleetWoodMode::Legacy=>Ok(()),FleetWoodMode::Unavailable=>Err(FieldService::Loading),
            FleetWoodMode::Verified{read,..}=>{
                if !read.vehicle_ready(i){return Err(FieldService::Loading);}
                let hull=Self::wood_between(i,a,b,0.,wheel_travel).map_err(|_|FieldService::Loading)?;
                wood_service(read.sweep_hull(&hull))
            }
        }
    }
    pub(super) fn motion_status(&self,world:&WorldView,frost:&FrostSurface,paid:Option<&dyn FleetPaidRead>,wood:FleetWoodMode<'_>,i:usize,
        from:(DVec3,DVec3,f64),to:(DVec3,DVec3,f64))->Result<(),FieldService> {
        if !self.paid_sweep_clear(world,frost,paid,i,from,to){return Err(FieldService::Blocked);}
        wood_service(self.wood_motion_status(world,frost,wood,i,from,to))
    }
    /// Read the actual selected owned, parked/occupied chassis for other paid
    /// placement/movement checks. No independent persisted collider or heat
    /// state. Caller supplies its real authoritative body dimensions/point.
    pub(crate) fn paid_body_read(&self,world:&WorldView,frost:&FrostSurface)->Result<Option<FleetBodyRead>,String>{
        if !self.unified{return Ok(None);}
        let Some(i)=self.index else{return Ok(None);};
        self.profiles.tiers.get(i).ok_or("actual selected chassis tier changed")?;
        if !self.garage.owned[i]||!self.dir.is_normalized()||!self.heading.is_normalized()||!self.altitude.is_finite()
            ||self.altitude<0.||world.terrain.radius_m().to_bits()!=frost.radius_m().to_bits(){
            return Err("invalid actual paid vehicle pose".into());
        }
        let pose=self.body_at(world,frost,i,self.dir,self.heading,self.altitude);
        if !pose.origin.is_finite()||pose.origin.length_squared()<=0.||!pose.forward.is_normalized()||!pose.up.is_normalized()||!pose.right.is_normalized(){
            return Err("invalid actual paid mechanical hull".into());
        }
        Ok(Some(FleetBodyRead{pose,tier:i,pad:0.03+self.art_collision_pad(i,self.altitude),hd_wood:self.hd_wood_world.is_some(),wheel_travel:self.profiles.road_suspension(i).map_or(0.,|c|c.travel_m)}))
    }
    pub(crate) fn blocks_paid_body(&self,world:&WorldView,frost:&FrostSurface,point:DVec3,r:f64,y:f64)->bool{
        self.paid_body_read(world,frost).map_or(true,|body|body.is_some_and(|b|b.blocks_body(point,r,y)))
    }
    /// Only actual selected owned stationary dry vehicle near confirmed
    /// scene coverage can request source-backed power. Existing frozen
    /// source rate/range (GlobalSupply) and vehicle charge rate both cap it.
    pub(crate) fn prepare_storage_power(&self,world:&WorldView,frost:&FrostSurface,paid:Option<&dyn FleetPaidRead>,
        identity:WorldIdentity,frame:ConfirmedWorldFrame)->Result<Option<FleetStorageDemand>,String>{
        self.prepare_storage_power_with_wood(world,frost,paid,FleetWoodMode::Legacy,identity,frame)
    }
    pub(crate) fn prepare_storage_power_with_wood(&self,world:&WorldView,frost:&FrostSurface,paid:Option<&dyn FleetPaidRead>,offered:FleetWoodMode<'_>,
        identity:WorldIdentity,frame:ConfirmedWorldFrame)->Result<Option<FleetStorageDemand>,String>{
        if identity.epoch==0||identity.profile==0||frame.frame==0||!frame.simulated_dt_s.is_finite()
            ||!(0.0..=1.0).contains(&frame.simulated_dt_s){return Err("invalid actual storage demand frame".into());}
        if self.profiles.energy_free_players(){return Ok(None);}
        let Some(i)=self.index.filter(|&i|self.unified&&self.garage.owned.get(i).copied()==Some(true))else{return Ok(None);};
        if !self.speed.is_finite()||!self.altitude.is_finite()||!self.recall.is_finite(){return Err("invalid actual parked storage pose".into());}
        let wood=self.resolve_wood_mode(offered);
        if self.driven||self.menu||self.charging||self.recall>0.||self.speed.abs()>STOP_EPS||self.altitude>STOP_EPS
            ||!wood.is_available()||self.hd_wood_world.is_some_and(|id|id!=identity)
            ||frame.simulated_dt_s==0.||!self.ready||world.center.is_none_or(|c|arc(c,self.dir)+8.>FIELD_SERVICE_READY_RADIUS_M)
            ||footprint(world,self.dir,self.heading,i,self.profiles.max_grade,wood.is_legacy()).is_err()
            ||!self.paid_clear(world,frost,paid,i,self.dir,self.heading,self.altitude,0.03)
            ||wood_service(self.wood_pose_status(world,frost,wood,i,(self.dir,self.heading,self.altitude))).is_err(){return Ok(None);}
        let p=&self.profiles.tiers[i];let before=self.garage.battery[i];let capacity=self.research_machine.capacity_kwh(p);
        if !before.is_finite()||before<0.||!capacity.is_finite()||before>capacity{return Err("actual storage target battery invalid".into());}
        let wanted=(capacity-before).min(p.charge_kw*frame.simulated_dt_s/3600.);
        if wanted<=0.||before+wanted<=before{return Ok(None);}
        let body=self.paid_body_read(world,frost)?.ok_or("actual selected storage hull missing")?;
        let ground=world.terrain.ground_position(self.dir).ok_or("actual storage vehicle ground missing")?;
        if body.pose.origin.try_normalize().is_none(){return Err("invalid storage vehicle physical anchor".into());}
        Ok(Some(FleetStorageDemand{world:identity,frame,tier:i,ground,heading:self.heading,before,capacity,
            request:ServiceRequest{consumer:ConsumerId::Vehicle(i as u32),ground,need:ServiceNeed::PowerKwh(wanted)}}))
    }
    fn home_road(&self,world:&WorldView)->Result<RoadId,FieldService> {
        if !world.layout.matches_terrain(&world.terrain) {return Err(FieldService::NoHomeRoad);}
        if let Some(access)=self.station_v2_access.as_ref(){
            if self.home!=access.home||self.home_heading!=access.heading{return Err(FieldService::NoHomeRoad);}
            return access.current_road(world).ok_or(FieldService::NoHomeRoad);
        }
        let home=world.layout.villages().iter().find(|v|v.is_homebase).ok_or(FieldService::NoHomeRoad)?;
        // Match the exact saved road direction of the seeded start, not an
        // arbitrary nearby route or newly invented station origin.
        world.layout.roads().iter().filter(|r|r.from==home.node||r.to==home.node)
            .filter_map(|r|world.layout.road_proximity(r.id,self.home))
            .filter(|r|r.centerline_distance_m<=r.half_width_m)
            .min_by(|a,b|a.centerline_distance_m.total_cmp(&b.centerline_distance_m).then(a.road.cmp(&b.road)))
            .map(|r|r.road).ok_or(FieldService::NoHomeRoad)
    }
    fn field_access(&self,world:&WorldView,pos:DVec3)->Result<RoadId,FieldService> {
        if !pos.is_normalized() || arc(self.home,pos)>self.profiles.service_radius_m {return Err(FieldService::Outside);}
        if world.center.is_none_or(|center|arc(center,self.home)+self.profiles.service_radius_m+8. > FIELD_SERVICE_READY_RADIUS_M) {
            return Err(FieldService::Loading);
        }
        if self.driven {
            if self.altitude>STOP_EPS {return Err(FieldService::Airborne);}
            if self.speed.abs()>STOP_EPS {return Err(FieldService::Moving);}
        }
        let road=self.home_road(world)?;
        field_point(world,pos,self.profiles.max_grade)?;
        Ok(road)
    }
    pub(super) fn board_pad(&self,world:&WorldView,frost:&FrostSurface,paid:Option<&dyn FleetPaidRead>,offered:FleetWoodMode<'_>,pos:DVec3,i:usize)->Result<FieldPad,FieldService> {
        let wood=self.resolve_wood_mode(offered);
        if !wood.is_available(){return Err(FieldService::Loading);}
        let road=self.field_access(world,pos)?;let mut unknown=false;
        // Prefer unchanged actual start. A small bounded ordered fallback on
        // the SAME home road may accommodate larger authored tiers.
        for delta in [0.,5.,-5.,10.,-10.] {
            let q=step_dir(self.home,self.home_heading,delta);
            let h=tangent(self.home_heading,q);
            if arc(self.home,q)>self.profiles.service_radius_m ||
                world.layout.road_proximity(road,q).is_none_or(|p|p.centerline_distance_m>p.half_width_m) {continue;}
            let plane=if self.arcade_aircraft(i){self.profiles.cessna_flight().and_then(|c|aircraft::ground_motion(world,frost,q,h,c)).is_some()}else{true};
            if plane&&footprint(world,q,h,i,self.profiles.max_grade,wood.is_legacy()).is_ok()&&self.paid_clear(world,frost,paid,i,q,h,0.,0.03) {
                match wood_service(self.cold_wood_pose_status(world,frost,wood,i,(q,h,0.))){
                    Ok(())=>return Ok(FieldPad{direction:q,heading:h,road,seed:world.terrain.seed(),tier:i}),
                    Err(FieldService::Loading)=>unknown=true,Err(_)=>{},
                }
            }
        }
        Err(if unknown{FieldService::Loading}else{FieldService::NoPad})
    }
    /// Existing emergency recall can return to the exact earlier checked
    /// stationary pad of this actual vehicle, even when that static district
    /// is not currently streamed. Recheck road/terrain identity; the normal
    /// streamer must confirm the new scene before any subsequent input/debit.
    /// No new far away support/asset clearance is pretended.
    pub(super) fn recall_pad(&self,world:&WorldView,frost:&FrostSurface,paid:Option<&dyn FleetPaidRead>,offered:FleetWoodMode<'_>,i:usize)->Result<FieldPad,FieldService> {
        let wood=self.resolve_wood_mode(offered);
        if !wood.is_available(){return Err(FieldService::Loading);}
        let pad=self.field_pad.filter(|p|p.tier==i&&p.seed==world.terrain.seed())
            .ok_or(FieldService::NoPad)?;
        if self.home_road(world)?!=pad.road || arc(self.home,pad.direction)>self.profiles.service_radius_m {
            return Err(FieldService::NoHomeRoad);
        }
        if world.center.is_some_and(|center|arc(center,pad.direction)+8.<=FIELD_SERVICE_READY_RADIUS_M) {
            footprint(world,pad.direction,pad.heading,i,self.profiles.max_grade,wood.is_legacy())?;
        } else {
            // Old emergency recall may use static terrain fallback. Selected
            // HD requires the actual destination witness and never teleports
            // into unstreamed geometry or reconstructs a legacy circle.
            if !wood.is_legacy(){return Err(FieldService::Loading);}
            let e=ENVELOPES[i];
            for x in [-e.half_x,0.,e.half_x] {for z in [-e.rear,0.,e.front] {
                let q=at(pad.direction,pad.heading,x,z);
                let t=world.terrain.sample(q).ok_or(FieldService::Blocked)?;
                if t.water!=terrain::WaterKind::Dry {return Err(FieldService::Wet);}
                if t.slope_radians().tan()>self.profiles.max_grade {return Err(FieldService::Blocked);}
            }}
        }
        // Paid rows have canonical body poses even outside current rendering.
        if self.arcade_aircraft(i)&&self.profiles.cessna_flight().and_then(|c|aircraft::ground_motion(world,frost,pad.direction,pad.heading,c)).is_none(){return Err(FieldService::Blocked);}
        if !self.paid_clear(world,frost,paid,i,pad.direction,pad.heading,0.,0.03){return Err(FieldService::Blocked);}
        wood_service(self.cold_wood_pose_status(world,frost,wood,i,(pad.direction,pad.heading,0.)))?;
        Ok(pad)
    }
    pub(super) fn field_charge(&self,world:&WorldView,frost:&FrostSurface,paid:Option<&dyn FleetPaidRead>,offered:FleetWoodMode<'_>)->Result<(),FieldService> {
        if self.profiles.energy_free_players(){return Err(FieldService::Unavailable);}
        let wood=self.resolve_wood_mode(offered);
        if !wood.is_available(){return Err(FieldService::Loading);}
        let i=self.index.filter(|&i|self.driven&&self.garage.owned[i]).ok_or(FieldService::Unavailable)?;
        self.field_access(world,self.dir)?;
        footprint(world,self.dir,self.heading,i,self.profiles.max_grade,wood.is_legacy())?;
        if !self.paid_clear(world,frost,paid,i,self.dir,self.heading,self.altitude,0.03){return Err(FieldService::Blocked);}
        wood_service(self.wood_pose_status(world,frost,wood,i,(self.dir,self.heading,self.altitude)))
    }
    pub(super) fn exit_extent(&self,i:usize,side:usize)->f64 {
        if !self.unified {return self.profiles.entry_radius_m;}
        let e=ENVELOPES[i];
        match side {0|1=>e.half_x+EDGE,2=>e.rear+EDGE,_=>e.front+EDGE}
    }
    pub(super) fn near_parked(&self,world:&WorldView,pos:DVec3)->bool {
        if !self.unified {return arc(self.dir,pos)<=self.profiles.entry_radius_m+movement_settings().max_substep_distance_m;}
        let Some(i)=self.index.filter(|&i|self.garage.owned[i]) else{return false;};
        if self.altitude>STOP_EPS || self.driven || world.support.walkable_ground(&world.terrain,pos).is_none() {return false;}
        let e=ENVELOPES[i];
        let radius=e.half_x.hypot(e.front.max(e.rear))+self.profiles.entry_radius_m;
        if arc(self.dir,pos)>radius {return false;}
        let d=pos-self.dir;
        let x=d.dot(self.heading.cross(self.dir))*world.terrain.radius_m();
        let z=d.dot(self.heading)*world.terrain.radius_m();
        let dx=(x.abs()-e.half_x).max(0.);
        let dz=(z-e.front).max(-z-e.rear).max(0.);
        (dx>0.||dz>0.) && dx.hypot(dz)<=self.profiles.entry_radius_m+movement_settings().max_substep_distance_m
    }
    pub(super) fn groundable(&self,world:&WorldView,i:usize,q:DVec3,h:DVec3,wood:FleetWoodMode<'_>)->bool {
        // The fixed landing envelope is checked only when touching down, not
        // per flight tick at cruise altitude. Hovercraft keeps its existing
        // genuine water surface path and cannot charge there.
        let wood=self.resolve_wood_mode(wood);
        wood.is_available()&&(!self.unified || i==HOVER || footprint(world,q,h,i,self.profiles.max_grade,wood.is_legacy()).is_ok())
    }
    /// Immutable display read from actual paid Garage + same authoritative
    /// wallet. No cached purchase/charge claim. Caller supplies the actual
    /// active scene/owner gate, never a pre-session or guest resource.
    pub(crate) fn availability(&self,world:&WorldView,pilot:&Pilot,e:&ForestEconomy,frost:&FrostSurface,paid:Option<&dyn FleetPaidRead>,active:bool,ready:bool,foot_grounded:bool)->FleetAvailability {
        self.availability_with_wood(world,pilot,e,frost,paid,FleetWoodMode::Legacy,active,ready,foot_grounded)
    }
    pub(crate) fn availability_with_wood(&self,world:&WorldView,pilot:&Pilot,e:&ForestEconomy,frost:&FrostSurface,paid:Option<&dyn FleetPaidRead>,offered:FleetWoodMode<'_>,active:bool,ready:bool,foot_grounded:bool)->FleetAvailability {
        let wood=self.resolve_wood_mode(offered);
        let enabled=self.unified&&active&&!e.sandbox();
        let ready=ready&&self.ready&&wood.is_available();
        let field=if !enabled {FieldService::Unavailable} else if !ready {FieldService::Loading}
            else if !self.driven&&!foot_grounded {FieldService::Airborne}
            else {self.field_access(world,pilot.dir).map_or_else(|e|e,|_|FieldService::Ready)};
        let selected=self.choice;
        let selected_pad=if field!=FieldService::Ready {field} else {
            self.board_pad(world,frost,paid,wood,pilot.dir,selected).map_or_else(|e|e,|_|FieldService::Ready)
        };
        let balance=e.balance();
        let tiers=std::array::from_fn(|i|{
            let p=&self.profiles.tiers[i];
            let ownership=if !enabled {TierAvailability::Unavailable}
                else if self.garage.owned[i]{TierAvailability::Owned}
                else if i>0&&!self.garage.owned[i-1]{TierAvailability::Predecessor}
                else if !balance.is_finite()||balance+64.*f64::EPSILON*balance.max(p.price).max(1.)<p.price{TierAvailability::Funds}
                else{TierAvailability::Buy};
            FleetTierRead{ownership,battery_kwh:self.garage.battery[i],capacity_kwh:self.profiles.player_capacity_kwh(i,self.research_machine),price:p.price}
        });
        let charge_reason=if self.profiles.energy_free_players()||!enabled{FieldService::Unavailable}else if !ready{FieldService::Loading}
            else{match self.field_charge(world,frost,paid,wood) {
                Err(why)=>why,
                Ok(()) if self.index.is_some_and(|i|self.garage.battery[i]>=self.research_machine.capacity_kwh(&self.profiles.tiers[i]))=>FieldService::Full,
                Ok(()) if !balance.is_finite()||balance<=0.=>FieldService::Funds,
                Ok(())=>FieldService::Ready,
            }};
        let charge_available=charge_reason==FieldService::Ready;
        FleetAvailability{field,selected_pad,authored:AuthoredGarageAvailability::NoRegisteredStation,
            tiers,selected,energy_free_players:self.profiles.energy_free_players(),charge_available,charge_reason,balance}
    }
}

#[cfg(test)]
mod hd_hull_source_tests {
    use super::*;
    #[test]
    fn selected_road_heading_is_tangent_and_canonical(){
        let home=(DVec3::X+DVec3::Z).normalize();
        let heading=selected_road_heading(DVec3::X,DVec3::Z,home).unwrap();
        assert!(heading.dot((DVec3::Z-DVec3::X).normalize())>0.999999);
        assert!(home.dot(heading).abs()<1e-12);
        assert_eq!(selected_road_heading(DVec3::Z,DVec3::X,home),Some(-heading));
        assert!(selected_road_heading(DVec3::X,DVec3::X,home).is_none());
        assert!(selected_road_heading(DVec3::X,DVec3::Z,DVec3::ZERO).is_none());
    }
    #[test]
    fn swept_original_box_encloses_mid_turn_corner_and_real_translation(){
        let a=drive::MechanicalPose{origin:DVec3::Y*2000.,right:DVec3::X,up:DVec3::Y,forward:-DVec3::Z};
        let turn=0.1_f64;let q=DQuat::from_axis_angle(DVec3::Y,turn);
        let b=drive::MechanicalPose{origin:a.origin+DVec3::Z,right:q*a.right,up:a.up,forward:q*a.forward};
        let center=DVec3::new(0.,1.,0.);let half=DVec3::new(1.21,1.,2.57);
        let bound=swept_wood_box(a,b,center,half,0.).unwrap();
        let middle=DQuat::from_axis_angle(DVec3::Y,turn*0.5);
        let corner=center+half;
        let p=a.origin.lerp(b.origin,0.5)+middle*(a.right*corner.x+a.up*corner.y+a.forward*corner.z);
        let d=p-bound.center;
        let local=DVec3::new(d.dot(bound.axes[0]),d.dot(bound.axes[1]),d.dot(bound.axes[2]));
        assert!(local.abs().cmple(bound.half).all());
        assert!(swept_wood_box(a,drive::MechanicalPose{origin:a.origin+DVec3::X*100.,..b},center,half,0.).is_err());
    }
}
