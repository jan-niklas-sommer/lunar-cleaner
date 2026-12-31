//! E342 bridge for the explicitly negotiated ground + original-object domain.
//! This is not a second balance or a source of heat. Historical save/replica
//! routes must never opt in implicitly; the selected outer product owns the
//! freeze/restore/publication of one ground+marks+wallet cut.
use crate::{
    global_object_frost::{
        ConfirmedObjectFrostRead, GlobalObjectMarks, GroundWitness, ObjectFrostError,
        ObjectMarkResult,
        area::{ObjectAreaBinding, ObjectAreaDomain, ObjectAreaReceipt},
    },
    global_save_adapter::GlobalSaveProfile,
    global_session_bridge::{GlobalSessionBridge, SessionRole},
    global_story_adapter::GlobalStoryAdapter,
    preview_aim::AimRay,
    preview_economy::{CombinedArea, ForestEconomy, MeasuredObjectPayment},
    preview_scene_contact::SceneContactQuery,
    preview_streaming_mesh::LocalFrame,
    replica::WorldIdentity,
    thaw::FrostSurface,
};
use bevy::prelude::World;

fn key(binding: ObjectAreaBinding) -> [u64; 3] {
    [
        binding.world_epoch,
        binding.world_profile,
        binding.surface_revision,
    ]
}
impl MeasuredObjectPayment for ObjectAreaReceipt {
    fn measured_parts(&self) -> ([u64; 3], u64, u64, u64) {
        (
            key(self.binding()),
            self.previous_revision(),
            self.revision(),
            self.newly_thawed_units(),
        )
    }
}
fn bound(world: WorldIdentity, domain: &ObjectAreaDomain) -> bool {
    let b = domain.binding();
    world.epoch != 0
        && world.profile != 0
        && world.epoch == b.world_epoch
        && world.profile == b.world_profile
}
fn owner_world(
    session: &GlobalSessionBridge,
    domain: &ObjectAreaDomain,
) -> Result<WorldIdentity, String> {
    if session.role() == SessionRole::Guest
        || session.fault().is_some()
        || session.hd_network_quarantined()
    {
        return Err("unavailable or non-authoritative object accounting session".into());
    }
    let world = session
        .extended_world_identity()
        .ok_or("missing selected authoritative world")?;
    if !bound(world, domain) {
        return Err("object catalogue belongs to a different world".into());
    }
    Ok(world)
}

pub(crate) struct FreshObjectEconomy {
    binding: ObjectAreaBinding,
    ground: u64,
    objects: u64,
}
impl FreshObjectEconomy {
    /// No default population or area guesses. Birth requires the actual
    /// registered roster and an untouched world; never upgrades a live slot.
    pub(crate) fn prepare(
        session: &GlobalSessionBridge,
        domain: &ObjectAreaDomain,
    ) -> Result<Self, String> {
        owner_world(session, domain)?;
        let ground = session.surface().ok_or("missing ground authority")?;
        let story = session.story().ok_or("missing confirmed story")?;
        let marks = session.object_marks().ok_or("missing marks")?;
        let eco = session.economy().ok_or("missing normal wallet")?;
        if session.profile().selected_size().is_none()
            || !session.profile().matches_frost_geometry(ground)
            || ground.stored_tiles() != 0
            || marks.revision() != 0
            || story.last_source_sequence() != 0
            || story.world().seed != session.profile().identity().seed
            || eco.compact_paid_area_bits() != Some((0, 0))
            || eco.has_object_area_profile()
            || eco.sandbox()
        {
            return Err("new confirmed compact world required; no save migration".into());
        }
        let hud = story.planet_counters();
        if hud.planet_thawed.0 != 0 {
            return Err("nonpristine story".into());
        }
        Ok(Self {
            binding: domain.binding(),
            ground: hud.planet_total.0,
            objects: domain.total_units(),
        })
    }
    /// Install on the same initial authority wallet while the owner holds
    /// exclusive access, immediately after selecting the new save schema.
    pub(crate) fn install(
        self,
        world: WorldIdentity,
        wallet: &mut ForestEconomy,
    ) -> Result<(), String> {
        if self.binding.world_epoch != world.epoch || self.binding.world_profile != world.profile {
            return Err("incompatible object economy owner".into());
        }
        wallet
            .begin_object_area_profile(key(self.binding), self.ground, self.objects)
            .map_err(Into::into)
    }
}

