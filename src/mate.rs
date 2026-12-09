//! The mate solvers: VCF (victory by continuous fours) and VCT (victory by
//! continuous threats).
//!
//! [`solve`] answers "does `attacker` have a mate on this board" in one
//! call. The pieces it is built from are public too, so that
//! a caller that asks many related questions can keep one solver — and the
//! tables it has filled — alive across them. They fit together like this:
//!
//! - A state is the question: a board, the attacker, the remaining limit,
//!   and for VCT the `threat_limit`. [`VCFState::from_board`] and
//!   [`VCTState::from_board`] make one with the attacker to move;
//!   [`VCTState::defending`] makes one with the defender to move.
//! - A [`Solver`] searches a state for a [`Mate`]. [`DFSSolver`] and
//!   [`IDDFSSolver`] search for VCFs, [`VCTSolver`] for VCTs, and the VCT
//!   solver has the VCF ones inside it, for telling threats apart from
//!   ordinary moves. Every solver memoizes across calls, keyed by the
//!   position, the turn, the remaining limit *and* the attacker, so one
//!   solver can be asked about both sides without its answers being
//!   confused. Each [`Solver::solve`] opens a new generation, which settles
//!   the memos at about two searches' worth however many searches are asked;
//!   [`Solver::clear`] throws the lot away, which nothing requires.
//! - [`NodeBudget`] bounds how much work a search may do, by node count
//!   and/or a caller stop signal ([`NodeBudget::with_stop`]). There is no
//!   built-in clock because everything here compiles for
//!   `wasm32-unknown-unknown`, so a caller with a time control passes a
//!   deadline predicate.
//!
//! [`VCTState::threat_defences`] lists the moves worth trying against a
//! threat that was found, for a caller that wants to defend.

mod attack;
mod budget;
mod game;
#[allow(clippy::module_inception)]
mod mate;
mod memo;
mod outcome;
mod path;
mod solve;
mod solver;
mod state;
mod vcf;
mod vct;

pub use attack::{solve_attack, solve_attack_with_budget};
pub use budget::NodeBudget;
pub use game::End;
pub use mate::Mate;
pub use outcome::{Outcome, Proof};
pub use path::{PathOptions, solve_path, solve_path_with_budget};
pub use solve::{
    SolveLimits, SolveMode, SolveResult, SolveStats, prove, prove_with_budget, prove_with_stats,
    solve, solve_with_budget, solve_with_stats, trivial_result,
};
pub use solver::Solver;
pub use vcf::{DFSSolver, IDDFSSolver, VCFState};
pub use vct::{
    AUTO_LIMIT, DFPNSThreshold, DFPNSVCTSolver, DFSThreshold, DFSVCTSolver, MoveStatus,
    PNSThreshold, PNSVCTSolver, ProofTree, RootMove, RootReport, VCTSolver, VCTState,
};
