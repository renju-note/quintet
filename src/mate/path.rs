use super::budget::NodeBudget;
use super::game::*;
use super::mate::Mate;
use super::outcome::Outcome;
use super::solve::{
    SolveLimits, SolveMode, SolveMode::*, SolveResult, SolveStats, solve_with_budget,
    solve_with_stats,
};
use super::solver::Solver;
use super::state::State;
use super::vcf::{DFSSolver, VCFState};
use super::vct::{
    AUTO_LIMIT, DFPNSVCTSolver, DFSVCTSolver, PNSVCTSolver, ThresholdPolicy, VCTSolver, VCTState,
};
use crate::board::RowKind::*;
use crate::board::*;

/// How [`solve_path`] trims the winning path it reports, for a reader
/// rather than for the search. The default changes nothing.
///
/// Both may be set: the path is made shortest first, then its redundant
/// fours are dropped.
#[derive(Debug, PartialEq, Eq, Clone, Copy, Default)]
#[non_exhaustive]
pub struct PathOptions {
    /// Report the mate proven at the smallest limit the solver proves one:
    /// the fewest attacks against the defender's best replies. Costs further
    /// searches, on the same budget.
    pub shortest: bool,
    /// Drop each four that the path does not need, with the block of it: a
    /// four of the attacker's that only delays the win, and a counter-four
    /// of the defender's, played against a threat, that only delays the
    /// defence. Threats (attacks that are not fours) are kept. Checked by
    /// replaying the shorter path (see [`solve_path`]).
    pub drop_redundant_four: bool,
}

impl PathOptions {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_shortest(self, shortest: bool) -> Self {
        Self { shortest, ..self }
    }

    pub fn with_drop_redundant_four(self, drop_redundant_four: bool) -> Self {
        Self {
            drop_redundant_four,
            ..self
        }
    }

    fn any(&self) -> bool {
        self.shortest || self.drop_redundant_four
    }
}

/// [`solve_with_stats`], with the winning path trimmed by `options`.
///
/// The answer is the one `solve` gives: the options only change which path
/// a proof is reported with, and a path they leave is as much a win as the
/// one `solve` returns. The work they take is counted in the statistics and
/// spends the same budget; when the budget runs out they stop and the path
/// they have reached is reported, so a proof is never lost to them.
///
/// - `shortest` finds the smallest limit at which the solver proves a mate,
///   under the same `threat_limit`, and reports the path proven there: the
///   mate that is shortest against the defender's best replies, which is not
///   always the one with the shortest path. It bisects between 0 and the
///   limit, taking a proof to hold at every larger limit and a disproof at
///   every smaller one (exact from where decisions carry between limits,
///   docs/06-solver-vct §4); it asks the path's own length first.
/// - `drop_redundant_four` tries to drop each counter-four of the
///   defender's with the attacker's block of it, from the last on, then,
///   from the first attack on, each attack that is a four with the
///   defender's block of it, and keeps every drop after which the path
///   still holds when replayed from the board. Threats are never dropped.
///   A counter-four is tried only against a threat and when the block of it
///   is not a four itself, so that the defence after it is still one
///   against the threat. The path holds when:
///   - every forced move — the block of a four, of either side — is the one
///     the path plays, and no side to move has a five to make instead;
///   - after every threat later than the dropped four, the attacker is still
///     proven to win against every defence within the limit the path was
///     proven at, less the attacks played: the four's two stones are gone
///     from the board it is played on (a VCT search, VCT modes only). A four
///     with no threat after it, the common case of a VCF closing the path,
///     is checked by the replay alone;
///   - the last attack wins at once (fours the defender cannot both block,
///     or a block that is a forbidden move).
///
///   The defences shown are ones the path had: where a counter-four is
///   dropped, the threat is answered by the defence that followed the
///   block of it. After a threat they are one defence among those the proof
///   answers.
///
/// `VCTAUTO` searches at [`AUTO_LIMIT`], and the options act under the
/// `threat_limit` its mate was proven under: `shortest` bisects between 0
/// and `AUTO_LIMIT`, asking the path's own length first. Its mate is often
/// longer than it needs, and proving that no shorter one exists is the
/// costly part: a caller who wants any mate fast asks without options. The
/// reserved modes ignore the options.
///
/// ```
/// use quintet::board::{Board, Player};
/// use quintet::mate::{PathOptions, SolveLimits, SolveMode, solve_path};
///
/// let board: Board = "H8,I9,J9,H7".parse().unwrap();
/// let limits = SolveLimits::new(3);
/// let options = PathOptions::new().with_shortest(true).with_drop_redundant_four(true);
/// let (result, _) = solve_path(SolveMode::VCFDFS, &board, Player::Black, limits, options);
/// assert!(result.is_disproven());
/// ```
pub fn solve_path(
    mode: SolveMode,
    board: &Board,
    attacker: Player,
    limits: SolveLimits,
    options: PathOptions,
) -> (SolveResult, SolveStats) {
    if !options.any() || matches!(mode, VCFIDDFS | VCTIDDFS) {
        return solve_with_stats(mode, board, attacker, limits);
    }
    let mut budget = limits.budget();
    let (outcome, memo_len) = solve_trimmed(mode, board, attacker, limits, options, &mut budget);
    let stats = SolveStats {
        nodes: budget.nodes(),
        memo_len,
    };
    (outcome, stats)
}