/// Call exclusively on the object branch of an already consumed authority
/// pulse (never additionally to the ground branch). The producer can commit
/// marks only if the existing wallet accepted that exact ordered receipt.
#[allow(clippy::too_many_arguments)]
pub(crate) fn confirm_object_contact(
    owner: WorldIdentity,
    marks: &mut GlobalObjectMarks,
    wallet: &mut ForestEconomy,
    domain: &ObjectAreaDomain,
    world: &World,
    scene: &SceneContactQuery<'_, '_>,
    frame: LocalFrame,
    ray: AimRay,
    ground: GroundWitness,
    radius_m: f32,
    consumed_m2: f64,
) -> Result<ObjectMarkResult, ObjectFrostError> {
    let k = key(domain.binding());
    let Some((revision, _, object_total, _)) = wallet.object_frontier(k) else {
        return Err(ObjectFrostError::AuthorityChanged);
    };
    if !bound(owner, domain) || revision != marks.revision() || object_total != domain.total_units()
    {
        return Err(ObjectFrostError::AuthorityChanged);
    }
    marks.confirm_reachable_accounted(
        world,
        scene,
        frame,
        ray,
        ground,
        radius_m,
        consumed_m2,
        domain,
        |r| {
            wallet
                .book_measured_object(r)
                .map_err(|_| ObjectFrostError::AuthorityChanged)
        },
    )
}

/// The input is the actual server story (its disjoint region capacities can
/// differ by a few fixed units from floor(4πr²)). Do not reconstruct from
/// screen percentage or loaded geometry. This is diagnostic only; it never
/// triggers village rewards on top of existing payments.
pub(crate) fn confirmed_area(
    session: &GlobalSessionBridge,
    domain: &ObjectAreaDomain,
) -> Option<CombinedArea> {
    owner_world(session, domain).ok()?;
    let wallet = session.economy()?;
    let story = session.story()?;
    let k = key(domain.binding());
    let (revision, _, objects, _) = wallet.object_frontier(k)?;
    if revision != session.object_marks()?.revision() || objects != domain.total_units() {
        return None;
    }
    story.validate_confirmed_area(wallet.area()).ok()?;
    let hud = story.planet_counters();
    wallet.combined_area(k, hud.planet_thawed.0, hud.planet_total.0)
}

const OBJECT_ACCOUNTING_SCHEMA: u16 = 1;
/// Typed extension to an explicit NEW atomic checkpoint, never optional with
/// a default in a previous manifest. No rewards, raw visual marks or duplicate
/// serialized mesh data. A standalone extension cannot mint a wallet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ObjectEconomyCut {
    schema: u16,
    world: [u64; 3],
    ground_total: u64,
    object_total: u64,
    ground_source: u64,
    ground_bits: (u64, u64),
    object_rev: u64,
    object_paid: u64,
}
impl ObjectEconomyCut {
    /// Expensive reconciliation only at an explicit stable checkpoint (or
    /// a cold audit), never per heat tick or HUD frame.
    pub(crate) fn capture(
        session: &GlobalSessionBridge,
        domain: &ObjectAreaDomain,
    ) -> Result<Self, String> {
        let tally = confirmed_area(session, domain).ok_or("no same-cut combined progress")?;
        let wallet = session.economy().ok_or("missing wallet")?;
        let marks = session.object_marks().ok_or("missing marks")?;
        let k = key(domain.binding());
        let (rev, paid, _, _) = wallet
            .object_frontier(k)
            .ok_or("no physical area frontier")?;
        if domain
            .recovered_units(marks)
            .map_err(|e| format!("{e:?}"))?
            != paid
        {
            return Err("paid object area differs from physical confirmed marks".into());
        }
        let ground = session.surface().ok_or("missing physical ground")?;
        let ground_bits = wallet
            .compact_paid_area_bits()
            .ok_or("missing compact ground frontier")?;
        if !wallet.compact_area_matches_physical(ground_bits, ground.thawed_area_m2()) {
            return Err("physical ground differs from confirmed paid frontier".into());
        }
        Ok(Self {
            schema: OBJECT_ACCOUNTING_SCHEMA,
            world: k,
            ground_source: session
                .source_sequence()
                .ok_or("missing confirmed ground source")?,
            ground_total: tally.ground_total,
            object_total: tally.object_total,
            ground_bits,
            object_rev: rev,
            object_paid: paid,
        })
    }

