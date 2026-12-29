//! The WebAssembly entry: see `../../blood/wasm.blood`.
use quintet::board::{Board, Player};
use quintet::mate::{SolveLimits, SolveMode, solve_with_stats};

#[unsafe(no_mangle)]
pub extern "C" fn vcf_alloc(n: usize) -> *mut u8 {
    Vec::leak(vec![0u8; n]).as_mut_ptr()
}

/// # Safety
/// `ptr` and `len` must describe memory from [`vcf_alloc`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vcf_run(ptr: *const u8, len: usize, iters: u32) -> u64 {
    let text = std::str::from_utf8(unsafe { std::slice::from_raw_parts(ptr, len) }).unwrap();
    let positions: Vec<(Player, Board)> = text
        .lines()
        .map(|l| {
            let f: Vec<&str> = l.split(' ').collect();
            let rows: Vec<&str> = (0..15).map(|i| &f[2][i * 15..i * 15 + 15]).collect();
            (f[1].parse().unwrap(), rows.join("\n").parse().unwrap())
        })
        .collect();
    let mut h = 0u64;
    let mut mix = |n: u64| h = h.wrapping_mul(31).wrapping_add(n);
    for _ in 0..iters {
        for (attacker, board) in &positions {
            let (r, s) =
                solve_with_stats(SolveMode::VCFDFS, board, *attacker, SolveLimits::new(255));
            mix(s.nodes);
            mix(s.memo_len as u64);
            for &p in r.mate().iter().flat_map(|m| &m.path) {
                mix(u8::from(p) as u64);
            }
        }
    }
    h
}
