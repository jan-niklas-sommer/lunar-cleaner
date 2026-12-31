//! E293 actual native settings. Single primary window feeds both local
//! split views; no alternate render owner or simulated monitor catalog.
use super::*;
use cozy_menu::display_contract::*;
use bevy::{
    render::{Render,RenderApp,RenderSystems,view::window::{ExtractedWindow,SurfaceData}},
    time::TimeSystems,
    window::{Monitor,MonitorSelection,OnMonitor,VideoMode,VideoModeSelection,WindowMode,WindowPosition,
        WindowMoved,WindowResized,WindowScaleFactorChanged,WindowBackendScaleFactorChanged},
    winit::{WINIT_WINDOWS,WinitMonitors},
};
use std::{
    collections::{BTreeMap,BTreeSet},sync::{Arc,Mutex},time::{Duration,Instant},
};
use winit::{monitor::MonitorHandle,window::Fullscreen};

const APPLY_TIMEOUT:Duration=Duration::from_secs(15);
const ROLLBACK_TIMEOUT:Duration=Duration::from_secs(5);
const STABLE:Duration=Duration::from_millis(250);
/// A hidden fieldbook never confirms display commands. Still poll at a
/// bounded cadence in case the backend does not report a monitor event.
const IDLE_READ_INTERVAL:Duration=Duration::from_secs(1);
const MAX_MONITORS:usize=64;
const PRESETS:&[(u32,u32)]=&[(640,480),(800,600),(960,540),(1024,576),(1280,720),(1280,800),(1366,768),
    (1600,900),(1920,1080),(1920,1200),(2560,1080),(2560,1440),(2560,1600),
    (3440,1440),(3840,1600),(3840,2160),(5120,1440)];

#[derive(Clone,Copy)]
struct RenderRead{physical:UVec2,present:PresentMode,serial:u64,at:Instant}
#[derive(Resource,Clone,Default)]
struct RenderWitness(Arc<Mutex<Option<RenderRead>>>);
/// This is the actual renderer's extracted present request with a usable
/// surface. Bevy's SurfaceData hides the effective fallback present mode, so
/// never claim AutoNoVsync is confirmed hardware VSync off.
fn render_read(mut serial:Local<u64>,bridge:Res<RenderWitness>,
    windows:Query<(&ExtractedWindow,Has<SurfaceData>),With<PrimaryWindow>>){
    let Ok(mut slot)=bridge.0.try_lock()else{return;};
    let Ok((window,surface))=windows.single()else{*slot=None;return;};
    if !surface||window.swap_chain_texture_format.is_none()||window.swap_chain_texture.is_none(){*slot=None;return;}
    *serial=serial.wrapping_add(1);
    *slot=Some(RenderRead{physical:UVec2::new(window.physical_width,window.physical_height),
        present:window.present_mode,serial:*serial,at:Instant::now()});
}
fn requested_present(sync:SyncMode)->PresentMode{match sync{
    SyncMode::Vsync=>PresentMode::Fifo,SyncMode::AutoNoVsync=>PresentMode::AutoNoVsync}}
fn sync_request(present:PresentMode)->Option<SyncMode>{match present{
    PresentMode::AutoVsync|PresentMode::Fifo|PresentMode::FifoRelaxed=>Some(SyncMode::Vsync),
    PresentMode::AutoNoVsync|PresentMode::Immediate|PresentMode::Mailbox=>Some(SyncMode::AutoNoVsync),
}}
#[derive(Resource)]
struct FramePacer{
    cap:FrameCap,last:Option<Instant>,measurement_start:Option<Instant>,frames:u32,measured:Option<f64>,
}
impl Default for FramePacer{fn default()->Self{Self{cap:FrameCap::Unlimited,last:None,
    measurement_start:None,frames:0,measured:None}}}