    /// Rebuild the tool component in detached memory with the actual frozen
    /// balance terms. The outer checkpoint owner still has to authenticate
    /// all other spend/reward ledgers, story+time, and publish atomically.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn restore_tools(
        &self,
        owner: WorldIdentity,
        profile: &GlobalSaveProfile,
        ground: &FrostSurface,
        story: &GlobalStoryAdapter,
        marks: &GlobalObjectMarks,
        domain: &ObjectAreaDomain,
        base: &ForestEconomy,
        ground_bits: (u64, u64),
        tool_spent: f64,
        owned: &[usize],
        selected: usize,
    ) -> Result<ForestEconomy, String> {
        if self.schema != OBJECT_ACCOUNTING_SCHEMA
            || !bound(owner, domain)
            || self.world != key(domain.binding())
            || profile.selected_size().is_none()
            || !profile.matches_frost_geometry(ground)
            || !ground.is_compact()
            || story.world().seed != profile.identity().seed
            || self.ground_total != story.planet_counters().planet_total.0
            || self.object_total != domain.total_units()
            || self.object_rev != marks.revision()
            || self.ground_source != story.last_source_sequence()
            || self.ground_bits != ground_bits
            || !base.compact_area_matches_physical(ground_bits, ground.thawed_area_m2())
        {
            return Err("invalid or foreign ground/object checkpoint cut".into());
        }
        let paid = domain
            .recovered_units(marks)
            .map_err(|e| format!("{e:?}"))?;
        if paid != self.object_paid {
            return Err("object checkpoint and physical coverage disagree".into());
        }
        story
            .validate_confirmed_area(f64::from_bits(ground_bits.0))
            .map_err(|e| e.to_string())?;
        base.detached_combined_tools(
            self.world,
            self.ground_total,
            self.object_total,
            ground_bits,
            self.object_rev,
            paid,
            tool_spent,
            owned,
            selected,
        )
    }
}

const CUT_MAGIC: [u8; 8] = *b"FROBCU01";
const VIEW_MAGIC: [u8; 8] = *b"FROBVW01";
const CUT_LEN: usize = 88; // 8-byte ID/version and ten fixed LE words
const VIEW_LEN: usize = 120; // same prefix + fourteen fixed LE words

