//! Survey only. A candidate is a set of directions for walking and aiming.
//! No Building, Robot, Job, order, support or frost row is ever constructed.
use super::*;
use global_automation::RobotKind;
use global_extended_owner::{ExtendedSessionOwner, NativeIndustryScene};
use global_supply::{BuildKind,BuildingId};

#[derive(Clone,Copy,Debug)]
pub(super) struct Yard {
    pub home:DVec3,
    pub village:DVec3,
    pub stand:DVec3,
    pub store:DVec3,
    pub solar:DVec3,
    pub large:DVec3,
    pub small:DVec3,
}

pub(super) fn offset(at:DVec3,x:f64,z:f64)->DVec3 {
    let o = at.normalize()*active_world_radius_m();
    let Ok(f) = LocalFrame::from_radial(o,at.normalize()) else { return at };
    f.local_to_body(DVec3::new(x,0.,z)).normalize()
}

pub(super) fn home(world:&World)->Option<DVec3> {
    world.get_resource::<NativeSessionPlay>()?.normal_homebase_direction
}

pub(super) fn industry(world:&World)->Option<&global_industry_state::IndustryState> {
    world.get_resource::<ExtendedSessionOwner>()?.industry()
}

fn plants(v:&WorldView,home:DVec3)->Vec<(DVec3,f64)> {
    let mut ids = BTreeSet::new();
    for x in -9..=9 { for z in -9..=9 {
        if let Some(id) = v.layout.cell_for(offset(home,x as f64*8.,z as f64*8.)) { ids.insert(id); }
    }}
    let mut plants = Vec::new();
    for cell in ids {
        for a in v.layout.vegetation_for_cell(&v.terrain,cell) {
            let margin = match a.kind {
                VegetationKind::Conifer|VegetationKind::Broadleaf|VegetationKind::Birch => 7.5,
                VegetationKind::Deadwood|VegetationKind::AridRock => 2.8,
                _ => 1.5,
            };
            if arc(a.direction,home) < 70. { plants.push((a.direction,margin*a.scale_hint)); }
        }
    }
    plants
}

fn grade(v:&WorldView,d:DVec3)->bool {
    let Some(earth) = v.terrain.ground_position(d) else { return false };
    for x in [-1.25,0.,1.25] { for z in [-1.1,0.,1.1] {
        let q = offset(d,x,z);
        if v.terrain.sample(q).is_none_or(|s| s.water != terrain::WaterKind::Dry
            || (s.ground_position()-earth).dot(d).abs() > 0.095) { return false; }
    }}
    true
}

