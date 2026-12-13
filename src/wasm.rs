//! The JS entry points (`wasm-bindgen`), published to npm as
//! `@renju-note/quintet`.
//!
//! Points cross the boundary as `u8` codes (`x * 15 + y`, see
//! [`encode_xy`]), a mode as its [`SolveMode`] code. Every `solve*`
//! function answers a [`Solution`], or `undefined` for input it cannot read:
//! an unknown mode code, or a point code out of range.

use super::board::*;
use super::mate;
use super::mate::SolveMode::{self, VCFDFS, VCTAUTO, VCTDFPNS, VCTDFS};
use std::convert::{From, TryFrom};
use wasm_bindgen::prelude::*;

/// What a search concluded: [`mate::Outcome`] without its payload.
#[wasm_bindgen]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// The attacker has a mate: [`Solution::path`] is its winning line.
    Proven = 0,
    /// The attacker has no mate within the limits.
    Disproven = 1,
    /// The search gave up before deciding: the node budget ran out, or the
    /// mode is a reserved one.
    Unknown = 2,
}

/// The answer of a `solve*` function.
///
/// A `wasm-bindgen` class: the garbage collector frees it (the bindings
/// register it with a `FinalizationRegistry`), and `free()` frees it at
/// once.
#[wasm_bindgen]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Solution {
    verdict: Verdict,
    path: Box<[u8]>,
    nodes: u64,
}

#[wasm_bindgen]
impl Solution {
    #[wasm_bindgen(getter)]
    pub fn verdict(&self) -> Verdict {
        self.verdict
    }

    /// The winning line as point codes, attacker first, when the verdict is
    /// [`Verdict::Proven`]; empty otherwise.
    #[wasm_bindgen(getter)]
    pub fn path(&self) -> Box<[u8]> {
        self.path.clone()
    }

    /// The nodes the search visited ([`mate::SolveStats::nodes`]). A `number`
    /// in JS: exact up to 2^53.
    #[wasm_bindgen(getter)]
    pub fn nodes(&self) -> f64 {
        self.nodes as f64
    }
}

impl Solution {
    fn new(result: mate::SolveResult, stats: mate::SolveStats) -> Self {
        let (verdict, path) = match result {
            mate::Outcome::Proven(mate) => (Verdict::Proven, mate.path),
            mate::Outcome::Disproven => (Verdict::Disproven, vec![]),
            mate::Outcome::Unknown => (Verdict::Unknown, vec![]),
        };
        Self {
            verdict,
            path: <Vec<u8>>::from(Points(path)).into_boxed_slice(),
            nodes: stats.nodes,
        }
    }
}

/// Searches with the mode of code `mode` ([`SolveMode`]): `undefined` for an
/// unknown code or a bad point code.
#[wasm_bindgen]
pub fn solve(
    mode: u8,
    limit: u8,
    blacks: &[u8],
    whites: &[u8],
    black: bool,
    threat_limit: u8,
) -> Option<Solution> {
    let mode = SolveMode::try_from(mode).ok()?;
    solve_mode(mode, limit, blacks, whites, black, threat_limit)
}

/// [`solve`] with the code `0`.
#[wasm_bindgen]
pub fn solve_vcf(blacks: &[u8], whites: &[u8], black: bool, limit: u8) -> Option<Solution> {
    solve_mode(VCFDFS, limit, blacks, whites, black, limit)
}

/// [`solve`] with the code `10` and `threat_limit = limit`.
#[wasm_bindgen]
pub fn solve_vct(blacks: &[u8], whites: &[u8], black: bool, limit: u8) -> Option<Solution> {
    solve_mode(VCTDFS, limit, blacks, whites, black, limit)
}

/// [`solve`] with the code `16` and `threat_limit = limit`.
#[wasm_bindgen]
pub fn solve_vct_dfpn(blacks: &[u8], whites: &[u8], black: bool, limit: u8) -> Option<Solution> {
    solve_mode(VCTDFPNS, limit, blacks, whites, black, limit)
}

/// A VCT by df-pn with no `limit` or `threat_limit`: only `max_nodes` bounds
/// the search (`SolveMode::VCTAUTO`, the code `17`).
#[wasm_bindgen]
pub fn solve_vct_auto(
    blacks: &[u8],
    whites: &[u8],
    black: bool,
    max_nodes: u32,
) -> Option<Solution> {
    let limits = mate::SolveLimits::new(0).with_max_nodes(max_nodes.into());
    solve_limits(VCTAUTO, limits, blacks, whites, black)
}

/// [`solve`] with the mode already decoded.
fn solve_mode(
    mode: SolveMode,
    limit: u8,
    blacks: &[u8],
    whites: &[u8],
    black: bool,
    threat_limit: u8,
) -> Option<Solution> {
    let limits = mate::SolveLimits::new(limit).with_threat_limit(threat_limit);
    solve_limits(mode, limits, blacks, whites, black)
}

fn solve_limits(
    mode: SolveMode,
    limits: mate::SolveLimits,
    blacks: &[u8],
    whites: &[u8],
    black: bool,
) -> Option<Solution> {
    let blacks = Points::try_from(blacks).ok()?;
    let whites = Points::try_from(whites).ok()?;
    let board = Board::from_stones(&blacks, &whites);
    let (result, stats) = mate::solve_with_stats(mode, &board, Player::from(black), limits);
    Some(Solution::new(result, stats))
}