fn read_words<const N: usize>(bytes: &[u8], magic: &[u8; 8]) -> Result<[u64; N], &'static str> {
    if bytes.len() != 8 + 8 * N || bytes.get(..8) != Some(magic.as_slice()) {
        return Err("unsupported/truncated/overlong object area section");
    }
    let mut result = [0; N];
    for (out, word) in result.iter_mut().zip(bytes[8..].chunks_exact(8)) {
        *out = u64::from_le_bytes(word.try_into().map_err(|_| "invalid area word")?);
    }
    Ok(result)
}
fn write_words(dst: &mut [u8], magic: &[u8; 8], words: &[u64]) {
    debug_assert_eq!(dst.len(), 8 + words.len() * 8);
    dst[..8].copy_from_slice(magic);
    for (encoded, word) in dst[8..].chunks_exact_mut(8).zip(words) {
        encoded.copy_from_slice(&word.to_le_bytes());
    }
}
fn valid_totals(gt: u64, ot: u64, paid: u64, rev: u64) -> bool {
    gt > 0
        && gt.checked_add(ot).is_some_and(|v| v <= 1u64 << 53)
        && paid <= ot
        && (rev != 0 || paid == 0)
        && rev < u64::MAX
}
impl ObjectEconomyCut {
    /// Embed the exact bytes as one mandatory typed section of the selected
    /// atomic cut. Not a file or a separate save timeline.
    pub(crate) fn encode(&self) -> [u8; CUT_LEN] {
        let mut bytes = [0; CUT_LEN];
        write_words(
            &mut bytes,
            &CUT_MAGIC,
            &[
                self.world[0],
                self.world[1],
                self.world[2],
                self.ground_source,
                self.ground_total,
                self.object_total,
                self.ground_bits.0,
                self.ground_bits.1,
                self.object_rev,
                self.object_paid,
            ],
        );
        bytes
    }
    /// Structural decoder: does NOT restore anything. Physical same-cut
    /// reconciliation in restore_tools is still mandatory before publication.
    pub(crate) fn decode(bytes: &[u8]) -> Result<Self, &'static str> {
        let [
            epoch,
            profile,
            surface,
            source,
            gt,
            ot,
            value,
            corr,
            rev,
            paid,
        ] = read_words(bytes, &CUT_MAGIC)?;
        let area = f64::from_bits(value);
        let correction = f64::from_bits(corr);
        if epoch == 0
            || profile == 0
            || surface == 0
            || !valid_totals(gt, ot, paid, rev)
            || !area.is_finite()
            || area < 0.
            || !correction.is_finite()
            || correction.abs() > area.abs() * f64::EPSILON * 4.
            || (area == 0. && (value != 0 || corr != 0))
            || (correction == 0. && corr != 0)
        {
            return Err("invalid ground/object checkpoint fields");
        }
        Ok(Self {
            schema: OBJECT_ACCOUNTING_SCHEMA,
            world: [epoch, profile, surface],
            ground_source: source,
            ground_total: gt,
            object_total: ot,
            ground_bits: (value, corr),
            object_rev: rev,
            object_paid: paid,
        })
    }
}

/// Bounded optional read projection only. Lifetime/authentication belongs
/// to the existing negotiated Host socket. The transport must pass the
/// binding of the *actual* accepted connection, never derive it from bytes.
pub(crate) fn host_view(
    session: &GlobalSessionBridge,
    domain: &ObjectAreaDomain,
    authenticated: crate::transport::SessionBinding,
) -> Result<[u8; VIEW_LEN], String> {
    let owner = owner_world(session, domain)?;
    if session.role() != SessionRole::Host
        || authenticated.world != owner
        || authenticated.peer != crate::preview_coop::GUEST_PEER
        || authenticated.session == 0
    {
        return Err("no authenticated normal Host area destination".into());
    }
    let view = confirmed_area(session, domain).ok_or("no current confirmed area")?;
    let clock = session
        .confirmed_world_time()
        .ok_or("missing confirmed world clock")?;
    clock.validate(owner.profile).map_err(str::to_owned)?;
    let source = session
        .source_sequence()
        .ok_or("no confirmed ground source")?;
    let rev = session
        .object_marks()
        .ok_or("no confirmed object source")?
        .revision();
    let mut bytes = [0; VIEW_LEN];
    let k = key(domain.binding());
    write_words(
        &mut bytes,
        &VIEW_MAGIC,
        &[
            k[0],
            k[1],
            k[2],
            authenticated.peer,
            authenticated.session,
            source,
            rev,
            view.ground_paid,
            view.ground_total,
            view.object_paid,
            view.object_total,
            clock.confirmed_frame,
            clock.phase_tick,
            clock.carry_bits,
        ],
    );
    Ok(bytes)
}
/// Must be called after the existing admitted Host lane delivered the body.
/// Returns an immutable snapshot, never a capability to mutate marks or pay.
/// Re-evaluate the exact world/session/ground/object/clock cut on every read;
/// a delayed frame, recovery, dirty bootstrap or a guest-local edit is hidden.
pub(crate) fn verified_guest_view(
    session: &GlobalSessionBridge,
    domain: &ObjectAreaDomain,
    authenticated: crate::transport::SessionBinding,
    bytes: &[u8],
) -> Option<CombinedArea> {
    let [
        epoch,
        profile,
        surface,
        peer,
        connection,
        source,
        rev,
        gp,
        gt,
        op,
        ot,
        frame,
        tick,
        carry,
    ] = read_words(bytes, &VIEW_MAGIC).ok()?;
    let world = WorldIdentity { epoch, profile };
    if session.role() != SessionRole::Guest
        || session.fault().is_some()
        || session.hd_network_quarantined()
        || session.hd_network_guest_recovering()
        || session.profile().selected_size().is_none()
        || epoch == 0
        || profile == 0
        || connection == 0
        || peer != crate::preview_coop::GUEST_PEER
        || authenticated.world != world
        || authenticated.session != connection
        || authenticated.peer != peer
        || session.network_world() != Some(world)
        || session.guest_session() != Some(connection)
        || session.source_sequence() != Some(source)
        || key(domain.binding()) != [epoch, profile, surface]
        || ot != domain.total_units()
        || !valid_totals(gt, ot, op, rev)
        || gp > gt
    {
        return None;
    }
    let stamp = session.confirmed_object_read()?.presentation_stamp()?;
    if stamp.revision != rev {
        return None;
    }
    let clock = session.confirmed_world_time()?;
    if clock.validate(profile).is_err()
        || (clock.confirmed_frame, clock.phase_tick, clock.carry_bits) != (frame, tick, carry)
    {
        return None;
    }
    let story = session.guest_story_view()?;
    let hud = story.planet_counters();
    if story.last_source_sequence() != source
        || hud.planet_thawed.0 != gp
        || hud.planet_total.0 != gt
    {
        return None;
    }
    Some(CombinedArea {
        ground_paid: gp,
        ground_total: gt,
        object_paid: op,
        object_total: ot,
    })
}

