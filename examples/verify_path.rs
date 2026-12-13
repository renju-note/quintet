//! Checks that a benchmark case's winning path is a mate, without trusting
//! the VCT solver's choice of defences.
//!
//! The path is walked from the case's board. At every defender's turn, every
//! empty point the defender may play is tried, and each one must lose:
//!
//! - The defender making five fails the check.
//! - A defence that leaves the attacker a five elsewhere loses at once.
//! - The defence the path plays is followed along the path.
//! - Any other defence needs a win of the attacker's within the limit left:
//!   a VCF, else (VCT modes) a VCT under the case's `threat_limit`. The path
//!   the solver finds is checked in the same way, so no solver answer is
//!   taken on trust: a solver only proposes paths.
//!
//! A path that ends without a five (two fours, or a four on a forbidden
//! point) is finished the same way. `limit` counts the attacker's moves
//! before the five. `vct_auto` cases have none (`AUTO_LIMIT`), and look for
//! a VCT off the path with `vct_auto` itself, within `AUTO_MAX_NODES`. In
//! `vcf` modes every attack must also be a four. A position
//! proven once is not checked again (memo by Zobrist hash and limit).
//!
//! ```sh
//! cargo run --release --example verify_path -- benches/cases/vct_black.txt
//! cargo run --release --example verify_path -- benches/cases/vct_black.txt F10,G9,I10,G10,H12,H11,G12
//! cargo run --release --example verify_path -- benches/cases/vct_*.txt   # each case with a path
//! ```

use quintet::board::RowKind::*;
use quintet::board::*;
use quintet::mate::*;
use std::collections::HashMap;
use std::fs;
use std::process::ExitCode;

/// The node budget of each `vct_auto` search for a defence off the path.
const AUTO_MAX_NODES: u64 = 1_000_000;

/// What a check needs from a case file of `benches/cases/`.
struct Case {
    mode: SolveMode,
    attacker: Player,
    limit: u8,
    threat_limit: u8,
    path: Option<Vec<Point>>,
    board: Board,
}

/// The `key: value` header and the board after `board:`, as
/// `benches/solvers.rs` reads them.
fn parse_case(text: &str) -> Result<Case, String> {
    let (head, board) = text.split_once("board:").ok_or("missing `board:`")?;
    let mut fields = HashMap::new();
    for entry in head.lines().map(str::trim) {
        if entry.is_empty() || entry.starts_with('#') {
            continue;
        }
        let (key, value) = entry
            .split_once(':')
            .ok_or_else(|| format!("expected `key: value`, got `{entry}`"))?;
        fields.insert(key.trim(), value.trim());
    }
    let field = |key: &str| fields.get(key).copied();
    let required = |key: &str| field(key).ok_or_else(|| format!("missing `{key}:`"));
    let mode = required("mode")?
        .parse::<SolveMode>()
        .map_err(|e| format!("`mode`: {e}"))?;
    let attacker = required("attacker")?
        .parse::<Player>()
        .map_err(|e| format!("`attacker`: {e}"))?;
    let limit = required("limit")?
        .parse::<u8>()
        .map_err(|e| format!("`limit`: {e}"))?;
    let threat_limit = match field("threat_limit") {
        Some(v) => v
            .parse::<u8>()
            .map_err(|e| format!("`threat_limit`: {e}"))?,
        None => SolveLimits::new(limit).threat_limit,
    };
    let path = match required("expect")? {
        "proven" | "disproven" | "aborted" => None,
        path => Some(parse_path(path)?),
    };
    let board = board
        .parse::<Board>()
        .map_err(|e| format!("`board`: {e}"))?;
    Ok(Case {
        mode,
        attacker,
        limit,
        threat_limit,
        path,
        board,
    })
}

fn parse_path(s: &str) -> Result<Vec<Point>, String> {
    s.split(',')
        .map(|p| p.trim().parse::<Point>().map_err(|e| format!("`{p}`: {e}")))
        .collect()
}

fn path_to_string(path: &[Point]) -> String {
    path.iter()
        .map(|p| p.to_string())
        .collect::<Vec<_>>()
        .join(",")
}

/// The points where `r` makes a five: exactly five for Black, five or more
/// for White. Always legal, forbidden or not.
fn five_points(board: &Board, r: Player) -> Vec<Point> {
    let mut points: Vec<_> = board.rows(r, Four).flat_map(|row| row.eyes()).collect();
    points.sort_by_key(|p| (p.x(), p.y()));
    points.dedup();
    points
}

