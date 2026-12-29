use super::generator::Candidate;
use super::generator::Candidates::*;
use super::generator::DefenceCandidates;
use super::report::RootReport;
use super::solver::VCTSolver;
use super::state::VCTState;
use super::threshold::ThresholdPolicy;
use crate::board::Point;
use crate::mate::budget::NodeBudget;
use crate::mate::game::*;
use crate::mate::solver::Solver;
use crate::mate::state::State;
use crate::mate::vct::proof::*;

/// AND/OR search over proof numbers.
///
/// `search_attacks` / `search_defences` evaluate one node (OR / AND
/// respectively); `expand_attacks` / `expand_defences` are the loop that keeps
/// descending into the most-proving child until the node's numbers reach the
/// threshold handed down by the parent; `select_attack` / `select_defence`
/// pick that child, expanding nothing.
///
/// An expansion reads its children's numbers from the tables once and
/// then keeps them itself (on `children`, one stack for all the expansions
/// under way, rather than a `Vec` of its own), writing back only the child it has just
/// searched, rather than looking every child up again at each step.
/// Nothing else can change them in the meantime: every position under
/// that child holds its stone, which none of its siblings does (the search
/// never passes).
impl<P: ThresholdPolicy> VCTSolver<P> {
    /// Runs the search and reports whether the attacker wins. `false` also
    /// covers "gave up": the caller tells the two apart by
    /// `budget.is_exhausted()`.
    ///
    /// A proof is never spurious, so a `true` that was reached just before the
    /// budget ran out still holds.
    pub fn search(&mut self, state: &mut VCTState, budget: &mut NodeBudget) -> bool {
        let start = budget.nodes();
        self.report.start(state.attacking());
        let node = if state.limit() == 0 {
            PnDn::disproven(0)
        } else {
            self.root_next = true;
            let node = if state.attacking() {
                self.search_attacks(state, PnDn::no_threshold(), budget)
            } else {
                self.search_defences(state, PnDn::no_threshold(), budget)
            };
            self.root_next = false;
            node
        };
        self.report.root = node;
        self.report.nodes = budget.nodes() - start;
        node.is_proven()
    }

    /// What the last [`Self::search`] knew about its root and each of the
    /// root's moves when it ended, decided or not: see [`RootReport`]. Every
    /// way of asking this solver searches through `search`
    /// ([`Solver::solve`], [`Solver::prove`], [`Self::solve_auto`], which
    /// reports its last round), so this reads what the last of them did.
    /// It reads nothing from the tables and costs nothing.
    ///
    /// [`Solver::solve`]: crate::mate::Solver::solve
    /// [`Solver::prove`]: crate::mate::Solver::prove
    pub fn root_report(&self) -> &RootReport {
        &self.report
    }

    /// Each of the root's attacks, and whether it starts a VCT within
    /// `state.limit()`: `Some(true)` proven, `Some(false)` disproven, `None`
    /// if its search ran out of `nodes_each`. Every attack is searched to
    /// its own answer, not only until one proves the root: this names all
    /// the winning first moves the search can show, where [`Solver::solve`]
    /// stops at the first. Empty when the root is decided without moves: a
    /// VCF (it proves the root before any attack is generated), a five the
    /// defender has made, or a limit of 0.
    ///
    /// The attacks are the ones the search would try, in its order; a
    /// forbidden one is disproven. The searches share the solver's tables,
    /// so a later attack reuses what an earlier one proved.
    ///
    /// [`Solver::solve`]: crate::mate::Solver::solve
    pub fn solve_attacks(
        &mut self,
        state: &mut VCTState,
        nodes_each: u64,
    ) -> Vec<(crate::board::Point, Option<bool>)> {
        self.advance_generation();
        if state.limit() == 0 {
            return Vec::new();
        }
        let attacks = match state.check_event() {
            Some(Defeated(_)) => return Vec::new(),
            Some(Forced(next_move)) => vec![Candidate::new(next_move, 1)],
            None => match self.generate_attacks(state, None, &mut NodeBudget::new(nodes_each)) {
                Moves(v) => v,
                Terminal(_) => return Vec::new(),
            },
        };
        attacks
            .iter()
            .map(|attack| {
                let budget = &mut NodeBudget::new(nodes_each);
                let attack = std::slice::from_ref(attack);
                let node = self
                    .expand_attacks(state, attack, None, PnDn::no_threshold(), budget)
                    .node;
                let answer = match (node.pn, node.dn) {
                    (0, _) => Some(true),
                    (_, 0) => Some(false),
                    _ => None,
                };
                (attack[0].point, answer)
            })
            .collect()
    }

    pub(crate) fn search_attacks(
        &mut self,
        state: &mut VCTState,
        threshold: PnDn,
        budget: &mut NodeBudget,
    ) -> PnDn {
        self.search_attacks_with_hint(state, None, threshold, budget)
    }

