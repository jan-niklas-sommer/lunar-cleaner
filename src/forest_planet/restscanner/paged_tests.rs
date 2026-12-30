//! Optional E249 compatibility test, linked by the development example only
//! where the owner already exports the paged transport. No substitute wire
//! format or fake "ready" event on an older checkout.
use crate::{
    replica::{
        AuthorizedThaw, COMPACT_REPLICA_VERSION, CommandId, CompactPaidArea, CompactReplicaMeta,
        FrostHost, WorldIdentity,
    },
    restscanner::{ground::GroundScan, session::NODE_BUDGET},
    thaw::{
        FINE_FACE_RESOLUTION, FULL_FROST, FrostCell, FrostFace, FrostSurface, FrostTileKey,
        PagedFrostBuilder,
    },
    transport::{
        SessionBinding,
        global_paged_replica::{
            PAGED_FRAME_MAX, PagedFrame, PagedKind, PagedReplicaCompleted, PagedReplicaReceiver,
            PagedReplicaSender,
        },
    },
};

const RADIUS: f64 = 2_000.;
const RES: u32 = FINE_FACE_RESOLUTION;

// Detached checkpoint fixture with enough unrelated mixed tiles for at
// least two data pages. The local pin is in the very last mixed tile.
fn checkpoint(world: WorldIdentity) -> (FrostHost, FrostCell) {
    let shape = FrostSurface::new_compact(RADIUS, RES).unwrap();
    let edge = shape.tile_edge();
    let mut keys = (0..32)
        .flat_map(|x| {
            (0..36).map(move |y| FrostTileKey {
                face: FrostFace::PosX,
                x,
                y,
            })
        })
        .collect::<Vec<_>>();
    keys.sort_by_key(|k| shape.compact_morton_key(*k).unwrap());
    let mut builder = PagedFrostBuilder::new(RADIUS, RES).unwrap();
    let count = (edge * edge) as usize;
    for key in keys {
        let mut values = vec![FULL_FROST; count];
        values[4] -= 1;
        builder.append_mixed(key, values).unwrap();
    }
    let middle = RES / 2;
    let c = middle + edge / 2;
    let cell = FrostCell {
        face: FrostFace::PosX,
        x: c,
        y: c,
    };
    let last = FrostTileKey {
        face: cell.face,
        x: middle / edge,
        y: middle / edge,
    };
    let mut values = vec![0; count];
    values[((edge + 1) * (edge / 2)) as usize] = 1;
    builder.append_mixed(last, values).unwrap();
    let expected = builder.storage();
    let surface = builder.finish(expected).unwrap();
    assert_eq!(surface.frost_cell(cell), Some(1));
    let area = CompactPaidArea::from_parts(surface.thawed_area_m2(), 0.).unwrap();
    let meta = CompactReplicaMeta {
        version: COMPACT_REPLICA_VERSION,
        world,
        sequence: 8,
        area,
        peers: vec![],
    };
    (
        FrostHost::restore_compact(meta, surface, world).unwrap(),
        cell,
    )
}

fn deliver(
    mut tx: PagedReplicaSender,
    binding: SessionBinding,
    transfer: u64,
    base: u64,
) -> PagedReplicaCompleted {
    let mut rx = PagedReplicaReceiver::new(binding, transfer, base, RADIUS, RES).unwrap();
    let mut data = 0;
    let mut duplicates = 0;
    while let Some(frame) = tx.frame().unwrap() {
        let bytes = frame.to_vec();
        let kind = PagedFrame::parse(&bytes).unwrap().kind;
        assert!(bytes.len() <= PAGED_FRAME_MAX);
        let ack = rx.accept(&bytes).unwrap();
        if kind == PagedKind::Data {
            data += 1;
            assert_eq!(rx.accept(&bytes).unwrap(), ack);
            duplicates += 1;
        }
        // Until release there is no surface for a public survey.
        if kind != PagedKind::Seal {
            assert!(rx.take_completed().is_none());
        }
        assert!(tx.acknowledge(&ack).unwrap());
    }
    let complete = rx.take_completed().unwrap();
    assert!(data > 1 && rx.take_completed().is_none());
    assert_eq!(Some(complete.seal()), tx.seal().as_ref());
    println!(
        "paged source={} data_pages={data} retried_pages={duplicates} early_reads=0",
        complete.meta().sequence
    );
    complete
}

fn trace(surface: &FrostSurface, cell: FrostCell) -> Option<u8> {
    let mut scan = GroundScan::new(surface, surface.cell_direction(cell).unwrap(), 0.08).unwrap();
    while !scan.complete() && !scan.limited() {
        assert!((1..=NODE_BUDGET).contains(&scan.step(surface, NODE_BUDGET).unwrap()));
    }
    assert!(scan.complete() && !scan.limited());
    let value = scan.point(surface, cell).map(|(_, p, n)| {
        assert_eq!(p.cells, 1);
        assert_eq!(p.cell, cell);
        n
    });
    assert_eq!(scan.patches().count(), usize::from(value.is_some()));
    value
}

#[test]
fn the_selected_cell_follows_only_complete_paged_cuts_across_an_owner_change() {
    let world = WorldIdentity {
        epoch: 1,
        profile: 7,
    };
    let binding = SessionBinding::new(world, 1, 1).unwrap();
    let (mut owner, cell) = checkpoint(world);
    owner.authorize_session(1, 1).unwrap();
    let center = owner.surface().cell_direction(cell).unwrap();
    let first = PagedReplicaSender::new(binding, 1, 0, &owner).unwrap();
    // The host removes the last local quantum *after* freezing the first
    // transfer, before the receiver accepts any page.
    let command = AuthorizedThaw {
        world,
        id: CommandId {
            peer: 1,
            session: 1,
            sequence: 1,
        },
        center,
        radius_m: 0.05,
        budget_m2: 0.01,
    };
    owner.apply(command).unwrap();
    let already_paid = owner.compact_metadata().unwrap();
    assert_eq!(already_paid.sequence, 9);
    assert_eq!(trace(owner.surface(), cell), None);
    let received = deliver(first, binding, 1, 0);
    assert_eq!(received.meta().sequence, 8);
    assert_eq!(trace(received.surface(), cell), Some(1));
    assert!(already_paid.area.value() > received.meta().area.value());
    // Replay the exact same host input and transfer the later complete cut.
    owner.apply(command).unwrap();
    assert_eq!(owner.compact_metadata().unwrap(), already_paid);
    let second = PagedReplicaSender::new(binding, 2, 8, &owner).unwrap();
    let latest = deliver(second, binding, 2, 8);
    assert_eq!(latest.meta(), &already_paid);
    assert_eq!(trace(latest.surface(), cell), None);
    assert_eq!(trace(received.surface(), cell), Some(1));
    println!("paged scan: cut 8 = 1/255, host and cut 9 clear, replay leaves paid area unchanged");
}