fn is_legal(board: &Board, r: Player, p: Point) -> bool {
    board.stone(p).is_none() && (r.is_white() || board.forbidden_strict(p).is_none())
}

/// Walks a path, trying every defence.
struct Verifier {
    attacker: Player,
    threat_limit: u8,
    vcf_only: bool,
    /// A `vct_auto` case: no limit, and VCTs looked for as `vct_auto` does.
    auto: bool,
    /// For each position the attacker was proven to win from, with the
    /// attacker to move: the smallest limit it was proven within.
    proven: HashMap<u64, u8>,
    /// The moves from the case's board to where the check is.
    moves: Vec<Point>,
    /// Attacker's turns checked.
    nodes: u64,
    /// Solver calls made for defences off the path.
    solves: u64,
}

impl Verifier {
    fn new(case: &Case) -> Self {
        Self {
            attacker: case.attacker,
            threat_limit: case.threat_limit,
            vcf_only: matches!(case.mode, SolveMode::VCFDFS | SolveMode::VCFIDDFS),
            auto: case.mode == SolveMode::VCTAUTO,
            proven: HashMap::new(),
            moves: vec![],
            nodes: 0,
            solves: 0,
        }
    }

    /// Why the check failed where it is, with the moves that led there.
    fn fail(&self, why: String) -> String {
        format!("after `{}`: {why}", path_to_string(&self.moves))
    }

    /// Whether the attacker, to move on `board`, wins within `limit` moves
    /// before the five, playing `path` when it has one.
    fn attack(&mut self, board: &mut Board, path: &[Point], limit: u8) -> Result<(), String> {
        self.nodes += 1;
        let attacker = self.attacker;
        let defender = attacker.opponent();
        if !five_points(board, attacker).is_empty() {
            return Ok(());
        }
        let hash = board.zobrist_hash();
        if self.proven.get(&hash).is_some_and(|&l| l <= limit) {
            return Ok(());
        }
        if limit == 0 {
            return Err(self.fail("no attacks left".to_string()));
        }
        let found;
        let path = match path.first() {
            Some(_) => path,
            None => {
                found = self.find(board, limit)?;
                &found[..]
            }
        };
        let p = path[0];
        if !is_legal(board, attacker, p) {
            return Err(self.fail(format!("attack {p} is not legal")));
        }
        // A four of the defender's has to be blocked first.
        let threats = five_points(board, defender);
        if threats.iter().any(|&t| t != p) {
            let t = threats.into_iter().find(|&t| t != p).unwrap();
            return Err(self.fail(format!("attack {p} leaves the defender a five at {t}")));
        }
        board.put(attacker, p);
        self.moves.push(p);
        let result = if self.vcf_only && five_points(board, attacker).is_empty() {
            Err(self.fail("not a four".to_string()))
        } else {
            self.defend(board, &path[1..], limit - 1)
        };
        self.moves.pop();
        board.remove(p);
        result?;
        self.proven
            .entry(hash)
            .and_modify(|l| *l = (*l).min(limit))
            .or_insert(limit);
        Ok(())
    }

    /// Whether every move of the defender's, to move on `board`, loses to
    /// a win of the attacker's within `limit`, the one `path` plays
    /// following the path.
    fn defend(&mut self, board: &mut Board, path: &[Point], limit: u8) -> Result<(), String> {
        let defender = self.attacker.opponent();
        if let Some(&p) = five_points(board, defender).first() {
            return Err(self.fail(format!("the defender makes five at {p}")));
        }
        let fives = five_points(board, self.attacker);
        let defences: Vec<Point> = match fives[..] {
            // Whatever the defender plays, the attacker makes five.
            [_, _, ..] => return Ok(()),
            [f] => vec![f],
            [] => board.empty_points().collect(),
        };
        for d in defences {
            if !is_legal(board, defender, d) {
                continue;
            }
            let rest = match path.split_first() {
                Some((&q, rest)) if q == d => rest,
                _ => &[],
            };
            board.put(defender, d);
            self.moves.push(d);
            let result = self.attack(board, rest, limit);
            self.moves.pop();
            board.remove(d);
            // Named once, at the deepest defence that holds.
            result.map_err(|e| match e.starts_with("defence") {
                true => e,
                false => format!("defence {d} is not refuted ({e})"),
            })?;
        }
        Ok(())
    }