const MARK_SECTION_MAGIC: [u8; 8] = *b"FROBMA01";
const MARK_SECTION_PREFIX: u64 = (CUT_LEN + 16) as u64;
fn section_length(count: u64) -> Result<u64, &'static str> {
    count
        .checked_mul(crate::global_object_frost::PAGED_OBJECT_MARK_BYTES as u64)
        .and_then(|n| n.checked_add(MARK_SECTION_PREFIX))
        .ok_or("object section size overflow")
}

/// Mandatory joint wallet frontier + sparse mark section, not two independent
/// files. Caller embeds it in its checksummed, selected-version atomic slot.
/// Fixed working buffer; the immutable COW pin represents this exact cut.
pub(crate) fn write_joint_section(
    session: &GlobalSessionBridge,
    domain: &ObjectAreaDomain,
    mut out: impl std::io::Write,
) -> Result<u64, String> {
    use crate::global_object_frost::{PAGED_OBJECT_MARK_BYTES, encode_paged_object_mark};
    let cut = ObjectEconomyCut::capture(session, domain)?;
    let pin = session
        .object_marks()
        .ok_or("missing authoritative marks")?
        .pin_paged_cut()
        .map_err(|e| format!("{e:?}"))?;
    if pin.revision() != cut.object_rev {
        return Err("mismatched object cut pin".into());
    }
    let len = section_length(pin.count())?;
    out.write_all(&cut.encode()).map_err(|e| e.to_string())?;
    out.write_all(&MARK_SECTION_MAGIC)
        .map_err(|e| e.to_string())?;
    out.write_all(&pin.count().to_le_bytes())
        .map_err(|e| e.to_string())?;
    // The existing scalar row encoding is lossless at any positive radius.
    // Its OLD decoder's policy lives in PagedObjectBuilder::append and
    // remains unchanged. This envelope alone selects the new geometry gate.
    let mut row_bytes = Vec::with_capacity(PAGED_OBJECT_MARK_BYTES);
    let mut seen = 0u64;
    for row in pin.rows_after(None) {
        row_bytes.clear();
        encode_paged_object_mark(row, &mut row_bytes).map_err(|e| format!("{e:?}"))?;
        if row_bytes.len() != PAGED_OBJECT_MARK_BYTES || seen >= pin.count() {
            return Err("malformed pinned object rows".into());
        }
        out.write_all(&row_bytes).map_err(|e| e.to_string())?;
        seen += 1;
    }
    if seen != pin.count() {
        return Err("incomplete pinned mark cut".into());
    }
    Ok(len)
}

