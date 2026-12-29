//! The WebAssembly entry: see `../../blood/wasm.blood`.
mod board;
mod solver;
mod zobrist;

use board::Board;

#[unsafe(no_mangle)]
pub extern "C" fn vcf_alloc(n: usize) -> *mut u8 {
    Vec::leak(vec![0u8; n]).as_mut_ptr()
}

/// # Safety
/// `ptr` and `len` must describe memory from [`vcf_alloc`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vcf_run(ptr: *const u8, len: usize, iters: u32) -> u64 {
    let text = std::str::from_utf8(unsafe { std::slice::from_raw_parts(ptr, len) }).unwrap();
    let positions: Vec<(u8, Board)> = text
        .lines()
        .map(|l| {
            let f: Vec<&str> = l.split(' ').collect();
            ((f[1] != "o") as u8, Board::parse(f[2].as_bytes()))
        })
        .collect();
    let mut h = 0u64;
    let mut mix = |n: u64| h = h.wrapping_mul(31).wrapping_add(n);
    for _ in 0..iters {
        for (attacker, board) in &positions {
            let a = solver::solve(board, *attacker, 255);
            mix(a.nodes);
            mix(a.memo_len as u64);
            for p in &a.path {
                mix(p.code() as u64);
            }
        }
    }
    h
}