    fn search_attacks_with_hint(
        &mut self,
        state: &mut VCTState,
        threat_hint: Option<&[Point]>,
        threshold: PnDn,
        budget: &mut NodeBudget,
    ) -> PnDn {
        if !budget.consume() {
            return PnDn::unknown();
        }

        if let Some(event) = state.check_event() {
            return match event {
                Defeated(_) => PnDn::disproven(state.limit()),
                Forced(next_move) => {
                    let attacks = &[Candidate::new(next_move, 1)];
                    self.expand_attacks(state, attacks, threat_hint, threshold, budget)
                        .node
                }
            };
        }

        let attacks = match self.generate_attacks(state, threat_hint, budget) {
            Moves(mut v) => {
                state.localize(&mut v);
                v
            }
            Terminal(node) => return node,
        };
        self.expand_attacks(state, &attacks, None, threshold, budget)
            .node
    }

    pub(crate) fn search_defences(
        &mut self,
        state: &mut VCTState,
        threshold: PnDn,
        budget: &mut NodeBudget,
    ) -> PnDn {
        self.search_defences_with_hint(state, None, threshold, budget)
    }

    fn search_defences_with_hint(
        &mut self,
        state: &mut VCTState,
        threat_hint: Option<&[Point]>,
        threshold: PnDn,
        budget: &mut NodeBudget,
    ) -> PnDn {
        if !budget.consume() {
            return PnDn::unknown();
        }

        if let Some(event) = state.check_event() {
            return match event {
                Defeated(_) => PnDn::proven(state.limit()),
                Forced(next_move) => {
                    if state.limit() <= 1 {
                        PnDn::disproven(state.limit())
                    } else {
                        let defences = &[Candidate::new(next_move, 1)];
                        self.expand_defences(state, defences, None, threshold, budget)
                            .node
                    }
                }
            };
        }

        if state.limit() <= 1 {
            return PnDn::disproven(state.limit());
        }

        let (defences, threat) = match self.generate_defences(state, threat_hint, budget) {
            DefenceCandidates::Moves { moves, threat } => (moves, threat),
            DefenceCandidates::Terminal(node) => return node,
        };
        self.expand_defences(state, &defences, Some(&threat), threshold, budget)
            .node
    }

    fn expand_attacks(
        &mut self,
        state: &mut VCTState,
        attacks: &[Candidate],
        threat_hint: Option<&[Point]>,
        threshold: PnDn,
        budget: &mut NodeBudget,
    ) -> Selection {
        let is_root = self.start_root(attacks.len());
        let base = self.children.len();
        self.attacker_table
            .lookup_children(state, attacks, &mut self.children);
        for (attack, child) in attacks.iter().zip(&mut self.children[base..]) {
            let forbidden = match child {
                // Found forbidden before, at the check below: disproven
                // again before the numbers are taken, so that they are the
                // numbers this node had when it was last searched.
                None => self
                    .forbidden_attacks
                    .get(state.move_key(attack.point))
                    .is_some(),
                // A child the table has may have been reached by another
                // order of the moves, one that played the point while it was
                // not forbidden (in this search or one before it on the same
                // solver). Its numbers hold for that position, but not for a
                // move Black cannot play now: a proven one would prove this
                // node through a forbidden move, before the check below for
                // unvisited children is ever reached.
                Some(c) => c.dn != 0 && state.is_forbidden_move(attack.point),
            };
            if forbidden {
                *child = Some(PnDn::disproven(state.limit()));
            }
        }
        let selection = loop {
            let children = &self.children[base..];
            let selection = Self::select_attack(state.limit(), attacks, children);
            if Self::exceeds_threshold(selection.node, threshold) {
                break selection;
            }
            if budget.is_exhausted() {
                break selection;
            }
            let best = attacks[selection.best].point;
            // Few attacks are forbidden, so each is only asked about when
            // it is first searched rather than when it is generated
            // (`compute_attacks`). A forbidden one is disproven: the
            // attacker cannot play it. The disproof is kept by the move
            // (`forbidden_attacks`), not in the table: the table is keyed by
            // the position, and another order of the moves may reach the
            // same position with the point played while it was not
            // forbidden. A disproof stored there would deny that order its
            // line.
            if selection.unvisited && state.is_forbidden_move(best) {
                self.forbidden_attacks.insert(state.move_key(best), ());
                self.children[base + selection.best] = Some(PnDn::disproven(state.limit()));
                continue;
            }
            let next_threshold = P::next_threshold_attack(&selection, threshold);
            let before = budget.nodes();
            let result = state.with_move(Some(best), |child| {
                let result =
                    self.search_defences_with_hint(child, threat_hint, next_threshold, budget);
                // A child the search gave up on proves nothing about the
                // position, so it must not enter the table.
                if !budget.is_exhausted() {
                    self.attacker_table.insert(child, result);
                }
                result
            });
            if is_root {
                self.root_nodes[selection.best] += budget.nodes() - before;
            }
            // The loop ends at the next check if the budget ran out, so the
            // result is only read back when it is also in the table.
            self.children[base + selection.best] = Some(result);
        };
        if is_root {
            let forbidden_attacks = &self.forbidden_attacks;
            self.report.record(
                attacks,
                &self.children[base..],
                |p| {
                    forbidden_attacks.get(state.move_key(p)).is_some() || state.is_forbidden_move(p)
                },
                &self.root_nodes,
            );
        }
        self.children.truncate(base);
        selection
    }