/// [`solve_path`] bounded by a caller-supplied [`NodeBudget`] (which may
/// carry a node cap, a stop signal such as a deadline, or both), as
/// [`solve_with_budget`]. `limits.max_nodes` is ignored in favour of
/// `budget`.
///
/// The search and the trimming spend the same budget: when it runs out
/// while the path is being trimmed, the path reached so far is reported.
///
/// ```
/// use quintet::board::{Board, Player};
/// use quintet::mate::{NodeBudget, PathOptions, SolveLimits, SolveMode, solve_path_with_budget};
///
/// let board: Board = "G8,H8,I8/G1,H1".parse().unwrap();
/// let stop = || false;
/// let mut budget = NodeBudget::unlimited().with_stop(&stop);
/// let options = PathOptions::new().with_shortest(true);
/// let result = solve_path_with_budget(
///     SolveMode::VCFDFS,
///     &board,
///     Player::Black,
///     SolveLimits::new(5),
///     options,
///     &mut budget,
/// );
/// assert!(result.is_proven());
/// ```
pub fn solve_path_with_budget(
    mode: SolveMode,
    board: &Board,
    attacker: Player,
    limits: SolveLimits,
    options: PathOptions,
    budget: &mut NodeBudget<'_>,
) -> SolveResult {
    if !options.any() || matches!(mode, VCFIDDFS | VCTIDDFS) {
        return solve_with_budget(mode, board, attacker, limits, budget);
    }
    solve_trimmed(mode, board, attacker, limits, options, budget).0
}

