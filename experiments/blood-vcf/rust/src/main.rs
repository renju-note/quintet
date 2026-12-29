//! The Rust side of the comparison: `solve_with_stats(VCFDFS)` over
//! `positions.txt`, in the output format the Blood side prints too.
//!
//!   vcf-bench-rust positions.txt RUNS          per-position results, then best/median time
//!   vcf-bench-rust --dump ../../benches/cases  write positions.txt to stdout
use quintet::board::{Board, Player, Points};
use quintet::mate::{SolveLimits, SolveMode, solve_with_stats};
use std::time::Instant;
use std::{env, fs};

const LIMIT: u8 = 255;

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args[0] == "--dump" {
        return dump(&args[1]);
    }
    let text = fs::read_to_string(&args[0]).unwrap();
    let runs: usize = args[1].parse().unwrap();
    let positions: Vec<(&str, Player, Board)> = text
        .lines()
        .map(|l| {
            let f: Vec<&str> = l.split(' ').collect();
            let rows: Vec<String> = f[2]
                .as_bytes()
                .chunks(15)
                .map(|r| String::from_utf8(r.to_vec()).unwrap())
                .collect();
            (
                f[0],
                f[1].parse().unwrap(),
                rows.join("\n").parse().unwrap(),
            )
        })
        .collect();
    let mut times = vec![];
    for run in 0..runs {
        let mut nodes = 0;
        let mut out = String::new();
        let start = Instant::now();
        for (name, attacker, board) in &positions {
            let limits = SolveLimits::new(LIMIT);
            let (r, s) = solve_with_stats(SolveMode::VCFDFS, board, *attacker, limits);
            nodes += s.nodes;
            if run == 0 {
                let path = r
                    .mate()
                    .map_or("-".into(), |m| Points(m.path.clone()).to_string());
                let a = char::from(*attacker);
                out += &format!("{name} {a} {} {} {path}\n", s.nodes, s.memo_len);
            }
        }
        times.push(start.elapsed().as_micros() as u64);
        if run == 0 {
            print!("{out}total {nodes}\n");
        }
    }
    times.sort();
    eprintln!("best_us {} median_us {}", times[0], times[runs / 2]);
}

fn dump(dir: &str) {
    let mut seen = std::collections::HashSet::new();
    let mut paths: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    paths.sort();
    for p in paths {
        let text = fs::read_to_string(&p).unwrap();
        let Some((_, b)) = text.split_once("board:") else {
            continue;
        };
        let board: Board = b.trim().parse().unwrap();
        let flat: String = board
            .to_string()
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        if seen.insert(flat.clone()) {
            let name = p.file_stem().unwrap().to_str().unwrap();
            println!("{name} o {flat}\n{name} x {flat}");
        }
    }
}
