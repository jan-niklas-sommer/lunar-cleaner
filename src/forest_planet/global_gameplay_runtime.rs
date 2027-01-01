//! Native-facing E247 gameplay composition. The caller retains the one world
//! terrain/support, frost authority, economy and optional story/save ledger.
//! This resource owns only player state and immutable caller movement settings.
use crate::{
    global_heat::{
        GlobalHeatReceipt, GlobalHeatTick, GroundContact, standing_ground_reach,
        tick_global_heat_with_receipt, tick_global_heat_with_standing_receipt,
    },
    global_movement::{CameraPose, GlobalMovement, MovementInput, MovementSettings, MovementStep,jetpack::JetpackStep},
    preview_economy::{ForestEconomy, HeatPulse},
    preview_streaming_mesh::LocalFrame,
    preview_world_support::WorldSupport,
    terrain::ForestTerrain,
    thaw::FrostSurface,
};
use bevy::{math::DVec3, prelude::Resource};

const MAX_RUNTIME_SUBSTEPS: usize = 4096;

// Scope only the actual call/expression, including its error path and any
// authoritative callback it invokes. Ordinary builds expand to the original
// expression with no tracing/environment lookup, allocation, or added timing.
macro_rules! runtime_trace_scope {
    ($name:literal, $work:expr) => {{
        #[cfg(all(feature = "perf-chrome-trace", not(feature = "shipping")))]
        let _span = bevy::log::info_span!($name).entered();
        $work
    }};
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShopAction {
    Purchase(usize),
    Select(usize),
    PurchaseAndSelect(usize),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShopOutcome {
    pub purchased: bool,
    pub selected_index: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RuntimeInput {
    pub movement: MovementInput,
    pub heat_held: bool,
    /// Host/native focus/capture. False suppresses camera input and heat.
    pub controls_enabled: bool,
    pub shop_open: bool,
    /// Actual native shop-access decision, never supplied by a remote guest.
    pub shop_allowed: bool,
    pub shop: Option<ShopAction>,
}
impl Default for RuntimeInput {
    fn default() -> Self {
        Self {
            movement: MovementInput::default(),
            heat_held: false,
            controls_enabled: true,
            shop_open: false,
            shop_allowed: false,
            shop: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RenderCameraPose {
    pub position: DVec3,
    pub forward: DVec3,
    pub up: DVec3,
    pub right: DVec3,
}

/// Movement-only result for local presentation in a network session. It carries
/// the same actual camera and ground-to-ground foot travel as the solo tick,
/// but no economy, tool, frost or shop authority.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MovementOnlyTick {
    pub movement: MovementStep,
    pub camera: CameraPose,
    pub grounded_distance_m: f64,
}

#[derive(Debug)]
pub struct RuntimeTick {
    pub movement: MovementStep,
    pub heat: GlobalHeatTick,
    pub shop: Option<Result<ShopOutcome, String>>,
    pub camera: CameraPose,
    /// Accepted ground-to-ground travel only; use this for actual footsteps.
    pub grounded_distance_m: f64,
    /// In the unlikely case a later movement substep fails, prior accepted
    /// movement/heat receipts must still be delivered to the caller.
    pub movement_rejected: Option<String>,
}

/// Actual post-movement camera and trusted stance, produced by the same
/// movement loop that accepted the substep. No caller-supplied pose or dt.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RuntimeHeatAim {
    pub camera: CameraPose,
    pub standing_eye_m: Option<f64>,
    pub snow_depth_m: f64,
}
impl RuntimeHeatAim {
    /// Existing unified dispatcher accepts a nonnegative eye-height. Zero
    /// explicitly disables the standing-floor envelope for all tools.
    pub fn floor_eye_height_m(self) -> f64 {
        self.standing_eye_m.unwrap_or(0.)
    }
}
/// Read-only target on the *current* post-movement camera. Native callers
/// obtain this from their trusted real scene/canonical ground resolver.
pub struct RuntimeResolvedTarget<T> {
    pub target: T,
    pub eligible: bool,
    pub ground_contact: Option<GroundContact>,
}
/// Each consumed pulse is routed by the caller's single real dispatcher. The
/// dispatcher owns the existing canonical mutation and is called precisely once;
/// the runtime never pays a Ground receipt a second time.
pub enum RuntimeRoutedPulse<T, O> {
    Ground(GlobalHeatReceipt),
    Object(O),
    NoChange(T),
    /// An admitted configured game heat action awaits its owner-only event
    /// execution; this is neither a paid receipt nor a no-change outcome.
    Deferred(T),
}
#[derive(Debug)]
pub struct DispatchedRuntimeTick<T, O> {
    pub runtime: RuntimeTick,
    pub target: Option<T>,
    pub object_outcomes: Vec<O>,
    /// Number of offers consumed from the one authoritative cadence. May
    /// include a rejected/unrouted suffix after an explicit dispatch error.
    pub consumed_pulses: usize,
    pub no_change_pulses: usize,
    pub deferred_pulses: usize,
}

#[derive(Resource, Debug)]
pub struct GlobalGameplayRuntime {
    movement: GlobalMovement,
    settings: MovementSettings,
    snow_depth_m: f64,
}

impl GlobalGameplayRuntime {
    pub fn new(
        terrain: &ForestTerrain,
        support: &WorldSupport,
        direction: DVec3,
        heading: DVec3,
        pitch: f64,
        settings: MovementSettings,
        snow_depth_m: f64,
    ) -> Result<Self, String> {
        if !snow_depth_m.is_finite() || snow_depth_m < 0. {
            return Err("invalid nominal snow thickness".into());
        }
        let movement = GlobalMovement::new(terrain, support, direction, heading, pitch, &settings)?;
        Ok(Self {
            movement,
            settings,
            snow_depth_m,
        })
    }

    pub fn movement(&self) -> &GlobalMovement {
        &self.movement
    }
    pub fn settings(&self) -> &MovementSettings {
        &self.settings
    }
    pub fn snow_depth_m(&self) -> f64 {
        self.snow_depth_m
    }
    pub fn camera(&self) -> CameraPose {
        self.movement.camera_pose(&self.settings)
    }
    /// E278 floor-only stance witness. The same current authored support and
    /// accepted body state used by movement must still agree. Airborne,
    /// crouched, invalid support, or occupied body poses never extend reach.
    /// The obstacle callback is a trusted read-only native scene query.
    pub fn standing_ground_eye_height(
        &self,
        terrain: &ForestTerrain,
        support: &WorldSupport,
        mut obstacle: impl FnMut(DVec3, f64) -> bool,
    ) -> Option<f64> {
        if !self.movement.grounded() || self.movement.crouched() {
            return None;
        }
        let foot = self.movement.foot_body();
        let actual = support.walkable_ground(terrain, self.movement.direction())?;
        if actual.distance(foot) > 1e-5 || obstacle(foot, self.settings.stand_body_m) {
            return None;
        }
        let height = self.camera().origin_body.distance(foot);
        (height.is_finite() && height > 0.).then_some(height)
    }

    /// Presentation-only conversion. Rebase cannot change body-space
    /// movement, frost lookup, tool contact, shop balance, or story identity.
    pub fn camera_in_frame(&self, frame: LocalFrame) -> RenderCameraPose {
        let c = self.camera();
        RenderCameraPose {
            position: frame.body_to_local(c.origin_body),
            forward: frame.vector_to_local(c.forward),
            up: frame.vector_to_local(c.up),
            right: frame.vector_to_local(c.right),
        }
    }

    /// Advance the very same player controller as the solo gameplay tick,
    /// without touching heat, shop, frost, economy or their clocks. The session
    /// owner decides control gating and supplies only movement/host time.
    pub fn step_movement_only(
        &mut self,
        terrain: &ForestTerrain,
        support: &WorldSupport,
        movement: MovementInput,
        dt_s: f64,
        obstacle: impl FnMut(DVec3, f64) -> bool,
    ) -> Result<MovementStep, String> {
        Ok(self
            .step_movement_only_with_evidence(terrain, support, movement, dt_s, obstacle)?
            .movement)
    }

    /// The same operation with presentation evidence for actual footsteps.
    /// No duplicated integrator: both paths use the shared runtime slicing and
    /// call the shared movement integrator with the same exact settings/input sequence.
    /// With no accepted heat receipts to preserve, errors roll back the entire
    /// movement-only frame. The callback must be a read-only scene query.
    pub fn step_movement_only_with_evidence(
        &mut self,
        terrain: &ForestTerrain,
        support: &WorldSupport,
        movement: MovementInput,
        dt_s: f64,
        mut obstacle: impl FnMut(DVec3, f64) -> bool,
    ) -> Result<MovementOnlyTick, String> {
        self.step_movement_only_with_evidence_and_sweep(terrain,support,movement,dt_s,|_,to,h|obstacle(to,h))
    }

    /// Explicit swept scene query, retaining the same staged movement copy
    /// and exact measured footsteps. No independent movement clock.
    pub(crate) fn step_movement_only_with_evidence_and_sweep(
        &mut self,
        terrain:&ForestTerrain,
        support:&WorldSupport,
        movement:MovementInput,
        dt_s:f64,
        mut obstacle:impl FnMut(DVec3,DVec3,f64)->bool,
    )->Result<MovementOnlyTick,String>{
        let (n, h) = frame_plan(&self.settings, dt_s)?;
        let mut next = self.movement;
        let mut accumulated = MovementStep::default();
        let mut grounded_distance_m = 0.;
        for i in 0..n {
            let was_grounded = next.grounded();
            let step = runtime_trace_scope!("forest_runtime_motion_only_slice", next.step_with_sweep(
                terrain,
                support,
                &self.settings,
                frame_motion(movement, i),
                h,
                &mut obstacle,
            ))?;
            accumulate_movement(
                &mut accumulated,
                &mut grounded_distance_m,
                was_grounded,
                &next,
                step,
            );
        }
        self.movement = next;
        Ok(MovementOnlyTick {
            movement: accumulated,
            camera: self.camera(),
            grounded_distance_m,
        })
    }

    /// One actual Host movement-only lease with the paid pack. The network
    /// owner, not this method, advances the sole tool/economy cadence. On a
    /// later rejected slice retain already accepted movement and spent
    /// reserve, report its actual elapsed time and fault the outer owner.
    pub(crate) fn step_movement_only_with_evidence_and_sweep_jetpack(
        &mut self,terrain:&ForestTerrain,support:&WorldSupport,movement:MovementInput,dt_s:f64,enabled:bool,
        mut obstacle:impl FnMut(DVec3,DVec3,f64)->bool,mut jetpack:Option<&mut JetpackStep<'_>>,
    )->Result<(MovementOnlyTick,Option<String>),String>{
        if jetpack.is_none(){return self.step_movement_only_with_evidence_and_sweep(terrain,support,movement,dt_s,obstacle).map(|t|(t,None));}
        let(n,h)=frame_plan(&self.settings,dt_s)?;
        let mut accumulated=MovementStep::default();let mut grounded_distance_m=0.;let mut rejected=None;
        for i in 0..n{
            let before=self.movement.grounded();let slice=jetpack.as_deref_mut().map(|p|p.reborrow(enabled));
            match runtime_trace_scope!("forest_runtime_motion_only_slice",
                self.movement.step_with_sweep_jetpack(terrain,support,&self.settings,frame_motion(movement,i),h,&mut obstacle,slice)){
                Ok(step)=>accumulate_movement(&mut accumulated,&mut grounded_distance_m,before,&self.movement,step),
                Err(e)=>{
                    if let Some(pack)=jetpack.as_deref_mut(){pack.suppress_input();}
                    if i==0{return Err(e.into());}rejected=Some(e.into());break;
                }
            }
        }
        Ok((MovementOnlyTick{movement:accumulated,camera:self.camera(),grounded_distance_m},rejected))
    }
    /// A physical Host seat parks the actual foot completely. Report the
    /// same bounded owner time without moving it or touching the wallet;
    /// the normal existing host network poll advances heat cadence once.
    pub(crate) fn suspended_host_movement(&self,dt_s:f64)->Result<MovementOnlyTick,String>{
        let(n,h)=frame_plan(&self.settings,dt_s)?;let mut elapsed=0.;for _ in 0..n{elapsed+=h;}
        Ok(MovementOnlyTick{movement:MovementStep{simulated_dt_s:elapsed,..MovementStep::default()},camera:self.camera(),grounded_distance_m:0.})
    }

    /// The caller passes the existing native authority resources, not copies.
    /// The geometry callbacks are trusted local scene queries: obstacle
    /// returns true when blocked, scene_blocker returns nearest real solid
    /// distance along the camera ray, limited to the requested floor envelope.
    /// A solid beyond catalog reach can block E278 standing ground, but does
    /// not become an object hit.
    /// The story observer receives exact after-state and prior witness
    /// synchronously, before any subsequent overlapping pulse is accepted.
    ///
    /// The movement and heat timelines share bounded simulated time. During
    /// moving heat input, substep before ray sampling so a stalled render
    /// frame cannot credit an entire interval at a teleported final pose.
    /// Shop/focus pauses new movement and heat, not gravity or cooldown.
    /// Confirmed local vehicle-owner frame: the old foot runtime is parked,
    /// not an input-disabled body still undergoing gravity, support probes,
    /// crouch changes or swimming. Only the existing tool cooldown clock
    /// advances by the same bounded authority frame partition. The report's
    /// simulated_dt_s is the actual owner time; ALL foot activity is zero.
    pub(crate) fn tick_suspended_seat(&self,terrain:&ForestTerrain,frost:&FrostSurface,
        economy:&mut ForestEconomy,dt_s:f64)->Result<RuntimeTick,String>{
        if terrain.radius_m().to_bits()!=frost.radius_m().to_bits(){return Err("terrain/frost reference radius mismatch".into());}
        let (n,h)=frame_plan(&self.settings,dt_s)?;
        let mut simulated_dt_s=0.0;
        for _ in 0..n{
            // Same sole economy, no held action, no resolver, receipt or shop.
            let _=economy.tick_heat(h,false,false);
            simulated_dt_s+=h;
        }
        Ok(RuntimeTick{movement:MovementStep{simulated_dt_s,..MovementStep::default()},
            // Kept for the existing RuntimeTick contract, never published as
            // local player/camera while the physical vehicle owns the seat.
            camera:self.camera(),heat:GlobalHeatTick::default(),shop:None,
            grounded_distance_m:0.0,movement_rejected:None})
    }

    pub fn tick(
        &mut self,
        terrain: &ForestTerrain,
        support: &WorldSupport,
        frost: &mut FrostSurface,
        economy: &mut ForestEconomy,
        input: RuntimeInput,
        dt_s: f64,
        mut obstacle: impl FnMut(DVec3, f64) -> bool,
        scene_blocker: impl FnMut(CameraPose, f64) -> Option<f64>,
        on_receipt: impl FnMut(&FrostSurface, &GlobalHeatReceipt),
    ) -> Result<RuntimeTick, String> {
        self.tick_with_sweep(terrain,support,frost,economy,input,dt_s,|_,to,h|obstacle(to,h),scene_blocker,on_receipt)
    }

    /// Same accepted movement/heat timeline with an explicit read-only
    /// capsule sweep per actual movement candidate.
    pub(crate) fn tick_with_sweep(
        &mut self,
        terrain:&ForestTerrain,
        support:&WorldSupport,
        frost:&mut FrostSurface,
        economy:&mut ForestEconomy,
        input:RuntimeInput,
        dt_s:f64,
        obstacle:impl FnMut(DVec3,DVec3,f64)->bool,
        mut scene_blocker:impl FnMut(CameraPose,f64)->Option<f64>,
        mut on_receipt:impl FnMut(&FrostSurface,&GlobalHeatReceipt),
    )->Result<RuntimeTick,String>{
        self.tick_with_heat_step(
            terrain,
            support,
            frost,
            economy,
            input,
            dt_s,
            obstacle,
            None,
            |frost, economy, aim, dt| {
                let base_reach = f64::from(economy.selected().reach_m);
                let reach = aim.standing_eye_m.map_or(base_reach, |eye| {
                    standing_ground_reach(
                        &economy.selected().id,
                        base_reach,
                        eye,
                        aim.camera.origin_body,
                        aim.camera.forward,
                    )
                });
                let blocker = scene_blocker(aim.camera, reach);
                if let Some(eye) = aim.standing_eye_m {
                    tick_global_heat_with_standing_receipt(
                        terrain,
                        frost,
                        economy,
                        aim.snow_depth_m,
                        dt,
                        true,
                        aim.camera.origin_body,
                        aim.camera.forward,
                        blocker,
                        eye,
                        &mut on_receipt,
                    )
                } else {
                    tick_global_heat_with_receipt(
                        terrain,
                        frost,
                        economy,
                        aim.snow_depth_m,
                        dt,
                        true,
                        aim.camera.origin_body,
                        aim.camera.forward,
                        blocker,
                        &mut on_receipt,
                    )
                }
            },
        )
    }

    /// Unified native heat dispatch without adding a module dependency to
    /// historical callers of `tick`. The native caller maps its actual
    /// `global_object_heat::resolve_heat_target`/`dispatch_consumed_pulse` into
    /// the generic target/outcome types. Resolve must be read-only and use
    /// the exact supplied camera and stance; dispatch must re-resolve and
    /// mutate exactly one canonical path for the consumed pulse. Do NOT call
    /// the old `tick_global_heat` or a second economy clock in either callback.
    /// Any scene/dispatch fault fails closed and retains earlier real receipts.
    pub fn tick_dispatched<T, O>(
        &mut self,
        terrain: &ForestTerrain,
        support: &WorldSupport,
        frost: &mut FrostSurface,
        economy: &mut ForestEconomy,
        input: RuntimeInput,
        dt_s: f64,
        mut obstacle: impl FnMut(DVec3, f64) -> bool,
        resolve: impl FnMut(
            &FrostSurface,
            &ForestEconomy,
            RuntimeHeatAim,
        ) -> Result<RuntimeResolvedTarget<T>, String>,
        dispatch: impl FnMut(
            &mut FrostSurface,
            &mut ForestEconomy,
            RuntimeHeatAim,
            HeatPulse,
        ) -> Result<RuntimeRoutedPulse<T, O>, String>,
        on_receipt: impl FnMut(&FrostSurface, &GlobalHeatReceipt),
    ) -> Result<DispatchedRuntimeTick<T, O>, String> {
        self.tick_dispatched_with_sweep(terrain,support,frost,economy,input,dt_s,
            |_,to,h|obstacle(to,h),resolve,dispatch,on_receipt)
    }

    /// Existing routed heat authority with an explicit actual body sweep.
    pub(crate) fn tick_dispatched_with_sweep<T, O>(
        &mut self,
        terrain: &ForestTerrain,
        support: &WorldSupport,
        frost: &mut FrostSurface,
        economy: &mut ForestEconomy,
        input: RuntimeInput,
        dt_s: f64,
        obstacle: impl FnMut(DVec3, DVec3, f64) -> bool,
        resolve: impl FnMut(
            &FrostSurface,
            &ForestEconomy,
            RuntimeHeatAim,
        ) -> Result<RuntimeResolvedTarget<T>, String>,
        dispatch: impl FnMut(
            &mut FrostSurface,
            &mut ForestEconomy,
            RuntimeHeatAim,
            HeatPulse,
        ) -> Result<RuntimeRoutedPulse<T, O>, String>,
        on_receipt: impl FnMut(&FrostSurface, &GlobalHeatReceipt),
    ) -> Result<DispatchedRuntimeTick<T, O>, String> {
        self.tick_dispatched_mode(terrain,support,frost,economy,input,dt_s,false,
            obstacle,None,resolve,dispatch,on_receipt)
    }

    /// Only for a session owner with the explicit delayed configured-action
    /// router. The same movement and economy cadence remains canonical.
    pub(crate) fn tick_dispatched_configured<T, O>(
        &mut self,
        terrain: &ForestTerrain,
        support: &WorldSupport,
        frost: &mut FrostSurface,
        economy: &mut ForestEconomy,
        input: RuntimeInput,
        dt_s: f64,
        mut obstacle: impl FnMut(DVec3, f64) -> bool,
        resolve: impl FnMut(
            &FrostSurface,
            &ForestEconomy,
            RuntimeHeatAim,
        ) -> Result<RuntimeResolvedTarget<T>, String>,
        dispatch: impl FnMut(
            &mut FrostSurface,
            &mut ForestEconomy,
            RuntimeHeatAim,
            HeatPulse,
        ) -> Result<RuntimeRoutedPulse<T, O>, String>,
        on_receipt: impl FnMut(&FrostSurface, &GlobalHeatReceipt),
    ) -> Result<DispatchedRuntimeTick<T, O>, String> {
        self.tick_dispatched_configured_with_sweep(terrain,support,frost,economy,input,dt_s,
            |_,to,h|obstacle(to,h),resolve,dispatch,on_receipt)
    }

    /// Existing routed heat authority with an explicit actual body sweep.
    pub(crate) fn tick_dispatched_configured_with_sweep<T, O>(
        &mut self,
        terrain: &ForestTerrain,
        support: &WorldSupport,
        frost: &mut FrostSurface,
        economy: &mut ForestEconomy,
        input: RuntimeInput,
        dt_s: f64,
        obstacle: impl FnMut(DVec3, DVec3, f64) -> bool,
        resolve: impl FnMut(
            &FrostSurface,
            &ForestEconomy,
            RuntimeHeatAim,
        ) -> Result<RuntimeResolvedTarget<T>, String>,
        dispatch: impl FnMut(
            &mut FrostSurface,
            &mut ForestEconomy,
            RuntimeHeatAim,
            HeatPulse,
        ) -> Result<RuntimeRoutedPulse<T, O>, String>,
        on_receipt: impl FnMut(&FrostSurface, &GlobalHeatReceipt),
    ) -> Result<DispatchedRuntimeTick<T, O>, String> {
        self.tick_dispatched_mode(terrain,support,frost,economy,input,dt_s,true,
            obstacle,None,resolve,dispatch,on_receipt)
    }

    /// Actual selected Solo owner seam. No second movement/heat timeline;
    /// each already accepted runtime slice reborrows the same paid pack.
    pub(crate) fn tick_dispatched_configured_with_sweep_jetpack<T,O>(
        &mut self,terrain:&ForestTerrain,support:&WorldSupport,frost:&mut FrostSurface,
        economy:&mut ForestEconomy,input:RuntimeInput,dt_s:f64,
        obstacle:impl FnMut(DVec3,DVec3,f64)->bool,jetpack:Option<&mut JetpackStep<'_>>,
        resolve:impl FnMut(&FrostSurface,&ForestEconomy,RuntimeHeatAim)->Result<RuntimeResolvedTarget<T>,String>,
        dispatch:impl FnMut(&mut FrostSurface,&mut ForestEconomy,RuntimeHeatAim,HeatPulse)->Result<RuntimeRoutedPulse<T,O>,String>,
        on_receipt:impl FnMut(&FrostSurface,&GlobalHeatReceipt),
    )->Result<DispatchedRuntimeTick<T,O>,String>{
        self.tick_dispatched_mode(terrain,support,frost,economy,input,dt_s,true,
            obstacle,jetpack,resolve,dispatch,on_receipt)
    }

    fn tick_dispatched_mode<T, O>(
        &mut self,
        terrain: &ForestTerrain,
        support: &WorldSupport,
        frost: &mut FrostSurface,
        economy: &mut ForestEconomy,
        input: RuntimeInput,
        dt_s: f64,
        configured_route: bool,
        obstacle: impl FnMut(DVec3, DVec3, f64) -> bool,
        jetpack:Option<&mut JetpackStep<'_>>,
        mut resolve: impl FnMut(
            &FrostSurface,
            &ForestEconomy,
            RuntimeHeatAim,
        ) -> Result<RuntimeResolvedTarget<T>, String>,
        mut dispatch: impl FnMut(
            &mut FrostSurface,
            &mut ForestEconomy,
            RuntimeHeatAim,
            HeatPulse,
        ) -> Result<RuntimeRoutedPulse<T, O>, String>,
        mut on_receipt: impl FnMut(&FrostSurface, &GlobalHeatReceipt),
    ) -> Result<DispatchedRuntimeTick<T, O>, String> {
        let mut target = None;
        let mut object_outcomes = Vec::new();
        let mut consumed_pulses = 0usize;
        let mut no_change_pulses = 0usize;
        let mut deferred_pulses = 0usize;
        let runtime = self.tick_with_heat_step(
            terrain,
            support,
            frost,
            economy,
            input,
            dt_s,
            obstacle,
            jetpack,
            |frost, economy, aim, dt| {
                let mut out = GlobalHeatTick::default();
                let picked = match runtime_trace_scope!("forest_runtime_target_resolve", resolve(frost, economy, aim)) {
                    Ok(t) => t,
                    Err(e) => {
                        target = None;
                        economy.tick_heat(dt, false, false);
                        out.rejected = Some(e);
                        return Ok(out);
                    }
                };
                let eligible = picked.eligible;
                out.contact = picked.ground_contact;
                target = Some(picked.target);
                // Exactly one consumed cadence for this accepted movement slice.
                let offers = runtime_trace_scope!("forest_runtime_heat_cadence", if configured_route {
                    economy.tick_routed_heat(dt, true, eligible)
                } else {
                    economy.tick_heat(dt, true, eligible)
                });
                consumed_pulses += offers.len();
                for pulse in offers {
                    match runtime_trace_scope!("forest_runtime_pulse_dispatch", dispatch(frost, economy, aim, pulse)) {
                        Ok(RuntimeRoutedPulse::Ground(receipt)) => {
                            out.contact = Some(receipt.contact);
                            runtime_trace_scope!("forest_runtime_ground_receipt_handoff", on_receipt(frost, &receipt));
                            out.receipts.push(receipt);
                        }
                        Ok(RuntimeRoutedPulse::Object(object)) => {
                            out.contact = None;
                            object_outcomes.push(object);
                        }
                        Ok(RuntimeRoutedPulse::Deferred(t)) => {
                            target = Some(t);
                            deferred_pulses += 1;
                        }
                        Ok(RuntimeRoutedPulse::NoChange(t)) => {
                            target = Some(t);
                            no_change_pulses += 1;
                            out.contact = None;
                        }
                        Err(e) => {
                            target = None;
                            out.contact = None;
                            out.rejected = Some(e);
                            break;
                        }
                    }
                }
                Ok(out)
            },
        )?;
        Ok(DispatchedRuntimeTick {
            runtime,
            target,
            object_outcomes,
            consumed_pulses,
            no_change_pulses,
            deferred_pulses,
        })
    }

    fn tick_with_heat_step(
        &mut self,
        terrain: &ForestTerrain,
        support: &WorldSupport,
        frost: &mut FrostSurface,
        economy: &mut ForestEconomy,
        input: RuntimeInput,
        dt_s: f64,
        mut obstacle: impl FnMut(DVec3, DVec3, f64) -> bool,
        mut jetpack:Option<&mut JetpackStep<'_>>,
        mut heat_step: impl FnMut(
            &mut FrostSurface,
            &mut ForestEconomy,
            RuntimeHeatAim,
            f64,
        ) -> Result<GlobalHeatTick, String>,
    ) -> Result<RuntimeTick, String> {
        if terrain.radius_m().to_bits() != frost.radius_m().to_bits() {
            return Err("terrain/frost reference radius mismatch".into());
        }
        if !dt_s.is_finite() || dt_s < 0. {
            return Err("invalid gameplay dt".into());
        }
        let enabled = input.controls_enabled && !input.shop_open;
        let motion = if enabled {
            input.movement
        } else {
            MovementInput {
                crouch: self.movement.crouched(),
                ..Default::default()
            }
        };
        let (n, h) = frame_plan(&self.settings, dt_s)?;
        let mut out = RuntimeTick {
            movement: MovementStep::default(),
            heat: GlobalHeatTick::default(),
            shop: None,
            camera: self.camera(),
            grounded_distance_m: 0.,
            movement_rejected: None,
        };

        for i in 0..n {
            let was_grounded = self.movement.grounded();
            let slice=jetpack.as_deref_mut().map(|pack|pack.reborrow(enabled));
            let step = match runtime_trace_scope!("forest_runtime_movement_slice", self.movement.step_with_sweep_jetpack(
                terrain,
                support,
                &self.settings,
                frame_motion(motion, i),
                h,
                &mut obstacle,
                slice,
            )) {
                Ok(step) => step,
                Err(e) if i == 0 => {
                    if let Some(pack)=jetpack.as_deref_mut(){pack.suppress_input();}
                    return Err(e.into());
                }
                Err(e) => {
                    if let Some(pack)=jetpack.as_deref_mut(){pack.suppress_input();}
                    out.movement_rejected = Some(e.into());
                    break;
                }
            };
            accumulate_movement(
                &mut out.movement,
                &mut out.grounded_distance_m,
                was_grounded,
                &self.movement,
                step,
            );
            out.camera = self.camera();
            // No offer or ray work while the shop or focus suppresses input.
            // Advancing the same economy clock prevents cooldown resets.
            // Both hands paddle while the ring carries the body.
            if !enabled || !input.heat_held || self.movement.swimming() || out.heat.rejected.is_some() {
                economy.tick_heat(step.simulated_dt_s, false, false);
                continue;
            }
            let standing_eye = if matches!(economy.selected().id.as_str(), "atem" | "feuerstock")
                && out.camera.forward.dot(out.camera.up) < 0.
            {
                runtime_trace_scope!("forest_runtime_standing_eye", self.standing_ground_eye_height(terrain,support,|foot,h|obstacle(foot,foot,h)))
            } else {
                None
            };
            let aim = RuntimeHeatAim {
                camera: out.camera,
                standing_eye_m: standing_eye,
                snow_depth_m: self.snow_depth_m,
            };
            let heat = match runtime_trace_scope!("forest_runtime_heat_slice", heat_step(frost, economy, aim, step.simulated_dt_s)) {
                Ok(heat) => heat,
                Err(e) => {
                    out.heat.rejected = Some(e);
                    continue;
                }
            };
            out.heat.contact = heat.contact;
            out.heat.receipts.extend(heat.receipts);
            if let Some(e) = heat.rejected {
                out.heat.rejected = Some(e);
            }
        }

        // A shop transaction is explicit and uses the same economy instance.
        // A denied transaction does not cancel already accepted simulation.
        if let Some(action) = input.shop {
            out.shop = Some(if input.shop_open && input.shop_allowed {
                apply_shop(economy, action)
            } else {
                Err("shop action outside authorized access".into())
            });
        }
        Ok(out)
    }
}

// Preserve the solo runtime's frame partition and one-shot input semantics.
// GlobalMovement applies its tighter distance/vertical limits inside each slice.
fn frame_plan(settings: &MovementSettings, dt_s: f64) -> Result<(usize, f64), String> {
    if !dt_s.is_finite() || dt_s < 0. {
        return Err("invalid gameplay dt".into());
    }
    let dt = dt_s.min(settings.max_dt_s);
    let n = (dt / settings.max_substep_s).ceil().max(1.) as usize;
    if n > MAX_RUNTIME_SUBSTEPS {
        return Err("gameplay frame exceeds bounded simulation".into());
    }
    Ok((n, dt / n as f64))
}

fn frame_motion(motion: MovementInput, i: usize) -> MovementInput {
    if i == 0 {
        motion
    } else {
        MovementInput {
            jump_pressed: false,
            yaw_rad: 0.,
            pitch_rad: 0.,
            ..motion
        }
    }
}

fn accumulate_movement(
    total: &mut MovementStep,
    grounded_distance_m: &mut f64,
    was_grounded: bool,
    movement: &GlobalMovement,
    step: MovementStep,
) {
    total.advanced_m += step.advanced_m;
    total.simulated_dt_s += step.simulated_dt_s;
    total.substeps += step.substeps;
    total.blocked |= step.blocked;
    total.jumped |= step.jumped;
    total.landed |= step.landed;
    total.entered_water |= step.entered_water;
    if was_grounded && movement.grounded() && !step.jumped {
        *grounded_distance_m += step.advanced_m;
    }
}

fn apply_shop(economy: &mut ForestEconomy, action: ShopAction) -> Result<ShopOutcome, String> {
    let (index, purchase, select) = match action {
        ShopAction::Purchase(i) => (i, true, false),
        ShopAction::Select(i) => (i, false, true),
        ShopAction::PurchaseAndSelect(i) => (i, true, true),
    };
    let purchased = if purchase {
        economy.purchase(index)?
    } else {
        false
    };
    if select && !economy.select(index) {
        return Err("tool is not owned or unavailable".into());
    }
    Ok(ShopOutcome {
        purchased,
        selected_index: economy.selected_index(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        receipt_regions::{RegionAccumulator, RegionOwner, RegionPartition, RegionTerritory},
        terrain::ForestTerrainSettings,
        thaw::FINE_FACE_RESOLUTION,
    };
    use std::path::PathBuf;
    fn settings() -> MovementSettings {
        MovementSettings {
            walk_speed_m_s: 3.5,
            sprint_speed_m_s: 6.,
            crouch_speed_m_s: 1.5,
            stand_eye_m: 1.68,
            crouch_eye_m: 0.43,
            stand_body_m: 1.74,
            crouch_body_m: 0.65,
            gravity_m_s2: 9.81,
            jump_speed_m_s: 4.5,
            step_height_m: 0.25,
            max_dt_s: 0.2,
            max_substep_s: 0.025,
            max_substep_distance_m: 0.1,
            max_pitch_rad: 1.35,
            swim: None,
        }
    }
    fn terrain() -> ForestTerrain {
        ForestTerrain::with_settings(
            42,
            2000.,
            ForestTerrainSettings {
                broad_amplitude_m: 0.,
                hill_amplitude_m: 0.,
                detail_amplitude_m: 0.,
                mean_elevation_m: 8.,
                ..Default::default()
            },
        )
        .unwrap()
    }
    fn economy(sandbox: bool) -> ForestEconomy {
        let assets = std::env::var_os("FOREST_ASSET_ROOT")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets"));
        ForestEconomy::load(&assets, sandbox).expect("actual tracked balancing.toml")
    }
    #[test]
    fn swept_runtime_keeps_actual_foot_and_movement_only_rollback() {
        let t=terrain();let support=WorldSupport::default();
        let mut runtime=GlobalGameplayRuntime::new(&t,&support,DVec3::X,DVec3::Z,0.,settings(),0.15).unwrap();
        let before=*runtime.movement();
        let input=MovementInput{forward:1.,..Default::default()};
        let mut candidates=0;
        let result=runtime.step_movement_only_with_evidence_and_sweep(&t,&support,input,0.06,|from,to,_|{
            assert_eq!(from,before.foot_body());
            if from!=to {candidates+=1;return true;}
            false
        }).unwrap();
        assert!(candidates>0&&result.movement.blocked);
        assert_eq!(result.grounded_distance_m,0.);
        assert_eq!(*runtime.movement(),before);
        let invalid=MovementInput{forward:f64::NAN,..Default::default()};
        assert!(runtime.step_movement_only_with_evidence_and_sweep(&t,&support,invalid,0.06,|_,_,_|panic!("invalid input cannot query scene")).is_err());
        assert_eq!(*runtime.movement(),before);
    }

    #[test]
    fn actual_runtime_movement_crouched_breath_story_shop_and_rebase() {
        let t = terrain();
        let support = WorldSupport::default();
        let mut frost = FrostSurface::new(t.radius_m(), FINE_FACE_RESOLUTION).unwrap();
        let mut eco = economy(false);
        let start = DVec3::new(1., 0., 1.).normalize();
        let heading = (DVec3::Z - start * start.dot(DVec3::Z)).normalize();
        let mut runtime =
            GlobalGameplayRuntime::new(&t, &support, start, heading, 0., settings(), 0.15).unwrap();
        let p = RegionPartition::from_territories(
            42,
            1,
            &frost,
            vec![RegionTerritory {
                id: 7,
                direction: start,
                radius_m: 80.,
            }],
        )
        .unwrap();
        let mut progress = RegionAccumulator::new(p);
        let mut seq = 0;
        let mut direct_area = 0.;
        let mut observed = 0;
        let mut observe = |after: &FrostSurface, r: &GlobalHeatReceipt| {
            assert!(r.delta.newly_thawed_m2 <= r.pulse.budget_m2);
            let d = progress
                .partition()
                .partition_delta(after, &r.delta, |c| r.before.frost_cell(c))
                .unwrap();
            seq += 1;
            progress.apply(seq, d).unwrap();
            direct_area += r.delta.newly_thawed_m2;
            observed += 1;
        };
        // Horizontal standing breath remains at ordinary catalog reach.
        let stand = runtime
            .tick(
                &t,
                &support,
                &mut frost,
                &mut eco,
                RuntimeInput {
                    movement: MovementInput {
                        pitch_rad: 0.,
                        ..Default::default()
                    },
                    heat_held: true,
                    ..Default::default()
                },
                0.2,
                |_, _| false,
                |_, _| None,
                &mut observe,
            )
            .unwrap();
        assert!(stand.heat.receipts.is_empty());
        assert_eq!(eco.area(), 0.);
        // Crouch changes the actual camera; downward contact uses strict reach.
        let first = runtime
            .tick(
                &t,
                &support,
                &mut frost,
                &mut eco,
                RuntimeInput {
                    movement: MovementInput {
                        crouch: true,
                        pitch_rad: -1.35,
                        ..Default::default()
                    },
                    heat_held: true,
                    ..Default::default()
                },
                0.2,
                |_, _| false,
                |camera, reach| {
                    assert!(
                        (camera.origin_body.length()
                            - t.ground_radius_m(camera.origin_body).unwrap()
                            - 0.43)
                            .abs()
                            < 1e-8
                    );
                    assert!((reach - 0.5).abs() < 1e-9);
                    None
                },
                &mut observe,
            )
            .unwrap();
        assert_eq!(first.heat.receipts.len(), 1);
        assert!(first.heat.newly_thawed_m2() >= 0.0099);
        let after_first = eco.area();
        // Shop opens while heat and movement are still held: neither action
        // is admitted, and the player cannot buy an unearned upgrade.
        let blocked = runtime
            .tick(
                &t,
                &support,
                &mut frost,
                &mut eco,
                RuntimeInput {
                    movement: MovementInput {
                        forward: 1.,
                        ..Default::default()
                    },
                    heat_held: true,
                    shop_open: true,
                    shop_allowed: true,
                    shop: Some(ShopAction::PurchaseAndSelect(1)),
                    ..Default::default()
                },
                0.2,
                |_, _| false,
                |_, _| panic!("shop must suppress scene queries"),
                &mut observe,
            )
            .unwrap();
        assert_eq!(blocked.movement.advanced_m, 0.);
        assert!(blocked.heat.receipts.is_empty());
        assert!(blocked.shop.unwrap().is_err());
        assert_eq!(eco.area(), after_first);
        // Keep moving on the real terrain and hold the starter tool until the
        // existing catalog upgrade can be paid solely by accepted receipts.
        let mut distance = 0.;
        for _ in 0..180 {
            let frame = runtime
                .tick(
                    &t,
                    &support,
                    &mut frost,
                    &mut eco,
                    RuntimeInput {
                        movement: MovementInput {
                            forward: 1.,
                            crouch: true,
                            ..Default::default()
                        },
                        heat_held: true,
                        ..Default::default()
                    },
                    0.2,
                    |_, _| false,
                    |_, _| None,
                    &mut observe,
                )
                .unwrap();
            assert!(frame.heat.rejected.is_none());
            distance += frame.grounded_distance_m;
            if eco.balance() >= eco.tools()[1].price {
                break;
            }
        }
        assert!(distance > 30. && eco.balance() >= eco.tools()[1].price);
        let before_purchase = eco.balance();
        let price = eco.tools()[1].price;
        let shop = runtime
            .tick(
                &t,
                &support,
                &mut frost,
                &mut eco,
                RuntimeInput {
                    shop_open: true,
                    shop_allowed: true,
                    shop: Some(ShopAction::PurchaseAndSelect(1)),
                    ..Default::default()
                },
                0.2,
                |_, _| false,
                |_, _| None,
                &mut observe,
            )
            .unwrap();
        assert_eq!(
            shop.shop.unwrap().unwrap(),
            ShopOutcome {
                purchased: true,
                selected_index: 1
            }
        );
        assert!((eco.balance() - (before_purchase - price)).abs() < 1e-12);
        drop(observe);
        assert_eq!(eco.area().to_bits(), direct_area.to_bits());
        assert_eq!(seq, observed);
        assert!((progress.credited_units().0 as f64 / 1e6 - direct_area).abs() < 2e-6);
        assert_eq!(
            progress.region_credited(RegionOwner::Village(7)),
            Some(progress.credited_units())
        );
        assert!((frost.thawed_area_m2() - eco.area()).abs() < 1e-10);
        let c = runtime.camera();
        let snapshot = frost.snapshot();
        let f1 = LocalFrame::from_radial(
            runtime.movement().foot_body(),
            runtime.movement().direction(),
        )
        .unwrap();
        let f2 = LocalFrame::from_radial(start * 2000., start).unwrap();
        for f in [f1, f2] {
            let local = runtime.camera_in_frame(f);
            assert!(f.local_to_body(local.position).distance(c.origin_body) < 1e-9);
            assert!((f.local_to_body(local.forward) - f.origin_body()).distance(c.forward) < 1e-10);
        }
        assert_eq!(runtime.camera(), c);
        assert_eq!(snapshot, frost.snapshot());
        println!(
            "GLOBAL_RUNTIME_PROOF distance_m={distance:.3} receipts={observed} accepted_m2={direct_area:.9} progress_units={} selected={}",
            progress.credited_units().0,
            eco.selected_index()
        );
    }

    #[test]
    fn standing_runtime_scans_extended_ground_only_and_keeps_real_pulse_budget() {
        let t = terrain();
        let support = WorldSupport::default();
        for index in [0, 1] {
            let mut frost = FrostSurface::new(t.radius_m(), FINE_FACE_RESOLUTION).unwrap();
            let mut eco = economy(true);
            if index != 0 {
                assert!(eco.purchase(index).unwrap());
                assert!(eco.select(index));
            }
            let mut runtime = GlobalGameplayRuntime::new(
                &t,
                &support,
                DVec3::X,
                DVec3::Z,
                -1.35,
                settings(),
                0.15,
            )
            .unwrap();
            let base = f64::from(eco.selected().reach_m);
            let area_before = frost.snapshot();
            let mut reach_seen = 0f64;
            // A real blocker reported *outside* normal reach must prevent the
            // E278 floor receipt; the caller scans the entire new envelope.
            let denied = runtime
                .tick(
                    &t,
                    &support,
                    &mut frost,
                    &mut eco,
                    RuntimeInput {
                        heat_held: true,
                        ..Default::default()
                    },
                    0.2,
                    |_, _| false,
                    |_, reach| {
                        reach_seen = reach;
                        Some((base + 1.53) * 0.5)
                    },
                    |_, _| panic!("blocked floor receipt"),
                )
                .unwrap();
            assert!(denied.heat.receipts.is_empty() && denied.heat.contact.is_none());
            assert!(reach_seen > 1.68 && reach_seen > base);
            assert_eq!(frost.snapshot(), area_before);
            let out = runtime
                .tick(
                    &t,
                    &support,
                    &mut frost,
                    &mut eco,
                    RuntimeInput {
                        heat_held: true,
                        ..Default::default()
                    },
                    0.01,
                    |_, _| false,
                    |_, reach| {
                        assert!((reach - reach_seen).abs() < 1e-10);
                        None
                    },
                    |_, _| {},
                )
                .unwrap();
            assert_eq!(out.heat.receipts.len(), 1);
            let receipt = &out.heat.receipts[0];
            assert!(receipt.contact.distance_m > base && receipt.contact.distance_m <= reach_seen);
            assert_eq!(f64::from(receipt.pulse.reach_m), base);
            assert!(receipt.delta.newly_thawed_m2 <= receipt.pulse.budget_m2);
            if index == 0 {
                assert!((0.0099..=0.01).contains(&receipt.delta.newly_thawed_m2));
            }
            assert!((frost.thawed_area_m2() - eco.area()).abs() < 1e-10);
            println!(
                "GLOBAL_RUNTIME_STANDING tool={} scan={reach_seen:.6} hit={:.6} paid_m2={:.9}",
                eco.selected().id,
                receipt.contact.distance_m,
                eco.area()
            );
            // Airborne actual movement, not a caller-declared stance.
            let air = runtime
                .tick(
                    &t,
                    &support,
                    &mut frost,
                    &mut eco,
                    RuntimeInput {
                        heat_held: true,
                        movement: MovementInput {
                            jump_pressed: true,
                            ..Default::default()
                        },
                        ..Default::default()
                    },
                    0.2,
                    |_, _| false,
                    |_, reach| {
                        assert_eq!(reach, base);
                        None
                    },
                    |_, _| panic!("jump extended floor"),
                )
                .unwrap();
            assert!(air.movement.jumped && !runtime.movement().grounded());
            assert!(
                air.heat.receipts.is_empty()
                    && runtime
                        .standing_ground_eye_height(&t, &support, |_, _| false)
                        .is_none()
            );
        }
    }

    #[test]
    fn runtime_native_obstacle_and_focus_gate_no_second_authority() {
        let t = terrain();
        let support = WorldSupport::default();
        let mut frost = FrostSurface::new(t.radius_m(), FINE_FACE_RESOLUTION).unwrap();
        let mut eco = economy(true);
        let mut runtime =
            GlobalGameplayRuntime::new(&t, &support, DVec3::X, DVec3::Z, -1.35, settings(), 0.15)
                .unwrap();
        let old = frost.snapshot();
        let denied = runtime
            .tick(
                &t,
                &support,
                &mut frost,
                &mut eco,
                RuntimeInput {
                    shop: Some(ShopAction::PurchaseAndSelect(1)),
                    ..Default::default()
                },
                0.2,
                |_, _| false,
                |_, _| None,
                |_, _| panic!("unexpected receipt"),
            )
            .unwrap();
        assert!(denied.shop.unwrap().is_err() && !eco.is_owned(1));
        let blocked = runtime
            .tick(
                &t,
                &support,
                &mut frost,
                &mut eco,
                RuntimeInput {
                    movement: MovementInput {
                        forward: 1.,
                        crouch: true,
                        ..Default::default()
                    },
                    heat_held: true,
                    ..Default::default()
                },
                0.2,
                |p, _| p.z > 0.15,
                |_, _| Some(0.01),
                |_, _| panic!("occluded heat"),
            )
            .unwrap();
        assert!(blocked.movement.blocked && blocked.grounded_distance_m < 0.15 + 1e-8);
        assert!(blocked.heat.receipts.is_empty());
        let lost = runtime
            .tick(
                &t,
                &support,
                &mut frost,
                &mut eco,
                RuntimeInput {
                    controls_enabled: false,
                    heat_held: true,
                    movement: MovementInput {
                        forward: 1.,
                        yaw_rad: 0.5,
                        ..Default::default()
                    },
                    ..Default::default()
                },
                0.2,
                |_, _| false,
                |_, _| panic!("focus gate"),
                |_, _| panic!("focus receipt"),
            )
            .unwrap();
        assert_eq!(lost.movement.advanced_m, 0.);
        assert!(lost.heat.receipts.is_empty());
        assert_eq!(old, frost.snapshot());
        assert_eq!(eco.area(), 0.);
        let buy = runtime
            .tick(
                &t,
                &support,
                &mut frost,
                &mut eco,
                RuntimeInput {
                    shop_open: true,
                    shop_allowed: true,
                    shop: Some(ShopAction::PurchaseAndSelect(1)),
                    ..Default::default()
                },
                0.2,
                |_, _| false,
                |_, _| None,
                |_, _| panic!("shop receipt"),
            )
            .unwrap();
        assert!(buy.shop.unwrap().unwrap().purchased);
        assert_eq!(eco.selected_index(), 1);
        assert_eq!(eco.area(), 0.);
    }
}