    fn expand_defences(
        &mut self,
        state: &mut VCTState,
        defences: &[Candidate],
        threat_hint: Option<&[Point]>,
        threshold: PnDn,
        budget: &mut NodeBudget,
    ) -> Selection {
        let is_root = self.start_root(defences.len());
        let base = self.children.len();
        self.defender_table
            .lookup_children(state, defences, &mut self.children);
        let selection = loop {
            let children = &self.children[base..];
            let selection = Self::select_defence(state.limit(), defences, children);
            if Self::exceeds_threshold(selection.node, threshold) {
                break selection;
            }
            if budget.is_exhausted() {
                break selection;
            }
            let best = defences[selection.best].point;
            let next_threshold = P::next_threshold_defence(&selection, threshold);
            let before = budget.nodes();
            let result = state.with_move(Some(best), |child| {
                let result =
                    self.search_attacks_with_hint(child, threat_hint, next_threshold, budget);
                // A child the search gave up on proves nothing about the
                // position, so it must not enter the table.
                if !budget.is_exhausted() {
                    self.defender_table.insert(child, result);
                }
                result
            });
            if is_root {
                self.root_nodes[selection.best] += budget.nodes() - before;
            }
            self.children[base + selection.best] = Some(result);
        };
        if is_root {
            // Defences are generated legal (`compute_defences`).
            self.report.record(
                defences,
                &self.children[base..],
                |_| false,
                &self.root_nodes,
            );
        }
        self.children.truncate(base);
        selection
    }

    /// Whether the expansion starting now is the root's ([`Self::search`]),
    /// and if so, readies the counts of nodes under its `n` moves.
    fn start_root(&mut self, n: usize) -> bool {
        let is_root = std::mem::take(&mut self.root_next);
        if is_root {
            self.root_nodes.clear();
            self.root_nodes.resize(n, 0);
        }
        is_root
    }

    /// Chooses among `attacks` by their numbers in `children`, as the
    /// attacker table had them (`None` for a child not in it).
    fn select_attack(limit: u8, attacks: &[Candidate], children: &[Option<PnDn>]) -> Selection {
        let mut best = 0;
        let mut unvisited = false;
        let mut node = PnDn::disproven(limit);
        let mut best_child = PnDn::disproven(limit);
        let mut second_child = PnDn::disproven(limit);
        let mut dn = WeakSum::default();
        for (i, (attack, &maybe_child)) in attacks.iter().zip(children).enumerate() {
            let child = maybe_child.unwrap_or(PnDn::unexpanded_defence(attack.estimate, limit));
            node = PnDn::new(
                node.pn.min(child.pn),
                dn.add(child.dn),
                node.limit.min(child.limit),
            );
            if child.pn < best_child.pn {
                best = i;
                unvisited = maybe_child.is_none();
                second_child = best_child;
                best_child = child;
            } else if child.pn < second_child.pn {
                second_child = child;
            }
            if node.pn == 0 {
                node.dn = INF;
                break;
            }
        }
        let rest = dn.rest();
        Selection {
            best,
            unvisited,
            node,
            best_child,
            second_child,
            rest,
        }
    }

    /// [`Self::select_attack`] for the defender, with `children` as the
    /// defender table had them.
    fn select_defence(limit: u8, defences: &[Candidate], children: &[Option<PnDn>]) -> Selection {
        let mut best = 0;
        let mut unvisited = false;
        let mut node = PnDn::proven(limit - 1);
        let mut best_child = PnDn::proven(limit - 1);
        let mut second_child = PnDn::proven(limit - 1);
        for (i, (defence, &maybe_child)) in defences.iter().zip(children).enumerate() {
            let child = maybe_child.unwrap_or(PnDn::unexpanded_attack(defence.estimate, limit - 1));
            node = node.min_dn_sum_pn(child);
            if child.dn < best_child.dn {
                best = i;
                unvisited = maybe_child.is_none();
                second_child = best_child;
                best_child = child;
            } else if child.dn < second_child.dn {
                second_child = child;
            }
            if node.dn == 0 {
                node.pn = INF;
                break;
            }
        }
        let rest = node.pn.saturating_sub(best_child.pn);
        Selection {
            best,
            unvisited,
            node,
            best_child,
            second_child,
            rest,
        }
    }

