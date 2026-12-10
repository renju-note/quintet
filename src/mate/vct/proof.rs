use super::generator::Candidate;
use super::state::VCTState;
use crate::board::Point;
use crate::mate::memo::Memo;
use crate::mate::state::{Key, State};
use std::fmt;

/// How many entries a table carries into a new search before it starts
/// dropping what older searches left behind. See [`Memo`].
pub(super) const DEFAULT_CARRY_CAPACITY: usize = 1 << 16;

pub(super) const INF: u32 = u32::MAX;

/// The largest number an open node can have. `INF` means decided: a proof
/// number of `INF` is a disproof and a disproof number of `INF` a proof. A
/// sum over children that reached it would pass for one, and at the root,
/// whose threshold is `INF`, end the search with nothing decided, which the
/// caller then reads as a disproof (`vct_auto_long`). So the sums, and
/// [`WeakSum`], stop one short of it.
pub(super) const MAX_OPEN: u32 = INF - 1;

/// Transposition table of proof numbers, in two halves.
///
/// `estimates` holds proof numbers short of a decision, one entry per
/// [`Key`] — position *and* limit — because an unfinished number belongs to
/// the limit it was computed at. `decided` holds what is settled, keyed by
/// [`Key::position`] alone, so that a proof found at one limit answers at
/// another and a search can use what a search from a different root
/// established.
///
/// `transfer_from` is where that is allowed to start. `VCTSolver`'s
/// candidate generation asks its nested VCF solvers with
/// `min(state.limit, depth)` (`VCTState::vcf_state` / `threat_state`), so
/// below that depth the moves generated still change with the limit, and two
/// limits are then answering about different trees. From `transfer_from` up,
/// generation no longer moves and the bound holds.
///
/// The `threat_limit` is in the key's position ([`VCTState`]'s `State::key`),
/// so nothing is carried from one `threat_limit` to another: under each,
/// other moves count as threats and the tree is another one.
pub(super) struct ProofTable {
    estimates: Memo<PnDn>,
    decided: Memo<Decided>,
    /// `transfer_from` for a `threat_limit` below it: what the
    /// defender's nested VCF and the cut-off of `search_defences` need.
    transfer_floor: u8,
}

impl ProofTable {
    pub(super) fn with_carry_capacity(carry_capacity: usize, transfer_floor: u8) -> Self {
        Self {
            estimates: Memo::new(carry_capacity),
            decided: Memo::new(carry_capacity),
            transfer_floor,
        }
    }

    /// The smallest limit from which a decision bounds other limits, for
    /// a search under `threat_limit`, the depth of the attacker's nested VCF.
    fn transfer_from(&self, threat_limit: u8) -> u8 {
        threat_limit.max(self.transfer_floor)
    }

    pub(super) fn clear(&mut self) {
        self.estimates.clear();
        self.decided.clear();
    }

    /// See [`Memo::advance_generation`]: once per search, not per node.
    pub(super) fn advance_generation(&mut self) {
        self.estimates.advance_generation();
        self.decided.advance_generation();
    }

    pub(super) fn len(&self) -> usize {
        self.estimates.len() + self.decided.len()
    }

    pub(super) fn insert(&mut self, state: &VCTState, node: PnDn) {
        let transfer_from = self.transfer_from(state.threat_limit());
        self.record(state.key(), node, transfer_from);
    }

    pub(super) fn lookup_next(
        &self,
        state: &mut VCTState,
        next_move: Option<Point>,
    ) -> Option<PnDn> {
        let key = state.next_key(next_move);
        if let Some(&node) = self.estimates.get(key.hash()) {
            return Some(node);
        }
        self.decided_at(key, self.transfer_from(state.threat_limit()))
    }

    /// [`Self::lookup_next`] for each of `candidates`, in their order,
    /// pushed onto `out`.
    pub(super) fn lookup_children(
        &self,
        state: &mut VCTState,
        candidates: &[Candidate],
        out: &mut Vec<Option<PnDn>>,
    ) {
        out.extend(
            candidates
                .iter()
                .map(|c| self.lookup_next(state, Some(c.point))),
        );
    }

    fn record(&mut self, key: Key, node: PnDn, transfer_from: u8) {
        self.estimates.insert(key.hash(), node);
        if key.limit < transfer_from {
            return;
        }
        // The bound is the limit the node was *asked* at. `node.limit` is an
        // aggregate over children and can be smaller than the depth the
        // decision actually needed, so it would claim too much.
        let mut decided = self.decided.get(key.position).copied().unwrap_or_default();
        if node.is_proven() {
            decided.min_proven = Some(decided.min_proven.unwrap_or(key.limit).min(key.limit));
        } else if node.dn == 0 {
            decided.max_disproven = Some(decided.max_disproven.unwrap_or(key.limit).max(key.limit));
        } else {
            return;
        }
        self.decided.insert(key.position, decided);
    }