/// The search and trimming of [`solve_path`] on `budget`, with any option
/// set and a mode that searches, and how much the solver's memos hold
/// afterwards.
fn solve_trimmed(
    mode: SolveMode,
    board: &Board,
    attacker: Player,
    limits: SolveLimits,
    options: PathOptions,
    budget: &mut NodeBudget,
) -> (SolveResult, usize) {
    let threat_limit = limits.threat_limit;
    let vcf = |limit| VCFState::from_board(board, attacker, limit);
    let vct = |limit| VCTState::from_board(board, attacker, limit, threat_limit);
    // After an attack that is not a four: does the attacker win against
    // every defence, with `left` attacks more?
    fn vct_wins<P: ThresholdPolicy>(
        attacker: Player,
        threat_limit: u8,
    ) -> impl FnMut(&mut VCTSolver<P>, &Board, u8, &mut NodeBudget) -> bool {
        move |solver, board, left, budget| {
            let state = &mut VCTState::defending(board, attacker, left, threat_limit);
            solver.search(state, budget)
        }
    }
    let never = |_: &mut DFSSolver, _: &Board, _: u8, _: &mut NodeBudget| false;
    match mode {
        VCFDFS => trimmed(
            DFSSolver::new(),
            limits.limit,
            vcf,
            options,
            false,
            never,
            budget,
        ),
        VCTDFS => {
            let wins = vct_wins(attacker, threat_limit);
            trimmed(
                DFSVCTSolver::new(),
                limits.limit,
                vct,
                options,
                true,
                wins,
                budget,
            )
        }
        VCTPNS => {
            let wins = vct_wins(attacker, threat_limit);
            trimmed(
                PNSVCTSolver::new(),
                limits.limit,
                vct,
                options,
                true,
                wins,
                budget,
            )
        }
        VCTDFPNS => {
            let wins = vct_wins(attacker, threat_limit);
            trimmed(
                DFPNSVCTSolver::new(),
                limits.limit,
                vct,
                options,
                true,
                wins,
                budget,
            )
        }
        VCTAUTO => {
            let mut solver = DFPNSVCTSolver::new();
            match solver.solve_auto_under(board, attacker, budget) {
                // Trimmed under the `threat_limit` the mate was proven under.
                (Outcome::Proven(mate), Some(threat_limit)) => trim(
                    solver,
                    mate,
                    AUTO_LIMIT,
                    |limit| VCTState::from_board(board, attacker, limit, threat_limit),
                    options,
                    true,
                    vct_wins(attacker, threat_limit),
                    budget,
                ),
                (outcome, _) => (outcome, solver.memo_len()),
            }
        }
        VCFIDDFS | VCTIDDFS => unreachable!("answered by the caller"),
    }
}

/// The steps of [`solve_path`] on `solver`, whose root at each limit
/// `state` builds, and how much its memos hold afterwards. `threats` says
/// whether an attack may be other than a four, and `wins(solver, board,
/// left, budget)` is the proof check of `drop_redundant_four` after such an
/// attack.
fn trimmed<S: Solver>(
    mut solver: S,
    limit: u8,
    state: impl Fn(u8) -> S::State,
    options: PathOptions,
    threats: bool,
    wins: impl FnMut(&mut S, &Board, u8, &mut NodeBudget) -> bool,
    budget: &mut NodeBudget,
) -> (Outcome<Mate>, usize) {
    let outcome = solver.solve(&mut state(limit), budget);
    let Outcome::Proven(mate) = outcome else {
        return (outcome, solver.memo_len());
    };
    trim(solver, mate, limit, state, options, threats, wins, budget)
}

/// The options of [`solve_path`] applied to `mate`, which `solver` proved
/// at `limit`: see [`trimmed`].
#[allow(clippy::too_many_arguments)]
fn trim<S: Solver>(
    mut solver: S,
    mut mate: Mate,
    limit: u8,
    state: impl Fn(u8) -> S::State,
    options: PathOptions,
    threats: bool,
    mut wins: impl FnMut(&mut S, &Board, u8, &mut NodeBudget) -> bool,
    budget: &mut NodeBudget,
) -> (Outcome<Mate>, usize) {
    let root = state(limit);
    let mut proven_at = limit;
    if options.shortest {
        (mate, proven_at) = shortest(
            mate,
            limit,
            |limit, budget| solver.solve(&mut state(limit), budget),
            budget,
        );
    }
    if options.drop_redundant_four {
        let board = root.game().board();
        mate = drop_redundant_fours(
            board,
            root.attacker(),
            mate,
            proven_at,
            threats,
            0,
            |b, left| !budget.is_exhausted() && wins(&mut solver, b, left, budget),
        );
    }
    (Outcome::Proven(mate), solver.memo_len())
}

