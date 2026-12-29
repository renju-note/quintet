//! The Blood port translated back into Rust, to tell what the language does
//! from what the rewrite does. Same arguments and output as `../rust`.
mod board;
mod solver;
mod zobrist;

use board::*;
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let text = std::fs::read_to_string(&args[0]).unwrap();
    let runs: usize = args[1].parse().unwrap();
    let positions: Vec<(&str, u8, Board)> = text
        .lines()
        .map(|l| {
            let f: Vec<&str> = l.split(' ').collect();
            (f[0], (f[1] != "o") as u8, Board::parse(f[2].as_bytes()))
        })
        .collect();
    let mut times = vec![];
    for run in 0..runs {
        let mut nodes = 0;
        let mut out = String::new();
        let start = Instant::now();
        for (name, attacker, board) in &positions {
            let a = solver::solve(board, *attacker, 255);
            nodes += a.nodes;
            if run == 0 {
                let names: Vec<String> = a
                    .path
                    .iter()
                    .map(|p| format!("{}{}", (b'A' + p.x) as char, p.y + 1))
                    .collect();
                let path = if names.is_empty() {
                    "-".into()
                } else {
                    names.join(",")
                };
                let r = if *attacker == BLACK { "o" } else { "x" };
                out += &format!("{name} {r} {} {} {path}\n", a.nodes, a.memo_len);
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