    fn decided_at(&self, key: Key, transfer_from: u8) -> Option<PnDn> {
        if key.limit < transfer_from {
            return None;
        }
        let decided = self.decided.get(key.position)?;
        if let Some(proven) = decided.min_proven
            && proven <= key.limit
        {
            return Some(PnDn::proven(proven));
        }
        if let Some(disproven) = decided.max_disproven
            && key.limit <= disproven
        {
            return Some(PnDn::disproven(key.limit));
        }
        None
    }
}

/// Proof and disproof numbers of a position, plus the smallest `limit` at
/// which the numbers were established.
#[derive(Debug, Clone, PartialEq, Eq, Copy)]
pub struct PnDn {
    pub pn: u32,
    pub dn: u32,
    pub limit: u8,
}

impl PnDn {
    pub fn new(pn: u32, dn: u32, limit: u8) -> Self {
        Self { pn, dn, limit }
    }

    /// A position the tables know nothing about.
    pub fn unknown() -> Self {
        Self::new(INF, INF, 0)
    }

    /// A threshold that is never exceeded.
    pub fn no_threshold() -> Self {
        Self::new(INF, INF, 0)
    }

    /// The attacker wins (pn = 0).
    pub fn proven(limit: u8) -> Self {
        Self::new(0, INF, limit)
    }

    /// The attacker cannot win within `limit` (dn = 0).
    pub fn disproven(limit: u8) -> Self {
        Self::new(INF, 0, limit)
    }

    /// Initial value of an unexpanded child of an AND node (a position where
    /// the attacker is to move). `approx_dn` is a heuristic disproof number.
    pub fn unexpanded_attack(approx_dn: u32, limit: u8) -> Self {
        Self::new(1, approx_dn, limit)
    }

    /// Initial value of an unexpanded child of an OR node (a position where
    /// the defender is to move). `approx_pn` is a heuristic proof number.
    pub fn unexpanded_defence(approx_pn: u32, limit: u8) -> Self {
        Self::new(approx_pn, 1, limit)
    }

    pub fn is_proven(&self) -> bool {
        self.pn == 0
    }

    /// Aggregation for an AND node: dn is the minimum, pn the sum over
    /// children, at most [`MAX_OPEN`]. A disproven child makes the node
    /// disproven: the caller sets its pn to `INF`.
    pub fn min_dn_sum_pn(&self, other: Self) -> Self {
        Self::new(
            self.pn.saturating_add(other.pn).min(MAX_OPEN),
            self.dn.min(other.dn),
            self.limit.min(other.limit),
        )
    }
}

impl fmt::Display for PnDn {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let pn = if self.pn == INF {
            "INF".to_string()
        } else {
            self.pn.to_string()
        };
        let dn = if self.dn == INF {
            "INF".to_string()
        } else {
            self.dn.to_string()
        };
        write!(f, "(pn: {}, dn: {})", pn, dn)
    }
}

/// The disproof number of an OR node: the largest of its children's, plus
/// one for each other child still open. This is weak proof-number search's
/// rule (Ueda et al., 2008), in place of the sum.
///
/// - The sum counts a position once for every path to it. The VCT tree is
///   a graph, the same position reached by many orders of the attacks, so
///   the sums grew into the billions (`vct_auto_long`), and the search
///   chased whatever those counts happened to favour.
/// - Only the OR side: on the AND side, the defences, weak proof numbers
///   cost far more than they saved (`vct_long_later` not proven within 30M
///   nodes, against 6M).
/// - Like the sums, it stops at [`MAX_OPEN`]. A disproven child (dn 0) adds
///   nothing; a proven one makes the node proven, and the caller sets its dn
///   to `INF`.
#[derive(Debug, Default, Clone, Copy)]
pub(super) struct WeakSum {
    max: u32,
    open: u32,
}

impl WeakSum {
    /// Adds a child's number, and returns the node's so far.
    pub(super) fn add(&mut self, n: u32) -> u32 {
        if n > 0 {
            self.max = self.max.max(n);
            self.open += 1;
        }
        self.value()
    }

    fn value(&self) -> u32 {
        match self.open {
            0 => 0,
            open => self.max.saturating_add(open - 1).min(MAX_OPEN),
        }
    }

    /// What the children other than the one with the largest number add:
    /// one each for the open ones. A child's number can rise until the
    /// node's reaches a threshold `t`, so to `t` less this.
    pub(super) fn rest(&self) -> u32 {
        self.open.saturating_sub(1)
    }
}

