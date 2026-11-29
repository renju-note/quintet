use super::state::VCTState;
use crate::board::Area;
use crate::mate::budget::NodeBudget;
use crate::mate::mate::Mate;
use crate::mate::solver::Solver;
use crate::mate::state::State;
use crate::mate::vcf::IDDFSSolver;

/// One side's nested VCF search: a VCF solver, how deep it may look, and
/// which side it looks for.
///
/// The VCT solver keeps two — `attacker_vcf` and `defender_vcf` — and asks
/// each of them two questions:
///
/// | | side to move | question |
/// | --- | --- | --- |
/// | `attacker_vcf.vcf` | attacker | Can the attacker win by fours right now? |
/// | `attacker_vcf.threat` | defender | If the defender passed, would the attacker have a VCF — was the last attack a threat? |
/// | `defender_vcf.vcf` | defender | Can the defender win by fours right now? |
/// | `defender_vcf.threat` | attacker | If the attacker passed, would the defender have a VCF — what must the attack also parry? |
///
/// The solver is an [`IDDFSSolver`] with `limits = [1]`, and its memo lives
/// as long as the VCT solver does.
///
/// The attacker's is as deep as the state's
/// [`threat_limit`](VCTState::threat_limit), so one solver serves every
/// `threat_limit`: its memo is keyed by the depth it was asked at, which says
/// nothing about the `threat_limit` it came from.
pub(super) struct NestedVCF {
    solver: IDDFSSolver,
    /// How many attacker moves the nested VCF may take, at most: fixed for
    /// the defender's, the state's `threat_limit` for the attacker's.
    depth: Option<u8>,
    /// Whether this is the VCT attacker's VCF or the defender's.
    for_attacker: bool,
}

impl NestedVCF {
    /// The attacker's, as deep as each state's `threat_limit`.
    pub(super) fn attacker(carry_capacity: usize) -> Self {
        Self::new(true, None, carry_capacity)
    }

    /// The defender's, `depth` deep whatever the state.
    pub(super) fn defender(depth: u8, carry_capacity: usize) -> Self {
        Self::new(false, Some(depth), carry_capacity)
    }

    fn new(for_attacker: bool, depth: Option<u8>, carry_capacity: usize) -> Self {
        Self {
            solver: IDDFSSolver::with_carry_capacity([1].to_vec(), carry_capacity),
            depth,
            for_attacker,
        }
    }

    fn depth(&self, state: &VCTState) -> u8 {
        self.depth.unwrap_or(state.threat_limit())
    }

    /// Does this side, to move now, have a VCF?
    pub(super) fn vcf(&mut self, state: &mut VCTState, budget: &mut NodeBudget) -> Option<Mate> {
        assert_eq!(state.attacking(), self.for_attacker);
        let state = &mut state.vcf_state(self.depth(state));
        self.solver.search(state, budget)
    }

    /// [`Self::vcf`], or when there is none, the points where one more
    /// stone of this side's could give it one: the zone of
    /// [`DFSSolver::search_zone`](crate::mate::DFSSolver::search_zone).
    /// The zone is only complete if the budget did not run out.
    pub(super) fn vcf_or_zone(
        &mut self,
        state: &mut VCTState,
        budget: &mut NodeBudget,
    ) -> Result<Mate, Area> {
        assert_eq!(state.attacking(), self.for_attacker);
        let state = &mut state.vcf_state(self.depth(state));
        let mut zone = Area::new();
        self.solver
            .search_zone(state, budget, &mut zone)
            .ok_or(zone)
    }

    /// Would this side have a VCF if the other side, to move now, passed?
    pub(super) fn threat(&mut self, state: &mut VCTState, budget: &mut NodeBudget) -> Option<Mate> {
        assert_ne!(state.attacking(), self.for_attacker);
        let state = &mut state.threat_state(self.depth(state));
        self.solver.search(state, budget)
    }

    pub(super) fn clear(&mut self) {
        self.solver.clear();
    }

    pub(super) fn advance_generation(&mut self) {
        self.solver.advance_generation();
    }

    pub(super) fn memo_len(&self) -> usize {
        self.solver.memo_len()
    }
}