    fn exceeds_threshold(node: PnDn, threshold: PnDn) -> bool {
        node.pn >= threshold.pn || node.dn >= threshold.dn
    }
}

/// Result of evaluating a node from its children's table entries.
pub struct Selection {
    /// The most-proving child (the move to search next), as an index into
    /// the candidates.
    pub best: usize,
    /// Whether the tables knew nothing of `best`: it has not been
    /// searched.
    pub unvisited: bool,
    /// The parent's own numbers, aggregated from the children.
    pub node: PnDn,
    /// The numbers of `best`.
    pub best_child: PnDn,
    /// The numbers of the second-most-proving child.
    pub second_child: PnDn,
    /// What the children other than `best` add to the parent's number on
    /// the side that combines them all: dn at an OR node ([`WeakSum::rest`]),
    /// pn at an AND node (the sum less `best`'s). The df-pn threshold of
    /// `best` is the parent's less this.
    pub rest: u32,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::ParseError;
    use crate::board::Player::Black;
    use crate::board::{Board, Point};
    use crate::mate::budget::NodeBudget;
    use crate::mate::solver::Solver;
    use crate::mate::vct::{DFPNSVCTSolver, VCTState};

    /// A forbidden attack is kept by the move, not in the table. The
    /// table is keyed by the position, and the same position may be reached
    /// by another order of the moves, one that plays the point before it is
    /// forbidden: a disproof stored for it would be wrong there.
    #[test]
    fn test_a_forbidden_attack_leaves_nothing_in_the_table() -> Result<(), ParseError> {
        // H8 is a double three (F8-G8-H8 and H6-H7-H8).
        let board = "F8,G8,H6,H7/A1,A3,A5,A7".parse::<Board>()?;
        let h8 = "H8".parse::<Point>()?;
        assert!(board.forbidden(h8).is_some());
        let mut solver = DFPNSVCTSolver::new();
        let state = &mut VCTState::from_board(&board, Black, 1, 1);
        assert!(
            solver
                .solve(state, &mut NodeBudget::unlimited())
                .is_disproven()
        );
        // Every child was disproven, a legal one in the table.
        let i8 = "I8".parse::<Point>()?;
        let legal = solver.attacker_table.lookup_next(state, Some(i8));
        assert!(legal.is_some_and(|node| node.dn == 0));
        assert_eq!(solver.attacker_table.lookup_next(state, Some(h8)), None);
        // It is kept by the move instead.
        assert!(solver.forbidden_attacks.get(state.move_key(h8)).is_some());
        Ok(())
    }

    /// An attacker's node takes its largest child's disproof number plus one
    /// per other open child, not their sum, and stays open under the root's
    /// threshold however large they are: a number of `INF` would end the
    /// search there with nothing decided (`vct_auto_long`).
    #[test]
    fn test_an_attackers_node_takes_weak_disproof_numbers() -> Result<(), ParseError> {
        let attacks = [
            Candidate::new("H8".parse::<Point>()?, 1),
            Candidate::new("I8".parse::<Point>()?, 1),
            Candidate::new("J8".parse::<Point>()?, 1),
        ];
        let children = [
            Some(PnDn::new(40, MAX_OPEN, 5)),
            Some(PnDn::new(30, 7, 6)),
            Some(PnDn::disproven(5)),
        ];
        let selection = DFPNSVCTSolver::select_attack(6, &attacks, &children);
        assert_eq!(selection.node, PnDn::new(30, MAX_OPEN, 5));
        assert_eq!(selection.best, 1);
        assert_eq!(selection.rest, 1);
        assert!(!DFPNSVCTSolver::exceeds_threshold(
            selection.node,
            PnDn::no_threshold()
        ));
        Ok(())
    }

    /// A defender's node still sums its children's proof numbers, up to
    /// `MAX_OPEN`, so it stays open under the root's threshold.
    #[test]
    fn test_a_defenders_node_with_huge_proof_numbers_stays_open() -> Result<(), ParseError> {
        let defences = [
            Candidate::new("H8".parse::<Point>()?, 1),
            Candidate::new("I8".parse::<Point>()?, 1),
        ];
        let child = Some(PnDn::new(INF / 2 + 1, 40, 5));
        let selection = DFPNSVCTSolver::select_defence(6, &defences, &[child, child]);
        assert_eq!(selection.node, PnDn::new(MAX_OPEN, 40, 5));
        assert!(!DFPNSVCTSolver::exceeds_threshold(
            selection.node,
            PnDn::no_threshold()
        ));
        Ok(())
    }
}