/// The smallest limit at which `solve_at` proves a mate, at most `limit`
/// where `mate` was proven, and the path it proves there, found by
/// bisection: a proof at one limit is taken to hold at every larger one, a
/// disproof at every smaller one. The first limit asked is the path's own
/// number of attacks, which is the answer more often than not. Stops where
/// it is when the budget runs out.
pub(super) fn shortest(
    mut mate: Mate,
    limit: u8,
    mut solve_at: impl FnMut(u8, &mut NodeBudget) -> Outcome<Mate>,
    budget: &mut NodeBudget,
) -> (Mate, u8) {
    // Proven at `hi`, not at `lo`.
    let (mut lo, mut hi) = (0, limit);
    let mut first = true;
    while hi - lo > 1 && !budget.is_exhausted() {
        let mid = if first {
            mate.n_attacks().clamp(lo + 1, hi - 1)
        } else {
            lo + (hi - lo) / 2
        };
        first = false;
        match solve_at(mid, budget) {
            Outcome::Proven(shorter) => (mate, hi) = (shorter, mid),
            Outcome::Disproven => lo = mid,
            Outcome::Unknown => break,
        }
    }
    (mate, hi)
}

/// `mate`, proven at `limit`, with every four, and the block of it, that
/// it does not need dropped: the defender's counter-fours from the last
/// on, then the attacker's fours from the first on. See [`solve_path`].
/// `threats` says whether an attack may be other than a four, and
/// `wins(board, left)` whether the attacker, after such an attack on
/// `board`, wins against every defence with `left` attacks more. The first
/// `kept` attacks are never dropped (the counter-fours after them may be).
pub(super) fn drop_redundant_fours(
    board: &Board,
    attacker: Player,
    mut mate: Mate,
    limit: u8,
    threats: bool,
    kept: usize,
    mut wins: impl FnMut(&Board, u8) -> bool,
) -> Mate {
    // A counter-four answers a threat, so there is none without threats.
    // From the last on: of a run of them, a later one may be a four only
    // with the earlier ones on the board. The block of one is never the
    // last attack, which is the one that wins.
    let counters = if threats { mate.path.len() } else { 0 };
    for j in (1..counters.saturating_sub(2)).step_by(2).rev() {
        // Against a threat (not a four), and the block of it is no four:
        // the defence after it then answers the threat.
        if !is_four(board, attacker, &mate.path, j)
            || is_four(board, attacker, &mate.path, j - 1)
            || is_four(board, attacker, &mate.path, j + 1)
        {
            continue;
        }
        let mut path = mate.path.clone();
        path.drain(j..j + 2);
        // The threat before it is played on the same board as before: only
        // the attacks after the block need checking again.
        if let Some(end) = replay(
            board,
            attacker,
            &path,
            limit,
            threats,
            j.div_ceil(2),
            &mut wins,
        ) {
            mate = Mate::new(end, path);
        }
    }
    let mut i = kept;
    // The last attack is the one that wins; it is never dropped.
    while 2 * i + 1 < mate.path.len() {
        if !is_four(board, attacker, &mate.path, 2 * i) {
            i += 1;
            continue;
        }
        let mut path = mate.path.clone();
        path.drain(2 * i..2 * i + 2);
        // The attacks before the dropped four are played on the same board
        // as before: only those after it need checking again.
        match replay(board, attacker, &path, limit, threats, i, &mut wins) {
            Some(end) => mate = Mate::new(end, path),
            None => i += 1,
        }
    }
    mate
}

/// Whether the `k`-th move of `path`, played from `board` by the attacker
/// first, makes a four: the reply to it is forced.
fn is_four(board: &Board, attacker: Player, path: &[Point], k: usize) -> bool {
    let side = |j: usize| [attacker, attacker.opponent()][j % 2];
    let mut board = board.clone();
    for (j, &p) in path[..=k].iter().enumerate() {
        board.put(side(j), p);
    }
    board.four_eyes_on(path[k], side(k)).next().is_some()
}

