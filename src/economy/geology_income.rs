//! E128: prospective premium on actual E101 direct material receipts.
//! No independent wallet, event-log growth, historical revaluation or extra
//! simulation. A detached plan is committed only by the existing E101
//! transaction; the old positional VolumeAccounting/VolumeReceipt remain.
use crate::{
    balancing::{
        campaign::CampaignSettings,
        strata::{DEPTH_UNITS_PER_M, MaterialId, WorldProfile, WorldSeed},
    },
    economy::{
        research::ResearchState,
        volume::{PaidField, VolumeAccounting, VolumeReceipt},
    },
    planet::excavation::VolumeDelta,
    session::types::{Cause, HexId, PlayerId},
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub const KEY: &str = "__campaign_geology_income_v1";
pub const NATURAL_KEY: &str = "__campaign_geology_income_v2";
const VERSION: u32 = 1;
const NATURAL_VERSION: u32 = 2;
const N: usize = MaterialId::ALL.len();
const MAX_BYTES: usize = 16 * 1024;

/// The immutable typed E113 rank, admitted only via ResearchState's validation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct GeologyRank {
    pub(crate) level: u8,
    pub(crate) factor: f64,
}
/// All ordinary team work is eligible. Environment, debug samples and any
/// future unclassified cause are never granted a research royalty.
pub fn eligible_cause(cause: Cause) -> bool {
    matches!(
        cause,
        Cause::Player(PlayerId::HOST | PlayerId::GUEST) | Cause::Vehicle(_) | Cause::Robot(_)
    )
}

/// Nature changes physical ice but never earns base payment. Dev retains the
/// historic debug base behavior; only actual team work receives the royalty.
pub fn billable_cause(cause: Cause) -> bool {
    !matches!(cause, Cause::Natural(_))
}

