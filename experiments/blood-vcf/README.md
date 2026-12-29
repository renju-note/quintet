# The VCF solver in Blood

What would quintet gain from being rewritten in
[Blood](https://github.com/anomalyco/blood) (v0.0.26)? This ports the VCF
solver (`DFSSolver` with the board, forbidden moves, `SwordMap` and memo) and
compares three programs:

| Directory | What |
| --- | --- |
| `rust/` | quintet itself, through `solve_with_stats(VCFDFS)` |
| `blood/` | the port |
| `rust-twin/` | the port translated back into Rust, function by function |

The twin tells the language from the rewrite: the port keeps the algorithm but
is written more plainly (one array of 72 lines, loops instead of iterator
chains, players and directions as `u8`).

`positions.txt` holds the distinct boards of `benches/cases/`, each with both
attackers: 154 questions at limit 255, 20,385 nodes. All three give the same
nodes, memo entries and path for every one.

## Results

Best time of a pass over all positions, on one cloud VM (Xeon 2.30 GHz,
rustc 1.100.1, clang 18, Node 22). Medians were noisy.

| Native | Time | Instructions |
| --- | --- | --- |
| quintet, `--release` (baseline x86-64) | 4.72 ms | 81.2 M |
| quintet, x86-64-v3 | 4.12 ms | 66.0 M |
| quintet, x86-64-v3, fat LTO | 3.91 ms | 64.3 M |
| twin, x86-64-v3, fat LTO | 3.68 ms | 62.8 M |
| Blood (x86-64-v3 is its default) | 3.57 ms | 64.9 M |

| WebAssembly (Node), before `wasm-opt` | Time | Size |
| --- | --- | --- |
| quintet, fat LTO | 10.73 ms | 221 KB (whole API) |
| twin, fat LTO | 7.83 ms | 55 KB |
| twin, fat LTO, simd128 | 7.70 ms | 55 KB |
| Blood (simd128 is its default) | 8.58 ms | 47 KB |

- Native: Blood and the twin are within about 3% of each other.
- WebAssembly: the port is 20% faster than quintet, but the twin is 27%
  faster, so the gain is the rewrite's and not Blood's.

Not covered: the VCT solvers, and what makes quintet's own code slower than
the twin in WebAssembly.

## Reproduce

```bash
cd experiments/blood-vcf
(cd blood && blood build vcf.main -o vcf-o2)
for d in rust rust-twin; do
  (cd $d && RUSTFLAGS="-C target-cpu=x86-64-v3" CARGO_TARGET_DIR=target/v3 cargo build --profile lto)
done
./compare.sh blood/vcf-o2 rust/target/v3/lto/vcf-bench-rust rust-twin/target/v3/lto/vcf-bench-twin

mkdir -p wasm-out
(cd blood && blood build vcf.vcf_run -o ../wasm-out/blood.wasm --emit cdylib --target wasm32-unknown-unknown)
for d in rust rust-twin; do
  (cd $d && RUSTFLAGS="-C strip=symbols" cargo build --lib --profile lto --target wasm32-unknown-unknown)
  cp $d/target/wasm32-unknown-unknown/lto/vcf_wasm.wasm wasm-out/$d.wasm
done
node wasm.mjs wasm-out/*.wasm
```
