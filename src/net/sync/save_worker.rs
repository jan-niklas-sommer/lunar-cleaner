//! E228 independent host/solo save coordinator. Only a detached owned capture
//! and registry enter the worker. Publication is an exclusive live-world
//! operation, not a side effect of a completed or abandoned worker.
use super::{NetRequest, NetRequests, save_result};
use crate::{
    save::{self, SaveWork, StagedSave},
    session::{GameState, LocalPlayer, Role, SnapshotEpoch, types::PlayerId},
    test_world::{self, Mode},
};
use bevy::prelude::*;
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
};

#[derive(PartialEq, Eq)]
struct Guard {
    epoch: u64,
    role: Role,
    player: PlayerId,
    mode: Mode,
    root: Option<PathBuf>,
    profile: Option<PathBuf>,
}
impl Guard {
    fn current(world: &World) -> Result<Self, String> {
        let role = *world.resource::<Role>();
        let player = world.resource::<LocalPlayer>().0;
        if role == Role::Guest
            || player != PlayerId::HOST
            || *world.resource::<State<GameState>>().get() != GameState::Playing
            || !matches!(
                world.resource::<NextState<GameState>>(),
                NextState::Unchanged
            )
        {
            return Err(
                "Nur der Host oder Solo-Spieler kann eine laufende Runde speichern.".into(),
            );
        }
        if world
            .get_resource::<Messages<AppExit>>()
            .is_some_and(|m| !m.is_empty())
        {
            return Err("Speichervorgang bei Spielende abgebrochen.".into());
        }
        // If a menu action was queued later than this Update's request drain,
        // still respect the already expressed round-change/leave intent.
        if world.resource::<NetRequests>().0.iter().any(|r| {
            matches!(
                r,
                NetRequest::Leave
                    | NetRequest::Join { .. }
                    | NetRequest::Host { .. }
                    | NetRequest::HostMode { .. }
                    | NetRequest::Load { .. }
            )
        }) {
            return Err("Speichervorgang beim Rundenwechsel abgebrochen.".into());
        }
        let ctx = test_world::for_world(world);
        Ok(Self {
            epoch: world.resource::<SnapshotEpoch>().0,
            role,
            player,
            mode: ctx.mode(),
            root: ctx.root().map(PathBuf::from),
            profile: ctx.data_root().map(PathBuf::from),
        })
    }
    fn matches(&self, world: &World) -> bool {
        Self::current(world).is_ok_and(|current| current == *self)
    }
}

struct Running {
    serial: u64,
    guard: Guard,
    exit_after: bool,
    cancel: Arc<AtomicBool>,
    handle: JoinHandle<Result<StagedSave, String>>,
}
#[derive(Resource, Default)]
pub(super) struct SaveWorker {
    serial: u64,
    running: Option<Running>,
    #[cfg(test)]
    gate: Option<TestGate>,
}
impl Drop for SaveWorker {
    fn drop(&mut self) {
        // Process/window close can interrupt a worker even without an explicit
        // Leave request. It can never publish; RAII removes an owned staging
        // file when the worker or its abandoned result is dropped.
        self.cancel();
    }
}
impl SaveWorker {
    #[cfg(test)]
    pub(super) fn gate(&mut self, after_stage: bool, hold_after_cancel: bool) -> TestGate {
        let gate = TestGate::new(after_stage, hold_after_cancel);
        self.gate = Some(gate.clone());
        gate
    }
    #[cfg(test)]
    pub(super) fn active(&self) -> bool {
        self.running.is_some()
    }
    #[cfg(test)]
    pub(super) fn finished(&self) -> bool {
        self.running
            .as_ref()
            .is_some_and(|job| job.handle.is_finished())
    }
    #[cfg(test)]
    pub(super) fn generation(&self) -> u64 {
        self.serial
    }

    fn cancel(&mut self) -> bool {
        self.running
            .as_ref()
            .is_some_and(|job| !job.cancel.swap(true, Ordering::AcqRel))
    }
    fn start(&mut self, work: SaveWork, guard: Guard, exit_after: bool) -> Result<(), String> {
        if self.running.is_some() {
            return Err("Ein vorheriger Speichervorgang läuft noch.".into());
        }
        let serial = self
            .serial
            .checked_add(1)
            .ok_or("Speicher-Generation übergelaufen.")?;
        let cancel = Arc::new(AtomicBool::new(false));
        let token = cancel.clone();
        #[cfg(test)]
        let gate = self.gate.take();
        let handle = thread::Builder::new()
            .name("eisplanet-host-save".into())
            .spawn(move || {
                #[cfg(test)]
                if let Some(gate) = gate.as_ref().filter(|g| !g.after_stage) {
                    gate.wait(&token)?;
                }
                let staged = work.stage(Some(&token))?;
                #[cfg(test)]
                if let Some(gate) = gate.as_ref().filter(|g| g.after_stage) {
                    gate.wait(&token)?;
                }
                Ok(staged)
            })
            .map_err(|e| format!("Speicher-Worker konnte nicht starten: {e}"))?;
        self.serial = serial;
        self.running = Some(Running {
            serial,
            guard,
            exit_after,
            cancel,
            handle,
        });
        Ok(())
    }
}

