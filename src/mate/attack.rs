//! A mate that starts with a given attack: [`solve_attack`].

use super::budget::NodeBudget;
use super::game::*;
use super::mate::Mate;
use super::outcome::Outcome;
use super::path::{PathOptions, drop_redundant_fours, shortest};
use super::solve::{SolveLimits, SolveMode, SolveMode::*, SolveResult, SolveStats};
use super::solver::Solver;
use super::vcf::{DFSSolver, VCFState};
use super::vct::{
    AUTO_LIMIT, DFPNSVCTSolver, DFSVCTSolver, PNSVCTSolver, ThresholdPolicy, VCTSolver, VCTState,
};
use crate::board::RowKind::*;
use crate::board::*;

/// [`solve_path`](super::solve_path) for the mates that start with
/// `attack`: does `attacker`, to move on `board`, have a mate within
/// `limits.limit` attacking moves whose first move is `attack`? And if so,
/// by which line.
///
/// The question a caller walking a mate asks when the attacker leaves it:
/// the move played instead may still win. The answer is the same kind as
/// [`solve`](super::solve)'s, and the path, when there is one, starts with
/// `attack`. `limit` counts `attack` among the attacks.
///
/// - `attack` on an occupied point, a forbidden move of Black's, a move
///   after the game is over, and a limit of 0 (unless `attack` makes five)
///   are `Disproven`.
/// - An `attack` that makes five is `Proven`, with [`End::Unknown`], as
///   [`trivial_result`](super::trivial_result) answers an attacker with a
///   four. An `attack` that does not, while the defender has a four, is
///   `Disproven`: the defender makes five.
/// - Otherwise the defender is to move after `attack`, and the search is
///   the one `VCTState::defending` and `VCTSolver::search` make (VCT
///   modes), or the block of `attack`, which must be a four, and a VCF
///   after it (`VCFDFS`). `VCTAUTO` searches the defending roots in the
///   rounds of `VCTSolver::solve_auto`, with `limit` and `threat_limit`
///   ignored. The reserved modes are `Unknown`.
///
/// `options` trim the path as in `solve_path`, `attack` always kept:
/// `shortest` reports the mate starting with `attack` at the smallest limit,
/// and `drop_redundant_four` drops no four of `attack` itself.
///
/// ```
/// use quintet::board::{Board, Player, Points};
/// use quintet::mate::{PathOptions, SolveLimits, SolveMode, solve_attack};
///
/// // Black's three G8-I8: F8 or J8 makes an open four.
/// let board: Board = "G8,H8,I8/A1,A2".parse().unwrap();
/// let limits = SolveLimits::new(3);
/// let options = PathOptions::new();
/// let f8 = "F8".parse().unwrap();
/// let (result, _) = solve_attack(SolveMode::VCFDFS, &board, Player::Black, f8, limits, options);
/// assert_eq!(Points(result.into_mate().unwrap().path).to_string(), "F8");
/// // H10 is no four: no VCF starts with it.
/// let h10 = "H10".parse().unwrap();
/// let (result, _) = solve_attack(SolveMode::VCFDFS, &board, Player::Black, h10, limits, options);
/// assert!(result.is_disproven());
/// ```
pub fn solve_attack(
    mode: SolveMode,
    board: &Board,
    attacker: Player,
    attack: Point,
    limits: SolveLimits,
    options: PathOptions,
) -> (SolveResult, SolveStats) {
    let mut budget = limits.budget();
    let (outcome, memo_len) = ask(mode, board, attacker, attack, limits, options, &mut budget);
    let stats = SolveStats {
        nodes: budget.nodes(),
        memo_len,
    };
    (outcome, stats)
}

/// [`solve_attack`] bounded by a caller-supplied [`NodeBudget`], as
/// [`solve_path_with_budget`](super::solve_path_with_budget):
/// `limits.max_nodes` is ignored in favour of `budget`.
pub fn solve_attack_with_budget(
    mode: SolveMode,
    board: &Board,
    attacker: Player,
    attack: Point,
    limits: SolveLimits,
    options: PathOptions,
    budget: &mut NodeBudget<'_>,
) -> SolveResult {
    ask(mode, board, attacker, attack, limits, options, budget).0
}