impl FramePacer{
    fn select(&mut self,cap:FrameCap){if cap.valid()&&self.cap!=cap{
        self.cap=cap;self.last=None;self.measurement_start=None;self.frames=0;self.measured=None;}}
    fn remaining(cap:FrameCap,last:Option<Instant>,now:Instant)->Option<Duration>{
        let interval=Duration::from_secs_f64(1.0/f64::from(cap.fps()?));
        interval.checked_sub(now.saturating_duration_since(last?)).filter(|d|!d.is_zero())
    }
    fn step(&mut self,focused:bool){
        // Winit may continue driving the event loop in the background.
        // Honor the same cap on every actual frame, even when unfocused.
        if let Some(wait)=Self::remaining(self.cap,self.last,Instant::now()){
            std::thread::sleep(wait);
        }
        let now=Instant::now();self.last=Some(now);
        // Keep the cadence label scoped to foreground measurements, not
        // the limiter itself. TimeSystems samples after the sleep.
        if !focused{self.measurement_start=None;self.frames=0;self.measured=None;return;}
        let start=*self.measurement_start.get_or_insert(now);
        let duration=now.duration_since(start);
        if duration>=Duration::from_secs(1){
            let cadence=f64::from(self.frames)/duration.as_secs_f64();
            self.measured=(cadence.is_finite()&&cadence>0.).then_some(cadence);
            self.measurement_start=Some(now);self.frames=0;
        }
        self.frames=self.frames.saturating_add(1);
    }
}
fn pace(window:Query<&Window,With<PrimaryWindow>>,mut pacer:ResMut<FramePacer>){
    pacer.step(window.single().is_ok_and(|w|w.focused));
}
struct NativeMonitor{entity:Entity,handle:MonitorHandle,public:DisplayMonitor}
#[derive(Clone)]
struct OsRead{entity:Entity,monitor:MonitorHandle,mode:DisplayMode,resolution:DisplayResolution}
fn actual_os(world:&mut World)->Option<OsRead>{
    let mut query=world.query_filtered::<Entity,(With<PrimaryWindow>,With<Window>)>();
    let entity=query.single(world).ok()?;
    WINIT_WINDOWS.with_borrow(|windows|{
        let window=windows.get_window(entity)?;
        let size=window.inner_size();
        let (mode,monitor,refresh,depth)=match window.fullscreen(){
            None=>(DisplayMode::Windowed,window.current_monitor()?,None,None),
            Some(Fullscreen::Borderless(monitor))=>(DisplayMode::Borderless,monitor.or_else(||window.current_monitor())?,None,None),
            Some(Fullscreen::Exclusive(video))=>{
                let expected=video.size();
                if size!=expected{return None;}
                (DisplayMode::Exclusive,video.monitor(),Some(video.refresh_rate_millihertz()),Some(video.bit_depth()))
            }
        };
        let resolution=DisplayResolution{width:size.width,height:size.height,refresh_millihertz:refresh,bit_depth:depth};
        resolution.valid(mode).then_some(OsRead{entity,monitor,mode,resolution})
    })
}
/// Selection never uses volatile Bevy Entity bits or untrusted index alone.
/// Monitor name and OS physical origin are stable across resolution changes.
/// If an identical key appears twice the catalog does not offer either.
fn monitor_key(handle:&MonitorHandle)->Option<String>{
    let p=handle.position();let name=handle.name().unwrap_or_default();
    if name.len()>96{return None;}
    let bytes=name.as_bytes().iter().map(|b|format!("{b:02x}")).collect::<String>();
    Some(format!("monitor:{}:{}:{}",p.x,p.y,bytes))
}
fn clean_name(handle:&MonitorHandle)->String{
    let name=handle.name().unwrap_or_else(||"Display".into()).chars().filter(|c|!c.is_control()).take(96).collect::<String>();
    if name.is_empty(){"Display".into()}else{name}
}
#[derive(Clone,Copy)]
struct Desktop{size:UVec2,refresh:Option<u32>}
struct CachedModes{
    key:String,size:UVec2,refresh:Option<u32>,component_tick:u32,polled:Instant,exact:Vec<DisplayResolution>,
}
fn native_resolution(v:VideoMode)->DisplayResolution{
    DisplayResolution{width:v.physical_size.x,height:v.physical_size.y,
        refresh_millihertz:Some(v.refresh_rate_millihertz),bit_depth:Some(v.bit_depth)}
}
fn monitor_catalog(world:&mut World,os:Option<&OsRead>,desktop:&mut BTreeMap<String,Desktop>,
    frozen_desktops:&BTreeSet<String>,cache:&mut BTreeMap<Entity,CachedModes>)->Vec<NativeMonitor>{
    let split=world.get_resource::<NativeSessionPlay>().is_some_and(|p|p.bridge.local_split_selected());
    let handles={
        let mut query=world.query::<(Entity,Ref<Monitor>)>();
        let rows=query.iter(world).take(MAX_MONITORS+1).map(|(e,m)|{
            let tick=m.last_changed().get();
            // The component is already the actual Winit mode enumeration.
            // Copy its bounded list only on addition or real component change.
            let seed=cache.get(&e).is_none_or(|c|c.component_tick!=tick)
                .then(||m.video_modes.iter().copied().take(4096).collect::<Vec<_>>());
            (e,tick,seed)
        }).collect::<Vec<_>>();
        let Some(native)=world.get_resource::<WinitMonitors>()else{return Vec::new();};
        if rows.len()>MAX_MONITORS{return Vec::new();}
        rows.into_iter().filter_map(|(e,tick,seed)|Some((e,native.find_entity(e)?,tick,seed))).collect::<Vec<_>>()
    };
    let mut ordered=Vec::new();let mut keys=BTreeSet::new();let mut duplicates=BTreeSet::new();
    for (entity,handle,tick,seed) in handles{
        if let Some(key)=monitor_key(&handle){
            if !keys.insert(key.clone()){duplicates.insert(key.clone());}
            ordered.push((key,entity,handle,tick,seed));
        }
    }
    ordered.retain(|(key,_,_,_,_)|!duplicates.contains(key));
    ordered.sort_by(|a,b|a.0.cmp(&b.0));
    desktop.retain(|key,_|keys.contains(key)&&!duplicates.contains(key));
    let live=ordered.iter().map(|(_,e,_,_,_)|*e).collect::<BTreeSet<_>>();
    cache.retain(|e,_|live.contains(e));
    ordered.into_iter().enumerate().filter_map(|(index,(key,entity,handle,tick,seed))|{
        let size=handle.size();let current_size=UVec2::new(size.width,size.height);
        let now=Instant::now();
        let previous=cache.get(&entity);
        let poll_refresh=previous.is_none_or(|c|c.key!=key||c.size!=current_size||c.component_tick!=tick
            ||now.saturating_duration_since(c.polled)>=Duration::from_secs(1));
        let refresh=if poll_refresh{handle.refresh_rate_millihertz()}else{previous.and_then(|c|c.refresh)};
        let exclusive=os.is_some_and(|o|o.mode==DisplayMode::Exclusive&&o.monitor==handle);
        // Keep real desktop mode across own exclusive switch (Windows can
        // change Monitor.size while exclusively driving a display).
        if !exclusive&&!frozen_desktops.contains(&key)&&(os.is_some()||!desktop.contains_key(&key)){
            desktop.insert(key.clone(),Desktop{size:current_size,refresh});
        }
        let desk=desktop.get(&key).copied()?;
        if !DisplayResolution::windowed(desk.size.x,desk.size.y).valid(DisplayMode::Borderless){return None;}
        let scale=handle.scale_factor();
        if !scale.is_finite()||scale<=0.{return None;}
        let split_usable=|r:DisplayResolution|!split||split_extent_usable(r.width,r.height,scale);
        let mut windowed=BTreeSet::new();
        // Windowed presets leave space for system decorations/taskbar. A
        // manually resized actual safe window is also a valid rollback source.
        let max_width=desk.size.x.saturating_sub(32);
        let max_height=desk.size.y.saturating_sub(96);
        let allowed_windowed=|r:DisplayResolution|r.valid(DisplayMode::Windowed)
            &&r.width<=max_width&&r.height<=max_height
            &&f64::from(r.width)/scale>=640.&&f64::from(r.height)/scale>=480.;
        for &(w,h) in PRESETS{let r=DisplayResolution::windowed(w,h);if allowed_windowed(r){windowed.insert(r);}}
        if let Some(o)=os.filter(|o|o.monitor==handle&&o.mode==DisplayMode::Windowed){
            if o.resolution.width<=desk.size.x&&o.resolution.height<=desk.size.y
                &&o.resolution.valid(DisplayMode::Windowed)&&split_usable(o.resolution){windowed.insert(o.resolution);}
        }
        let refresh_cache=cache.get(&entity).is_none_or(|c|c.component_tick!=tick||c.key!=key
            ||c.size!=current_size||c.refresh!=refresh);
        if refresh_cache{
            let mut exact=BTreeSet::new();
            if cfg!(target_os="windows"){
                if let Some(seed)=seed{
                    // Bevy already obtained the modes when this real monitor
                    // appeared or changed; avoid a duplicate Win32 enumeration.
                    for mode in seed{
                        let r=native_resolution(mode);
                        if r.valid(DisplayMode::Exclusive){exact.insert(r);}
                    }
                }else{
                    // Same handle, actual externally changed size/refresh:
                    // refresh once for this hardware change, never every frame.
                    for mode in handle.video_modes().take(4096){
                        let size=mode.size();let r=DisplayResolution{width:size.width,height:size.height,
                            refresh_millihertz:Some(mode.refresh_rate_millihertz()),bit_depth:Some(mode.bit_depth())};
                        if r.valid(DisplayMode::Exclusive){exact.insert(r);}
                    }
                }
            }
            cache.insert(entity,CachedModes{key:key.clone(),size:current_size,refresh,component_tick:tick,polled:now,
                exact:exact.into_iter().collect()});
        }else if poll_refresh{
            if let Some(entry)=cache.get_mut(&entity){entry.polled=now;}
        }
        let exact=cache.get(&entity)?.exact.iter().copied().filter(|r|split_usable(*r)).collect();
        Some(NativeMonitor{entity,public:DisplayMonitor{index:index as u16,key,name:clean_name(&handle),
            width:desk.size.x,height:desk.size.y,refresh_millihertz:desk.refresh,
            borderless_available:split_usable(DisplayResolution::windowed(desk.size.x,desk.size.y)),
            windowed_modes:windowed.into_iter().collect(),exclusive_modes:exact},handle})
    }).collect()
}
fn actual_settings(os:&OsRead,catalog:&[NativeMonitor],render:RenderRead,cap:FrameCap)->Option<DisplaySettings>{
    if render.physical!=UVec2::new(os.resolution.width,os.resolution.height)
        ||render.at.elapsed()>Duration::from_secs(3){return None;}
    let m=catalog.iter().find(|m|m.handle==os.monitor)?;
    let r=os.resolution;
    let actual=DisplaySettings{mode:os.mode,width:r.width,height:r.height,refresh_millihertz:r.refresh_millihertz,
        bit_depth:r.bit_depth,monitor_index:m.public.index,monitor_key:m.public.key.clone(),sync:sync_request(render.present)?,frame_cap:cap};
    actual.validate().then_some(actual)
}
fn read_render(world:&World)->Option<RenderRead>{
    let bridge=world.get_resource::<RenderWitness>()?;
    let slot=bridge.0.try_lock().ok()?;*slot
}
fn display_window(world:&mut World)->Option<Entity>{
    let mut query=world.query_filtered::<Entity,(With<Window>,With<PrimaryWindow>)>();query.single(world).ok()
}
fn split_extent_usable(width:u32,height:u32,scale:f64)->bool{
    scale.is_finite()&&scale>0.&&width>=640&&height>=480&&f64::from(width)/scale>=640.&&f64::from(height)/scale>=480.
}
fn apply_window(world:&mut World,catalog:&[NativeMonitor],s:&DisplaySettings)->Result<(),String>{
    let m=catalog.iter().find(|m|m.public.index==s.monitor_index&&m.public.key==s.monitor_key).ok_or("selection monitor disappeared")?;
    if world.get_resource::<NativeSessionPlay>().is_some_and(|p|p.bridge.local_split_selected())
        &&!split_extent_usable(s.width,s.height,m.handle.scale_factor()){
        return Err("Local split needs at least 640x480 logical screen pixels".into());
    }
    let entity=display_window(world).ok_or("primary display unavailable")?;
    let monitor=MonitorSelection::Entity(m.entity);
    let r=s.resolution();
    // FPS-only and VSync-only edits must not recenter a window or
    // recreate an exclusive swapchain by rewriting its unchanged mode.
    let geometry_change=!actual_os(world).is_some_and(|o|o.monitor==m.handle&&o.mode==s.mode&&o.resolution==r);
    {
        let mut window=world.get_mut::<Window>(entity).ok_or("primary Window vanished")?;
        if geometry_change{match s.mode{
            DisplayMode::Windowed=>{
                window.mode=WindowMode::Windowed;
                window.position=WindowPosition::Centered(monitor);
                window.resolution.set_physical_resolution(r.width,r.height);
            }
            DisplayMode::Borderless=>window.mode=WindowMode::BorderlessFullscreen(monitor),
            DisplayMode::Exclusive=>{
                let refresh=r.refresh_millihertz.ok_or("exclusive refresh missing")?;
                let depth=r.bit_depth.ok_or("exclusive bit depth missing")?;
                // Recheck hardware modes immediately before applying. No
                // invented VideoMode or automatic downgrade to borderless.
                if !m.handle.video_modes().take(4096).any(|v|v.size().width==r.width&&v.size().height==r.height
                    &&v.refresh_rate_millihertz()==refresh&&v.bit_depth()==depth){return Err("exclusive mode disappeared".into());}
                window.mode=WindowMode::Fullscreen(monitor,VideoModeSelection::Specific(VideoMode{
                    physical_size:UVec2::new(r.width,r.height),refresh_rate_millihertz:refresh,bit_depth:depth}));
            }
        }
        }
        let wanted=requested_present(s.sync);
        if window.present_mode!=wanted{window.present_mode=wanted;}
    }
    world.resource_mut::<FramePacer>().select(s.frame_cap);
    Ok(())
}