/// E101 itself uses Neumaier compensation. Keep the audit similarly bounded,
/// preserve all meaningful tiny receipt amounts without allocating one row
/// per purchase/melt. Absolute material quantities remain integer mm-cells.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Sum {
    sum: f64,
    correction: f64,
}
impl Sum {
    fn add(&mut self, value: f64) -> Result<(), String> {
        let next = self.sum + value;
        let e = if self.sum.abs() >= value.abs() {
            (self.sum - next) + value
        } else {
            (value - next) + self.sum
        };
        let correction = self.correction + e;
        if !value.is_finite()
            || !next.is_finite()
            || !correction.is_finite()
            || !(next + correction).is_finite()
        {
            return Err("E128 income audit overflow".into());
        }
        self.sum = next;
        self.correction = correction;
        Ok(())
    }
    fn merge(&mut self, other: Self) -> Result<(), String> {
        self.add(other.sum)?;
        self.add(other.correction)
    }
    fn value(self) -> f64 {
        self.sum + self.correction
    }
    fn valid(self) -> bool {
        self.sum.is_finite()
            && self.sum >= 0.
            && self.correction.is_finite()
            && self.value().is_finite()
            && self.value() >= 0.
    }
}
fn add_qty(dst: &mut u128, q: u128) -> Result<(), String> {
    *dst = dst.checked_add(q).ok_or("E128 material amount overflow")?;
    Ok(())
}
fn m3(q: u128, area: f64) -> f64 {
    q as f64 * area / f64::from(DEPTH_UNITS_PER_M)
}
fn finite_nonnegative(v: f64) -> bool {
    v.is_finite() && v >= 0.
}
// Only a floating point comparison tolerance, not an economic tolerance or
// a rounding policy. E101 groups integer quantities by field before one
// price multiplication, whilst our per-cause eligible quantities split it.
fn near(a: f64, b: f64) -> bool {
    a.is_finite()
        && b.is_finite()
        && (a - b).abs() <= 128. * f64::EPSILON * a.abs().max(b.abs()).max(f64::MIN_POSITIVE)
}
fn at_least(new: f64, old: f64) -> bool {
    new >= old || near(new, old)
}
fn sum(values: impl IntoIterator<Item = f64>) -> Result<f64, String> {
    let mut s = Sum::default();
    for v in values {
        s.add(v)?;
    }
    Ok(s.value())
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Mass {
    mm_cells: u128,
    volume: Sum,
}
impl Mass {
    fn add(&mut self, q: u128, v: f64) -> Result<(), String> {
        if !finite_nonnegative(v) || (q == 0) != (v == 0.) {
            return Err("E128 invalid material mass".into());
        }
        add_qty(&mut self.mm_cells, q)?;
        self.volume.add(v)
    }
    fn merge(&mut self, other: Self) -> Result<(), String> {
        add_qty(&mut self.mm_cells, other.mm_cells)?;
        self.volume.merge(other.volume)
    }
    fn valid(self) -> bool {
        self.volume.valid() && (self.mm_cells == 0) == (self.volume.value() == 0.)
    }
    fn same(self, other: Self) -> bool {
        self.mm_cells == other.mm_cells && near(self.volume.value(), other.volume.value())
    }
    fn grows_from(self, old: Self) -> bool {
        // New integer cell mass requires actual positive physical volume;
        // compare the compensated parts, not a rounded f64 total that can
        // hide a tiny valid increment after a large cumulative receipt.
        if self.mm_cells == old.mm_cells {
            return self.same(old);
        }
        if self.mm_cells < old.mm_cells {
            return false;
        }
        let mut delta = Sum::default();
        [
            self.volume.sum,
            -old.volume.sum,
            self.volume.correction,
            -old.volume.correction,
        ]
        .into_iter()
        .try_for_each(|x| delta.add(x))
        .is_ok()
            && delta.value() > 0.
    }
    fn within(self, other: Self) -> bool {
        other.grows_from(self)
    }
}

/// V2 partition of genuinely removed material, keeping compensated sums for
/// both portions instead of subtracting nearly equal large floats. Full
/// physical mass must match E97/E101, billed mass must match wallet rates.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
struct SourceSplit {
    billed_direct: Mass,
    billed_auto: Mass,
    natural_direct: Mass,
    natural_auto: Mass,
}
impl SourceSplit {
    fn add(&mut self, q: u128, a: u128, area: f64, billable: bool) -> Result<(), String> {
        let (d, auto) = if billable {
            (&mut self.billed_direct, &mut self.billed_auto)
        } else {
            (&mut self.natural_direct, &mut self.natural_auto)
        };
        d.add(q, m3(q, area))?;
        auto.add(a, m3(a, area))
    }
    fn merge(&mut self, other: Self) -> Result<(), String> {
        self.billed_direct.merge(other.billed_direct)?;
        self.billed_auto.merge(other.billed_auto)?;
        self.natural_direct.merge(other.natural_direct)?;
        self.natural_auto.merge(other.natural_auto)
    }
    fn all_billed(direct: Mass, auto: Mass) -> Self {
        Self {
            billed_direct: direct,
            billed_auto: auto,
            ..Self::default()
        }
    }
    fn has_natural(self) -> bool {
        self.natural_direct.mm_cells != 0 || self.natural_auto.mm_cells != 0
    }
    fn matches(self, direct: Mass, auto: Mass) -> Result<bool, String> {
        let mut d = self.billed_direct;
        d.merge(self.natural_direct)?;
        let mut a = self.billed_auto;
        a.merge(self.natural_auto)?;
        Ok([
            self.billed_direct,
            self.billed_auto,
            self.natural_direct,
            self.natural_auto,
        ]
        .into_iter()
        .all(Mass::valid)
            && d.same(direct)
            && a.same(auto))
    }
    fn grows_from(self, old: Self) -> bool {
        self.billed_direct.grows_from(old.billed_direct)
            && self.billed_auto.grows_from(old.billed_auto)
            && self.natural_direct.grows_from(old.natural_direct)
            && self.natural_auto.grows_from(old.natural_auto)
    }
}
fn mass_from(q: u128, v: f64) -> Mass {
    Mass {
        mm_cells: q,
        volume: Sum {
            sum: v,
            correction: 0.,
        },
    }
}

/// V2 suffix is independently encoded only when actual Natural work has ever
/// occurred. V1 positional bytes are exact: skipped fields below are absent
/// from the original postcard body. The last partition is restored from this
/// suffix before any detached audit candidate is accepted.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct NaturalAudit {
    observed: [SourceSplit; N],
    last: [SourceSplit; N],
    completed: u64,
    last_completed: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GeologyMaterialReceipt {
    pub direct_mm_cells: u128,
    pub auto_mm_cells: u128,
    pub eligible_mm_cells: u128,
    pub direct_m3: f64,
    pub auto_m3: f64,
    pub eligible_m3: f64,
    /// Existing E101 money before this one additional eligible premium.
    pub direct_base: f64,
    pub auto_base: f64,
    pub eligible_base: f64,
    pub premium: f64,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GeologyReceipt {
    pub seq: u64,
    pub rank: u8,
    pub materials: [GeologyMaterialReceipt; N],
    #[serde(skip)]
    source_split: Option<[SourceSplit; N]>,
    #[serde(skip)]
    natural_completed: u32,
}
impl GeologyReceipt {
    /// E218: distribute ordinary direct cash across all causes, this exact
    /// premium only across eligible causes of that material. Auto/bonuses
    /// are unchanged. No extra or duplicated payout here.
    pub fn premium_for(&self, m: MaterialId) -> f64 {
        self.materials[m.index()].premium
    }
    pub fn premium_total(&self) -> f64 {
        self.materials.iter().map(|m| m.premium).sum()
    }
    pub fn natural_m3(&self, m: MaterialId) -> (f64, f64) {
        self.source_split.map_or((0., 0.), |s| {
            (
                s[m.index()].natural_direct.volume.value(),
                s[m.index()].natural_auto.volume.value(),
            )
        })
    }
    pub fn billed_m3(&self, m: MaterialId) -> (f64, f64) {
        let i = m.index();
        self.source_split.map_or(
            (self.materials[i].direct_m3, self.materials[i].auto_m3),
            |s| {
                (
                    s[i].billed_direct.volume.value(),
                    s[i].billed_auto.volume.value(),
                )
            },
        )
    }
    pub fn natural_completed(&self) -> u32 {
        self.natural_completed
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
struct ObservedMaterial {
    direct: Mass,
    auto: Mass,
    base_direct: Sum,
    base_auto: Sum,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
struct RankMaterial {
    eligible: Mass,
    base: Sum,
    premium: Sum,
}

/// This optional sidecar activates on the first actual natural cut or positive
/// eligible geology receipt. Pre-existing paid volume and wallet totals are
/// frozen before it: old campaign saves with purchased ranks are NOT revalued.
/// Memory/encoding is constant O(3x8), independent of sessions/tick count.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GeologyIncome {
    version: u32,
    seed: WorldSeed,
    radius: f64,
    campaign_id: String,
    rates: [f64; N],
    rank_factors: [f64; 4],
    rest_paid: bool,
    rest_cap: f64,
    start_seq: Option<u64>,
    start_direct: f64,
    start_auto: f64,
    start_paid: [Mass; N],
    observed: [ObservedMaterial; N],
    ranks: [[RankMaterial; N]; 3],
    last: GeologyReceipt,
    #[serde(skip)]
    natural: Option<NaturalAudit>,
}
/// Detached outcome: `premium` is added exactly once to E101's current
/// per-material stable direct cash BEFORE its existing money/earned credit.
/// Install `income` only after all E101 checks and credit succeed.
pub struct GeologyPlan {
    pub income: GeologyIncome,
    pub premium: [f64; N],
}

fn paid_mass(fields: impl IntoIterator<Item = (u128, f64)>) -> Result<Mass, String> {
    let mut m = Mass::default();
    for (q, area) in fields {
        m.add(q, m3(q, area))?;
    }
    Ok(m)
}
fn paid_totals(account: &VolumeAccounting) -> Result<[Mass; N], String> {
    let mut result = [Mass::default(); N];
    for id in MaterialId::ALL {
        let i = id.index();
        result[i] = paid_mass(
            account
                .fields()
                .values()
                .map(|f| (f.paid_mm_cells[i], f.reference_cell_area_m2)),
        )?;
    }
    Ok(result)
}
fn actual_rates(profile: &WorldProfile) -> [f64; N] {
    MaterialId::ALL.map(|m| profile.material(m).erloes_pro_m3)
}
fn rank_context(
    frozen: Option<&CampaignSettings>,
    research: Option<&ResearchState>,
) -> Result<Option<GeologyRank>, String> {
    match (frozen, research) {
        (None, None) => Ok(None),
        (Some(f), Some(r)) => Ok(Some(r.confirmed_geology_rank(f)?)),
        _ => Err("E128 missing frozen campaign/research pair".into()),
    }
}

/// The raw source split is from genuine E97 VolumeDelta; the base receipt
/// from existing E101 material booking is the independent payment reference.
/// Never price a requested hit, unremoved ice, or automatic rest.
fn current_receipt(
    base: &VolumeReceipt,
    deltas: &[VolumeDelta],
    rank: GeologyRank,
    profile: &WorldProfile,
) -> Result<GeologyReceipt, String> {
    let rates = actual_rates(profile);
    let mut direct = [Mass::default(); N];
    let mut auto = [Mass::default(); N];
    let mut eligible = [Mass::default(); N];
    let mut split = [SourceSplit::default(); N];
    let mut natural_completed = 0u32;
    let mut unique = BTreeSet::new();
    for d in deltas {
        if !d.reference_cell_area_m2.is_finite()
            || d.reference_cell_area_m2 <= 0.
            || !unique.insert((d.hex, d.cause))
        {
            return Err("E128 invalid or repeated confirmed material row".into());
        }
        if !billable_cause(d.cause) && d.completed {
            if !base
                .completed
                .iter()
                .any(|(hex, bonus)| *hex == d.hex && *bonus == 0.)
            {
                return Err("E202 natural completion paid a bonus".into());
            }
            natural_completed = natural_completed
                .checked_add(1)
                .ok_or("E202 completion count overflow")?;
        }
        for i in 0..N {
            let q = d.direct_mm_cells[i];
            let a = d.auto_mm_cells[i];
            split[i].add(q, a, d.reference_cell_area_m2, billable_cause(d.cause))?;
            direct[i].add(q, m3(q, d.reference_cell_area_m2))?;
            auto[i].add(a, m3(a, d.reference_cell_area_m2))?;
            if eligible_cause(d.cause) {
                eligible[i].add(q, m3(q, d.reference_cell_area_m2))?;
            }
        }
    }
    let mut materials = [GeologyMaterialReceipt::default(); N];
    for i in 0..N {
        let d = direct[i];
        let a = auto[i];
        let e = eligible[i];
        let r = base.materials[i];
        let rate = rates[i];
        let rest_rate = if profile.strata.rest_bezahlen {
            rate.min(profile.strata.rest_basis_erloes_pro_m3)
        } else {
            0.
        };
        if !near(d.volume.value(), r.direct_m3)
            || !near(a.volume.value(), r.auto_m3)
            || !split[i].matches(d, a)?
            || !near(r.direct_money, split[i].billed_direct.volume.value() * rate)
            || !near(
                r.auto_money,
                split[i].billed_auto.volume.value() * rest_rate,
            )
            || !e.within(split[i].billed_direct)
        {
            return Err("E128 source rows do not reconcile with actual E101 base receipt".into());
        }
        // If every direct unit is eligible, use the EXACT already computed
        // E101 money, not a second summation. A mixed batch uses actual
        // eligible measured volume; only one-ULP representational overshoot
        // may be normalized to the base receipt's upper bound.
        let raw = e.volume.value() * rate;
        if raw > r.direct_money && !near(raw, r.direct_money) {
            return Err("E128 eligible base exceeds actual direct cash".into());
        }
        let e_base = if e.same(split[i].billed_direct) {
            r.direct_money
        } else {
            raw.min(r.direct_money)
        };
        let premium = e_base * (rank.factor - 1.);
        if !finite_nonnegative(premium) {
            return Err("E128 premium outside finite money range".into());
        }
        materials[i] = GeologyMaterialReceipt {
            direct_mm_cells: d.mm_cells,
            auto_mm_cells: a.mm_cells,
            eligible_mm_cells: e.mm_cells,
            direct_m3: r.direct_m3,
            auto_m3: r.auto_m3,
            eligible_m3: e.volume.value(),
            direct_base: r.direct_money,
            auto_base: r.auto_money,
            eligible_base: e_base,
            premium,
        };
    }
    if !near(
        base.direct_money,
        sum(materials.iter().map(|m| m.direct_base))?,
    ) || !near(base.auto_money, sum(materials.iter().map(|m| m.auto_base))?)
    {
        return Err("E128 inconsistent E101 receipt totals".into());
    }
    Ok(GeologyReceipt {
        seq: base.seq,
        rank: rank.level,
        materials,
        source_split: Some(split),
        natural_completed,
    })
}

impl GeologyIncome {
    pub fn latest_for(&self, seq: u64) -> Option<&GeologyReceipt> {
        (self.last.seq == seq).then_some(&self.last)
    }
    pub fn last_seq(&self) -> u64 {
        self.last.seq
    }
    pub fn total_premium(&self) -> Result<f64, String> {
        sum(self
            .ranks
            .iter()
            .flat_map(|r| r.iter().map(|m| m.premium.value())))
    }
    /// Exact independent E202 source runtime mass cross-check (integer mm-cells).
    pub fn natural_mm_cells(&self) -> ([u128; N], [u128; N]) {
        self.natural.as_ref().map_or(([0; N], [0; N]), |n| {
            (
                n.observed.map(|s| s.natural_direct.mm_cells),
                n.observed.map(|s| s.natural_auto.mm_cells),
            )
        })
    }
    fn has_natural(&self) -> bool {
        self.natural
            .as_ref()
            .is_some_and(|n| n.observed.iter().any(|s| s.has_natural()))
    }
    fn profile_matches(
        &self,
        config: &CampaignSettings,
        rank: GeologyRank,
        profile: &WorldProfile,
    ) -> bool {
        ((self.version == VERSION && self.natural.is_none() && self.last.rank > 0)
            || (self.version == NATURAL_VERSION && self.natural.is_some()))
            && self.seed == profile.seed
            && self.radius.to_bits() == profile.radius_m.to_bits()
            && self.campaign_id == config.profil_id
            && self.rates.map(f64::to_bits) == actual_rates(profile).map(f64::to_bits)
            && self.rank_factors.map(f64::to_bits)
                == config.forschung.geologie.wirkungsfaktoren.map(f64::to_bits)
            && self.rest_paid == profile.strata.rest_bezahlen
            && self.rest_cap.to_bits() == profile.strata.rest_basis_erloes_pro_m3.to_bits()
            && self.last.rank <= rank.level
    }
    fn observed_mass(&self, i: usize) -> Result<Mass, String> {
        let mut m = self.start_paid[i];
        m.merge(self.observed[i].direct)?;
        m.merge(self.observed[i].auto)?;
        Ok(m)
    }
    fn expected_direct(&self) -> Result<f64, String> {
        sum(std::iter::once(self.start_direct)
            .chain(self.observed.iter().map(|m| m.base_direct.value()))
            .chain(std::iter::once(self.total_premium()?)))
    }
    fn expected_auto(&self) -> Result<f64, String> {
        sum(std::iter::once(self.start_auto)
            .chain(self.observed.iter().map(|m| m.base_auto.value())))
    }
    fn observe(&mut self, receipt: &GeologyReceipt) -> Result<(), String> {
        let split = receipt
            .source_split
            .ok_or("E202 confirmed source split missing")?;
        let has_natural = split.iter().any(|s| s.has_natural());
        // First true environmental cut upgrades the old exact V1 audit in
        // place, with zero historical natural mass. Prior paid material is
        // not repriced. Rank zero is allowed only for a natural audit.
        if self.natural.is_none() && has_natural {
            self.version = NATURAL_VERSION;
            self.natural = Some(NaturalAudit {
                observed: self
                    .observed
                    .map(|o| SourceSplit::all_billed(o.direct, o.auto)),
                last: [SourceSplit::default(); N],
                completed: 0,
                last_completed: 0,
            });
        }
        if let Some(n) = self.natural.as_mut() {
            for i in 0..N {
                n.observed[i].merge(split[i])?;
            }
            n.last = split;
            n.last_completed = receipt.natural_completed;
            n.completed = n
                .completed
                .checked_add(u64::from(n.last_completed))
                .ok_or("E202 natural completion overflow")?;
        } else if receipt.rank == 0 || receipt.natural_completed != 0 {
            return Err("E128 rank-zero audit without natural material".into());
        }
        let rank = receipt.rank.checked_sub(1).map(usize::from);
        if rank.is_some_and(|r| r >= self.ranks.len()) {
            return Err("E128 invalid rank".into());
        }
        for (i, m) in receipt.materials.iter().enumerate() {
            let o = &mut self.observed[i];
            o.direct.add(m.direct_mm_cells, m.direct_m3)?;
            o.auto.add(m.auto_mm_cells, m.auto_m3)?;
            o.base_direct.add(m.direct_base)?;
            o.base_auto.add(m.auto_base)?;
            if let Some(j) = rank {
                let r = &mut self.ranks[j][i];
                r.eligible.add(m.eligible_mm_cells, m.eligible_m3)?;
                r.base.add(m.eligible_base)?;
                r.premium.add(m.premium)?;
            }
        }
        self.last = receipt.clone();
        if self.natural.is_none() {
            self.last.source_split = None;
        }
        Ok(())
    }
    fn validate_summary(
        &self,
        config: &CampaignSettings,
        rank: GeologyRank,
        profile: &WorldProfile,
        seq: Option<u64>,
        direct: f64,
        auto: f64,
        last: Option<&VolumeReceipt>,
    ) -> Result<(), String> {
        if !self.profile_matches(config, rank, profile)
            || Some(self.last.seq) != seq
            || self.last.seq == 0
            || self.start_seq.is_some_and(|s| s >= self.last.seq)
            || self.start_seq.is_none()
                && (self.start_direct != 0.
                    || self.start_auto != 0.
                    || self.start_paid.iter().any(|m| m.mm_cells != 0))
            || !finite_nonnegative(self.start_direct)
            || !finite_nonnegative(self.start_auto)
            || !near(self.expected_direct()?, direct)
            || !near(self.expected_auto()?, auto)
            || (self.total_premium()? <= 0. && !self.has_natural())
        {
            return Err("E128 audit/profile/sequence/cumulative wallet mismatch".into());
        }
        let r = last
            .filter(|r| r.seq == self.last.seq)
            .ok_or("E128 actual E101 last receipt missing")?;
        let factor = self.rank_factors[usize::from(self.last.rank)];
        match &self.natural {
            Some(n)
                if self.has_natural()
                    && self.last.source_split == Some(n.last)
                    && self.last.natural_completed == n.last_completed
                    && u64::from(n.last_completed) <= n.completed
                    && n.last_completed as usize
                        <= r.completed.iter().filter(|(_, m)| *m == 0.).count() => {}
            None if self.last.source_split.is_none() && self.last.natural_completed == 0 => {}
            _ => return Err("E202 invalid bounded natural audit suffix".into()),
        }
        let mut last_direct = Sum::default();
        let mut last_auto = Sum::default();
        for i in 0..N {
            let rate = self.rates[i];
            let rest_rate = if self.rest_paid {
                rate.min(self.rest_cap)
            } else {
                0.
            };
            let o = self.observed[i];
            let m = self.last.materials[i];
            let rr = r.materials[i];
            let split = self.natural.as_ref().map_or_else(
                || SourceSplit::all_billed(o.direct, o.auto),
                |n| n.observed[i],
            );
            let last_d = mass_from(m.direct_mm_cells, m.direct_m3);
            let last_a = mass_from(m.auto_mm_cells, m.auto_m3);
            let last_split = self
                .natural
                .as_ref()
                .map_or_else(|| SourceSplit::all_billed(last_d, last_a), |n| n.last[i]);
            if !split.matches(o.direct, o.auto)?
                || !last_split.matches(last_d, last_a)?
                || !split.grows_from(last_split)
            {
                return Err(
                    "E202 natural+billed partition differs from confirmed physical mass".into(),
                );
            }
            if !self.start_paid[i].valid()
                || !o.direct.valid()
                || !o.auto.valid()
                || !o.base_direct.valid()
                || !o.base_auto.valid()
                || !near(
                    o.base_direct.value(),
                    split.billed_direct.volume.value() * rate,
                )
                || !near(
                    o.base_auto.value(),
                    split.billed_auto.volume.value() * rest_rate,
                )
            {
                return Err("E128 cumulative material base invalid".into());
            }
            let base_full = self.start_paid[i].volume.value() * rate;
            if !finite_nonnegative(base_full) {
                return Err("E128 invalid activation material value".into());
            }
            let mut eligible = Mass::default();
            for (j, audit_rank) in self.ranks.iter().enumerate() {
                let a = audit_rank[i];
                let f = self.rank_factors[j + 1];
                if !a.eligible.valid()
                    || !a.base.valid()
                    || !a.premium.valid()
                    || !near(a.base.value(), a.eligible.volume.value() * rate)
                    || !near(a.premium.value(), a.base.value() * (f - 1.))
                    || ((j + 1) > usize::from(self.last.rank) && a.eligible.mm_cells != 0)
                {
                    return Err("E128 cumulative rank material/premium invalid".into());
                }
                eligible.merge(a.eligible)?;
            }
            if !eligible.within(split.billed_direct) {
                return Err("E128 cumulative eligible mass exceeds actual direct mass".into());
            }
            let d = last_d;
            let a = last_a;
            let e = mass_from(m.eligible_mm_cells, m.eligible_m3);
            let rank_row = self
                .last
                .rank
                .checked_sub(1)
                .map(|r| self.ranks[usize::from(r)][i]);
            if !d.valid()
                || !a.valid()
                || !e.valid()
                || !e.within(last_split.billed_direct)
                || !d.within(o.direct)
                || !a.within(o.auto)
                || rank_row.is_some_and(|r| !e.within(r.eligible))
                || ![m.direct_base, m.auto_base, m.eligible_base, m.premium]
                    .into_iter()
                    .all(finite_nonnegative)
                || !near(
                    m.direct_base,
                    last_split.billed_direct.volume.value() * rate,
                )
                || !near(
                    m.auto_base,
                    last_split.billed_auto.volume.value() * rest_rate,
                )
                || !near(m.eligible_base, m.eligible_m3 * rate)
                || !at_least(m.direct_base, m.eligible_base)
                || m.premium.to_bits() != (m.eligible_base * (factor - 1.)).to_bits()
                || rank_row.is_some_and(|r| !at_least(r.premium.value(), m.premium))
                || !near(rr.direct_m3, m.direct_m3)
                || !near(rr.auto_m3, m.auto_m3)
                || !near(rr.direct_money, m.direct_base + m.premium)
                || !near(rr.auto_money, m.auto_base)
            {
                return Err(
                    "E128 last premium does not reconcile with E101 material/source/rank".into(),
                );
            }
            last_direct.add(m.direct_base)?;
            last_direct.add(m.premium)?;
            last_auto.add(m.auto_base)?;
        }
        // Total before activation must be compatible with the exact paid
        // mass at that boundary and fixed material rates. Older E101 only
        // stored aggregate paid direct+auto mass (not historical source split).
        let cap = sum(self
            .start_paid
            .iter()
            .zip(self.rates)
            .map(|(m, r)| m.volume.value() * r))?;
        if !at_least(cap, self.start_direct + self.start_auto)
            || !near(last_direct.value(), r.direct_money)
            || !near(last_auto.value(), r.auto_money)
        {
            return Err("E128 activation or latest payment outside physical paid bounds".into());
        }
        Ok(())
    }
    /// Reconcile the proposed E101 receipt and projected cumulative totals
    /// before its one irreversible wallet/field commit. Same read-only
    /// summary contract used for live capture and detached installation.
    pub(crate) fn validate_booking(
        &self,
        frozen: Option<&CampaignSettings>,
        research: Option<&ResearchState>,
        profile: &WorldProfile,
        seq: Option<u64>,
        direct: f64,
        auto: f64,
        last: Option<&VolumeReceipt>,
    ) -> Result<(), String> {
        let config = frozen.ok_or("E128 missing actual frozen profile")?;
        let rank = research
            .ok_or("E128 missing actual research")?
            .confirmed_geology_rank(config)?;
        self.validate_summary(config, rank, profile, seq, direct, auto, last)
    }
    /// A separately fully validated absolute rejoin/save may advance but
    /// never rewrite a previously confirmed activation/rank history.
    pub fn extends(&self, old: &Self) -> Result<(), String> {
        if self.version < old.version
            || self.seed != old.seed
            || self.radius.to_bits() != old.radius.to_bits()
            || self.campaign_id != old.campaign_id
            || self.rates != old.rates
            || self.rank_factors != old.rank_factors
            || self.rest_paid != old.rest_paid
            || self.rest_cap.to_bits() != old.rest_cap.to_bits()
            || self.start_seq != old.start_seq
            || self.start_paid != old.start_paid
            || self.start_direct.to_bits() != old.start_direct.to_bits()
            || self.start_auto.to_bits() != old.start_auto.to_bits()
            || self.last.seq < old.last.seq
            || self.last.rank < old.last.rank
            || (self.last.seq == old.last.seq && self != old)
        {
            return Err("E128 changed activation/repeated/rank regression".into());
        }
        for i in 0..N {
            let n = self.observed[i];
            let o = old.observed[i];
            let new_split = self.natural.as_ref().map_or_else(
                || SourceSplit::all_billed(n.direct, n.auto),
                |a| a.observed[i],
            );
            let old_split = old.natural.as_ref().map_or_else(
                || SourceSplit::all_billed(o.direct, o.auto),
                |a| a.observed[i],
            );
            if !new_split.grows_from(old_split) {
                return Err("E202 natural partition was reversed or repriced".into());
            }
            if old.last.seq.checked_add(1) == Some(self.last.seq) {
                if let Some(a) = self.natural.as_ref() {
                    let mut expected = old_split;
                    expected.merge(a.last[i])?;
                    if new_split != expected {
                        return Err(
                            "E202 source partition differs from exact consecutive receipt".into(),
                        );
                    }
                }
            }
            if !n.direct.grows_from(o.direct)
                || !n.auto.grows_from(o.auto)
                || !at_least(n.base_direct.value(), o.base_direct.value())
                || !at_least(n.base_auto.value(), o.base_auto.value())
            {
                return Err("E128 reversed observed material".into());
            }
            for j in 0..3 {
                let n = self.ranks[j][i];
                let o = old.ranks[j][i];
                // A consecutive confirmed E101 receipt proves exactly what
                // changed, including the formerly current rank when a
                // purchase advanced it between these receipts. Coalesced
                // receipts may genuinely have added work to that old rank.
                if old.last.seq.checked_add(1) == Some(self.last.seq) {
                    let mut expected = o;
                    if j + 1 == usize::from(self.last.rank) {
                        let m = self.last.materials[i];
                        expected.eligible.add(m.eligible_mm_cells, m.eligible_m3)?;
                        expected.base.add(m.eligible_base)?;
                        expected.premium.add(m.premium)?;
                    }
                    if n != expected {
                        return Err(
                            "E128 rank history differs from exact consecutive receipt".into()
                        );
                    }
                }
                if !n.eligible.grows_from(o.eligible)
                    || !at_least(n.base.value(), o.base.value())
                    || !at_least(n.premium.value(), o.premium.value())
                    || ((j + 1) < usize::from(old.last.rank) && n != o)
                {
                    return Err("E128 retroactive or reversed rank material".into());
                }
            }
        }
        if old.natural.as_ref().is_some_and(|o| {
            self.natural
                .as_ref()
                .is_none_or(|n| n.completed < o.completed)
        }) {
            return Err("E202 reversed natural completion history".into());
        }
        if old.last.seq.checked_add(1) == Some(self.last.seq) {
            if let Some(n) = self.natural.as_ref() {
                let expected = old
                    .natural
                    .as_ref()
                    .map_or(0, |o| o.completed)
                    .checked_add(u64::from(n.last_completed))
                    .ok_or("E202 natural completion overflow")?;
                if n.completed != expected {
                    return Err(
                        "E202 natural completion history differs from exact consecutive receipt"
                            .into(),
                    );
                }
            }
        }
        Ok(())
    }
    pub fn validate_snapshot(
        &self,
        config: &CampaignSettings,
        research: &ResearchState,
        profile: &WorldProfile,
        account: &VolumeAccounting,
    ) -> Result<(), String> {
        let rank = research.confirmed_geology_rank(config)?;
        let (d, a, _) = account.income_totals();
        self.validate_summary(
            config,
            rank,
            profile,
            account.last_seq(),
            d,
            a,
            account.last_receipt.as_ref(),
        )?;
        if self.natural.as_ref().is_some_and(|n| {
            n.completed > account.fields().values().filter(|f| f.completed).count() as u64
        }) {
            return Err("E202 natural completions exceed actual completed fields".into());
        }
        for (i, m) in paid_totals(account)?.into_iter().enumerate() {
            if !m.same(self.observed_mass(i)?) {
                return Err(
                    "E128 audited material mass differs from exact E101 paid fields".into(),
                );
            }
        }
        Ok(())
    }
    pub fn encode(&self) -> Result<Vec<u8>, String> {
        let mut b = postcard::to_stdvec(self).map_err(|e| e.to_string())?;
        match (self.version, &self.natural) {
            (VERSION, None) => {}
            (NATURAL_VERSION, Some(n)) => {
                b.extend(postcard::to_stdvec(n).map_err(|e| e.to_string())?)
            }
            _ => return Err("E202 inconsistent audit version".into()),
        }
        if b.len() > MAX_BYTES {
            return Err("E128 audit exceeds bounded format".into());
        }
        Ok(b)
    }
    /// A v1 body decodes exactly as before. V2 requires the bounded explicit
    /// suffix; no implicit new positional struct field changes old bytes.
    pub fn decode_candidate(bytes: &[u8]) -> Result<Self, String> {
        if bytes.is_empty() || bytes.len() > MAX_BYTES {
            return Err("E128 invalid audit byte length".into());
        }
        let (mut v, rest) = postcard::take_from_bytes::<Self>(bytes).map_err(|e| e.to_string())?;
        match v.version {
            VERSION if rest.is_empty() => {}
            NATURAL_VERSION => {
                let (n, trailing) =
                    postcard::take_from_bytes::<NaturalAudit>(rest).map_err(|e| e.to_string())?;
                if !trailing.is_empty() {
                    return Err("E202 trailing natural audit bytes".into());
                }
                v.last.source_split = Some(n.last);
                v.last.natural_completed = n.last_completed;
                v.natural = Some(n);
            }
            _ => return Err("E128 unsupported/trailing audit".into()),
        }
        Ok(v)
    }
    /// Prepare a compact received absolute delta using only prior validated
    /// sidecar mass plus changed existing E101 paid fields. On first
    /// activation only, read existing paid map once. No copying full map.
    pub fn validate_update(
        &self,
        previous: Option<&Self>,
        config: &CampaignSettings,
        research: &ResearchState,
        profile: &WorldProfile,
        prior: &VolumeAccounting,
        fields: &[(HexId, PaidField)],
        next_seq: Option<u64>,
        next_direct: f64,
        next_auto: f64,
        next_receipt: Option<&VolumeReceipt>,
    ) -> Result<(), String> {
        let rank = research.confirmed_geology_rank(config)?;
        self.validate_summary(
            config,
            rank,
            profile,
            next_seq,
            next_direct,
            next_auto,
            next_receipt,
        )?;
        let (prior_direct, prior_auto, _) = prior.income_totals();
        if let Some(old) = previous {
            old.validate_summary(
                config,
                rank,
                profile,
                prior.last_seq(),
                prior_direct,
                prior_auto,
                prior.last_receipt.as_ref(),
            )?;
            self.extends(old)?;
        } else if self.start_seq < prior.last_seq()
            || !at_least(self.start_direct, prior_direct)
            || !at_least(self.start_auto, prior_auto)
            || self.start_seq == prior.last_seq()
                && (!near(self.start_direct, prior_direct) || !near(self.start_auto, prior_auto))
        {
            return Err("E128 invalid activation before received prior state".into());
        }
        let mut total = if let Some(old) = previous {
            let mut result = [Mass::default(); N];
            for (i, m) in result.iter_mut().enumerate() {
                *m = old.observed_mass(i)?;
            }
            result
        } else {
            paid_totals(prior)?
        };
        let prior_mass = total;
        if let Some(n) = self.natural.as_ref() {
            let before = previous
                .and_then(|p| p.natural.as_ref())
                .map_or(0, |p| p.completed);
            let completed = fields
                .iter()
                .filter(|(h, f)| {
                    f.completed && !prior.fields().get(h).is_some_and(|old| old.completed)
                })
                .count() as u64;
            if n.completed
                > before
                    .checked_add(completed)
                    .ok_or("E202 natural completion overflow")?
            {
                return Err("E202 natural completion delta exceeds actual completed fields".into());
            }
        }
        let mut seen = BTreeSet::new();
        for (h, f) in fields {
            if !seen.insert(*h) {
                return Err("E128 duplicate updated paid field".into());
            }
            let old = prior.fields().get(h);
            if old.is_some_and(|o| {
                o.reference_cell_area_m2.to_bits() != f.reference_cell_area_m2.to_bits()
            }) {
                return Err("E128 changed paid reference area".into());
            }
            for i in 0..N {
                let q = f.paid_mm_cells[i]
                    .checked_sub(old.map_or(0, |o| o.paid_mm_cells[i]))
                    .ok_or("E128 reversed paid material")?;
                total[i].add(q, m3(q, f.reference_cell_area_m2))?;
            }
        }
        for i in 0..N {
            if !total[i].same(self.observed_mass(i)?)
                || previous.is_none()
                    && (!self.start_paid[i].grows_from(prior_mass[i])
                        || self.start_seq == prior.last_seq()
                            && !self.start_paid[i].same(prior_mass[i]))
            {
                return Err(
                    "E128 delta audit material does not match exact paid field increase".into(),
                );
            }
        }
        Ok(())
    }
}

/// Called inside E101 after its cumulative material/base receipt checks but
/// before its single stable wallet credit. No base-profile changes. If no
/// premium has ever been earned, rank-zero/legacy/unpaid samples produce no
/// sidecar and exactly the original receipt/map bytes. Once active, every
/// later actual paid E101 seq (including only environmental/direct-zero) is
/// reconciled without a second payout/event.
pub fn stage(
    previous: Option<&GeologyIncome>,
    frozen: Option<&CampaignSettings>,
    research: Option<&ResearchState>,
    profile: &WorldProfile,
    prior: &VolumeAccounting,
    base: &VolumeReceipt,
    deltas: &[VolumeDelta],
) -> Result<Option<GeologyPlan>, String> {
    let rank = rank_context(frozen, research)?;
    let natural = deltas.iter().any(|d| !billable_cause(d.cause));
    if previous.is_none() && !natural && rank.is_none_or(|r| r.level == 0) {
        return Ok(None);
    }
    let rank = rank.ok_or("E128/E202 audit lost its actual campaign research authority")?;
    let frozen = frozen.ok_or("E128 missing campaign profile")?;
    if base.seq == 0 || prior.last_seq().is_some_and(|s| base.seq <= s) || deltas.is_empty() {
        return Err("E128 receipt is not a new confirmed E101 batch".into());
    }
    let receipt = current_receipt(base, deltas, rank, profile)?;
    let premium = receipt.materials.map(|m| m.premium);
    if previous.is_none() && !natural && !premium.iter().any(|v| *v > 0.) {
        return Ok(None);
    }
    let (d, a, _) = prior.income_totals();
    let mut income = if let Some(old) = previous {
        old.validate_summary(
            frozen,
            rank,
            profile,
            prior.last_seq(),
            d,
            a,
            prior.last_receipt.as_ref(),
        )?;
        old.clone()
    } else {
        GeologyIncome {
            version: VERSION,
            seed: profile.seed,
            radius: profile.radius_m,
            campaign_id: frozen.profil_id.clone(),
            rates: actual_rates(profile),
            rank_factors: frozen.forschung.geologie.wirkungsfaktoren,
            rest_paid: profile.strata.rest_bezahlen,
            rest_cap: profile.strata.rest_basis_erloes_pro_m3,
            start_seq: prior.last_seq(),
            start_direct: d,
            start_auto: a,
            start_paid: paid_totals(prior)?,
            observed: [ObservedMaterial::default(); N],
            ranks: [[RankMaterial::default(); N]; 3],
            last: receipt.clone(),
            natural: None,
        }
    };
    income.observe(&receipt)?;
    Ok(Some(GeologyPlan { income, premium }))
}

/// An old absent sidecar is backward-compatible: the original direct+auto
/// credit can never exceed the full frozen base value of all paid material.
/// New streams must additionally reject disappearance once activated. This
/// boundary is a structural consistency check, not an anti-cheat signature.
pub fn validate_legacy_absence(
    previous: Option<&GeologyIncome>,
    profile: &WorldProfile,
    account: &VolumeAccounting,
) -> Result<(), String> {
    if previous.is_some() {
        return Err("E128 active audit may not disappear".into());
    }
    let (d, a, _) = account.income_totals();
    let p = paid_totals(account)?;
    let cap = sum(MaterialId::ALL
        .into_iter()
        .map(|m| p[m.index()].volume.value() * profile.material(m).erloes_pro_m3))?;
    if !at_least(cap, d + a) {
        return Err("E128 premium-bearing account requires its audit".into());
    }
    if let Some(r) = account.last_receipt.as_ref() {
        validate_unenhanced_receipt(profile, r)?;
    }
    Ok(())
}
fn validate_unenhanced_receipt(
    profile: &WorldProfile,
    receipt: &VolumeReceipt,
) -> Result<(), String> {
    for id in MaterialId::ALL {
        let m = receipt.materials[id.index()];
        let rate = profile.material(id).erloes_pro_m3;
        let cap = if profile.strata.rest_bezahlen {
            rate.min(profile.strata.rest_basis_erloes_pro_m3)
        } else {
            0.
        };
        if !near(m.direct_money, m.direct_m3 * rate) || !near(m.auto_money, m.auto_m3 * cap) {
            return Err("E128 premium receipt missing its required sidecar".into());
        }
    }
    Ok(())
}
/// A campaign delta without any active sidecar must still reconcile the
/// latest material base and the maximum value of its new paid field mass.
/// No full-world scan for every rank-zero/legacy no-audit delta.
pub(crate) fn validate_absence_update(
    profile: &WorldProfile,
    prior: &VolumeAccounting,
    update: &crate::economy::volume::VolumeAccountingUpdate,
) -> Result<(), String> {
    if update.last_seq() == prior.last_seq() {
        return Ok(());
    }
    let last = update
        .last_receipt()
        .ok_or("E128 missing actual new receipt")?;
    validate_unenhanced_receipt(profile, last)?;
    let (prior_direct, prior_auto, _) = prior.income_totals();
    let (next_direct, next_auto, _) = update.income_totals();
    let mut ceiling = Sum::default();
    ceiling.add(prior_direct)?;
    ceiling.add(prior_auto)?;
    for (h, field) in update.fields() {
        let old = prior.fields().get(h);
        for id in MaterialId::ALL {
            let i = id.index();
            let q = field.paid_mm_cells[i]
                .checked_sub(old.map_or(0, |f| f.paid_mm_cells[i]))
                .ok_or("E128 reversed paid material without audit")?;
            ceiling
                .add(m3(q, field.reference_cell_area_m2) * profile.material(id).erloes_pro_m3)?;
        }
    }
    if !at_least(ceiling.value(), next_direct + next_auto) {
        return Err("E128 cumulative premium delta missing its sidecar".into());
    }
    Ok(())
}

/// Separate optional state-blob envelope. The existing V4/Round wire body
/// and unrelated registry identifiers remain unmodified. At capture the
/// actual live E101 summary has already been checked before every credit;
/// detached disk/guest installation additionally scans exact paid fields.
pub(crate) fn append_state_blob(
    world: &bevy::prelude::World,
    blobs: &mut Vec<crate::session::types::StateBlob>,
) -> Result<(), String> {
    let Some(v) = world
        .get_resource::<crate::planet::ice::IceWorld>()
        .and_then(|i| i.volume())
    else {
        return Ok(());
    };
    let Some(a) = v.geology_income.as_ref() else {
        return Ok(());
    };
    let frozen = world
        .get_resource::<crate::session::FrozenCampaignProfile>()
        .map(|p| p.settings());
    let research = world.get_resource::<ResearchState>();
    let (d, auto, _) = v.accounting.income_totals();
    a.validate_booking(
        frozen,
        research,
        &v.profile,
        v.accounting.last_seq(),
        d,
        auto,
        v.accounting.last_receipt.as_ref(),
    )?;
    if blobs
        .iter()
        .any(|b| b.key.starts_with("__campaign_geology_income_"))
    {
        return Err("E128 duplicate geology income extension".into());
    }
    blobs.push(crate::session::types::StateBlob {
        key: if a.version == NATURAL_VERSION {
            NATURAL_KEY
        } else {
            KEY
        }
        .into(),
        data: a.encode()?,
    });
    Ok(())
}
pub(crate) fn take_state_blob(
    blobs: &mut Vec<crate::session::types::StateBlob>,
) -> Result<Option<GeologyIncome>, String> {
    let indices = blobs
        .iter()
        .enumerate()
        .filter(|(_, b)| b.key.starts_with("__campaign_geology_income_"))
        .map(|(i, _)| i)
        .collect::<Vec<_>>();
    match indices.as_slice() {
        [] => Ok(None),
        [i] if blobs[*i].key == KEY || blobs[*i].key == NATURAL_KEY => {
            let b = blobs.remove(*i);
            let candidate = GeologyIncome::decode_candidate(&b.data)?;
            if (candidate.version == NATURAL_VERSION) != (b.key == NATURAL_KEY) {
                return Err("E202 audit key/version mismatch".into());
            }
            Ok(Some(candidate))
        }
        _ => Err("E128 unsupported/duplicate geology sidecar".into()),
    }
}
pub(crate) fn validate_detached(
    candidate: Option<GeologyIncome>,
    config: Option<&CampaignSettings>,
    research: Option<&ResearchState>,
    profile: &WorldProfile,
    account: &VolumeAccounting,
) -> Result<Option<GeologyIncome>, String> {
    if let Some(a) = candidate.as_ref() {
        a.validate_snapshot(
            config.ok_or("E128 geology audit outside frozen campaign")?,
            research.ok_or("E128 geology audit missing saved research")?,
            profile,
            account,
        )?;
    } else if config.is_some() {
        validate_legacy_absence(None, profile, account)?;
    }
    Ok(candidate)
}
/// Independent E202 runtime/ER03 integer totals are not inferred from money.
/// Cross-check before capture or detached guest/save installation. Old absent
/// V1/V2 is allowed only if the independently confirmed natural total is zero.
pub fn verify_natural_mass(
    audit: Option<&GeologyIncome>,
    direct: [u128; N],
    auto: [u128; N],
) -> Result<(), String> {
    if audit.map_or(([0; N], [0; N]), GeologyIncome::natural_mm_cells) != (direct, auto) {
        return Err("E202 natural runtime and independent E101 source audit disagree".into());
    }
    Ok(())
}
pub(crate) fn preserve_successor(
    old: Option<&GeologyIncome>,
    next: Option<&GeologyIncome>,
) -> Result<(), String> {
    if let Some(old) = old {
        next.ok_or("E128 confirmed active income audit may not disappear")?
            .extends(old)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        balancing::{Balancing, strata::ToolFamily},
        economy::{
            ledger::Ledger,
            research::{PurchaseStatus, ResearchNode, ResearchRequest, ResearchTrack},
        },
        game::home_base::HomeBase,
        planet::{excavation::VolumeHit, grid::PlanetGrid, volume_round::VolumeRound},
        save::format_v4::{SaveSnapshot, SavedWorld, VolumeSave, decode_payload, encode_payload},
        session::{
            Players, Role, RoundInfo,
            types::{HitShape, OrderId, PlayerPose, StateBlob, SurfaceHit},
        },
        tools::{thermal::ThermalHit, use_tool::travel},
    };
    use bevy::math::DVec3;

    fn fixture() -> (
        Balancing,
        CampaignSettings,
        PlanetGrid,
        HomeBase,
        VolumeRound,
        VolumeRound,
        ResearchState,
        Players,
        Ledger,
        Ledger,
    ) {
        let (mut values, strata) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        values.welt.radius_m = 100.;
        values.welt.hex_ziel_m2 = 25.;
        values.wirtschaft.startgeld = 10_000.;
        let profile = strata.unwrap().freeze(WorldSeed(77), &values.welt).unwrap();
        let config = CampaignSettings::parse_fragment(include_str!(
            "../../assets/campaign-profiles/playtest_kompakt.toml"
        ))
        .unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let normal = VolumeRound::new(profile.clone(), &grid, &home).unwrap();
        let researched = VolumeRound::new(profile, &grid, &home).unwrap();
        let mut players = Players::default();
        for id in [PlayerId::HOST, PlayerId::GUEST] {
            players.join(
                id,
                PlayerPose {
                    pos: home.anchor * grid.radius(),
                    look: home.forward,
                },
            );
        }
        let mut base_wallet = Ledger::default();
        base_wallet.money = values.wirtschaft.startgeld;
        let wallet = base_wallet.clone();
        let research = ResearchState::from_frozen(&config).unwrap();
        (
            values,
            config,
            grid,
            home,
            normal,
            researched,
            research,
            players,
            base_wallet,
            wallet,
        )
    }
    fn buy(state: &mut ResearchState, ledger: &mut Ledger, players: &Players, level: u8) {
        let result = state.purchase(
            ledger,
            Role::Host,
            players,
            ResearchRequest {
                order: OrderId {
                    player: PlayerId::HOST,
                    seq: u32::from(level),
                },
                target: ResearchNode::new(ResearchTrack::Geology, level),
            },
        );
        assert_eq!(result.status, PurchaseStatus::Purchased);
    }
    fn hit(center: DVec3, cause: Cause) -> VolumeHit {
        let thermal = ThermalHit {
            family: ToolFamily::Flame,
            energy_uj: 317,
        };
        VolumeHit {
            surface: SurfaceHit {
                cause,
                shape: HitShape::Disc {
                    center,
                    radius_m: 0.07,
                },
                max_area_m2: None,
                thermal: Some(thermal),
            },
            thermal,
        }
    }
    #[test]
    fn e128_geology_real_volume_mixed_receipts_ranks_and_saved_delta_audit() {
        let (
            values,
            config,
            grid,
            home,
            mut normal,
            mut geo,
            mut state,
            players,
            mut plain_wallet,
            mut wallet,
        ) = fixture();
        let direction = |m| travel(home.anchor, home.forward, m, grid.radius());
        // Rank zero remains byte-identical to legacy, even though a campaign
        // exists. Research later must not retroactively revalue this receipt.
        let first = [hit(direction(23.), Cause::Player(PlayerId::HOST))];
        let (_, plain) = normal
            .process(&grid, &values, &mut plain_wallet, &first)
            .unwrap();
        let (_, paid) = geo
            .process_with_research(
                &grid,
                &values,
                &mut wallet,
                &first,
                Some(&config),
                Some(&state),
            )
            .unwrap();
        assert_eq!(plain, paid);
        let first = plain.unwrap();
        assert!(first.direct_money > 0.);
        assert_eq!(
            postcard::to_stdvec(&geo.accounting).unwrap(),
            postcard::to_stdvec(&normal.accounting).unwrap()
        );
        assert!(geo.geology_income.is_none());
        let prior_account = geo.accounting.clone();
        let pre_earned = wallet.earned;
        buy(&mut state, &mut wallet, &players, 1);
        assert_eq!(wallet.earned.to_bits(), pre_earned.to_bits());
        // Three genuinely separate real E97 ablations, confirmed in a single
        // host batch. Dev earns only the pre-existing ordinary base, not the
        // geology royalty. Rank-one pricing changes no mm, thermal offer,
        // terrain/generator, auto or completion reward.
        let work = [
            hit(direction(24.), Cause::Player(PlayerId::HOST)),
            hit(direction(25.), Cause::Player(PlayerId::GUEST)),
            hit(direction(26.), Cause::Dev),
        ];
        let (_, base) = normal
            .process(&grid, &values, &mut plain_wallet, &work)
            .unwrap();
        let base = base.unwrap();
        let (report, paid) = geo
            .process_with_research(
                &grid,
                &values,
                &mut wallet,
                &work,
                Some(&config),
                Some(&state),
            )
            .unwrap();
        let paid = paid.unwrap();
        let audit = geo.geology_income.as_ref().unwrap();
        let r = audit.latest_for(paid.seq).unwrap();
        let eligible_m3: f64 = report
            .deltas
            .iter()
            .filter(|d| eligible_cause(d.cause))
            .flat_map(|d| MaterialId::ALL.map(|m| d.direct_m3(m)))
            .sum();
        let dev_m3: f64 = report
            .deltas
            .iter()
            .filter(|d| d.cause == Cause::Dev)
            .flat_map(|d| MaterialId::ALL.map(|m| d.direct_m3(m)))
            .sum();
        assert!(eligible_m3 > 0. && dev_m3 > 0.);
        let factor = state.factor(ResearchTrack::Geology);
        for m in MaterialId::ALL {
            let i = m.index();
            let eligible_base: f64 = report
                .deltas
                .iter()
                .filter(|d| eligible_cause(d.cause))
                .map(|d| d.direct_m3(m) * geo.profile.material(m).erloes_pro_m3)
                .sum();
            assert!(near(r.premium_for(m), eligible_base * (factor - 1.)));
            assert_eq!(
                paid.materials[i].direct_m3.to_bits(),
                base.materials[i].direct_m3.to_bits()
            );
            assert_eq!(
                paid.materials[i].auto_m3.to_bits(),
                base.materials[i].auto_m3.to_bits()
            );
            assert_eq!(
                paid.materials[i].auto_money.to_bits(),
                base.materials[i].auto_money.to_bits()
            );
            assert!(near(
                paid.materials[i].direct_money,
                base.materials[i].direct_money + r.premium_for(m)
            ));
        }
        assert_eq!(paid.bonus_money.to_bits(), base.bonus_money.to_bits());
        assert_eq!(geo.accounting.fields(), normal.accounting.fields());
        assert_eq!(geo.removed_m3().to_bits(), normal.removed_m3().to_bits());
        assert!(r.premium_total() > 0. && r.premium_total() < base.direct_money * (factor - 1.));
        assert!(near(wallet.earned, plain_wallet.earned + r.premium_total()));
        assert_eq!(audit.start_seq, Some(first.seq));
        assert!(near(audit.start_direct, first.direct_money));
        audit
            .validate_snapshot(&config, &state, &geo.profile, &geo.accounting)
            .unwrap();
        geo.accounting.validate(&wallet, grid.len()).unwrap();
        geo.accounting.validate_wallet(&wallet, &values).unwrap();
        let touched = report.deltas.iter().map(|d| d.hex).collect::<Vec<_>>();
        let update = geo.accounting.update(&touched);
        let (d, a, _) = geo.accounting.income_totals();
        audit
            .validate_update(
                None,
                &config,
                &state,
                &geo.profile,
                &prior_account,
                update.fields(),
                update.last_seq(),
                d,
                a,
                update.last_receipt(),
            )
            .unwrap();
        assert!(
            stage(
                Some(audit),
                Some(&config),
                Some(&state),
                &geo.profile,
                &geo.accounting,
                &base,
                &report.deltas
            )
            .is_err()
        );
        assert!(validate_legacy_absence(Some(audit), &geo.profile, &geo.accounting).is_err());
        let saved_audit = audit.clone();
        let saved_account = geo.accounting.clone();
        // Actual V4 encoding/decoding of the ORIGINAL volume/accounting body
        // with explicit separate optional state blob; not a claim that the
        // external save file writer or two-machine transport ran.
        let saved = VolumeSave::from_excavation(
            &geo.profile,
            &geo.excavation,
            &geo.accounting,
            geo.simulation_tick,
        )
        .unwrap();
        let bytes = encode_payload(&SaveSnapshot {
            balancing: values.clone(),
            states: vec![
                StateBlob {
                    key: "runde".into(),
                    data: postcard::to_stdvec(&RoundInfo {
                        seed: geo.profile.seed.0,
                    })
                    .unwrap(),
                },
                StateBlob {
                    key: KEY.into(),
                    data: audit.encode().unwrap(),
                },
            ],
            world: SavedWorld::Volume(saved),
        })
        .unwrap();
        let decoded = decode_payload(&bytes).unwrap();
        let SavedWorld::Volume(volume) = decoded.world else {
            panic!("actual V4 volume missing")
        };
        let recovered = GeologyIncome::decode_candidate(
            &decoded.states.iter().find(|b| b.key == KEY).unwrap().data,
        )
        .unwrap();
        assert_eq!(recovered, saved_audit);
        recovered
            .validate_snapshot(&config, &state, &volume.profile, &volume.accounting)
            .unwrap();
        volume
            .validate_accounting(&wallet, &values, grid.len())
            .unwrap();
        let old_premium = recorded_total(&saved_audit);
        let old_earned = wallet.earned;
        buy(&mut state, &mut wallet, &players, 2);
        assert_eq!(wallet.earned.to_bits(), old_earned.to_bits());
        saved_audit
            .validate_snapshot(&config, &state, &geo.profile, &saved_account)
            .unwrap();
        let second = [hit(direction(27.), Cause::Player(PlayerId::GUEST))];
        let (_, control2) = normal
            .process(&grid, &values, &mut plain_wallet, &second)
            .unwrap();
        let control2 = control2.unwrap();
        let (report2, new) = geo
            .process_with_research(
                &grid,
                &values,
                &mut wallet,
                &second,
                Some(&config),
                Some(&state),
            )
            .unwrap();
        let new = new.unwrap();
        let newer = geo.geology_income.as_ref().unwrap();
        let latest = newer.latest_for(new.seq).unwrap();
        assert!(near(
            latest.premium_total(),
            control2.direct_money * (state.factor(ResearchTrack::Geology) - 1.)
        ));
        assert_eq!(saved_audit.ranks[0], newer.ranks[0]);
        assert!(near(
            recorded_total(newer),
            old_premium + latest.premium_total()
        ));
        assert!(near(
            wallet.earned,
            plain_wallet.earned + recorded_total(newer)
        ));
        let update = geo
            .accounting
            .update(&report2.deltas.iter().map(|d| d.hex).collect::<Vec<_>>());
        let (d, a, _) = geo.accounting.income_totals();
        newer
            .validate_update(
                Some(&saved_audit),
                &config,
                &state,
                &geo.profile,
                &saved_account,
                update.fields(),
                update.last_seq(),
                d,
                a,
                update.last_receipt(),
            )
            .unwrap();
        newer
            .validate_snapshot(&config, &state, &geo.profile, &geo.accounting)
            .unwrap();
        let mut invalid_money = newer.clone();
        invalid_money.ranks[0][MaterialId::Snow.index()].premium.sum += 1.;
        assert!(
            invalid_money
                .validate_snapshot(&config, &state, &geo.profile, &geo.accounting)
                .is_err()
        );
        // A forged historical mm count inside the overall mass upper bound
        // is not an immutable prior rank. Incremental validation must reject
        // changing it after the rank has advanced, independent of money.
        let mut invalid = newer.clone();
        invalid.ranks[0][MaterialId::Snow.index()].eligible.mm_cells += 1;
        assert!(
            invalid
                .validate_update(
                    Some(&saved_audit),
                    &config,
                    &state,
                    &geo.profile,
                    &saved_account,
                    update.fields(),
                    update.last_seq(),
                    d,
                    a,
                    update.last_receipt()
                )
                .is_err()
        );
        let mut incompatible = config.clone();
        incompatible.forschung.geologie.wirkungsfaktoren[2] += 0.01;
        assert!(
            newer
                .validate_snapshot(&incompatible, &state, &geo.profile, &geo.accounting)
                .is_err()
        );
        let mut corrupt = newer.encode().unwrap();
        corrupt.push(0);
        assert!(GeologyIncome::decode_candidate(&corrupt).is_err());
        assert!(GeologyIncome::decode_candidate(&vec![0; MAX_BYTES + 1]).is_err());
        println!(
            "E128 real E97/E101 Seed77 rank1 eligible_m3={eligible_m3:.9} Dev_m3={dev_m3:.9} old_base={:.9} rank1_premium={old_premium:.9} rank2_premium={:.9} total={:.9} actual_audit_bytes={}",
            first.direct_money,
            latest.premium_total(),
            recorded_total(newer),
            newer.encode().unwrap().len()
        );
        // A live sidecar may never fall back to an old no-context process.
        let snapshot = postcard::to_stdvec(&geo.accounting).unwrap();
        let frozen_money = (wallet.money.to_bits(), wallet.earned.to_bits());
        let mass = geo.removed_m3().to_bits();
        let dev_sample = [hit(direction(28.), Cause::Dev)];
        assert!(
            geo.process(&grid, &values, &mut wallet, &dev_sample)
                .is_err()
        );
        assert_eq!(snapshot, postcard::to_stdvec(&geo.accounting).unwrap());
        assert_eq!(
            frozen_money,
            (wallet.money.to_bits(), wallet.earned.to_bits())
        );
        assert_eq!(mass, geo.removed_m3().to_bits());
        let old = geo.geology_income.clone().unwrap();
        let prior = geo.accounting.clone();
        let (_, control_dev) = normal
            .process(&grid, &values, &mut plain_wallet, &dev_sample)
            .unwrap();
        let control_dev = control_dev.unwrap();
        let (rep, dev) = geo
            .process_with_research(
                &grid,
                &values,
                &mut wallet,
                &dev_sample,
                Some(&config),
                Some(&state),
            )
            .unwrap();
        let dev = dev.unwrap();
        let audit = geo.geology_income.as_ref().unwrap();
        assert_eq!(dev, control_dev);
        assert_eq!(audit.latest_for(dev.seq).unwrap().premium_total(), 0.);
        assert_eq!(
            audit.total_premium().unwrap().to_bits(),
            old.total_premium().unwrap().to_bits()
        );
        let update = geo
            .accounting
            .update(&rep.deltas.iter().map(|d| d.hex).collect::<Vec<_>>());
        let (d, a, _) = geo.accounting.income_totals();
        audit
            .validate_update(
                Some(&old),
                &config,
                &state,
                &geo.profile,
                &prior,
                update.fields(),
                update.last_seq(),
                d,
                a,
                update.last_receipt(),
            )
            .unwrap();
        audit
            .validate_snapshot(&config, &state, &geo.profile, &geo.accounting)
            .unwrap();
    }
    fn recorded_total(a: &GeologyIncome) -> f64 {
        a.total_premium().unwrap()
    }

    #[test]
    fn e128_geology_real_e101_rest_bonus_and_noneligible_base_do_not_get_premium() {
        let (values, config, _grid, _home, normal, _geo, mut state, players, _plain, mut wallet) =
            fixture();
        buy(&mut state, &mut wallet, &players, 1);
        // A focused direct E101 cumulative quantity/receipt fixture. This is
        // not an invented game-world visual or native E97 excavation proof:
        // E101 itself verifies exact old+direct+auto final paid quantities.
        let mut account = VolumeAccounting::default();
        let before = account.clone();
        let mat = MaterialId::Ice;
        let quant = |v| {
            let mut q = [0; N];
            q[mat.index()] = v;
            q
        };
        let row = |cause, direct, auto, completed| VolumeDelta {
            hex: HexId(0),
            cause,
            direct_mm_cells: quant(direct),
            auto_mm_cells: quant(auto),
            hex_removed_mm_cells: quant(100_000),
            initial_mm_cells: quant(100_000),
            reference_cell_area_m2: 0.000625,
            completed,
        };
        let rows = [
            row(Cause::Player(PlayerId::HOST), 48_000, 0, false),
            row(Cause::Dev, 50_000, 2_000, true),
        ];
        let receipt = account
            .book(&mut wallet, 1, &rows, &values, &normal.profile)
            .unwrap()
            .unwrap();
        assert!(receipt.bonus_money > 0. && receipt.materials[mat.index()].auto_m3 > 0.);
        let proposed = stage(
            None,
            Some(&config),
            Some(&state),
            &normal.profile,
            &before,
            &receipt,
            &rows,
        )
        .unwrap()
        .unwrap();
        let expected = rows[0].direct_m3(mat)
            * normal.profile.material(mat).erloes_pro_m3
            * (state.factor(ResearchTrack::Geology) - 1.);
        assert!(near(proposed.premium[mat.index()], expected));
        assert!(near(
            proposed.income.last.materials[mat.index()].auto_base,
            receipt.materials[mat.index()].auto_money
        ));
        let mut forged = rows.to_vec();
        forged.push(rows[0].clone());
        assert!(
            stage(
                None,
                Some(&config),
                Some(&state),
                &normal.profile,
                &before,
                &receipt,
                &forged
            )
            .is_err()
        );
        let mut bad = receipt.clone();
        bad.materials[mat.index()].direct_money *= 2.;
        assert!(
            stage(
                None,
                Some(&config),
                Some(&state),
                &normal.profile,
                &before,
                &bad,
                &rows
            )
            .is_err()
        );
        let mut dev = rows[1].clone();
        dev.direct_mm_cells = quant(98_000);
        assert!(
            stage(
                None,
                Some(&config),
                Some(&state),
                &normal.profile,
                &before,
                &receipt,
                &[dev]
            )
            .unwrap()
            .is_none()
        );
        assert!(eligible_cause(Cause::Player(PlayerId::GUEST)));
        assert!(!eligible_cause(Cause::Dev));
    }

    #[test]
    fn e202_geology_rank_zero_natural_only_and_later_mixed_real_e97() {
        use crate::planet::reactions::{RegionId, SourceId};
        let (values, config, grid, home, _, mut volume, mut state, players, _, mut wallet) =
            fixture();
        let source = Cause::Natural(SourceId {
            region: RegionId(7),
            slot: 0,
        });
        let direction = |m| travel(home.anchor, home.forward, m, grid.radius());
        let money = wallet.money.to_bits();
        let earned = wallet.earned.to_bits();
        let (report, receipt) = volume
            .process_with_research(
                &grid,
                &values,
                &mut wallet,
                &[hit(direction(24.), source)],
                Some(&config),
                Some(&state),
            )
            .unwrap();
        let receipt = receipt.unwrap();
        assert!(
            report
                .deltas
                .iter()
                .any(|d| d.cause == source && d.direct_mm_cells.iter().any(|&v| v > 0))
        );
        assert_eq!(receipt.total_money(), 0.);
        assert_eq!(wallet.money.to_bits(), money);
        assert_eq!(wallet.earned.to_bits(), earned);
        let prior = volume.geology_income.clone().unwrap();
        assert_eq!(prior.version, NATURAL_VERSION);
        assert_eq!(prior.total_premium().unwrap(), 0.);
        assert_eq!(prior.last.rank, 0);
        let exact = |rows: &[VolumeDelta]| {
            let (mut d, mut a) = ([0u128; N], [0u128; N]);
            for row in rows.iter().filter(|d| d.cause == source) {
                for i in 0..N {
                    d[i] += row.direct_mm_cells[i];
                    a[i] += row.auto_mm_cells[i];
                }
            }
            (d, a)
        };
        let (d0, a0) = exact(&report.deltas);
        verify_natural_mass(Some(&prior), d0, a0).unwrap();
        assert!(verify_natural_mass(None, d0, a0).is_err());
        assert_ne!(d0, [0; N]);
        prior
            .validate_snapshot(&config, &state, &volume.profile, &volume.accounting)
            .unwrap();
        let encoded = prior.encode().unwrap();
        assert_eq!(GeologyIncome::decode_candidate(&encoded).unwrap(), prior);
        let mut bad = encoded.clone();
        bad.push(0);
        assert!(GeologyIncome::decode_candidate(&bad).is_err());
        let mut wrong = vec![StateBlob {
            key: KEY.into(),
            data: encoded.clone(),
        }];
        assert!(take_state_blob(&mut wrong).is_err());
        let mut right = vec![StateBlob {
            key: NATURAL_KEY.into(),
            data: encoded,
        }];
        assert_eq!(take_state_blob(&mut right).unwrap(), Some(prior.clone()));
        let old_account = volume.accounting.clone();
        buy(&mut state, &mut wallet, &players, 1);
        let work = [
            hit(direction(25.), source),
            hit(direction(26.), Cause::Player(PlayerId::HOST)),
            hit(direction(27.), Cause::Dev),
        ];
        let (report, receipt) = volume
            .process_with_research(
                &grid,
                &values,
                &mut wallet,
                &work,
                Some(&config),
                Some(&state),
            )
            .unwrap();
        let receipt = receipt.unwrap();
        let audit = volume.geology_income.as_ref().unwrap();
        assert!(audit.total_premium().unwrap() > 0.);
        audit.extends(&prior).unwrap();
        let (d1, a1) = exact(&report.deltas);
        let (mut d, mut a) = (d0, a0);
        for i in 0..N {
            d[i] += d1[i];
            a[i] += a1[i];
        }
        verify_natural_mass(Some(audit), d, a).unwrap();
        d[MaterialId::Ice.index()] += 1;
        assert!(verify_natural_mass(Some(audit), d, a).is_err());
        let proof = audit.latest_for(receipt.seq).unwrap();
        for m in MaterialId::ALL {
            let rate = volume.profile.material(m).erloes_pro_m3;
            let expected: f64 = report
                .deltas
                .iter()
                .filter(|d| billable_cause(d.cause))
                .map(|d| d.direct_m3(m) * rate)
                .sum();
            let premium: f64 = report
                .deltas
                .iter()
                .filter(|d| eligible_cause(d.cause))
                .map(|d| d.direct_m3(m) * rate * (state.factor(ResearchTrack::Geology) - 1.))
                .sum();
            assert!(near(proof.materials[m.index()].direct_base, expected));
            assert!(near(proof.premium_for(m), premium));
            assert!(near(
                receipt.materials[m.index()].direct_money,
                expected + premium
            ));
        }
        let touched = report
            .deltas
            .iter()
            .map(|d| d.hex)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        let update = volume.accounting.update(&touched);
        let (direct, auto, _) = update.income_totals();
        audit
            .validate_update(
                Some(&prior),
                &config,
                &state,
                &volume.profile,
                &old_account,
                update.fields(),
                update.last_seq(),
                direct,
                auto,
                update.last_receipt(),
            )
            .unwrap();
        audit
            .validate_snapshot(&config, &state, &volume.profile, &volume.accounting)
            .unwrap();
        assert!(preserve_successor(Some(audit), Some(&prior)).is_err());
    }

    #[test]
    fn e202_geology_v1_exact_layout_then_natural_completion_v2_no_credit() {
        use crate::planet::reactions::{RegionId, SourceId};
        let (values, config, _grid, _home, volume, _, mut state, players, _, mut wallet) =
            fixture();
        buy(&mut state, &mut wallet, &players, 1);
        let mut account = VolumeAccounting::default();
        let mut audit = None;
        let mat = MaterialId::Ice;
        let q = |x| {
            let mut a = [0u128; N];
            a[mat.index()] = x;
            a
        };
        let make = |hex, cause, direct, auto, removed, completed| VolumeDelta {
            hex,
            cause,
            direct_mm_cells: q(direct),
            auto_mm_cells: q(auto),
            hex_removed_mm_cells: q(removed),
            initial_mm_cells: q(100_000),
            reference_cell_area_m2: 0.000625,
            completed,
        };
        let player = Cause::Player(PlayerId::HOST);
        let natural = Cause::Natural(SourceId {
            region: RegionId(7),
            slot: 1,
        });
        let first = make(HexId(0), player, 10_000, 0, 10_000, false);
        account
            .book_with_geology(
                &mut wallet,
                1,
                &[first],
                &values,
                &volume.profile,
                &mut audit,
                Some(&config),
                Some(&state),
            )
            .unwrap()
            .unwrap();
        let v1 = audit.clone().unwrap();
        assert_eq!(v1.version, VERSION);
        assert!(!v1.has_natural());
        // Independent legacy serialization layout, not merely a round-trip of
        // the new struct. No V2 optional field/key changes these bytes.
        #[derive(Serialize)]
        struct OldLast {
            seq: u64,
            rank: u8,
            materials: [GeologyMaterialReceipt; N],
        }
        #[derive(Serialize)]
        struct OldAudit {
            version: u32,
            seed: WorldSeed,
            radius: f64,
            campaign_id: String,
            rates: [f64; N],
            rank_factors: [f64; 4],
            rest_paid: bool,
            rest_cap: f64,
            start_seq: Option<u64>,
            start_direct: f64,
            start_auto: f64,
            start_paid: [Mass; N],
            observed: [ObservedMaterial; N],
            ranks: [[RankMaterial; N]; 3],
            last: OldLast,
        }
        let old = OldAudit {
            version: v1.version,
            seed: v1.seed,
            radius: v1.radius,
            campaign_id: v1.campaign_id.clone(),
            rates: v1.rates,
            rank_factors: v1.rank_factors,
            rest_paid: v1.rest_paid,
            rest_cap: v1.rest_cap,
            start_seq: v1.start_seq,
            start_direct: v1.start_direct,
            start_auto: v1.start_auto,
            start_paid: v1.start_paid,
            observed: v1.observed,
            ranks: v1.ranks,
            last: OldLast {
                seq: v1.last.seq,
                rank: v1.last.rank,
                materials: v1.last.materials,
            },
        };
        let bytes = v1.encode().unwrap();
        assert_eq!(bytes, postcard::to_stdvec(&old).unwrap());
        assert_eq!(GeologyIncome::decode_candidate(&bytes).unwrap(), v1);
        let prior = account.clone();
        let display_before = wallet.money;
        let earned_before = wallet.earned;
        let rows = [
            make(HexId(0), player, 3_000, 0, 100_000, false),
            make(HexId(0), Cause::Dev, 4_000, 0, 100_000, false),
            make(HexId(0), natural, 81_000, 2_000, 100_000, true),
        ];
        let r = account
            .book_with_geology(
                &mut wallet,
                2,
                &rows,
                &values,
                &volume.profile,
                &mut audit,
                Some(&config),
                Some(&state),
            )
            .unwrap()
            .unwrap();
        let v2 = audit.as_ref().unwrap();
        assert_eq!(v2.version, NATURAL_VERSION);
        assert_eq!(v2.last.natural_completed(), 1);
        assert_eq!(r.completed, vec![(HexId(0), 0.)]);
        assert_eq!(r.auto_money, 0.);
        assert_eq!(r.bonus_money, 0.);
        assert_eq!(v2.natural_mm_cells(), (q(81_000), q(2_000)));
        assert_eq!(wallet.completed, 1);
        let rate = volume.profile.material(mat).erloes_pro_m3;
        let base = (rows[0].direct_m3(mat) + rows[1].direct_m3(mat)) * rate;
        let premium = rows[0].direct_m3(mat) * rate * (state.factor(ResearchTrack::Geology) - 1.);
        assert!(near(r.direct_money, base + premium));
        assert!(near(wallet.money, display_before + base + premium));
        assert!(near(wallet.earned, earned_before + base + premium));
        assert!(near(
            v2.total_premium().unwrap(),
            v1.total_premium().unwrap() + premium
        ));
        v2.extends(&v1).unwrap();
        assert!(v1.extends(v2).is_err());
        let update = account.update(&[HexId(0)]);
        let (d, a, _) = update.income_totals();
        v2.validate_update(
            Some(&v1),
            &config,
            &state,
            &volume.profile,
            &prior,
            update.fields(),
            update.last_seq(),
            d,
            a,
            update.last_receipt(),
        )
        .unwrap();
        v2.validate_snapshot(&config, &state, &volume.profile, &account)
            .unwrap();
        assert_eq!(
            GeologyIncome::decode_candidate(&v2.encode().unwrap()).unwrap(),
            *v2
        );
        // Natural mass cannot be dropped or reclassified as billed even
        // when all paid physical fields and ledger remain untouched.
        let mut forged = v2.clone();
        forged.natural.as_mut().unwrap().observed[mat.index()]
            .natural_direct
            .mm_cells += 1;
        assert!(
            forged
                .validate_snapshot(&config, &state, &volume.profile, &account)
                .is_err()
        );
    }
}