impl Yard {
    pub(super) fn find(world:&World,skip:usize)->Option<Self> {
        let play = world.get_resource::<NativeSessionPlay>()?;
        let plan = native_homebase::selected_station_reservation(world,&play.bridge)?;
        let home = plan.base().frame.origin.try_normalize()?;
        let v = world.get_resource::<WorldView>()?;
        let village = v.layout.villages().iter().find(|a| a.is_homebase)?.direction;
        let frost = play.bridge.surface()?;
        let ind = industry(world)?;
        let storage = ind.supply().buildings().values().find(|b| b.kind==BuildKind::Speicher);
        let solar = storage.and_then(|s| ind.supply().buildings().values().find(|b|
            b.kind==BuildKind::Solarzelle{speicher:s.id}));
        let plants = plants(v,home);
        let fits = |d:DVec3, radius:f64, build:bool| -> bool {
            if arc(home,d)+radius > 47.8 || v.layout.village_near(d,radius+0.3).is_some() { return false; }
            let Some(sample) = v.terrain.sample(d) else { return false };
            let ground = sample.ground_position();
            if sample.water!=terrain::WaterKind::Dry || plan.blocks_unrelated(ground,radius)
                || plants.iter().any(|(q,margin)| q.distance(d)*v.terrain.radius_m() < radius+margin) {
                return false;
            }
            if build && (v.layout.road_near(d,radius).is_some() || !grade(v,d)) { return false; }
            true
        };
        let mut choices = Vec::new();
        // Sweep outwards from the actual original station towards the village.
        // An existing private checkpoint instead searches around its paid store.
        let ref_heading = tangent(village,home);
        let mut centers = Vec::new();
        for distance in [18.,23.,28.,33.,37.,40.] {
            for j in 0..40 {
                let angle = std::f64::consts::TAU*j as f64/40.;
                centers.push(step_dir(home,walk::turn(ref_heading,home,angle),distance));
            }
        }
        if let Some(store) = storage {
            for i in 0..16 {
                let a = std::f64::consts::TAU*i as f64/16.;
                centers.push(offset(store.ground.normalize(),13.*a.cos(),13.*a.sin()));
            }
        }
        for center in centers {
            if !fits(center,5.5,false) { continue; }
            if storage.is_none() && frost.frost_at(center)==Some(0) { continue; }
            // Keep the 7 × 7 physical sweeps in a dry work yard. Live track
            // authorisation is still mandatory after buying the actual model.
            let mut large_ok = true;
            for x in [-4.5,0.,4.5] { for z in [-4.5,0.,4.5] {
                if !fits(offset(center,x,z),2.3,false) {large_ok=false;}
            }}
            if !large_ok {continue;}
            for rotate in [false,true] { for side in [1.,-1.] { for behind in [-1.,1.] {
                let point = |x:f64,z:f64| if rotate {offset(center,behind*z,side*x)}
                    else {offset(center,side*x,behind*z)};
                let stand = point(4.,8.5);
                let small = point(10.5,2.);
                if !fits(stand,0.5,false) || !fits(small,3.,false)
                    || storage.is_none() && frost.frost_at(small)==Some(0) {continue;}
                let store = storage.map_or_else(||point(1.,14.),|s|s.ground.normalize());
                if !(3.3..=15.).contains(&arc(store,stand)) || !(9.5..=17.).contains(&arc(store,center))
                    || arc(store,small)>20. || !fits(store,1.9,true) {continue;}
                let panel = solar.map_or_else(||point(7.,14.),|s|s.ground.normalize());
                if !(4.5..=13.).contains(&arc(store,panel)) || !(3.3..=15.).contains(&arc(panel,stand))
                    || !fits(panel,1.8,true) {continue;}
                if !(1..6).all(|n| {
                    let p = store.lerp(panel,n as f64/6.).normalize();
                    fits(p,0.4,false) && v.layout.road_near(p,0.35).is_none()
                }) {continue;}
                let towards=tangent(village,stand);
                let mut path_cost=0.;
                for i in 1..=7 {
                    let p=step_dir(stand,towards,2.*i as f64);
                    if arc(p,center)<9. || arc(p,small)<4.2 || arc(p,store)<2. || arc(p,panel)<2. {
                        path_cost+=6.;
                    }
                }
                let merit = arc(village,center) + 0.45*arc(village,small)
                    + 0.2*arc(home,stand) + 2.*(arc(store,panel)-6.).abs()
                    + 0.7*arc(village,stand) + path_cost;
                choices.push((merit,Self {home,village,stand,store,solar:panel,large:center,small}));
            }}}
        }
        choices.sort_by(|a,b| a.0.total_cmp(&b.0));
        let mut accepted = 0;
        for (_,candidate) in choices {
            if [(candidate.store,2.),(candidate.solar,2.),(candidate.large,6.),(candidate.small,3.)]
                .iter().all(|(q,r)| v.terrain.ground_position(*q)
                    .is_some_and(|p| native_gas::NativeGasSites::clear_of_reserved(world,p,*r))) {
                if accepted == skip { return Some(candidate) }
                accepted += 1;
            }
        }
        None
    }

    pub(super) fn work(&self,kind:RobotKind)->DVec3 {
        if kind==RobotKind::Large {self.large} else {self.small}
    }

    // Work in a serpentine pattern over actual uncleared frost tiles. A row is
    // skipped only once its own canonical tile was certified completely clear.
    pub(super) fn clearing(&self,world:&World,pass:usize)->Vec<DVec3> {
        let mut targets = Vec::new();
        let Some(frost) = world.resource::<NativeSessionPlay>().bridge.surface() else { return targets };
        let a = self.store;
        let forward = tangent(self.solar,a);
        let side = forward.cross(a).normalize();
        let distance = arc(a,self.solar);
        let pitch = if pass == 0 {0.72} else {0.40};
        let n = ((distance+5.)/pitch).ceil() as usize;
        let m = (5.0/pitch).ceil() as usize;
        let step = frost.tile_edge();
        for row in 0..=m { for k in 0..=n {
            let col = if row%2 == 0 {k} else {n-k};
            let along = -2.5+(distance+5.)*col as f64/n as f64;
            let across = -2.5+5.*row as f64/m as f64;
            let d = (a*active_world_radius_m()+forward*along+side*across).normalize();
            let Some(c) = frost.cell_at(d) else { continue };
            if frost.tile_is_clear(thaw::FrostTileKey{face:c.face,x:c.x/step,y:c.y/step})!=Some(true) {
                targets.push(d);
            }
        }}
        targets
    }
}

// Read the candidate against the installed HD geometry. The actual paid
// command independently picks and validates its own ray and hit afterwards.
pub(super) fn building_ok(world:&World,kind:BuildKind,ground:DVec3)->bool {
    let Some(home) = home(world) else {return false};
    let p = world.resource::<NativeSessionPlay>();
    let owner = world.resource::<ExtendedSessionOwner>();
    let link = match kind {
        BuildKind::Solarzelle{speicher} => owner.industry().and_then(|i|i.supply().buildings().get(&speicher)).map(|b|b.ground),
        _=>None,
    };
    let request = native_industry_scene::BuildCandidate {ground,kind,link};
    native_industry_scene::IndustryScene::current(world,p,owner,home,Some(request))
        .is_some_and(|s| s.local_actor_ground(&p.bridge).is_some() && s.verified_build(ground,kind,link))
}

pub(super) fn storage(world:&World)->Option<BuildingId> {
    industry(world)?.supply().buildings().values().find(|b| b.kind==BuildKind::Speicher).map(|b|b.id)
}
