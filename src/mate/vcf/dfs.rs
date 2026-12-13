use super::state::VCFState;
use crate::board::Area;
use crate::board::*;
use crate::mate::budget::NodeBudget;
use crate::mate::game::*;
use crate::mate::mate::*;
use crate::mate::memo::Memo;
use crate::mate::solver::Solver;
use crate::mate::solver::sealed::Search;
use crate::mate::state::State;

/// How many dead ends a solver carries into a new search before it starts
/// dropping what older searches left behind. See [`Memo`].
pub(super) const DEFAULT_CARRY_CAPACITY: usize = 1 << 16;

/// Depth-first VCF search.
///
/// The attacker plays four-making moves only, so every defender reply is
/// forced: the tree is a chain of `(attack, defence)` pairs and the search is
/// a plain DFS over them. `search` is the recursive routine; [`Solver::solve`]
/// wraps it in a generation.
pub struct DFSSolver {
    /// For each position already shown to have no VCF, the largest limit it
    /// was shown for — and so, since no VCF within `limit` is no VCF within
    /// less, every limit up to it.
    ///
    /// Keyed by [`Key::position`](crate::mate::Key::position) alone. Nothing this solver generates
    /// depends on `limit` (`move_pairs` and `neighbor_move_pairs` read only
    /// the board), so the tree at one limit is the tree at a larger one cut
    /// short, and the bound holds exactly. `search` is only ever called with
    /// the attacker to move, so the attacker in the position pins the turn.
    ///
    /// Each dead end also keeps the [zone](Self::search_zone) of the search
    /// that showed it, so that a search running into it can still tell its
    /// own.
    dead_ends: Memo<(u8, Area)>,
}

impl DFSSolver {
    pub fn new() -> Self {
        Self::with_carry_capacity(DEFAULT_CARRY_CAPACITY)
    }

    pub fn with_carry_capacity(carry_capacity: usize) -> Self {
        Self {
            dead_ends: Memo::new(carry_capacity),
        }
    }

    /// The search itself, with the attacker to move. Unlike
    /// [`Solver::solve`] it opens no generation, so a caller that asks it
    /// many times within one question — [`IDDFSSolver`] deepening, the VCT
    /// solver evaluating threats — does not churn the memo.
    ///
    /// [`IDDFSSolver`]: super::IDDFSSolver
    pub(crate) fn search(&mut self, state: &mut VCFState, budget: &mut NodeBudget) -> Option<Mate> {
        self.search_zone(state, budget, &mut Area::new())
    }

    /// [`Self::search`], also adding to `zone` the points where one more
    /// attacker stone could change its answer.
    ///
    /// When the search finds no VCF (and the budget did not run out), a
    /// stone put on any other empty point — besides one in a segment that
    /// already holds two of the attacker's stones, which the caller has to
    /// check itself — leaves the attacker without a VCF too. The zone is
    /// what the search looked at:
    ///
    /// - around each attack, the empty cells of the five-cell windows it
    ///   shares with another of the attacker's stones and no defender
    ///   stone (`attack_zone`): where the stone may find two of the
    ///   attacker's stones that were not there before;
    /// - the eyes of the defender's fours, where the stone would block
    ///   them;
    /// - around each point whose forbiddenness mattered, its four lines up
    ///   to five cells away: an attack of Black's found forbidden, the eye
    ///   of White's four that Black could not block, and each of Black's
    ///   blocks when White attacks. This one is an approximation, as in
    ///   `VCTState::threat_defences`: a three there may be no real three
    ///   because of a point further away.
    ///
    /// Nothing else is looked at, and the rest of the board plays no part
    /// in the answer. After a VCF was found `zone` means nothing.
    pub(crate) fn search_zone(
        &mut self,
        state: &mut VCFState,
        budget: &mut NodeBudget,
        zone: &mut Area,
    ) -> Option<Mate> {
        if state.limit() == 0 {
            return None;
        }
        if !budget.consume() {
            return None;
        }

        let key = state.key();
        if let Some((limit, known)) = self.dead_ends.get(key.position)
            && key.limit <= *limit
        {
            *zone |= known;
            return None;
        }
        let mut own = Area::new();
        let result = self.search_move_pairs(state, budget, &mut own);
        *zone |= own;
        // A search that gave up proves nothing, so it must not be memoized.
        // Any dead end already there is for a smaller limit: its tree is cut
        // shorter than this one, and so is its zone.
        if result.is_none() && !budget.is_exhausted() {
            self.dead_ends.insert(key.position, (key.limit, own));
        }
        result
    }