/// Parse only an already length-bounded subsection of the selected outer
/// save. No preallocation based on untrusted row counts and no whole-world
/// copy: rows are streamed into a detached, domain-validated mark store.
/// If any check fails the caller's live wallet, marks and world are untouched.
pub(crate) fn read_joint_section(
    mut input: impl std::io::Read,
    section_len: u64,
    outer_source: u64,
    domain: &ObjectAreaDomain,
) -> Result<(ObjectEconomyCut, GlobalObjectMarks), String> {
    use crate::global_object_frost::{
        PAGED_OBJECT_MARK_BYTES,
        area::{AccountedObjectCutBuilder, OBJECT_AREA_VERSION},
        decode_paged_object_mark,
    };
    if section_len < MARK_SECTION_PREFIX {
        return Err("truncated object economy section".into());
    }
    let mut bytes = [0; CUT_LEN];
    input.read_exact(&mut bytes).map_err(|e| e.to_string())?;
    let cut = ObjectEconomyCut::decode(&bytes)?;
    if cut.world != key(domain.binding())
        || cut.object_total != domain.total_units()
        || cut.ground_source != outer_source
    {
        return Err("foreign object economy section".into());
    }
    let mut mark_prefix = [0; 16];
    input
        .read_exact(&mut mark_prefix)
        .map_err(|e| e.to_string())?;
    let [count] = read_words(&mark_prefix, &MARK_SECTION_MAGIC)?;
    if section_length(count)? != section_len {
        return Err("bounded object section size/count mismatch".into());
    }
    let mut builder = AccountedObjectCutBuilder::new(
        domain,
        OBJECT_AREA_VERSION,
        domain.binding(),
        cut.object_rev,
        count,
    )
    .map_err(|e| format!("{e:?}"))?;
    let mut row = [0; PAGED_OBJECT_MARK_BYTES];
    for _ in 0..count {
        input.read_exact(&mut row).map_err(|e| e.to_string())?;
        builder
            .append(decode_paged_object_mark(&row).map_err(|e| format!("{e:?}"))?)
            .map_err(|e| format!("{e:?}"))?;
    }
    let marks = builder
        .finish(cut.object_paid)
        .map_err(|e| format!("{e:?}"))?;
    Ok((cut, marks))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn cut() -> ObjectEconomyCut {
        ObjectEconomyCut {
            schema: OBJECT_ACCOUNTING_SCHEMA,
            world: [9, 17, 31],
            ground_source: 403,
            ground_total: 1_000_000,
            object_total: 1_000_000,
            ground_bits: (0.25f64.to_bits(), 0),
            object_rev: 19,
            object_paid: 120_001,
        }
    }
    #[test]
    fn exact_cut_encoding_and_strict_bound() {
        let c = cut();
        let bytes = c.encode();
        assert_eq!(ObjectEconomyCut::decode(&bytes).unwrap(), c);
        for n in 0..CUT_LEN {
            assert!(ObjectEconomyCut::decode(&bytes[..n]).is_err());
        }
        let mut over = bytes.to_vec();
        over.push(0);
        assert!(ObjectEconomyCut::decode(&over).is_err());
        let mut b = bytes;
        b[..8].copy_from_slice(&VIEW_MAGIC);
        assert!(ObjectEconomyCut::decode(&b).is_err());
        assert_eq!(&bytes[32..40], &403u64.to_le_bytes()); // outer cut source is not inferred
    }
    #[test]
    fn reject_corrupted_cut_fields_without_publishing() {
        for (index, value) in [
            (0, 0),
            (1, 0),
            (2, 0),
            (4, 0),
            (5, u64::MAX),
            (6, (-0.0f64).to_bits()),
            (6, f64::INFINITY.to_bits()),
            (7, (-0.0f64).to_bits()),
            (7, 1f64.to_bits()),
            (8, 0),
            (8, u64::MAX),
            (9, 1_000_001),
        ] {
            let mut b = cut().encode();
            let start = 8 + 8 * index;
            b[start..start + 8].copy_from_slice(&value.to_le_bytes());
            assert!(ObjectEconomyCut::decode(&b).is_err(), "{index}");
        }
    }

    #[test]
    fn joint_record_verifies_actual_surface_amount_and_rejects_stale_dry_or_torn_sections() {
        use crate::global_decor_stream::DecorId;
        use crate::global_object_frost::{
            ObjectMarkEntry, ObjectMarkSnapshot, PagedObjectMark,
            area::{CanonicalFrostSurface, PlacementFrost, SurfaceFamily},
            encode_paged_object_mark,
        };
        use crate::layout::VegetationId;
        use bevy::prelude::Vec3;
        let binding = ObjectAreaBinding {
            world_epoch: 9,
            world_profile: 17,
            surface_revision: 31,
        };
        let cold = DecorId::Vegetation(VegetationId(1));
        let dry = DecorId::Vegetation(VegetationId(2));
        let shape = CanonicalFrostSurface::from_validated_frost_skin(
            SurfaceFamily::Vegetation,
            [[Vec3::ZERO, Vec3::X, Vec3::Z]],
        )
        .unwrap();
        let domain = ObjectAreaDomain::from_complete_roster(
            binding,
            2,
            [(9, std::sync::Arc::new(shape))].into_iter().collect(),
            [
                (cold, PlacementFrost::Cold(9), 1.),
                (dry, PlacementFrost::Dry, 1.),
            ],
        )
        .unwrap();
        let row = PagedObjectMark {
            id: cold,
            index: 0,
            point_m: Vec3::new(0.3, 0., 0.3),
            radius_m: 0.125,
        };
        let physical = GlobalObjectMarks::from_snapshot(
            ObjectMarkSnapshot {
                revision: 1,
                entries: vec![ObjectMarkEntry {
                    id: cold,
                    point_m: row.point_m,
                    radius_m: row.radius_m,
                }],
            },
            |id| id == cold,
        )
        .unwrap();
        let paid = domain.recovered_units(&physical).unwrap();
        assert!(paid > 0);
        let mut c = cut();
        c.object_total = domain.total_units();
        c.object_rev = 1;
        c.object_paid = paid;
        let bytes = |c: &ObjectEconomyCut, row: PagedObjectMark| {
            let mut b = c.encode().to_vec();
            b.extend(MARK_SECTION_MAGIC);
            b.extend(1u64.to_le_bytes());
            encode_paged_object_mark(row, &mut b).unwrap();
            b
        };
        let b = bytes(&c, row);
        let size = b.len() as u64;
        let (copy, restored) = read_joint_section(b.as_slice(), size, 403, &domain).unwrap();
        assert_eq!(copy, c);
        assert_eq!(domain.recovered_units(&restored).unwrap(), paid);
        assert!(read_joint_section(b.as_slice(), size + 1, 403, &domain).is_err());
        assert!(read_joint_section(&b[..b.len() - 1], size, 403, &domain).is_err());
        assert!(read_joint_section(b.as_slice(), size, 404, &domain).is_err());
        c.object_paid = paid + 1;
        assert!(read_joint_section(bytes(&c, row).as_slice(), size, 403, &domain).is_err());
        c.object_paid = 0;
        // Less than 10 cm with an untouched triangle has zero payout but is
        // a real representable local mark; old readers must remain unchanged.
        let small = PagedObjectMark {
            point_m: Vec3::new(2., 0., 2.),
            radius_m: 0.04,
            ..row
        };
        let (_, restored) =
            read_joint_section(bytes(&c, small).as_slice(), size, 403, &domain).unwrap();
        assert_eq!(
            restored.snapshot().entries[0].radius_m.to_bits(),
            small.radius_m.to_bits()
        );
        assert!(
            read_joint_section(
                bytes(&c, PagedObjectMark { id: dry, ..small }).as_slice(),
                size,
                403,
                &domain
            )
            .is_err()
        );
        assert!(section_length(u64::MAX).is_err());
    }

    #[test]
    fn guest_read_framing_has_distinct_type_and_length() {
        let mut bytes = [0; VIEW_LEN];
        let words = [31u64; 14];
        write_words(&mut bytes, &VIEW_MAGIC, &words);
        assert_eq!(read_words::<14>(&bytes, &VIEW_MAGIC).unwrap(), words);
        assert!(read_words::<14>(&bytes, &CUT_MAGIC).is_err());
        assert!(read_words::<14>(&bytes[..VIEW_LEN - 1], &VIEW_MAGIC).is_err());
        assert!(ObjectEconomyCut::decode(&bytes).is_err());
    }
}