/// [`solve_attack`] on `budget`, and how much the solver's memos hold
/// afterwards.
fn ask(
    mode: SolveMode,
    board: &Board,
    attacker: Player,
    attack: Point,
    limits: SolveLimits,
    options: PathOptions,
    budget: &mut NodeBudget,
) -> (SolveResult, usize) {
    if matches!(mode, VCFIDDFS | VCTIDDFS) {
        return (Outcome::Unknown, 0);
    }
    let after = match after_attack(board, attacker, attack) {
        Ok(after) => after,
        Err(outcome) => return (outcome, 0),
    };
    if limits.limit == 0 && mode != VCTAUTO {
        return (Outcome::Disproven, 0);
    }
    let root = Root {
        board,
        after: &after,
        attacker,
        attack,
    };
    let threat_limit = limits.threat_limit;
    match mode {
        VCFDFS => root.vcf(limits.limit, options, budget),
        VCTDFS => root.vct(
            DFSVCTSolver::new(),
            limits.limit,
            threat_limit,
            options,
            budget,
        ),
        VCTPNS => root.vct(
            PNSVCTSolver::new(),
            limits.limit,
            threat_limit,
            options,
            budget,
        ),
        VCTDFPNS => root.vct(
            DFPNSVCTSolver::new(),
            limits.limit,
            threat_limit,
            options,
            budget,
        ),
        VCTAUTO => root.vct_auto(options, budget),
        VCFIDDFS | VCTIDDFS => unreachable!("answered above"),
    }
}

/// The board after `attack`, with the defender to move and no five for
/// either side to make at once, or the answer when there is nothing to
/// search.
fn after_attack(board: &Board, attacker: Player, attack: Point) -> Result<Board, SolveResult> {
    let over = board.rows(Player::Black, Five).next().is_some()
        || board.rows(Player::White, Five).next().is_some()
        || board.rows(Player::Black, Overlined).next().is_some();
    if over
        || board.stone(attack).is_some()
        || (attacker.is_black() && board.forbidden(attack).is_some())
    {
        return Err(Outcome::Disproven);
    }
    let mut after = board.clone();
    after.put(attacker, attack);
    if after.rows(attacker, Five).next().is_some() {
        return Err(Outcome::Proven(Mate::new(Unknown, vec![attack])));
    }
    if after.rows(attacker.opponent(), Four).next().is_some() {
        return Err(Outcome::Disproven);
    }
    Ok(after)
}

/// The position a mate starting with `attack` is asked on.
struct Root<'a> {
    board: &'a Board,
    /// `board` with `attack` played.
    after: &'a Board,
    attacker: Player,
    attack: Point,
}

