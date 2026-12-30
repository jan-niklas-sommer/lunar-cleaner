//! Camera and marks in metres. Origin is the first actual controlled standing pose.
//! +x = right, +y = up, +z = along the opening view. Rebase-safe even while moving.
use super::*;

#[derive(Resource)]
struct CueOrigin(u64);

#[derive(Resource)]
struct Dolly{
    anchor:DVec3,axis:[DVec3;3],
    path:Vec<[f64;8]>,actions:Vec<[f64;7]>,relative:bool
}
fn from_file<const N:usize>(dir:&Path,file:&str)->Vec<[f64;N]>{
    let p=dir.join(file);
    if !p.exists(){return vec![]}
    let txt=std::fs::read_to_string(p).unwrap();
    txt.lines().filter_map(|line|{
        let line=line.split('#').next()?.trim();
        if line.is_empty(){return None;}
        let v:Vec<_>=line.split_whitespace().map(|n|n.parse::<f64>().unwrap()).collect();
        assert!(v.iter().all(|n|n.is_finite()));
        Some(v.try_into().expect("frame table column count"))
    }).collect()
}
impl Dolly{
    fn point(&self,local:DVec3)->DVec3{
        self.anchor+self.axis[0]*local.x+self.axis[1]*local.y+self.axis[2]*local.z
    }
    fn read(&self,p:DVec3)->DVec3{
        let d=p-self.anchor;
        DVec3::new(self.axis[0].dot(d),self.axis[1].dot(d),self.axis[2].dot(d))
    }
}
pub(super) fn set(world:&mut World,film:&Film){
    if world.contains_resource::<Dolly>(){return;}
    let p=world.resource::<Pilot>();
    let v=world.resource::<WorldView>();
    let origin=v.terrain.ground_position(p.dir).unwrap();
    let up=p.dir;
    let ahead=tangent(p.heading,up);
    let controls=PathBuf::from(parameter("RECIPE","."));
    let rail=Dolly{anchor:origin,axis:[ahead.cross(up).normalize(),up,ahead],
        path:from_file(&controls,"rail.tsv"),actions:from_file(&controls,"controls.tsv"),
        relative:parameter("FOLLOW","0")=="1"};
    println!("CAMERA MARK clock={} seed={} radius={} keys={} acts={}",film.frame,v.terrain.seed(),v.terrain.radius_m(),rail.path.len(),rail.actions.len());
    for b in v.support.buildings(){
        let o=rail.read(b.frame.origin);
        let back=rail.read(b.frame.origin+b.frame.back)-o;
        println!("CAMERA HUT {} {:.3} {:.3} {:.3} {:.3} {:.3}",b.model,o.x,o.y,o.z,back.x,back.z);
    }
    world.insert_resource(rail);
}
pub(super) fn act(world:&mut World,t:u64){
    let Some(rail)=world.get_resource::<Dolly>()else{return;};
    let Some(row)=rail.actions.iter().rev().find(|r|r[0]<=t as f64)else{return;};
    let [_,forward,right,yaw,pitch,heat,sprint]=*row;
    let crouch=parameter("CROUCH","0")=="1";
    let mut session=world.resource_mut::<NativeSessionPlay>();
    let m=session.bridge.runtime().movement();
    let base=rail_heading(m.heading(),m.direction(),yaw);
    let turn=m.heading().cross(base).dot(-m.direction()).atan2(m.heading().dot(base));
    let dy=(pitch-m.pitch()).clamp(-0.035,0.035);
    if let Some((frame,_))=session.queued.as_mut(){
        if !frame.simulation_paused && !frame.local.shop_open&&frame.local.shop.is_none(){
            frame.local=RuntimeInput{movement:MovementInput{
                pitch_rad:dy, yaw_rad:turn.clamp(-0.04,0.04),forward,right,crouch,sprint:sprint>0.,
                ..default()}, heat_held:heat>0.,controls_enabled:true,..default()};
        }
    }
}
fn rail_heading(from:DVec3,up:DVec3,by:f64)->DVec3{
    tangent(from*by.cos()+from.cross(up)*by.sin(),up)
}
fn curve(path:&[[f64;8]],at:f64)->[f64;8]{
    let i=path.partition_point(|p|p[0]<=at);
    if i==0{return path[0];}
    if i==path.len(){return path[i-1];}
    let a=path[i-1];let b=path[i];
    let dt=b[0]-a[0];
    let u=((at-a[0])/dt).clamp(0.,1.);
    let w=u*u*(3.-2.*u);
    std::array::from_fn(|j|{
        let va=if i<2{0.}else{(b[j]-path[i-2][j])*dt/(b[0]-path[i-2][0])};
        let vb=if i+1==path.len(){0.}else{(path[i+1][j]-a[j])*dt/(path[i+1][0]-a[0])};
        a[j]+w*(b[j]-a[j])+u*(1.-u)*((1.-u)*va-u*vb)
    })
}
pub(super) fn camera(world:&mut World){
    if !world.contains_resource::<CueOrigin>() && parameter("ON_SLATE","0")=="1" {
        let path=PathBuf::from(parameter("SYNC","."));
        if path.join("duo-host-001.cue").is_file() && path.join("duo-guest-001.cue").is_file(){
            let clock=world.resource::<Film>().frame;
            println!("CAMERA SLATE {clock}");
            world.insert_resource(CueOrigin(clock));
        }
    }
    let f=world.resource::<Film>();
    let clock=f.frame;
    if f.mode.starts_with("cat"){
        let mode=f.mode.clone();
        home::camera(world,clock,&mode);
        return;
    }
    let Some(rail)=world.get_resource::<Dolly>()else{return;};
    let p=world.resource::<Pilot>();
    let fr=p.frame;
    let here=rail.read(fr.local_to_body(DVec3::ZERO));
    if clock%30==0{
        let ahead=rail.read(fr.local_to_body(DVec3::ZERO)+p.heading)-here;
        println!("CAMERA FOOT {clock} {} {:.3} {:.3} {:.3} {:.4} {:.4} {:.4}",f.ready,here.x,here.y,here.z,ahead.x,ahead.z,p.pitch);
    }
    if rail.path.is_empty(){return;}
    let t=if parameter("ON_SLATE","0")=="1" {
        world.get_resource::<CueOrigin>().map_or(0,|cue|clock.saturating_sub(cue.0))
    }else{f.ready};
    let [_,x,y,z,tx,ty,tz,fov]=curve(&rail.path,t as f64);
    let relative=if rail.relative{here}else{DVec3::ZERO};
    let local=|v|fr.body_to_local(rail.point(v+relative)).as_vec3();
    let eye=local(DVec3::new(x,y,z));
    let target=local(DVec3::new(tx,ty,tz));
    let up=fr.vector_to_local(rail.axis[1]).as_vec3();
    assert!(eye.distance(target)>0.01&&(9.0..=114.).contains(&fov));
    let pose=Transform::from_translation(eye).looking_at(target,up);
    let mut cams=world.query_filtered::<(&mut Transform,&mut Projection),With<GlobalCamera>>();
    let (mut current,mut lens)=cams.single_mut(world).expect("one native camera");
    *current=pose;
    if let Projection::Perspective(lens)=&mut *lens {lens.fov=(fov as f32).to_radians();}
}
