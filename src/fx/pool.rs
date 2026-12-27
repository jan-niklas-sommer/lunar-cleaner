//! Presentation-only reuse of already created ECS render entities. A slot has
//! no game identity: while idle its payload is absent and it is hidden.
//! Reacquisition replaces the complete render bundle. No simulation reads
//! these slots or their capacity.
use bevy::prelude::*;

#[derive(Component, Debug)]
pub(crate) struct Slot<T: Send + Sync + 'static>(pub Option<T>);
impl<T: Send + Sync + 'static> Slot<T> {
    pub(crate) fn active(value: T) -> Self {
        Self(Some(value))
    }
    pub(crate) fn idle(&self) -> bool {
        self.0.is_none()
    }
    pub(crate) fn hide(&mut self, visible: &mut Visibility) {
        self.0 = None;
        *visible = Visibility::Hidden;
    }
}

/// Reusable scratch for one visual update. Rebuilt from the actual query
/// every call, so state exit, snapshot replacement and despawn can never leave
/// an old entity ID in a persistent free list. Newly queued allocations and
/// reused entities are accounted for immediately within the same call.
#[derive(Default)]
pub(crate) struct FramePool {
    free: Vec<Entity>,
    total: usize,
    max_live: usize,
}
impl FramePool {
    pub(crate) fn begin(&mut self, max_live: usize) {
        self.free.clear();
        self.total = 0;
        self.max_live = max_live;
    }
    pub(crate) fn record(&mut self, e: Entity, idle: bool) {
        self.total += 1;
        if idle {
            self.free.push(e);
        }
    }
    pub(crate) fn take<B: Bundle>(&mut self, commands: &mut Commands, bundle: B) -> bool {
        if let Some(e) = self.free.pop() {
            commands.entity(e).insert(bundle);
            true
        } else if self.total < self.max_live {
            commands.spawn(bundle);
            self.total += 1;
            true
        } else {
            false
        }
    }
    /// Limit retained idle entities, not active visuals, when a renderer had
    /// no previous effect count limit. Overflow preserves the old despawn.
    /// Call only after hiding and clearing the slot's owner/lifetime payload.
    pub(crate) fn retire(&mut self, commands: &mut Commands, e: Entity, keep_idle: usize) {
        if self.free.len() < keep_idle {
            self.free.push(e);
        } else {
            commands.entity(e).despawn();
            self.total = self.total.saturating_sub(1);
        }
    }
    pub(crate) fn trim_idle(&mut self, commands: &mut Commands, keep_idle: usize) {
        while self.free.len() > keep_idle {
            let e = self.free.pop().unwrap();
            commands.entity(e).despawn();
            self.total = self.total.saturating_sub(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world_origin::AbsolutePosition;
    use bevy::math::DVec3;
    use std::{collections::BTreeSet, time::Instant};

    #[derive(Debug, PartialEq, Eq)]
    struct Cue {
        owner: u32,
        epoch: u32,
        life: u32,
    }
    #[derive(Resource)]
    struct Batch {
        serial: u32,
        size: usize,
        retain: usize,
    }
    #[derive(Resource)]
    struct Looks {
        mesh: Handle<Mesh>,
        material: [Handle<StandardMaterial>; 2],
    }
    fn bundle(l: &Looks, serial: u32, i: usize) -> impl Bundle {
        (
            Slot::active(Cue {
                owner: i as u32,
                epoch: serial,
                life: 100,
            }),
            Mesh3d(l.mesh.clone()),
            MeshMaterial3d(l.material[serial as usize % 2].clone()),
            Transform::from_xyz(i as f32, serial as f32, 1.)
                .with_scale(Vec3::splat(1. + serial as f32)),
            AbsolutePosition(DVec3::new(i as f64, serial as f64, 1.)),
            Visibility::Inherited,
        )
    }
    fn old_spawn(mut cmds: Commands, l: Res<Looks>, batch: Res<Batch>) {
        for i in 0..batch.size {
            cmds.spawn(bundle(&l, batch.serial, i));
        }
    }
    fn old_hide(mut cmds: Commands, entities: Query<Entity, With<Slot<Cue>>>) {
        for e in &entities {
            cmds.entity(e).despawn();
        }
    }
    fn new_spawn(
        mut cmds: Commands,
        l: Res<Looks>,
        batch: Res<Batch>,
        mut pool: Local<FramePool>,
        slots: Query<(Entity, &Slot<Cue>)>,
    ) {
        pool.begin(usize::MAX);
        for (e, s) in &slots {
            pool.record(e, s.idle());
        }
        for i in 0..batch.size {
            assert!(pool.take(&mut cmds, bundle(&l, batch.serial, i)));
        }
        pool.trim_idle(&mut cmds, batch.retain);
    }
    fn new_hide(
        mut cmds: Commands,
        batch: Res<Batch>,
        mut pool: Local<FramePool>,
        mut slots: Query<(Entity, &mut Slot<Cue>, &mut Visibility)>,
    ) {
        pool.begin(usize::MAX);
        for (e, s, _) in &slots {
            pool.record(e, s.idle());
        }
        for (e, mut s, mut v) in &mut slots {
            if !s.idle() {
                s.hide(&mut v);
                pool.retire(&mut cmds, e, batch.retain);
            }
        }
    }
    fn exercise(pooled: bool, retain: usize) -> (usize, u128) {
        let mut world = World::new();
        let mut meshes = Assets::<Mesh>::default();
        let mut materials = Assets::<StandardMaterial>::default();
        world.insert_resource(Looks {
            mesh: meshes.add(Sphere::new(1.0).mesh().uv(8, 6)),
            material: [
                materials.add(StandardMaterial::default()),
                materials.add(StandardMaterial::default()),
            ],
        });
        world.insert_resource(Batch {
            serial: 0,
            size: 32,
            retain,
        });
        let mut spawn = Schedule::default();
        let mut hide = Schedule::default();
        if pooled {
            spawn.add_systems(new_spawn);
            hide.add_systems(new_hide);
        } else {
            spawn.add_systems(old_spawn);
            hide.add_systems(old_hide);
        }
        let mut allocated = BTreeSet::new();
        let mut work_micros = 0;
        for serial in 0..128 {
            world.resource_mut::<Batch>().serial = serial;
            let now = Instant::now();
            spawn.run(&mut world);
            work_micros += now.elapsed().as_micros();
            let expected = world.resource::<Looks>().material[serial as usize % 2].clone();
            let mut query = world.query::<(
                Entity,
                &Slot<Cue>,
                &Transform,
                &AbsolutePosition,
                &Visibility,
                &MeshMaterial3d<StandardMaterial>,
            )>();
            let mut owners = BTreeSet::new();
            for (e, slot, t, p, v, m) in query.iter(&world) {
                if let Some(cue) = &slot.0 {
                    allocated.insert(e);
                    assert!(owners.insert(cue.owner));
                    assert_eq!((cue.epoch, cue.life), (serial, 100));
                    assert_eq!(*v, Visibility::Inherited);
                    assert_eq!(m.0, expected);
                    assert_eq!(
                        t.translation,
                        Vec3::new(cue.owner as f32, serial as f32, 1.)
                    );
                    assert_eq!(p.0, DVec3::new(cue.owner as f64, serial as f64, 1.));
                } else {
                    assert_eq!(*v, Visibility::Hidden);
                }
            }
            assert_eq!(owners.len(), 32);
            let now = Instant::now();
            hide.run(&mut world);
            work_micros += now.elapsed().as_micros();
            let remaining = query.iter(&world).count();
            assert!(remaining <= if pooled { retain } else { 0 });
            for (_, slot, _, _, v, _) in query.iter(&world) {
                assert!(slot.idle());
                assert_eq!(*v, Visibility::Hidden);
            }
        }
        // Same randomized numeric owner reused next epoch cannot retain prior
        // transform, material or lifetime; every iteration checked full tuple.
        (allocated.len(), work_micros)
    }
    #[test]
    fn e119_entity_churn_measured_and_idle_budget_never_limits_active_views() {
        let old = exercise(false, 0);
        let small = exercise(true, 4);
        let large = exercise(true, 64);
        assert_eq!(old.0, 32 * 128);
        assert_eq!(small.0, 32 + 28 * 127);
        assert_eq!(large.0, 32);
        println!(
            "E119 actual ECS allocations old={} small={} large={}; schedule CPU us old={} small={} large={} (headless; not GPU frame times)",
            old.0, small.0, large.0, old.1, small.1, large.1
        );
    }
}
