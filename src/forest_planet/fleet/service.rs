//! E267 real field-service access. This is the existing seeded dry home-road
//! service point, NOT a registered authored workshop/hangar or a new economy.
use super::*;
use crate::layout::RoadId;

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
struct Envelope { half_x:f64, front:f64, rear:f64 }
const ENVELOPES:[Envelope;5]=[
    Envelope{half_x:1.21,front:2.57,rear:2.55},
    Envelope{half_x:5.50,front:3.54,rear:4.96},
    Envelope{half_x:1.43,front:3.32,rear:3.10},
    Envelope{half_x:2.64,front:3.94,rear:4.05},
    Envelope{half_x:5.21,front:5.21,rear:5.21},
];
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
fn footprint(world:&WorldView,q:DVec3,h:DVec3,i:usize,grade:f64)->Result<(),FieldService> {
    let e=ENVELOPES.get(i).ok_or(FieldService::NoPad)?;
    let right=h.cross(q);
    // Full tier-dependent rectangle against actual resident woody instances,
    // not the bumper clearance used for ordinary low-speed driving.
    if world.woody.iter().any(|tree| {
        let d=*tree-q;
        let x=d.dot(right)*RADIUS;
        let z=d.dot(h)*RADIUS;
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

impl Fleet {
    fn home_road(&self,world:&WorldView)->Result<RoadId,FieldService> {
        if !world.layout.matches_terrain(&world.terrain) {return Err(FieldService::NoHomeRoad);}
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
    pub(super) fn board_pad(&self,world:&WorldView,pos:DVec3,i:usize)->Result<FieldPad,FieldService> {
        let road=self.field_access(world,pos)?;
        // Prefer unchanged actual start. A small bounded ordered fallback on
        // the SAME home road may accommodate larger authored tiers.
        for delta in [0.,5.,-5.,10.,-10.] {
            let q=step_dir(self.home,self.home_heading,delta);
            let h=tangent(self.home_heading,q);
            if arc(self.home,q)>self.profiles.service_radius_m ||
                world.layout.road_proximity(road,q).is_none_or(|p|p.centerline_distance_m>p.half_width_m) {continue;}
            if footprint(world,q,h,i,self.profiles.max_grade).is_ok() {
                return Ok(FieldPad{direction:q,heading:h,road,seed:world.terrain.seed(),tier:i});
            }
        }
        Err(FieldService::NoPad)
    }
    /// Existing emergency recall can return to the exact earlier checked
    /// stationary pad of this actual vehicle, even when that static district
    /// is not currently streamed. Recheck road/terrain identity; the normal
    /// streamer must confirm the new scene before any subsequent input/debit.
    /// No new far away support/asset clearance is pretended.
    pub(super) fn recall_pad(&self,world:&WorldView,i:usize)->Result<FieldPad,FieldService> {
        let pad=self.field_pad.filter(|p|p.tier==i&&p.seed==world.terrain.seed())
            .ok_or(FieldService::NoPad)?;
        if self.home_road(world)?!=pad.road || arc(self.home,pad.direction)>self.profiles.service_radius_m {
            return Err(FieldService::NoHomeRoad);
        }
        if world.center.is_some_and(|center|arc(center,pad.direction)+8.<=FIELD_SERVICE_READY_RADIUS_M) {
            footprint(world,pad.direction,pad.heading,i,self.profiles.max_grade)?;
        } else {
            let e=ENVELOPES[i];
            for x in [-e.half_x,0.,e.half_x] {for z in [-e.rear,0.,e.front] {
                let q=at(pad.direction,pad.heading,x,z);
                let t=world.terrain.sample(q).ok_or(FieldService::Blocked)?;
                if t.water!=terrain::WaterKind::Dry {return Err(FieldService::Wet);}
                if t.slope_radians().tan()>self.profiles.max_grade {return Err(FieldService::Blocked);}
            }}
        }
        Ok(pad)
    }
    pub(super) fn field_charge(&self,world:&WorldView)->Result<(),FieldService> {
        let i=self.index.filter(|&i|self.driven&&self.garage.owned[i]).ok_or(FieldService::Unavailable)?;
        self.field_access(world,self.dir)?;
        footprint(world,self.dir,self.heading,i,self.profiles.max_grade)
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
        let x=d.dot(self.heading.cross(self.dir))*RADIUS;
        let z=d.dot(self.heading)*RADIUS;
        let dx=(x.abs()-e.half_x).max(0.);
        let dz=(z-e.front).max(-z-e.rear).max(0.);
        (dx>0.||dz>0.) && dx.hypot(dz)<=self.profiles.entry_radius_m+movement_settings().max_substep_distance_m
    }
    pub(super) fn groundable(&self,world:&WorldView,i:usize,q:DVec3,h:DVec3)->bool {
        // The fixed landing envelope is checked only when touching down, not
        // per flight tick at cruise altitude. Hovercraft keeps its existing
        // genuine water surface path and cannot charge there.
        !self.unified || i==HOVER || footprint(world,q,h,i,self.profiles.max_grade).is_ok()
    }
    /// Immutable display read from actual paid Garage + same authoritative
    /// wallet. No cached purchase/charge claim. Caller supplies the actual
    /// active scene/owner gate, never a pre-session or guest resource.
    pub(crate) fn availability(&self,world:&WorldView,pilot:&Pilot,e:&ForestEconomy,active:bool,ready:bool,foot_grounded:bool)->FleetAvailability {
        let enabled=self.unified&&active&&!e.sandbox();
        let ready=ready&&self.ready;
        let field=if !enabled {FieldService::Unavailable} else if !ready {FieldService::Loading}
            else if !self.driven&&!foot_grounded {FieldService::Airborne}
            else {self.field_access(world,pilot.dir).map_or_else(|e|e,|_|FieldService::Ready)};
        let selected=self.choice;
        let selected_pad=if field!=FieldService::Ready {field} else {
            self.board_pad(world,pilot.dir,selected).map_or_else(|e|e,|_|FieldService::Ready)
        };
        let balance=e.balance();
        let tiers=std::array::from_fn(|i|{
            let p=&self.profiles.tiers[i];
            let ownership=if !enabled {TierAvailability::Unavailable}
                else if self.garage.owned[i]{TierAvailability::Owned}
                else if i>0&&!self.garage.owned[i-1]{TierAvailability::Predecessor}
                else if !balance.is_finite()||balance+64.*f64::EPSILON*balance.max(p.price).max(1.)<p.price{TierAvailability::Funds}
                else{TierAvailability::Buy};
            FleetTierRead{ownership,battery_kwh:self.garage.battery[i],capacity_kwh:self.research_machine.capacity_kwh(p),price:p.price}
        });
        let charge_reason=if !enabled{FieldService::Unavailable}else if !ready{FieldService::Loading}
            else{match self.field_charge(world) {
                Err(why)=>why,
                Ok(()) if self.index.is_some_and(|i|self.garage.battery[i]>=self.research_machine.capacity_kwh(&self.profiles.tiers[i]))=>FieldService::Full,
                Ok(()) if !balance.is_finite()||balance<=0.=>FieldService::Funds,
                Ok(())=>FieldService::Ready,
            }};
        let charge_available=charge_reason==FieldService::Ready;
        FleetAvailability{field,selected_pad,authored:AuthoredGarageAvailability::NoRegisteredStation,
            tiers,selected,charge_available,charge_reason,balance}
    }
}