/// What [`encode_xy`] answers for a point off the board: no point's code,
/// so `decode_x` / `decode_y` answer `undefined` for it, and every `solve*`
/// given it answers `undefined`.
const NO_POINT: u8 = u8::MAX;

/// The code of the point `(x, y)`: `x * 15 + y`, both `0..15`. Off the
/// board, `255`, which is no point's code.
///
/// Not `undefined`: copied into the `Uint8Array` a `solve*` takes, it would
/// become `0`, the code of A1.
#[wasm_bindgen]
pub fn encode_xy(x: u8, y: u8) -> u8 {
    Point::new(x, y).map_or(NO_POINT, u8::from)
}

/// The `x` of the point of `code`, or `undefined` if `code` is not one
/// (`225` or more).
#[wasm_bindgen]
pub fn decode_x(code: u8) -> Option<u8> {
    Point::try_from(code).ok().map(|p| p.0)
}

/// The `y` of the point of `code`, or `undefined` if `code` is not one.
#[wasm_bindgen]
pub fn decode_y(code: u8) -> Option<u8> {
    Point::try_from(code).ok().map(|p| p.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_encode_decode() {
        // E6: `x * 15 + y`, the same code as `u8::from(Point)`.
        assert_eq!(encode_xy(4, 5), 65);
        assert_eq!(encode_xy(14, 14), 224);
        // Off the board: no point's code, not that of another point (`x * 15
        // + y` would make (0, 15) the code of B1).
        for (x, y) in [(0, 15), (15, 0), (15, 15), (255, 255)] {
            let code = encode_xy(x, y);
            assert_eq!(code, 255, "({x}, {y})");
            assert_eq!((decode_x(code), decode_y(code)), (None, None));
        }
        assert_eq!((decode_x(65), decode_y(65)), (Some(4), Some(5)));
        assert_eq!((decode_x(224), decode_y(224)), (Some(14), Some(14)));
        // Not a point: `undefined` rather than a panic.
        assert_eq!((decode_x(225), decode_y(225)), (None, None));
        assert_eq!((decode_x(255), decode_y(255)), (None, None));
    }

    #[test]
    fn test_solve() {
        // Black H8-I8-J8 with White far away: Black has a VCF.
        let blacks = [encode_xy(7, 7), encode_xy(8, 7), encode_xy(9, 7)];
        let whites = [encode_xy(0, 0), encode_xy(0, 1)];

        // The path comes back as point codes, the same as `mate::solve`'s.
        let board = Board::from_stones(
            &Points::try_from(&blacks[..]).unwrap(),
            &Points::try_from(&whites[..]).unwrap(),
        );
        let limits = mate::SolveLimits::new(3).with_threat_limit(3);
        let (expected, stats) =
            mate::solve_with_stats(mate::SolveMode::VCFDFS, &board, Player::Black, limits);
        let expected = <Vec<u8>>::from(Points(expected.into_mate().unwrap().path));
        let result = solve_vcf(&blacks, &whites, true, 3).unwrap();
        assert_eq!(result.verdict(), Verdict::Proven);
        assert_eq!(result.path().to_vec(), expected);
        assert_eq!(result.nodes(), stats.nodes as f64);
        assert_eq!(solve(0, 3, &blacks, &whites, true, 3), Some(result));

        // The fixed-mode functions are the codes 10 and 16.
        let vct = solve_vct(&blacks, &whites, true, 3).unwrap();
        assert_eq!(vct.verdict(), Verdict::Proven);
        assert_eq!(solve(10, 3, &blacks, &whites, true, 3), Some(vct));
        let dfpn = solve_vct_dfpn(&blacks, &whites, true, 3).unwrap();
        assert_eq!(dfpn.verdict(), Verdict::Proven);
        assert_eq!(solve(16, 3, &blacks, &whites, true, 3), Some(dfpn));

        // Only a budget: the same as the code 17.
        let auto = solve_vct_auto(&blacks, &whites, true, 100_000).unwrap();
        assert_eq!(auto.verdict(), Verdict::Proven);
        assert_eq!(solve(17, 3, &blacks, &whites, true, 3), Some(auto));

        // No mate for White, and giving up, are told apart.
        let none = solve_vcf(&blacks, &whites, false, 3).unwrap();
        assert_eq!(none.verdict(), Verdict::Disproven);
        assert!(none.path().is_empty());
        let gave_up = solve_vct_auto(&blacks, &whites, false, 1).unwrap();
        assert_eq!(gave_up.verdict(), Verdict::Unknown);
        assert!(gave_up.path().is_empty());

        // A reserved mode searches nothing.
        let reserved = solve(1, 3, &blacks, &whites, true, 3).unwrap();
        assert_eq!(reserved.verdict(), Verdict::Unknown);

        // Bad input is `undefined` rather than a panic.
        assert_eq!(solve(2, 3, &blacks, &whites, true, 3), None);
        assert_eq!(solve(0, 3, &[225], &whites, true, 3), None);
        assert_eq!(solve(0, 3, &blacks, &[255], true, 3), None);
        assert_eq!(solve(0, 3, &[encode_xy(0, 15)], &whites, true, 3), None);
    }
}