/// How `path` ends if it holds when played from `board` within
/// `limit` attacks (see [`solve_path`]), `None` if it does not. Threats
/// from the `check_from`-th attack on are proven again with `wins`; the
/// ones before it are taken as proven.
fn replay(
    board: &Board,
    attacker: Player,
    path: &[Point],
    limit: u8,
    threats: bool,
    check_from: usize,
    wins: &mut impl FnMut(&Board, u8) -> bool,
) -> Option<End> {
    let defender = attacker.opponent();
    let mut game = Game::new(board, attacker);
    for (i, &p) in path.iter().enumerate() {
        let attacking = i % 2 == 0;
        let side = if attacking { attacker } else { defender };
        if game.board().stone(p).is_some() || game.is_forbidden_move(p) {
            return None;
        }
        // The other side's four must be blocked, here or not at all.
        match game.check_event() {
            Some(Forced(q)) if q != p => return None,
            Some(Defeated(_)) => return None,
            _ => {}
        }
        // Nobody passes up a five.
        if game.board().rows(side, Four).next().is_some() {
            return None;
        }
        game.play(Some(p));
        if !attacking {
            continue;
        }
        let last = i + 1 == path.len();
        match game.check_event() {
            Some(Defeated(end)) => return last.then_some(end),
            _ if last => return None,
            Some(Forced(_)) => {}
            None => {
                // The other defences may need more attacks than the path
                // shows: as many as the proof had.
                if !threats {
                    return None;
                }
                let left = limit.saturating_sub(1 + (i / 2) as u8);
                if i / 2 >= check_from && !wins(game.board(), left) {
                    return None;
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::Player::{Black, White};

    fn points(s: &str) -> Vec<Point> {
        s.parse::<Points>().unwrap().0
    }

    fn path(m: &Mate) -> String {
        Points(m.path.clone()).to_string()
    }

    /// An independent check of a path, with fresh solvers: every move is
    /// legal on an empty point, and after each attack the attacker wins
    /// against every defence within `limit` less the attacks played.
    fn holds(board: &Board, attacker: Player, m: &Mate, limit: u8, threat_limit: u8) -> bool {
        let mut b = board.clone();
        for (i, &p) in m.path.iter().enumerate() {
            let side = if i % 2 == 0 {
                attacker
            } else {
                attacker.opponent()
            };
            if b.stone(p).is_some() || (side.is_black() && b.forbidden(p).is_some()) {
                return false;
            }
            b.put(side, p);
            if i % 2 == 0 {
                let left = limit.saturating_sub(1 + (i / 2) as u8);
                let state = &mut VCTState::defending(&b, attacker, left, threat_limit.max(1));
                let mut solver = DFPNSVCTSolver::new();
                if !solver.search(state, &mut NodeBudget::unlimited()) {
                    return false;
                }
            }
        }
        m.path.len() % 2 == 1
    }

    /// A four the path does not need is dropped with its block; the four
    /// that wins is kept.
    #[test]
    fn test_drop_redundant_four() {
        // Black's B5 is a four (B2-B5, White on B1) blocked at B6; K8 then
        // makes the straight four H8-K8 on its own.
        let board: Board = "H8,I8,J8,B2,B3,B4/B1,O15,N15".parse().unwrap();
        let mate = Mate::new(End::NoDefence, points("B5,B6,K8"));
        let m = drop_redundant_fours(&board, Black, mate, 2, false, 0, |_, _| false);
        assert_eq!(path(&m), "K8");
        assert!(matches!(m.end, Fours(_, _)));
        // A path that needs its first four keeps it: without B5 there is no
        // five at B6 to threaten.
        let mate = Mate::new(End::NoDefence, points("B5,B6,B7"));
        assert_eq!(
            path(&drop_redundant_fours(
                &board,
                Black,
                mate,
                2,
                false,
                0,
                |_, _| false
            )),
            "B5,B6,B7"
        );
    }

    /// A counter-four the path does not need is dropped with its block, the
    /// last of a run of them first; one whose block is a four is kept.
    #[test]
    fn test_drop_redundant_counter_four() {
        // Black's J8 is an open three. White's O4 and A4 are fours (O1-O4
        // and A1-A4), blocked at O5 and A5; whatever White plays then, K8
        // makes the straight four H8-K8.
        let board: Board = "H8,I8/O1,O2,O3,A1,A2,A3".parse().unwrap();
        let drop = |mate| drop_redundant_fours(&board, Black, mate, 4, true, 0, |_, _| true);
        let m = drop(Mate::new(End::NoDefence, points("J8,O4,O5,A4,A5,A15,K8")));
        assert_eq!(path(&m), "J8,A15,K8");
        assert!(matches!(m.end, Fours(_, _)));
        // Without threats, there is no counter-four to drop.
        let mate = Mate::new(End::NoDefence, points("J8,O4,O5,A15,K8"));
        let m = drop_redundant_fours(&board, Black, mate, 4, false, 0, |_, _| true);
        assert_eq!(path(&m), "J8,O4,O5,A15,K8");
        // Black's block at O5 makes the four O5-O8, which White blocks at
        // O9: that is no defence against the three, so the pair is kept.
        let board: Board = "H8,I8,O6,O7,O8/O1,O2,O3".parse().unwrap();
        let mate = Mate::new(End::NoDefence, points("J8,O4,O5,O9,K8"));
        let m = drop_redundant_fours(&board, Black, mate, 4, true, 0, |_, _| true);
        assert_eq!(path(&m), "J8,O4,O5,O9,K8");
    }

    /// Without options the call is `solve_with_stats`; a position without a
    /// mate, or a search cut short, is answered the same with them.
    #[test]
    fn test_options_leave_the_answer() {
        let board: Board = "H8,I9,J9,H7".parse().unwrap();
        let both = PathOptions::new()
            .with_shortest(true)
            .with_drop_redundant_four(true);
        for mode in [VCFDFS, VCTDFPNS, VCTAUTO] {
            let limits = SolveLimits::new(3).with_threat_limit(1);
            let plain = solve_with_stats(mode, &board, Black, limits);
            assert_eq!(
                solve_path(mode, &board, Black, limits, PathOptions::new()),
                plain
            );
            assert_eq!(solve_path(mode, &board, Black, limits, both).0, plain.0);
        }
        let limits = SolveLimits::new(4).with_threat_limit(1).with_max_nodes(5);
        let board = vct_board();
        assert!(
            solve_path(VCTDFPNS, &board, Black, limits, both)
                .0
                .is_unknown()
        );
    }

    /// DFS finds a longer VCF first; the shortest is the straight four.
    #[test]
    fn test_shortest_vcf() {
        let board: Board = "F10,G9,G10,G11,H5,H8,J10,K5,L5/D7,D9,D10,E11,I8,J6,J11,L4,L7"
            .parse()
            .unwrap();
        let limits = SolveLimits::new(5);
        let options = PathOptions::new().with_shortest(true);
        let plain = solve_path(VCFDFS, &board, Black, limits, PathOptions::new()).0;
        assert_eq!(path(plain.mate().unwrap()), "G7,G8,I9");
        let short = solve_path(VCFDFS, &board, Black, limits, options).0;
        assert_eq!(path(short.mate().unwrap()), "G8");
    }

    /// With a budget: the same path as [`solve_path`], and a stop while the
    /// path is trimmed keeps the proof, with the path reached.
    #[test]
    fn test_solve_path_with_budget() {
        let board: Board = "F10,G9,G10,G11,H5,H8,J10,K5,L5/D7,D9,D10,E11,I8,J6,J11,L4,L7"
            .parse()
            .unwrap();
        let limits = SolveLimits::new(5);
        let options = PathOptions::new().with_shortest(true);
        let never = || false;
        let mut budget = NodeBudget::unlimited().with_stop(&never);
        let short = solve_path_with_budget(VCFDFS, &board, Black, limits, options, &mut budget);
        assert_eq!(path(short.mate().unwrap()), "G8");
        let (expected, stats) = solve_path(VCFDFS, &board, Black, limits, options);
        assert_eq!(short, expected);
        assert_eq!(budget.nodes(), stats.nodes);

        // Stopped once the plain search has spent its nodes: in the trimming.
        let plain_nodes = solve_path(VCFDFS, &board, Black, limits, PathOptions::new())
            .1
            .nodes;
        let mut budget = NodeBudget::new(plain_nodes + 1);
        let stopped = solve_path_with_budget(VCFDFS, &board, Black, limits, options, &mut budget);
        assert!(budget.is_exhausted());
        assert_eq!(path(stopped.mate().unwrap()), "G7,G8,I9");
    }

    /// A VCT asked with four attacks more than it needs: each option
    /// shortens the path, and every path still holds.
    #[test]
    fn test_vct_paths_hold() {
        let board = game_board();
        let limits = SolveLimits::new(8).with_threat_limit(2);
        let mut lengths = vec![];
        for (shortest, drop) in [(false, false), (true, false), (false, true), (true, true)] {
            let options = PathOptions::new()
                .with_shortest(shortest)
                .with_drop_redundant_four(drop);
            let (result, _) = solve_path(VCTDFPNS, &board, White, limits, options);
            let mate = result.into_mate().expect("a VCT");
            assert!(
                holds(&board, White, &mate, 8, 2),
                "{options:?}: {}",
                path(&mate)
            );
            lengths.push(mate.n_attacks());
        }
        let plain = lengths[0];
        assert!(lengths[1..].iter().all(|&n| n < plain), "{lengths:?}");
        // The shortest is the 4 attacks the case is known for.
        assert_eq!(lengths[1], 4);
    }

    /// `VCTAUTO` finds a longer VCT than it needs; `shortest` brings it
    /// down to the 4 attacks of the case, and the path still holds.
    #[test]
    fn test_shortest_auto() {
        let board = game_board();
        let limits = SolveLimits::new(0).with_max_nodes(1_000_000);
        let options = PathOptions::new().with_shortest(true);
        let plain = solve_path(VCTAUTO, &board, White, limits, PathOptions::new()).0;
        let (short, stats) = solve_path(VCTAUTO, &board, White, limits, options);
        let (plain, short) = (plain.into_mate().unwrap(), short.into_mate().unwrap());
        assert!(plain.n_attacks() > 4, "{}", path(&plain));
        assert_eq!(short.n_attacks(), 4, "{}", path(&short));
        assert!(holds(&board, White, &short, 4, 2), "{}", path(&short));
        assert!(stats.nodes <= 1_000_000);
    }

    /// The board of `vct_board` in `solve.rs`'s tests.
    fn vct_board() -> Board {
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
        "
        .parse()
        .unwrap()
    }

    /// `benches/cases/vct_game_white_l04_2.txt`: White's shortest VCT
    /// needs 4 attacks (`threat_limit` 2).
    fn game_board() -> Board {
        "
         . . . . . . . . . . . . . . .
         . . . . . x . x . . . . . . .
         . . . . . o x o o o x . . . .
         . . o . . o . o x x x o . . .
         . . . x . o x o o o . x . . .
         . . . . x o o o x x o . . . .
         . . . x o x x x x o x . . . .
         . . x . o x . o . . o . . . .
         . . . . o x . o . . o . . . .
         . . o x o o x o . . . . . . .
         . . o x x x x o . . . . . . .
         . . . . x . . . . . . . . . .
         . . . . . . . . . . . . . . .
         . . . . . . . . . . . . . . .
         . . . . . . . . . . . . . . .
        "
        .parse()
        .unwrap()
    }
}
