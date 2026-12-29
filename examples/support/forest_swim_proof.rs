//! Explicit development route FOREST_SWIM_PROOF=<folder>: starts on a real
//! lake shore, walks in, paddles, floats and returns with ordinary inputs only
//! and stores pictures. Works solo and as a host/guest pair on one machine.
use super::*;

#[derive(Clone,Copy,PartialEq)]
enum Eye { Own,Side,Front,Behind }
#[derive(Resource)]
pub(super) struct SwimProof {
    out:PathBuf,
    start:DVec3,
    phase:usize,
    at:f64,
    shot:usize,
    warm:f64,
    turned:f64,
    /// Seconds inside the photographed part of a phase.
    seen:f64,
    /// Last checked place, time to the next check and remaining sidestep.
    check:(DVec3,f64),
    aside:f64,
    /// Session route: the lake point both walk to and the metres before its shore.
    lake:Option<(DVec3,f64)>,
}
/// name, pitch, forward, camera, length in seconds, pictures; a negative
/// length runs until that many metres from the start are reached.
type Phase=(&'static str,f64,f64,Eye,f64,usize);
const SOLO:&[Phase]=&[
    ("01-ufer",-0.10,0.,Eye::Own,0.6,1),
    ("02-hineinwaten",-0.10,1.,Eye::Own,-16.,2),
    ("03-ich-paddeln",-0.07,1.,Eye::Own,2.4,4),
    ("04-ich-paddeln-tief",-0.45,1.,Eye::Own,1.8,3),
    ("05-ich-treiben",-0.07,0.,Eye::Own,2.4,2),
    ("06-ich-ring",-0.95,0.,Eye::Own,1.6,2),
    ("07-treiben-seite",-0.07,0.,Eye::Side,3.6,4),
    ("08-treiben-vorn",-0.07,0.,Eye::Front,1.8,2),
    ("09-paddeln-seite",-0.07,1.,Eye::Side,2.4,6),
    ("10-paddeln-vorn",-0.07,1.,Eye::Front,1.6,4),
    ("11-paddeln-hinten",-0.07,1.,Eye::Behind,1.2,2),
    ("12-hinaus",-0.10,-1.,Eye::Side,14.,14),
];
/// The development session keeps both within ten metres: the guest leads, the
/// host follows closely, then each films the other.
const HOST:&[Phase]=&[
    ("01-warten",-0.10,0.,Eye::Own,120.,1),
    ("02-hinterher",-0.10,1.,Eye::Own,-16.5,6),
    ("03-treiben",-0.12,0.,Eye::Own,5.,5),
    ("04-heran",-0.14,1.,Eye::Own,2.2,4),
    ("05-treiben",-0.14,0.,Eye::Own,6.,3),
];
const GUEST:&[Phase]=&[
    ("01-warten",-0.10,0.,Eye::Own,2.,1),
    ("02-hinein",-0.10,1.,Eye::Own,-22.,2),
    ("03-umdrehen",-0.12,0.,Eye::Own,11.,16),
];
/// Deterministic search for a dry start with open water straight ahead.
pub(super) fn shore(terrain:&ForestTerrain,layout:&ForestLayout)->(DVec3,DVec3) {
    let depth=|d:DVec3|terrain.sample(d).map_or(0.,|s|s.water_surface_radius_m.map_or(0.,|w|w-s.ground_radius_m));
    for i in 0..40_000 {
        let y=1.-2.*(f64::from(i)+0.5)/40_000.;
        let r=(1.-y*y).sqrt();
        let (sin,cos)=(f64::from(i)*2.399_963_229_728_653).sin_cos();
        let start=DVec3::new(r*cos,y,r*sin);
        if terrain.sample(start).is_none_or(|s|s.water!=terrain::WaterKind::Dry)
            || layout.villages().iter().any(|v|arc(v.direction,start)<120.) {continue;}
        let side=start.any_orthonormal_vector();
        for k in 0..8 {
            let (s,c)=(f64::from(k)*std::f64::consts::FRAC_PI_4).sin_cos();
            let heading=side*c+start.cross(side)*s;
            if [12.,18.,26.,34.].iter().all(|&m|depth(step_dir(start,heading,m))>1.6) {return (start,heading);}
        }
    }
    panic!("FOREST_SWIM_PROOF: kein echtes Ufer gefunden")
}
/// A session may only start inside the home clearing: closest real lake from
/// there, the dry start nearest to it and the metres left to its shore.
pub(super) fn home_lake(terrain:&ForestTerrain,home:DVec3,clearing_m:f64)->(DVec3,DVec3,f64) {
    let depth=|d:DVec3|terrain.sample(d).map_or(0.,|s|s.water_surface_radius_m.map_or(0.,|w|w-s.ground_radius_m));
    let side=home.any_orthonormal_vector();
    for metre in 12..3000 {
        for k in 0..180 {
            let (s,c)=(f64::from(k)*std::f64::consts::PI/90.).sin_cos();
            let heading=side*c+home.cross(side)*s;
            let at=|m:f64|step_dir(home,heading,m);
            let shore=f64::from(metre);
            if ![8.,14.,22.].iter().all(|&m|depth(at(shore+m))>1.6) {continue;}
            let begin=(shore-8.).min(clearing_m-2.);
            if begin<4.||terrain.sample(at(begin)).is_none_or(|s|s.water!=terrain::WaterKind::Dry) {continue;}
            println!("SWIM_PROOF home_shore_m={shore} start_m={begin}");
            return (at(begin),at(shore+60.),shore-8.-begin);
        }
    }
    panic!("FOREST_SWIM_PROOF: kein See in Reichweite")
}
/// FOREST_SWIM_PROOF_BOOK=1: the same session route inside the complete
/// fieldbook presentation, including its own remote player body.
pub(super) fn book_view()->bool {requested().is_some()&&std::env::var("FOREST_SWIM_PROOF_BOOK").as_deref()==Ok("1")}
pub(super) fn requested()->Option<PathBuf> {std::env::var_os("FOREST_SWIM_PROOF").map(PathBuf::from)}
pub(super) fn install(app:&mut App,out:PathBuf,start:DVec3,lake:Option<(DVec3,f64)>) {
    std::fs::create_dir_all(&out).expect("swim proof folder");
    if book_view() {app.add_systems(PostStartup,native_visuals::begin_session);}
    app.insert_resource(SwimProof {out,start,phase:0,at:0.,shot:0,warm:0.,turned:0.,seen:0.,check:(start,1.),aside:0.,lake})
        .add_systems(Update,(
            drive.after(pilot_control).after(native_session_input).before(native_foot_dispatch).before(native_session_dispatch),
            picture.after(native_swim::present).before(GlobalStreamingRenderSet),
        ));
}
fn phases(world:&World)->&'static [Phase] {
    match world.get_resource::<NativeSessionPlay>().map(|p|p.bridge.role()) {
        Some(SessionRole::Host)=>HOST,Some(SessionRole::Guest)=>GUEST,_=>SOLO,
    }
}
fn drive(world:&mut World) {
    let list=phases(world);
    let dt=world.resource::<Time>().delta_secs_f64();
    let pilot=world.resource::<Pilot>();
    let (dir,pitch,ahead)=(pilot.dir,pilot.pitch,pilot.heading);
    let (streamed,near)=(world.resource::<GlobalStreamRender>().observers_ready(),world.resource::<WorldView>().center.is_some());
    let shown=world.query_filtered::<&Camera,With<GlobalCamera>>().single(world).is_ok_and(|c|c.is_active);
    let partner=world.get_resource::<NativeSessionPlay>().and_then(|p|p.controls.hud(&p.bridge).ok()?.confirmed_remote_pose)
        .map(|p|DVec3::from_array(p.foot_body).normalize());
    let connected=world.get_resource::<NativeSessionPlay>().is_none_or(|p|p.controls.hud(&p.bridge)
        .is_ok_and(|h|h.role==SessionRole::Solo||h.confirmed_remote_pose.is_some()));
    let ready=shown&&streamed&&near&&connected&&world.get_resource::<GlobePlay>().is_none_or(|p|p.snow_ready)
        &&world.get_resource::<NativeSessionPlay>().is_none_or(|p|p.snow_ready);
    let status=world.get_resource::<NativeSessionPlay>().map_or(String::new(),|p|p.status.clone());
    let mut proof=world.resource_mut::<SwimProof>();
    if !ready&&proof.warm<8. {return;}
    proof.warm+=dt;
    if proof.warm<8. {return;} // textures and near scene settle first
    let Some(&(_,target,forward,_,length,_))=list.get(proof.phase) else {return};
    proof.at+=dt;
    let start=proof.start;
    // The host sets off as soon as the leading guest does.
    let follow=list==HOST&&proof.phase==0&&partner.is_some_and(|p|arc(start,p)>2.);
    let gone=arc(proof.start,dir);
    let far=proof.lake.map_or(0.,|l|l.1);
    if if length<0. {gone>=far-length||proof.at>40.+far} else {proof.at>=length||follow} {
        println!("SWIM_PROOF phase={} seconds={:.1} metres={gone:.1}",list[proof.phase].0,proof.at);
        proof.phase+=1;proof.at=0.;proof.shot=0;proof.seen=0.;
        if proof.phase>=list.len() {return;}
    }
    if length>=0.||gone>far-2. {proof.seen+=dt;}
    let mut yaw=0.;
    if let Some((lake,_))=proof.lake.filter(|_|length<0.) {
        let to=tangent(lake,dir);
        yaw=ahead.cross(to).dot(-dir).atan2(ahead.dot(to)).clamp(-2.*dt,2.*dt);
    }
    let sprint=gone<far;
    // Walk round a tree instead of pushing against it.
    proof.check.1-=dt;proof.aside-=dt;
    if proof.check.1<=0. {
        let moved=arc(proof.check.0,dir);
        println!("SWIM_PROOF walk={gone:.1} moved={moved:.2} partner_m={:.1} status={status}",partner.map_or(-1.,|p|arc(p,dir)));
        if length<0.&&gone<far&&!partner.is_some_and(|p|gone>arc(start,p)+3.)&&moved<0.4 {proof.aside=0.8;}
        proof.check=(dir,1.);
    }
    // Whoever leads waits for the other, the session keeps them close.
    let leads=length<0.&&partner.is_some_and(|p|gone>arc(start,p)+4.);
    let forward=if leads {0.}else{forward};
    let right=if !leads&&proof.aside>0. {1.}else{0.};
    if list==GUEST&&proof.phase==2&&proof.turned<std::f64::consts::PI {
        yaw=(2.6*dt).min(std::f64::consts::PI-proof.turned);proof.turned+=yaw;
    }
    let movement=MovementInput {forward,right,sprint,yaw_rad:yaw,pitch_rad:(target-pitch)*(6.*dt).min(1.),..default()};
    if let Some(mut play)=world.get_resource_mut::<GlobePlay>() {
        play.queued_foot=Some(QueuedFoot {input:RuntimeInput {movement,controls_enabled:true,..default()},dt_s:dt,proof:false});
    }
    if let Some(mut play)=world.get_resource_mut::<NativeSessionPlay>() {
        if let Some((frame,_))=play.queued.as_mut() {
            frame.local=RuntimeInput {movement,controls_enabled:!frame.simulation_paused,..default()};
        }
    }
}
fn picture(world:&mut World) {
    let list=phases(world);
    let proof=world.resource::<SwimProof>();
    let eye=if proof.warm<8. {Eye::Own} else {list.get(proof.phase).map_or(Eye::Own,|p|p.3)};
    native_swim::set_outside(world,eye!=Eye::Own);
    if eye!=Eye::Own {
        let (foot,heading)={let m=world.resource::<GlobePlay>().runtime.movement();(m.foot_body(),m.heading())};
        let frame=world.resource::<Pilot>().frame;
        let up=foot.normalize();
        let right=heading.cross(up);
        let target=foot+up*1.05;
        let at=target+up*0.75+match eye {
            Eye::Side=>right*2.9-heading*0.5,Eye::Front=>heading*2.7-right*1.1,_=>-heading*2.9-right*0.9,
        };
        let view=Transform::from_translation(frame.body_to_local(at).as_vec3())
            .looking_at(frame.body_to_local(target).as_vec3(),frame.vector_to_local(up).as_vec3());
        let mut cameras=world.query_filtered::<&mut Transform,With<GlobalCamera>>();
        if let Ok(mut camera)=cameras.single_mut(world) {*camera=view;}
    }
    let mut proof=world.resource_mut::<SwimProof>();
    if proof.warm<8. {return;}
    let Some(&(name,_,_,_,length,count))=list.get(proof.phase) else {
        // Leave the last pictures time to reach the disk.
        proof.at+=0.;proof.warm+=0.02;
        if proof.warm>1e6||proof.shot>240 {world.write_message(AppExit::Success);return;}
        proof.shot+=1;return;
    };
    let span=if length<0. {8.}else{length.min(12.)};
    if proof.shot<count&&proof.seen>=span*(proof.shot as f64+0.8)/(count as f64+0.2) {
        proof.shot+=1;
        let path=proof.out.join(format!("{name}-{:02}.png",proof.shot));
        world.spawn(Screenshot::primary_window()).observe(save_to_disk(path));
    }
}
