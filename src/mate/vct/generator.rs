use super::solver::VCTSolver;
use super::threshold::ThresholdPolicy;
use crate::board::Point;
use crate::board::Shape;
use crate::mate::budget::NodeBudget;
use crate::mate::state::State;
use crate::mate::vct::proof::*;
use crate::mate::vct::state::VCTState;

use Candidates::*;

/// Candidate move generation, cached by position.
impl<P: ThresholdPolicy> VCTSolver<P> {
    pub(crate) fn generate_attacks(
        &mut self,
        state: &mut VCTState,
        threat_hint: Option<&[Point]>,
        budget: &mut NodeBudget,
    ) -> Candidates {
        let key = state.zobrist_hash();
        if let Some(hit) = self.attacks_cache.get(&key) {
            hit.clone()
        } else {
            let result = self.compute_attacks(state, threat_hint, budget);
            // A nested search that gave up may have missed a VCF, so what it
            // produced must not be cached.
            if !budget.is_exhausted() {
                self.attacks_cache.put(key, result.clone());
            }
            result
        }
    }

    pub(crate) fn generate_defences(
        &mut self,
        state: &mut VCTState,
        threat_hint: Option<&[Point]>,
        budget: &mut NodeBudget,
    ) -> DefenceCandidates {
        let key = state.zobrist_hash();
        if let Some(hit) = self.defences_cache.get(&key) {
            hit.clone()
        } else {
            let result = self.compute_defences(state, threat_hint, budget);
            // A nested search that gave up may have missed a threat, so what
            // it produced must not be cached.
            if !budget.is_exhausted() {
                self.defences_cache.put(key, result.clone());
            }
            result
        }
    }

    fn compute_attacks(
        &mut self,
        state: &mut VCTState,
        threat_hint: Option<&[Point]>,
        budget: &mut NodeBudget,
    ) -> Candidates {
        if let Some(path) = threat_hint {
            let max_attacks = state.limit().min(state.threat_limit());
            if super::tree::replay_vcf_len(state.game_mut(), path, max_attacks).is_some() {
                return Terminal(PnDn::proven(state.limit()));
            }
        }

        // This is not necessary but improves speed
        let zone = match self.attacker_vcf.vcf_or_zone(state, budget) {
            Ok(_) => return Terminal(PnDn::proven(state.limit())),
            Err(zone) => zone,
        };

        // This is not necessary but narrows candidates
        let maybe_threat = self.defender_vcf.threat(state, budget);
        let maybe_threat_defences = maybe_threat.map(|t| state.threat_defences(&t));
        // A zone the budget cut short proves nothing, but then nothing
        // generated here is kept anyway: the twos stand in for it.
        let zone = (!budget.is_exhausted()).then_some(&zone);
        let (result, width) = state.sorted_attacks_in(maybe_threat_defences, zone);

        if result.is_empty() {
            return Terminal(PnDn::disproven(state.limit()));
        }

        // An attack is expanded in the order of its estimated proof number
        // (`select_attack`), so these decide how far the search follows the
        // forcing moves before it tries the others. They are the trick of
        // seeding with the number of siblings, so that narrow nodes look
        // easier, lowered for a move that narrows the defender's replies: a
        // four to one, a three to a few. The siblings are counted before the
        // moves that cannot be threats were ruled out (`width`): leaving out
        // moves that would only be disproven at once does not make the
        // others any easier to prove.
        let moves = result
            .into_iter()
            .map(|p| {
                let shape = state.best_shape(p);
                let estimate = if shape.rank() >= Shape::Four.rank() {
                    width / 4
                } else if shape.rank() == Shape::Three.rank() {
                    width / 2
                } else {
                    width
                };
                Candidate::new(p, estimate)
            })
            .collect();
        Moves(moves)
    }