#[derive(Clone)]
struct Transaction{
    requested:DisplaySettings,previous:DisplaySettings,started:Instant,
    serial:u64,stable_since:Option<(Instant,u64)>,latest_serial:Option<u64>,restoring:bool,
}
impl Transaction{
    fn observe(&mut self,actual:Option<&DisplaySettings>,render:Option<RenderRead>,now:Instant)->bool{
        let matching=render.filter(|r|actual==Some(&self.requested)
            &&r.serial>self.serial&&r.at>=self.started&&r.at<=now
            &&now.saturating_duration_since(r.at)<=Duration::from_secs(1)
            &&r.present==requested_present(self.requested.sync));
        let Some(sample)=matching else{self.stable_since=None;self.latest_serial=None;return false;};
        if self.latest_serial.is_some_and(|serial|sample.serial<serial){
            self.stable_since=None;self.latest_serial=None;return false;
        }
        // Time from real render witnesses, not repeated polling of a stale
        // single frame. At least two increasing samples must span the window.
        let (first_at,first_serial)=*self.stable_since.get_or_insert((sample.at,sample.serial));
        self.latest_serial=Some(sample.serial);
        sample.serial>first_serial&&sample.at.saturating_duration_since(first_at)>=STABLE
    }
    fn timed_out(&self,now:Instant)->bool{now.saturating_duration_since(self.started)>=APPLY_TIMEOUT}
    fn seconds_left(&self,now:Instant)->u32{
        APPLY_TIMEOUT.saturating_sub(now.saturating_duration_since(self.started)).as_secs_f64().ceil() as u32
    }
}
struct Reverting{wanted:Option<DisplaySettings>,started:Instant,used_fallback:bool}
#[derive(Resource,Default)]
struct DisplayRuntime{
    desktops:BTreeMap<String,Desktop>,
    monitor_modes:BTreeMap<Entity,CachedModes>,
    // OS inner size and video mode may change asynchronously during a switch.
    // Preserve known real desktop dimensions through the entire transaction
    // (including rollback from an exclusive mode), not only steady state.
    frozen_desktops:BTreeSet<String>,
    queued:Option<DisplayCommand>,
    transaction:Option<Transaction>,
    reverting:Option<Reverting>,
    restore:Option<(DisplaySettings,Instant)>,
    restore_seen:bool,
    last_valid:Option<DisplaySettings>,
    confirmed:Option<DisplaySettings>,
    status:Option<String>,
    last_full_read:Option<Instant>,
}
impl DisplayRuntime{
    fn needs_full_read(&self,now:Instant,menu_visible:bool,device_changed:bool)->bool{
        menu_visible||device_changed||self.queued.is_some()||self.transaction.is_some()
            ||self.reverting.is_some()||self.restore.is_some()
            ||self.last_full_read.is_none_or(|last|now.saturating_duration_since(last)>=IDLE_READ_INTERVAL)
    }
    /// Remember only previously real (or previously persisted confirmed)
    /// custom windowed size, not arbitrary future dimensions. Revalidate
    /// monitor bounds and minimum actual logical size before reuse.
    fn known_windowed(&self,monitors:&mut [NativeMonitor]){
        let mut known=Vec::new();
        known.extend(self.last_valid.iter());
        known.extend(self.confirmed.iter());
        known.extend(self.restore.as_ref().map(|(s,_)|s));
        if let Some(t)=&self.transaction{known.push(&t.previous);}
        if let Some(r)=&self.reverting{known.extend(r.wanted.iter());}
        for s in known{
            if s.mode!=DisplayMode::Windowed||!s.validate(){continue;}
            if let Some(m)=monitors.iter_mut().find(|m|m.public.key==s.monitor_key){
                let scale=m.handle.scale_factor();
                if s.width<=m.public.width&&s.height<=m.public.height
                    &&f64::from(s.width)/scale>=640.&&f64::from(s.height)/scale>=480.{
                    let r=s.resolution();
                    if !m.public.windowed_modes.contains(&r){m.public.windowed_modes.push(r);m.public.windowed_modes.sort_unstable();}
                }
            }
        }
    }
    fn start(&mut self,world:&mut World,catalog:&[NativeMonitor],read:&DisplayReadback,
        selected:DisplaySettings,restore:bool,now:Instant,serial:u64)->Result<(),String>{
        if self.transaction.is_some()||self.reverting.is_some(){return Err("another display transition is already running".into());}
        if !read.supports(&selected){return Err("actual display catalog does not support requested mode".into());}
        let before=read.current.clone().filter(|s|read.supports(s))
            .or_else(||self.last_valid.clone().and_then(|s|read.remap_preference(s)))
            .ok_or("no current valid rollback display")?;
        apply_window(world,catalog,&selected)?;
        if selected.mode==DisplayMode::Exclusive{self.frozen_desktops.insert(selected.monitor_key.clone());}
        if before.mode==DisplayMode::Exclusive{self.frozen_desktops.insert(before.monitor_key.clone());}
        self.transaction=Some(Transaction{requested:selected,previous:before,started:now,serial,stable_since:None,latest_serial:None,restoring:restore});
        self.status=Some(if restore{"Restoring confirmed display; checking actual window and renderer"}
            else{"Applying display; confirm only when actual window and renderer match"}.into());
        Ok(())
    }
    fn accept(&mut self,tx:Transaction){
        self.last_valid=Some(tx.requested.clone());self.confirmed=Some(tx.requested);
        self.status=Some(if tx.restoring{"Stored display restored and verified"}else{"Display confirmed"}.into());
    }
    fn rollback(&mut self,world:&mut World,catalog:&[NativeMonitor],read:&DisplayReadback,
        wanted:DisplaySettings,now:Instant,reason:&str){
        // Attempt original monitor and mode only if it still exists. Do
        // not reopen an unplugged display, choose an unrelated exclusive
        // mode or retain unconfirmed settings as persisted preferences.
        if let Some(valid)=read.remap_preference(wanted){
            if apply_window(world,catalog,&valid).is_ok(){
                self.reverting=Some(Reverting{wanted:Some(valid),started:now,used_fallback:false});
                self.status=Some(format!("{reason}; reverting to last valid display"));
                return;
            }
        }
        self.safe_fallback(world,catalog,read,now,reason);
    }
    fn safe_fallback(&mut self,world:&mut World,catalog:&[NativeMonitor],read:&DisplayReadback,now:Instant,reason:&str){
        let selected=read.current.as_ref().and_then(|s|catalog.iter().find(|m|m.public.key==s.monitor_key)).or_else(||catalog.first());
        // Hardware/monitor recovery can lower the resolution, but must never
        // silently replace the player's frame pacing with a 60 Hz/VSync lock.
        let prior=self.confirmed.as_ref().or(self.last_valid.as_ref());
        let sync=prior.map_or(SyncMode::AutoNoVsync,|s|s.sync);
        let frame_cap=prior.map_or(world.resource::<FramePacer>().cap,|s|s.frame_cap);
        let target=selected.and_then(|m|{
            let r=m.public.windowed_modes.iter().copied().filter(|r|r.width<=1280&&r.height<=800)
                .max_by_key(|r|u64::from(r.width)*u64::from(r.height))?;
            Some(DisplaySettings{mode:DisplayMode::Windowed,width:r.width,height:r.height,refresh_millihertz:None,bit_depth:None,
                monitor_index:m.public.index,monitor_key:m.public.key.clone(),sync,frame_cap})
        });
        let wanted=target.filter(|s|read.supports(s)&&apply_window(world,catalog,s).is_ok());
        if wanted.is_none(){
            // Last-resort ordinary window, no unsupported exclusive mode
            // and no guessed monitor identifier. Verified readback remains
            // unavailable until hardware actually returns a usable window.
            if let Some(entity)=display_window(world){
                if let Some(mut window)=world.get_mut::<Window>(entity){
                    window.mode=WindowMode::Windowed;window.position=WindowPosition::Centered(MonitorSelection::Primary);
                    window.resolution.set_physical_resolution(960,540);
                    window.present_mode=requested_present(sync);
                }
            }
            world.resource_mut::<FramePacer>().select(frame_cap);
        }
        self.reverting=Some(Reverting{wanted,started:now,used_fallback:true});
        self.status=Some(format!("{reason}; original device unavailable, recovering safe window"));
    }
    fn tick(&mut self,world:&mut World){
        let now=Instant::now();
        self.last_full_read=Some(now);
        let os=actual_os(world);
        let mut catalog=monitor_catalog(world,os.as_ref(),&mut self.desktops,&self.frozen_desktops,&mut self.monitor_modes);
        self.known_windowed(&mut catalog);
        let render=read_render(world);
        let (cap,measured)={let p=world.resource::<FramePacer>();(p.cap,p.measured)};
        let current=os.as_ref().zip(render).and_then(|(o,r)|actual_settings(o,&catalog,r,cap));
        let effective_vsync=render.filter(|r|r.at.elapsed()<=Duration::from_secs(3))
            .and_then(|r|(r.present==PresentMode::Fifo&&current.is_some()).then_some(true));
        let mut read=DisplayReadback{current,monitors:catalog.iter().map(|m|m.public.clone()).collect(),
            pending:None,confirmed:self.confirmed.clone(),status:self.status.clone(),
            supported_sync_modes:SyncMode::ALL.to_vec(),frame_caps:FrameCap::ALL.to_vec(),
            adjustable_frame_cap:true,effective_vsync,measured_fps:measured};
        if let Some(mut tx)=self.transaction.take(){
            let ready=tx.observe(read.current.as_ref(),render,now);
            let decision=self.queued.take();
            let timed_out=tx.timed_out(now);
            if timed_out||matches!(decision,Some(DisplayCommand::Cancel)){
                self.rollback(world,&catalog,&read,tx.previous,now,if timed_out{"Display confirmation timed out"}else{"Display change cancelled"});
            }else if ready&&(tx.restoring||matches!(decision,Some(DisplayCommand::Confirm))){
                self.accept(tx);
            }else{
                if matches!(decision,Some(DisplayCommand::Confirm)){
                    self.status=Some("Display not yet confirmed by actual OS and renderer".into());
                }
                read.pending=Some(DisplayPending{requested:tx.requested.clone(),seconds_remaining:tx.seconds_left(now),can_confirm:ready&&!tx.restoring});
                self.transaction=Some(tx);
            }
        }else if let Some(r)=self.reverting.take(){
            self.queued=None;
            let restored=match &r.wanted{
                Some(wanted)=>read.current.as_ref()==Some(wanted),
                None=>read.current.as_ref().is_some_and(|s|s.mode==DisplayMode::Windowed&&read.supports(s)),
            }&&render.is_some_and(|v|v.at>=r.started);
            if restored{
                self.last_valid=read.current.clone();
                self.status=Some(if r.used_fallback{"Safe window restored; old preference not silently replaced"}
                    else{"Previous display restored"}.into());
            }else if now.saturating_duration_since(r.started)>=ROLLBACK_TIMEOUT{
                if !r.used_fallback{self.safe_fallback(world,&catalog,&read,now,"Previous display no longer responds");}
                else{self.status=Some("Safe window requested; actual display readback still unavailable".into());}
            }else{self.reverting=Some(r);}
        }else{
            // External user window resizing is an actual valid rollback base;
            // it does not silently overwrite the private confirmed preference.
            if let Some(actual)=read.current.clone().filter(|s|read.supports(s)){
                self.last_valid=Some(actual.clone());
                // Only an explicit Apply/Confirm or previously confirmed
                // successful restore is a new confirmed private preference.
            }
            if let Some((stored,queued_at))=self.restore.take(){
                if let Some(selected)=read.remap_preference(stored.clone()){
                    if read.current.is_some(){
                        let serial=render.map_or(0,|r|r.serial);
                        if let Err(e)=self.start(world,&catalog,&read,selected,true,now,serial){self.status=Some(e);}
                    }else if queued_at.elapsed()<APPLY_TIMEOUT{self.restore=Some((stored,queued_at));}
                    else{self.status=Some("Stored display skipped: actual startup readback unavailable".into());}
                }else if queued_at.elapsed()<APPLY_TIMEOUT{self.restore=Some((stored,queued_at));}
                else{self.status=Some("Stored display skipped: monitor or mode unavailable".into());}
                self.queued=None;
            }else if let Some(action)=self.queued.take(){
                if let DisplayCommand::Apply(selected)=action{
                    if let Err(e)=self.start(world,&catalog,&read,selected,false,now,render.map_or(0,|r|r.serial)){
                        self.status=Some(e);
                    }
                }
            }
        }
        // Publish pending immediately; the renderer catches up asynchronously.
        if read.pending.is_none(){if let Some(tx)=&self.transaction{
            read.pending=Some(DisplayPending{requested:tx.requested.clone(),seconds_remaining:tx.seconds_left(now),can_confirm:false});
        }}
        if self.transaction.is_none()&&self.reverting.is_none(){self.frozen_desktops.clear();}
        read.confirmed=self.confirmed.clone();
        read.status=self.status.clone();
        let mut exposed=world.resource_mut::<DisplayReadback>();
        if *exposed!=read{*exposed=read;}
    }
}
/// Native Winit geometry/topology witnesses. Consume all events in each
/// reader; no stale device event can be lost through a short-circuit.
#[derive(Resource,Default)]
struct DisplayDirty(bool);
fn display_device_changed(
    primary:Query<Entity,With<PrimaryWindow>>,
    mut moved:MessageReader<WindowMoved>,mut resized:MessageReader<WindowResized>,
    mut scale:MessageReader<WindowScaleFactorChanged>,mut backend_scale:MessageReader<WindowBackendScaleFactorChanged>,
    monitors:Query<(),Changed<Monitor>>,
    on_monitor:Query<(),(With<PrimaryWindow>,Changed<OnMonitor>)>,
    mut removed:RemovedComponents<Monitor>,mut dirty:ResMut<DisplayDirty>,
){
    let primary=primary.single().ok();
    let changed_move=moved.read().filter(|v|Some(v.window)==primary).count()!=0;
    let changed_size=resized.read().filter(|v|Some(v.window)==primary).count()!=0;
    let changed_scale=scale.read().filter(|v|Some(v.window)==primary).count()!=0;
    let changed_backend_scale=backend_scale.read().filter(|v|Some(v.window)==primary).count()!=0;
    let changed_topology=removed.read().count()!=0;
    if changed_move||changed_size||changed_scale||changed_backend_scale||changed_topology
        ||!monitors.is_empty()||!on_monitor.is_empty(){dirty.0=true;}
}
fn fresh_read(world:&mut World){
    world.resource_scope(|world,mut runtime:Mut<DisplayRuntime>|runtime.tick(world));
    if let Some(mut dirty)=world.get_resource_mut::<DisplayDirty>(){if dirty.0{dirty.0=false;}}
}
fn update(world:&mut World){
    let menu_visible=world.get_resource::<cozy_menu::FieldState>().is_some_and(|s|!s.is_hidden());
    let device_changed=world.get_resource::<DisplayDirty>().is_some_and(|d|d.0);
    // Drop out before any native handle queries or monitor/settings clones.
    // Menu-open and safety paths retain their original per-frame readbacks.
    if world.resource::<DisplayRuntime>().needs_full_read(Instant::now(),menu_visible,device_changed){
        fresh_read(world);
    }
}
/// No private preference yet: do not impose VSync or a software cap. The
/// E293 confirmed-preference owner restores explicit settings after readback.
fn default_present(mut windows:Query<&mut Window,With<PrimaryWindow>>){
    if let Ok(mut window)=windows.single_mut(){
        if window.present_mode==PresentMode::AutoVsync{window.present_mode=PresentMode::AutoNoVsync;}
    }
}
pub(super) fn install(app:&mut App){
    if app.world().contains_resource::<DisplayRuntime>(){return;}
    let witness=RenderWitness::default();
    app.insert_resource(witness.clone()).init_resource::<DisplayRuntime>().init_resource::<FramePacer>()
        .init_resource::<DisplayReadback>().init_resource::<DisplayDirty>().add_systems(Startup,default_present).add_systems(First,pace.before(TimeSystems)).add_systems(Update,(display_device_changed,update).chain());
    if let Some(render)=app.get_sub_app_mut(RenderApp){
        render.insert_resource(witness).add_systems(Render,render_read
            .after(bevy::render::view::window::prepare_windows).before(RenderSystems::Render));
    }
}
pub(super) fn read(world:&World)->DisplayReadback{world.get_resource::<DisplayReadback>().cloned().unwrap_or_default()}
pub(super) fn preferred(world:&World)->Option<DisplaySettings>{
    world.get_resource::<DisplayRuntime>().and_then(|r|r.confirmed.clone())
}
/// Persisted prior confirmed setting: wait real Winit/renderer, revalidate
/// exact current hardware, then automatically accept only verified restore.
/// First interactive Apply still requires its own new explicit confirmation.
pub(super) fn restore_preferred(world:&mut World,settings:DisplaySettings)->Result<(),String>{
    if !settings.validate(){return Err("invalid stored display preference".into());}
    let mut runtime=world.get_resource_mut::<DisplayRuntime>().ok_or("native display not installed")?;
    if runtime.restore_seen||runtime.transaction.is_some()||runtime.reverting.is_some()||runtime.queued.is_some(){
        return Err("display restore already selected or busy".into());
    }
    runtime.restore_seen=true;runtime.restore=Some((settings,Instant::now()));Ok(())
}
pub(super) fn command(world:&mut World,action:DisplayCommand)->Result<(),String>{
    // Do not reject or accept a real request solely because it arrived
    // before this frame's menu-open/monitor read. Never process another
    // queued command or an active recovery from inside this preflight.
    let native=world.get_resource::<DisplayRuntime>().ok_or("native display not installed")?;
    if matches!(&action,DisplayCommand::Apply(_)|DisplayCommand::Confirm)
        &&native.queued.is_none()&&native.restore.is_none()&&native.reverting.is_none(){
        fresh_read(world);
    }
    let read=read(world);
    let mut runtime=world.get_resource_mut::<DisplayRuntime>().ok_or("native display not installed")?;
    if runtime.restore.is_some()||runtime.reverting.is_some(){return Err("display restore or rollback in progress".into());}
    match &action{
        DisplayCommand::Apply(s)=>{
            if runtime.transaction.is_some()||runtime.queued.is_some(){return Err("display change already pending".into());}
            if read.current.is_none()||!read.supports(s){return Err("actual display mode unavailable".into());}
        }
        DisplayCommand::Confirm=>{
            if runtime.queued.is_some()||!read.pending.as_ref().is_some_and(|p|p.can_confirm){return Err("display cannot yet be confirmed".into());}
        }
        DisplayCommand::Cancel=>{
            if matches!(runtime.queued,Some(DisplayCommand::Apply(_)))&&runtime.transaction.is_none(){
                runtime.queued=None;return Ok(());
            }
            if runtime.transaction.is_none(){return Err("no pending display change".into());}
        }
    }
    runtime.queued=Some(action);Ok(())
}
#[cfg(test)]
mod tests{
    use super::*;
    fn setting()->DisplaySettings{DisplaySettings{mode:DisplayMode::Windowed,width:1280,height:720,
        refresh_millihertz:None,bit_depth:None,monitor_index:0,monitor_key:"monitor:0:0:4162".into(),
        sync:SyncMode::Vsync,frame_cap:FrameCap::Fps60}}
    #[test]
    fn only_actual_new_render_and_os_match_can_enable_display_confirmation(){
        let now=Instant::now();let s=setting();let mut tx=Transaction{requested:s.clone(),previous:s.clone(),
            started:now,serial:3,stable_since:None,latest_serial:None,restoring:false};
        let stale=RenderRead{physical:UVec2::new(1280,720),present:PresentMode::Fifo,serial:3,at:now};
        assert!(!tx.observe(Some(&s),Some(stale),now));
        let fresh=RenderRead{serial:4,..stale};
        assert!(!tx.observe(Some(&s),Some(fresh),now));
        assert!(!tx.observe(Some(&s),Some(fresh),now+STABLE)); // stale single witness
        let later=RenderRead{serial:5,at:now+STABLE,..fresh};
        assert!(tx.observe(Some(&s),Some(later),now+STABLE));
        let other=DisplaySettings{width:1920,..s.clone()};
        assert!(!tx.observe(Some(&other),Some(fresh),now+STABLE));
        assert!(!tx.observe(Some(&s),Some(RenderRead{present:PresentMode::AutoNoVsync,..fresh}),now+STABLE));
        assert_eq!(tx.seconds_left(now+APPLY_TIMEOUT),0);
        assert!(tx.timed_out(now+APPLY_TIMEOUT));
    }
    #[test]
    fn split_display_rejects_small_logical_view_even_with_valid_physical_mode(){
        assert!(!split_extent_usable(800,600,1.5));
        assert!(split_extent_usable(960,720,1.5));
        assert!(!split_extent_usable(1920,1080,f64::NAN));
    }
    #[test]
    fn background_pacer_keeps_single_interval_but_not_foreground_cadence(){
        let now=Instant::now();
        let mut pacer=FramePacer::default();
        pacer.select(FrameCap::Fps30);
        assert!(FramePacer::remaining(pacer.cap,Some(now),now).is_some());
        assert!(FramePacer::remaining(FrameCap::Unlimited,Some(now),now).is_none());
        // A genuine unfocused frame after the deadline need not actually sleep.
        pacer.last=now.checked_sub(Duration::from_secs(1));
        pacer.measurement_start=Some(now);pacer.measured=Some(30.);
        pacer.step(false);
        assert!(pacer.last.is_some());
        assert!(pacer.measured.is_none()&&pacer.measurement_start.is_none());
        assert!(FramePacer::remaining(pacer.cap,pacer.last,pacer.last.unwrap()).is_some());
    }
    #[test]
    fn idle_read_can_sleep_but_never_skips_devices_ui_or_commands(){
        let now=Instant::now();
        let mut runtime=DisplayRuntime::default();
        assert!(runtime.needs_full_read(now,false,false));
        runtime.last_full_read=Some(now);
        assert!(!runtime.needs_full_read(now,false,false));
        assert!(runtime.needs_full_read(now,true,false));
        assert!(runtime.needs_full_read(now,false,true));
        assert!(runtime.needs_full_read(now+IDLE_READ_INTERVAL,false,false));
        runtime.queued=Some(DisplayCommand::Confirm);
        assert!(runtime.needs_full_read(now,false,false));
        runtime.queued=None;
        runtime.reverting=Some(Reverting{wanted:None,started:now,used_fallback:false});
        assert!(runtime.needs_full_read(now,false,false));
    }
    #[test]
    fn vsync_off_request_uses_backend_safe_auto_mode(){
        assert_eq!(requested_present(SyncMode::AutoNoVsync),PresentMode::AutoNoVsync);
        assert_eq!(requested_present(SyncMode::Vsync),PresentMode::Fifo);
        assert_eq!(FrameCap::Fps30.fps(),Some(30));
        assert_eq!(FrameCap::Unlimited.fps(),None);
    }
}