    /// A path for the attacker to move on `board`, proposed by a solver,
    /// to be checked like any other.
    fn find(&mut self, board: &Board, limit: u8) -> Result<Vec<Point>, String> {
        let mut modes = vec![(SolveMode::VCFDFS, SolveLimits::new(limit))];
        if self.auto {
            let limits = SolveLimits::new(limit).with_max_nodes(AUTO_MAX_NODES);
            modes.push((SolveMode::VCTAUTO, limits));
        } else if !self.vcf_only {
            let limits = SolveLimits::new(limit).with_threat_limit(self.threat_limit);
            modes.push((SolveMode::VCTDFPNS, limits));
        }
        for (mode, limits) in modes {
            self.solves += 1;
            if let Some(mate) = solve(mode, board, self.attacker, limits).mate() {
                return Ok(mate.path.clone());
            }
        }
        Err(self.fail(match self.auto {
            true => format!("no win found within {AUTO_MAX_NODES} nodes"),
            false => format!("no win within {limit} attacks"),
        }))
    }
}

/// Checks `path` on `case`, telling how much it took.
fn verify(case: &Case, path: &[Point]) -> Result<(u64, u64), String> {
    let limit = match case.mode {
        SolveMode::VCTAUTO => AUTO_LIMIT,
        _ => case.limit,
    };
    let mut verifier = Verifier::new(case);
    let mut board = case.board.clone();
    verifier.attack(&mut board, path, limit)?;
    Ok((verifier.nodes, verifier.solves))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (files, path) = match &args[..] {
        [file, path] if !path.ends_with(".txt") => (&args[..1], Some(path)),
        [] => {
            eprintln!("usage: verify_path <case.txt> [path] | verify_path <case.txt>...");
            return ExitCode::FAILURE;
        }
        _ => (&args[..], None),
    };
    let mut failed = false;
    for file in files {
        let result = fs::read_to_string(file)
            .map_err(|e| e.to_string())
            .and_then(|text| parse_case(&text))
            .and_then(|case| {
                let path = match path {
                    Some(path) => parse_path(path)?,
                    None => match &case.path {
                        Some(path) => path.clone(),
                        None => return Ok(None),
                    },
                };
                verify(&case, &path).map(Some)
            });
        match result {
            Ok(Some((nodes, solves))) => println!("{file}: ok ({nodes} nodes, {solves} solves)"),
            Ok(None) => println!("{file}: skipped (no path)"),
            Err(e) => {
                println!("{file}: FAIL: {e}");
                failed = true;
            }
        }
    }
    if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn case(name: &str) -> Case {
        let text = fs::read_to_string(format!("benches/cases/{name}.txt")).unwrap();
        parse_case(&text).unwrap()
    }

    fn check(name: &str, path: &str) -> Result<(u64, u64), String> {
        verify(&case(name), &parse_path(path).unwrap())
    }

    #[test]
    fn test_expected_paths_pass() {
        for name in ["vct_black", "vct_white", "vcf_black", "vcf_white"] {
            let case = case(name);
            let path = case.path.clone().unwrap();
            assert!(verify(&case, &path).is_ok(), "{name}");
        }
    }

    #[test]
    fn test_an_auto_path_passes() {
        let case = case("vct_auto_fukumi");
        let path = case.path.clone().unwrap();
        assert!(verify(&case, &path).is_ok());
    }

    #[test]
    fn test_swapped_moves_fail() {
        // H11 and H12 swapped: the attacker runs out of attacks.
        let result = check("vct_black", "F10,G9,I10,G10,H12,H11,G12");
        let e = result.unwrap_err();
        assert!(e.starts_with("defence A1 is not refuted"), "{e}");
    }

    #[test]
    fn test_a_path_too_long_for_the_limit_fails() {
        // vct_black's path takes 4 attacks; vct_black_short allows 3.
        let result = check("vct_black_short", "F10,G9,I10,G10,H11,H12,G12");
        let e = result.unwrap_err();
        assert!(e.starts_with("defence E11 is not refuted"), "{e}");
    }

    #[test]
    fn test_a_vcf_needs_fours() {
        // vct_black's path wins, but its first attack is a three.
        let mut case = case("vct_black");
        case.mode = SolveMode::VCFDFS;
        let path = case.path.clone().unwrap();
        let e = verify(&case, &path).unwrap_err();
        assert!(e.ends_with("not a four"), "{e}");
    }
}