/// What a search has settled about a position, whatever limit it was asked
/// at. A mate within `limit` is a mate within more, and no mate within
/// `limit` is no mate within less, so one decision bounds a whole range.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Decided {
    /// Proven at this limit, hence at every limit at least this large.
    min_proven: Option<u8>,
    /// Disproven at this limit, hence at every limit at most this large.
    max_disproven: Option<u8>,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What `transfer_from` is in these tests.
    const FROM: u8 = 3;

    fn table() -> ProofTable {
        ProofTable::with_carry_capacity(64, FROM)
    }

    #[test]
    fn test_a_proof_answers_at_every_larger_limit() {
        let mut t = table();
        t.record(Key::new(0xabc, 5), PnDn::proven(5), FROM);
        assert_eq!(
            t.decided_at(Key::new(0xabc, 5), FROM),
            Some(PnDn::proven(5))
        );
        assert_eq!(
            t.decided_at(Key::new(0xabc, 9), FROM),
            Some(PnDn::proven(5))
        );
        // Nothing is claimed below the limit it was proven at.
        assert_eq!(t.decided_at(Key::new(0xabc, 4), FROM), None);
        // A shallower proof tightens the bound.
        t.record(Key::new(0xabc, 4), PnDn::proven(4), FROM);
        assert_eq!(
            t.decided_at(Key::new(0xabc, 4), FROM),
            Some(PnDn::proven(4))
        );
        assert_eq!(
            t.decided_at(Key::new(0xabc, 9), FROM),
            Some(PnDn::proven(4))
        );
    }

    #[test]
    fn test_a_disproof_answers_at_every_smaller_limit() {
        let mut t = table();
        t.record(Key::new(0xabc, 4), PnDn::disproven(4), FROM);
        assert_eq!(
            t.decided_at(Key::new(0xabc, 4), FROM),
            Some(PnDn::disproven(4))
        );
        assert_eq!(
            t.decided_at(Key::new(0xabc, 3), FROM),
            Some(PnDn::disproven(3))
        );
        assert_eq!(t.decided_at(Key::new(0xabc, 5), FROM), None);
        // A deeper disproof widens the bound.
        t.record(Key::new(0xabc, 6), PnDn::disproven(6), FROM);
        assert_eq!(
            t.decided_at(Key::new(0xabc, 5), FROM),
            Some(PnDn::disproven(5))
        );
    }

    #[test]
    fn test_nothing_carries_below_transfer_from() {
        let mut t = table();
        // Recorded below the threshold, so not carried at all.
        t.record(Key::new(0xabc, 2), PnDn::proven(2), FROM);
        assert_eq!(t.decided_at(Key::new(0xabc, 2), FROM), None);
        assert_eq!(t.decided_at(Key::new(0xabc, 8), FROM), None);
        // Recorded above it, but not read below it.
        t.record(Key::new(0xdef, 4), PnDn::disproven(4), FROM);
        assert_eq!(t.decided_at(Key::new(0xdef, 2), FROM), None);
        assert_eq!(
            t.decided_at(Key::new(0xdef, 4), FROM),
            Some(PnDn::disproven(4))
        );
    }

    /// A larger `threat_limit` moves the start up with it.
    #[test]
    fn test_transfer_from_follows_the_threat_limit() {
        let t = table();
        assert_eq!(t.transfer_from(1), FROM);
        assert_eq!(t.transfer_from(FROM), FROM);
        assert_eq!(t.transfer_from(5), 5);
    }

    /// Numbers of open nodes stop short of `INF`, which means decided: a
    /// root whose disproof number added up to `INF` stopped the search
    /// undecided, and was reported disproven (`vct_auto_long`).
    #[test]
    fn test_sums_of_open_numbers_stay_open() {
        let mut dn = WeakSum::default();
        dn.add(MAX_OPEN);
        assert_eq!(dn.add(MAX_OPEN), MAX_OPEN);
        let big = PnDn::new(INF / 2 + 1, 3, 5);
        let and = big.min_dn_sum_pn(big).min_dn_sum_pn(big);
        assert_eq!(and, PnDn::new(MAX_OPEN, 3, 5));
    }

    /// An OR node's dn is its largest child's plus one per other open
    /// child; disproven children add nothing.
    #[test]
    fn test_weak_sum_counts_the_open_children() {
        let mut dn = WeakSum::default();
        assert_eq!(dn.value(), 0);
        assert_eq!(dn.add(0), 0);
        assert_eq!(dn.add(5), 5);
        assert_eq!(dn.add(9), 10);
        assert_eq!(dn.add(0), 10);
        assert_eq!(dn.add(2), 11);
        assert_eq!(dn.rest(), 2);
    }

    #[test]
    fn test_undecided_numbers_are_not_carried() {
        let mut t = table();
        t.record(Key::new(0xabc, 5), PnDn::new(3, 7, 5), FROM);
        assert_eq!(t.decided_at(Key::new(0xabc, 5), FROM), None);
        assert_eq!(t.decided_at(Key::new(0xabc, 9), FROM), None);
    }
}