/// The exclusive Update request drain is already after the last authoritative
/// FixedUpdate tick. Take a consistent snapshot now, not on a later worker
/// tick when wallet, patches and receipt counters may have changed.
pub(super) fn begin(
    world: &mut World,
    path: Option<PathBuf>,
    exit_after: bool,
) -> Result<String, String> {
    if world.resource::<SaveWorker>().running.is_some() {
        return Err("Ein vorheriger Speichervorgang läuft noch.".into());
    }
    let guard = Guard::current(world)?;
    let path = save::path_for_world_or_default(world,path)?;
    let work = SaveWork::capture(world, &path)?;
    world
        .resource_mut::<SaveWorker>()
        .start(work, guard, exit_after)?;
    Ok("Spielstand wird im Hintergrund geprüft und gespeichert …".into())
}

/// Called before an explicit round replacement/leave. A canceled but still
/// running job continues to occupy the same single slot until actual exit.
pub(super) fn cancel(world: &mut World) {
    if world.resource_mut::<SaveWorker>().cancel() {
        save_result(
            world,
            Err("Speichervorgang beim Rundenwechsel abgebrochen.".into()),
        );
    }
}

/// After all this Update's accepted requests and guest staging. Never join a
/// running thread on the frame thread. Only this exclusive poll may publish.
pub(super) fn poll(world: &mut World) {
    let outcome = world.resource_scope(|world, mut workers: Mut<SaveWorker>| {
        let job = workers.running.as_ref()?;
        let became_stale = job.serial != workers.serial || !job.guard.matches(world);
        let newly_canceled = became_stale && !job.cancel.swap(true, Ordering::AcqRel);
        if !job.handle.is_finished() {
            return newly_canceled.then(|| {
                (
                    Err("Speichervorgang beim Rundenwechsel abgebrochen.".into()),
                    false,
                )
            });
        }
        let job = workers.running.take().unwrap();
        let canceled = job.cancel.load(Ordering::Acquire);
        let finished = job.handle.join();
        if canceled {
            // Dropping even a successfully staged stale result deletes its
            // private temporary. Never report stale success or exit the new
            // round. Reap only now, once the worker really finished.
            drop(finished);
            return newly_canceled.then(|| {
                (
                    Err("Speichervorgang beim Rundenwechsel abgebrochen.".into()),
                    false,
                )
            });
        }
        // `job` is the exact current generation's handle. No mutable World or
        // request can interleave between the guard above and atomic rename.
        let result = finished
            .map_err(|_| "Speicher-Worker abgebrochen.".to_string())
            .and_then(|result| result)
            .and_then(StagedSave::commit)
            .map(|path| format!("Spielstand gespeichert: {}", path.display()));
        Some((result, job.exit_after))
    });
    if let Some((result, exit_after)) = outcome {
        let success = result.is_ok();
        save_result(world, result);
        if success && exit_after {
            world.write_message(AppExit::Success);
        }
    }
}

// A deterministic CPU regression latch, never present in a production build.
// Holds a real worker before validation or after its actual durable temporary
// write. Cancellation is observed while waiting; no timing threshold or fake
// successful file is used. The deadline prevents a faulty test hanging CI.
#[cfg(test)]
#[derive(Clone)]
pub(super) struct TestGate {
    after_stage: bool,
    hold_after_cancel: bool,
    reached: Arc<AtomicBool>,
    release: Arc<AtomicBool>,
}
#[cfg(test)]
impl TestGate {
    fn new(after_stage: bool, hold_after_cancel: bool) -> Self {
        Self {
            after_stage,
            hold_after_cancel,
            reached: Arc::new(AtomicBool::new(false)),
            release: Arc::new(AtomicBool::new(false)),
        }
    }
    pub(super) fn reached(&self) -> bool {
        self.reached.load(Ordering::Acquire)
    }
    pub(super) fn release(&self) {
        self.release.store(true, Ordering::Release);
    }
    fn wait(&self, cancel: &AtomicBool) -> Result<(), String> {
        use std::time::{Duration, Instant};
        self.reached.store(true, Ordering::Release);
        let deadline = Instant::now() + Duration::from_secs(30);
        while !self.release.load(Ordering::Acquire) {
            if !self.hold_after_cancel && cancel.load(Ordering::Acquire) {
                return Err("Speichervorgang abgebrochen.".into());
            }
            if Instant::now() >= deadline {
                return Err("E228 Testlatch abgelaufen.".into());
            }
            thread::sleep(Duration::from_millis(1));
        }
        if cancel.load(Ordering::Acquire) {
            return Err("Speichervorgang abgebrochen.".into());
        }
        Ok(())
    }
}