    fn search_move_pairs(
        &mut self,
        state: &mut VCFState,
        budget: &mut NodeBudget,
        zone: &mut Area,
    ) -> Option<Mate> {
        if let Some(event) = state.check_event() {
            return match event {
                Defeated(end) => {
                    match end {
                        Fours(e1, e2) => {
                            zone.insert(e1);
                            zone.insert(e2);
                        }
                        Forbidden(e) => *zone |= Area::around(e, 5),
                        End::Five | NoDefence => {}
                    }
                    None
                }
                Forced(p) => {
                    zone.insert(p);
                    state
                        .forced_move_pair(p)
                        .and_then(|(a, d)| self.search_attack(state, a, d, budget, zone))
                }
            };
        }

        let neighbor_pairs = state.neighbor_move_pairs();
        for &(attack, defence) in &neighbor_pairs {
            let result = self.search_attack(state, attack, defence, budget, zone);
            if result.is_some() {
                return result;
            }
            if budget.is_exhausted() {
                return None;
            }
        }

        let pairs = state.move_pairs();
        for &(attack, defence) in &pairs {
            if neighbor_pairs.iter().any(|(a, _)| *a == attack) {
                continue;
            }
            let result = self.search_attack(state, attack, defence, budget, zone);
            if result.is_some() {
                return result;
            }
            if budget.is_exhausted() {
                return None;
            }
        }

        None
    }

    fn search_attack(
        &mut self,
        state: &mut VCFState,
        attack: Point,
        defence: Point,
        budget: &mut NodeBudget,
        zone: &mut Area,
    ) -> Option<Mate> {
        // The defence is in a window with the attack and three more stones.
        *zone |= attack_zone(state.game().board(), attack, state.attacker());
        let result = state.with_move(Some(attack), |s| {
            self.search_defence(s, defence, budget, zone)
                .map(|m| m.prepend(attack))
        });

        // Few attacks are forbidden, so whether this one is is only asked
        // once it would win. A forbidden attack whose search found nothing
        // has its zone all the same: whether or not it is forbidden, a stone
        // outside it leaves the search finding nothing.
        if result.is_some() && state.is_forbidden_move(attack) {
            *zone |= Area::around(attack, 5);
            return None;
        }
        result
    }

    fn search_defence(
        &mut self,
        state: &mut VCFState,
        defence: Point,
        budget: &mut NodeBudget,
        zone: &mut Area,
    ) -> Option<Mate> {
        if let Some(Defeated(end)) = state.check_event() {
            return Some(Mate::new(end, vec![]));
        }

        // The block was not forbidden, but a White stone nearby might make it.
        if state.game().turn.is_black() {
            *zone |= Area::around(defence, 5);
        }
        state.with_move(Some(defence), |s| {
            self.search_zone(s, budget, zone)
                .map(|m| m.prepend(defence))
        })
    }
}

/// The empty cells of the five-cell windows through `attack` that hold no
/// stone of the defender and at least one other stone of `attacker`: where
/// one more stone would join `attack` and that stone in a window that a
/// later four may fill. A window with fewer of the attacker's stones needs
/// a further attack in it, which then counts it.
fn attack_zone(board: &Board, attack: Point, attacker: Player) -> Area {
    let mut area = Area::new();
    for d in Direction::ALL {
        let idx = attack.to_index(d);
        let Some(line) = board.line(d, idx.i) else {
            continue;
        };
        let j = idx.j as u32;
        let cells = (1u32 << (idx.max_j() as u32 + 1)) - 1;
        let mine = line.stone_mask(attacker) as u32;
        let theirs = line.stone_mask(attacker.opponent()) as u32;
        // Bit `s` of each is the window of cells `s..s + 5`: on the line
        // and free of the defender's stones, holding one of the attacker's,
        // and holding `attack`.
        let free = !theirs & cells;
        let free = free & free >> 1 & free >> 2 & free >> 3 & free >> 4;
        let held = mine | mine >> 1 | mine >> 2 | mine >> 3 | mine >> 4;
        let through = (0b11111 << j) >> 4;
        let starts = free & held & through;
        let mut found = starts | starts << 1 | starts << 2 | starts << 3 | starts << 4;
        found &= cells & !(mine | theirs | 1 << j);
        while found != 0 {
            let k = found.trailing_zeros() as u8;
            area.insert(Index::new(d, idx.i, k).to_point());
            found &= found - 1;
        }
    }
    area
}