    fn compute_defences(
        &mut self,
        state: &mut VCTState,
        threat_hint: Option<&[Point]>,
        budget: &mut NodeBudget,
    ) -> DefenceCandidates {
        let replayed = threat_hint.and_then(|path| {
            let max_attacks = (state.limit() - 1).min(state.threat_limit());
            state
                .game_mut()
                .with_move(None, |g| super::tree::replay_vcf_len(g, path, max_attacks))
                .map(|(end, len)| crate::mate::mate::Mate::new(end, path[..len].to_vec()))
        });
        let Some(threat) = replayed.or_else(|| self.attacker_vcf.threat(state, budget)) else {
            return DefenceCandidates::Terminal(PnDn::disproven(state.limit()));
        };

        // This is not necessary but improves speed
        if self.defender_vcf.vcf(state, budget).is_some() {
            return DefenceCandidates::Terminal(PnDn::disproven(state.limit()));
        }

        let threat_defences = state.threat_defences(&threat);
        let mut result = state.sorted_defences(threat_defences);
        result.retain(|&p| !state.is_forbidden_move(p));

        if result.is_empty() {
            return DefenceCandidates::Terminal(PnDn::proven(state.limit()));
        }

        let width = result.len() as u32;
        DefenceCandidates::Moves {
            moves: result
                .into_iter()
                .map(|p| Candidate::new(p, width))
                .collect(),
            threat: threat.path,
        }
    }
}

/// What move generation found for a node.
#[derive(Clone)]
pub(crate) enum Candidates {
    /// The moves to expand, best first.
    Moves(Vec<Candidate>),
    /// The node is decided without expansion (e.g. the attacker has a VCF, or
    /// there is no move at all); this is its value.
    Terminal(PnDn),
}

/// What move generation found for a defender node, keeping the threat VCF
/// path so a child reached via a counter-four and forced block can replay it
/// without re-running the nested VCF search.
#[derive(Clone)]
pub(crate) enum DefenceCandidates {
    Moves {
        moves: Vec<Candidate>,
        threat: Vec<Point>,
    },
    Terminal(PnDn),
}

/// A move to expand, with the number its child starts from while the tables
/// know nothing about it: the proof number of an attack, the disproof number
/// of a defence.
#[derive(Clone, Copy)]
pub(crate) struct Candidate {
    pub point: Point,
    pub estimate: u32,
}

/// How many rows and columns away from the last two moves an attack may
/// stand and still count as near them ([`VCTState::localize`]).
const LOCALITY_DISTANCE: u8 = 4;

/// What the estimate of an attack far from the last two moves is
/// multiplied by ([`VCTState::localize`]).
const LOCALITY_FACTOR: u32 = 8;

impl VCTState {
    /// Multiplies by [`LOCALITY_FACTOR`] the estimate of each attack more
    /// than [`LOCALITY_DISTANCE`] rows or columns away from both the
    /// attacker's last move and the defender's reply. The search then
    /// follows the area it is fighting in before it turns to another: a
    /// threat elsewhere is answered there and leaves the mate here standing,
    /// so it looks as easy to prove, but costs the mate proven again under
    /// each of its defences (docs/06-solver-vct.en.md §5).
    ///
    /// Done on each expansion's copy of the candidates, not in the cache:
    /// it depends on the moves that led to the position, not on the
    /// position. Nothing changes at the root, which has no last move.
    pub(crate) fn localize(&self, attacks: &mut [Candidate]) {
        let game = self.game();
        let Some(attack) = game.second_last_move() else {
            return;
        };
        let defence = game.last_move();
        let near = |q: Point, p: Point| {
            q.0.abs_diff(p.0) <= LOCALITY_DISTANCE && q.1.abs_diff(p.1) <= LOCALITY_DISTANCE
        };
        for a in attacks {
            if !near(attack, a.point) && defence.is_none_or(|q| !near(q, a.point)) {
                a.estimate = a.estimate.saturating_mul(LOCALITY_FACTOR);
            }
        }
    }
}

impl Candidate {
    pub(crate) fn new(point: Point, estimate: u32) -> Self {
        Self {
            point,
            estimate: estimate.max(1),
        }
    }
}