impl Root<'_> {
    /// `VCFDFS`: `attack` must make a four; after its block, a VCF.
    fn vcf(
        &self,
        limit: u8,
        options: PathOptions,
        budget: &mut NodeBudget,
    ) -> (SolveResult, usize) {
        let mut solver = DFSSolver::new();
        let solve_at =
            |solver: &mut DFSSolver, limit: u8, budget: &mut NodeBudget| -> SolveResult {
                let mut game = Game::new(self.board, self.attacker);
                game.play(Some(self.attack));
                let block = match game.check_event() {
                    None => return Outcome::Disproven,
                    Some(Defeated(end)) => {
                        return Outcome::Proven(Mate::new(end, vec![self.attack]));
                    }
                    Some(Forced(block)) => block,
                };
                game.play(Some(block));
                let state = &mut VCFState::from_board(game.board(), self.attacker, limit - 1);
                solver
                    .solve(state, budget)
                    .map(|mate| mate.prepend(block).prepend(self.attack))
            };
        let outcome = solve_at(&mut solver, limit, budget);
        let Outcome::Proven(mut mate) = outcome else {
            return (outcome, solver.memo_len());
        };
        let mut proven_at = limit;
        if options.shortest {
            (mate, proven_at) = shortest(
                mate,
                limit,
                |limit, budget| solve_at(&mut solver, limit, budget),
                budget,
            );
        }
        if options.drop_redundant_four {
            let never = |_: &Board, _: u8| false;
            mate =
                drop_redundant_fours(self.board, self.attacker, mate, proven_at, false, 1, never);
        }
        (Outcome::Proven(mate), solver.memo_len())
    }

    /// The VCT modes but `VCTAUTO`: the defending root after `attack`.
    fn vct<P: ThresholdPolicy>(
        &self,
        mut solver: VCTSolver<P>,
        limit: u8,
        threat_limit: u8,
        options: PathOptions,
        budget: &mut NodeBudget,
    ) -> (SolveResult, usize) {
        solver.advance_generation();
        let outcome = self.vct_at(&mut solver, limit, threat_limit, budget);
        let Outcome::Proven(mate) = outcome else {
            return (outcome, solver.memo_len());
        };
        let mate = self.trim_vct(&mut solver, mate, limit, threat_limit, options, budget);
        (Outcome::Proven(mate), solver.memo_len())
    }

    /// `VCTAUTO`: the defending roots after `attack`, in the rounds of
    /// `VCTSolver::solve_auto`.
    fn vct_auto(&self, options: PathOptions, budget: &mut NodeBudget) -> (SolveResult, usize) {
        let mut solver = DFPNSVCTSolver::new();
        let root = |threat_limit| self.defending(AUTO_LIMIT, threat_limit);
        let Some(mut state) = solver.search_auto_from(root, budget) else {
            return (Outcome::found(None, budget), solver.memo_len());
        };
        let threat_limit = state.threat_limit();
        // As in `solve`, a proof is not abandoned for want of budget.
        let found = solver.extract_defending(&mut state, &mut NodeBudget::unlimited());
        let Some(mate) = found.map(|m| m.prepend(self.attack)) else {
            return (Outcome::found(None, budget), solver.memo_len());
        };
        let mate = self.trim_vct(&mut solver, mate, AUTO_LIMIT, threat_limit, options, budget);
        (Outcome::Proven(mate), solver.memo_len())
    }

    /// The root after `attack` with the defender to move, `limit` counting
    /// `attack`.
    fn defending(&self, limit: u8, threat_limit: u8) -> VCTState {
        VCTState::defending(self.after, self.attacker, limit - 1, threat_limit)
    }

    /// The mate starting with `attack` within `limit`, searched in the
    /// generation the caller has opened.
    fn vct_at<P: ThresholdPolicy>(
        &self,
        solver: &mut VCTSolver<P>,
        limit: u8,
        threat_limit: u8,
        budget: &mut NodeBudget,
    ) -> SolveResult {
        let state = &mut self.defending(limit, threat_limit);
        let found = if solver.search(state, budget) {
            // As in `solve`, a proof is not abandoned for want of budget.
            solver.extract_defending(state, &mut NodeBudget::unlimited())
        } else {
            None
        };
        Outcome::found(found.map(|m| m.prepend(self.attack)), budget)
    }

    /// `options` applied to `mate`, proven at `limit`, `attack` kept.
    fn trim_vct<P: ThresholdPolicy>(
        &self,
        solver: &mut VCTSolver<P>,
        mut mate: Mate,
        limit: u8,
        threat_limit: u8,
        options: PathOptions,
        budget: &mut NodeBudget,
    ) -> Mate {
        let mut proven_at = limit;
        if options.shortest {
            (mate, proven_at) = shortest(
                mate,
                limit,
                |limit, budget| self.vct_at(solver, limit, threat_limit, budget),
                budget,
            );
        }
        if options.drop_redundant_four {
            let attacker = self.attacker;
            mate =
                drop_redundant_fours(self.board, attacker, mate, proven_at, true, 1, |b, left| {
                    !budget.is_exhausted() && {
                        let state = &mut VCTState::defending(b, attacker, left, threat_limit);
                        solver.search(state, budget)
                    }
                });
        }
        mate
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mate::solve;

    fn point(s: &str) -> Point {
        s.parse().unwrap()
    }

    fn ask(mode: SolveMode, board: &str, attacker: Player, attack: &str, limit: u8) -> String {
        let board: Board = board.parse().unwrap();
        let limits = SolveLimits::new(limit).with_threat_limit(2);
        let options = PathOptions::new();
        let (result, _) = solve_attack(mode, &board, attacker, point(attack), limits, options);
        match result {
            Outcome::Proven(mate) => Points(mate.path).to_string(),
            Outcome::Disproven => "disproven".to_string(),
            Outcome::Unknown => "unknown".to_string(),
        }
    }

    const MODES: [SolveMode; 4] = [VCFDFS, VCTDFS, VCTPNS, VCTDFPNS];

    #[test]
    fn test_answered_before_searching() {
        let board = "G8,H8,I8,J8/A1,A2,A3";
        for mode in MODES.into_iter().chain([VCTAUTO]) {
            // Five at once, whatever the limit.
            assert_eq!(ask(mode, board, Player::Black, "K8", 0), "K8");
            // Occupied.
            assert_eq!(ask(mode, board, Player::Black, "H8", 3), "disproven");
            // White, not making five, while Black has a four.
            assert_eq!(ask(mode, board, Player::White, "O15", 3), "disproven");
        }
        // A limit of 0 for anything but five.
        assert_eq!(
            ask(VCTDFPNS, "G8,H8,I8/A1,A2", Player::Black, "F8", 0),
            "disproven"
        );
        // A forbidden move: H8 makes a double-three for Black.
        let board = "H7,H6,G8,F8/A1,C1,E1,G1";
        assert_eq!(ask(VCTDFPNS, board, Player::Black, "H8", 3), "disproven");
        // The reserved modes search nothing.
        assert_eq!(
            ask(VCFIDDFS, "G8,H8,I8/A1,A2", Player::Black, "F8", 3),
            "unknown"
        );
    }

    #[test]
    fn test_open_four_at_once() {
        for mode in MODES {
            assert_eq!(ask(mode, "G8,H8,I8/A1,A2", Player::Black, "F8", 1), "F8");
        }
    }

    /// The first move `solve` finds, asked as the attack, is a mate again,
    /// starting with it; a move that is no threat is not.
    #[test]
    fn test_agrees_with_solve() {
        let board: Board = "H8,H7,I9,G7,J8,J9,G9,F10".parse().unwrap();
        let limits = SolveLimits::new(5).with_threat_limit(3);
        let mate = solve(VCTDFPNS, &board, Player::Black, limits)
            .into_mate()
            .unwrap();
        let first = mate.path[0];
        for mode in [VCTDFS, VCTPNS, VCTDFPNS, VCTAUTO] {
            let (result, _) = solve_attack(
                mode,
                &board,
                Player::Black,
                first,
                limits,
                PathOptions::new(),
            );
            let found = result.into_mate().unwrap();
            assert_eq!(found.path[0], first, "{mode:?}");
            assert_eq!(found.path.len() % 2, 1, "{mode:?}");
            // Far from everything: no threat, no mate.
            let (result, _) = solve_attack(
                mode,
                &board,
                Player::Black,
                point("A15"),
                limits,
                PathOptions::new(),
            );
            assert!(result.is_disproven(), "{mode:?}");
        }
    }

    /// The attack is kept by the options, the path holds, and `shortest`
    /// makes it no longer.
    #[test]
    fn test_options_keep_the_attack() {
        let board: Board = "H8,H7,I9,G7,J8,J9,G9,F10".parse().unwrap();
        let limits = SolveLimits::new(7).with_threat_limit(3);
        let first = solve(VCTDFPNS, &board, Player::Black, limits)
            .into_mate()
            .unwrap()
            .path[0];
        let plain = solve_attack(
            VCTDFPNS,
            &board,
            Player::Black,
            first,
            limits,
            PathOptions::new(),
        )
        .0
        .into_mate()
        .unwrap();
        let options = PathOptions::new()
            .with_shortest(true)
            .with_drop_redundant_four(true);
        let trimmed = solve_attack(VCTDFPNS, &board, Player::Black, first, limits, options)
            .0
            .into_mate()
            .unwrap();
        assert_eq!(trimmed.path[0], first);
        assert!(trimmed.n_moves() <= plain.n_moves());
    }

    /// Every attack `solve_attacks` proves is proven here, with a path that
    /// starts with it and replays as a win; every one it disproves is
    /// disproven.
    #[test]
    fn test_agrees_with_solve_attacks() {
        // The quick start's position, and those of the benchmark's
        // `vct_black` and `vct_white`.
        let cases = [
            ("H8,H7,I9,G7,J8,J9,G9,F10", Player::Black, 5, 3),
            (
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
                Player::Black,
                4,
                1,
            ),
            (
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
                Player::White,
                4,
                1,
            ),
        ];
        for (moves, attacker, limit, threat_limit) in cases {
            let board: Board = moves.parse().unwrap();
            let mut solver = DFPNSVCTSolver::new();
            let state = &mut VCTState::from_board(&board, attacker, limit, threat_limit);
            let limits = SolveLimits::new(limit).with_threat_limit(threat_limit);
            let mut proven = 0;
            for (attack, answer) in solver.solve_attacks(state, 1_000_000) {
                let Some(answer) = answer else { continue };
                let (result, _) = solve_attack(
                    VCTDFPNS,
                    &board,
                    attacker,
                    attack,
                    limits,
                    PathOptions::new(),
                );
                assert_eq!(result.is_proven(), answer, "{moves} {attack}");
                if let Outcome::Proven(mate) = result {
                    proven += 1;
                    assert_eq!(mate.path[0], attack);
                    assert!(mate.n_attacks() <= limit);
                    assert_replays(&board, attacker, &mate);
                }
            }
            assert!(proven > 0, "{moves}");
        }
    }

    /// `mate` plays on `board` from `attacker` on, every move legal, every
    /// four of either side blocked, and the defender lost at its end.
    fn assert_replays(board: &Board, attacker: Player, mate: &Mate) {
        let mut game = Game::new(board, attacker);
        for (i, &p) in mate.path.iter().enumerate() {
            assert!(game.board().stone(p).is_none(), "{p} occupied");
            assert!(!game.is_forbidden_move(p), "{p} forbidden");
            if i > 0
                && let Some(Forced(forced)) = game.check_event()
            {
                assert_eq!(p, forced, "{p} ignores a four");
            }
            game.play(Some(p));
        }
        let five = game.board().rows(attacker, Five).next().is_some();
        let lost = matches!(game.check_event(), Some(Defeated(_)));
        assert!(five || lost, "not lost after {}", Points(mate.path.clone()));
    }

    /// On the benchmark's `vcf_black`, every point as the attack: the first
    /// move of `solve`'s VCF is proven, and every proven one replays as a
    /// win starting with it, with as many attacks at most as the limit.
    #[test]
    fn test_vcf_every_attack() {
        let board: Board = "
             . . . . . . . . . . . . . . .
             . . . . . . . . x . . o . . .
             . . . . o . x o . . . . . . .
             . . . . . . . o . . x . . . .
             . . . . . . . x o . . x . . .
             . . . . . . o o x . o . . . .
             . . . . . x . x x o . x . . .
             . . . . . . . o o x . . . . .
             . . . . . . . . . . . . . . .
             . . . . . . . . . . . . . . .
             . . . . . . . . . . . . . . .
             . . . . . . . . . . . . . . .
             . . . . . . . . . . . . . . .
             . . . . . . . . . . . . . . .
             . . . . . . . . . . . . . . .
            "
        .parse()
        .unwrap();
        let limits = SolveLimits::new(12);
        let first = solve(VCFDFS, &board, Player::Black, limits)
            .into_mate()
            .unwrap()
            .path[0];
        let mut proven = vec![];
        for y in 0..15 {
            for x in 0..15 {
                let attack = Point(x, y);
                let options = PathOptions::new().with_drop_redundant_four(true);
                let (result, _) =
                    solve_attack(VCFDFS, &board, Player::Black, attack, limits, options);
                if let Outcome::Proven(mate) = result {
                    assert_eq!(mate.path[0], attack);
                    assert!(mate.n_attacks() <= limits.limit);
                    assert_replays(&board, Player::Black, &mate);
                    proven.push(attack);
                }
            }
        }
        assert!(proven.contains(&first), "{}", Points(proven));
    }
}