impl Search for DFSSolver {
    type State = VCFState;

    fn search_path(&mut self, state: &mut VCFState, budget: &mut NodeBudget) -> Option<Mate> {
        self.search(state, budget)
    }
}

impl Solver for DFSSolver {
    fn clear(&mut self) {
        self.dead_ends.clear();
    }

    fn advance_generation(&mut self) {
        self.dead_ends.advance_generation();
    }

    fn memo_len(&self) -> usize {
        self.dead_ends.len()
    }
}

impl Default for DFSSolver {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::Player::{Black, White};
    use crate::board::Shape;
    use crate::feature::shape::ShapeMap;

    /// The boards of `test_vct_black`, `test_vct_white` and
    /// `test_vct_dual_forbiddens` in `solve.rs`.
    fn boards() -> Vec<Board> {
        [
            "
             . . . . . . . . . . . . . . .
             . . . . . . . . . . . . . . .
             . . . . . . . . . . . . . . .
             . . . . . . . . . . . . . . .
             . . . . . . . . x . . . . . .
             . . . . . . . o . . . . . . .
             . . . . . . . o x o . . . . .
             . . . . . . x o . x . . . . .
             . . . . . . . x o . . . . . .
             . . . . . . . . . . . . . . .
             . . . . . . . . . . . . . . .
             . . . . . . . . . . . . . . .
             . . . . . . . . . . . . . . .
             . . . . . . . . . . . . . . .
             . . . . . . . . . . . . . . .
            ",
            "
             . . . . . . . . . . . . . . .
             . . . . . . . . . . . . . . .
             . . . . . . . . . . . . . . .
             . . . . . . . . . . . . . . .
             . . . . . . . . . . . . . . .
             . . . . . . o . . o . . . . .
             . . . . . . o x x . . . . . .
             . . . . . . . o . . . . . . .
             . . . . . . . . x . . . . . .
             . . . . . . . . . . . . . . .
             . . . . . . . . . . . . . . .
             . . . . . . . . . . . . . . .
             . . . . . . . . . . . . . . .
             . . . . . . . . . . . . . . .
             . . . . . . . . . . . . . . .
            ",
            "
             . . . . . . . . . . . . . . .
             . . . . . . . . . . . . . . .
             . . . . . . . . . . . . . . .
             . . . . . . . . . . . . . . .
             . . . . . . . . . . . . . . .
             . . . . . . . . . . . . . . .
             . . . . . . . x . . . . . . .
             . . . . . . . o o . . . . . .
             . . . . . . . o x . . . . . .
             . . . . . . . x x o . . . . .
             . . . . . . o o x . . . . . .
             . . . . . . . . . . . . . . .
             . . . . . . . . . . . . . . .
             . . . . . . . . . . . . . . .
             . . . . . . . . . . . . . . .
            ",
        ]
        .iter()
        .map(|s| s.parse().unwrap())
        .collect()
    }

    /// Where the attacker has no VCF, one more stone gives it one only in
    /// the zone or in a segment already holding two of its stones.
    #[test]
    fn test_zone_holds_every_stone_that_gives_a_vcf() {
        let budget = &mut NodeBudget::unlimited();
        let mut tested = 0;
        for board in boards() {
            let shapes = ShapeMap::from_board(&board);
            for attacker in [Black, White] {
                let mut zone = Area::new();
                let state = &mut VCFState::from_board(&board, attacker, 5);
                if DFSSolver::new()
                    .search_zone(state, budget, &mut zone)
                    .is_some()
                {
                    continue;
                }
                tested += 1;

                let mut outside = 0;
                for p in board.empty_points() {
                    let next = board.with_stone(attacker, p);
                    let state = &mut VCFState::from_board(&next, attacker, 5);
                    let gives = DFSSolver::new().search(state, budget).is_some();
                    let ruled_out = !zone.contains(p)
                        && shapes.get(p, attacker).count_at_least(Shape::Sword) == 0;
                    assert!(!(gives && ruled_out), "{attacker:?} {p}");
                    outside += ruled_out as usize;
                }
                // The zone does rule something out.
                assert!(outside > 0, "{attacker:?}");
            }
        }
        assert!(tested >= 3);
    }
}
