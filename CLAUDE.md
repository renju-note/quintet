# CLAUDE.md

Guidance for Claude Code when working in this repository.

## What this is

`quintet` is a Renju (five-in-a-row with forbidden-move rules for Black) mate
solver written in Rust. It is a library crate (`rlib`) that is also compiled to
WebAssembly (`cdylib` via `wasm-bindgen`) and published to npm as
`@renju-note/quintet` on GitHub release. The primary consumer is the
[renju-note](https://github.com/renju-note) web app.

## Commands

```bash
cargo test --release          # run all tests (release: solvers are too slow in debug)
cargo test --release -- --ignored   # also run the slow tests
cargo fmt --check
cargo clippy --all-targets
cargo build --target wasm32-unknown-unknown   # verify the wasm target still compiles
scripts/semver-check.sh main [title]          # does the Rust API break against main? (cargo-semver-checks)
wasm-pack build --scope renju-note            # what the npm release workflow runs

# Solver benchmark (benches/solvers.rs, cases in benches/cases/)
cargo bench --bench solvers -- --tag quick        # a few seconds
cargo bench --bench solvers                       # everything but `heavy`
cargo bench --bench solvers -- --save base.tsv    # then --baseline base.tsv
scripts/bench-compare.sh main                     # this tree vs. a git ref

# CLI for manual experiments (examples/solve.rs)
cargo run --release --example solve <mode> <limit> <threat_limit> <x|o> <moves>
#   mode: vcf | vct | vct_pns | vct_dfpns | vct_auto (vcf_iddfs, vct_iddfs are reserved)
#   vct_auto ignores limit and threat_limit, and runs with no node budget here
#   moves: comma-separated like H8,H7,F6 (alternating Black, White, ...)

# What VCTSolver::proof_tree / proves cost against searching again (examples/proof_tree.rs)
cargo run --release --example proof_tree      # benchmark cases tagged `quick`; ~12 minutes

# What Solver::prove saves against Solver::solve (examples/prove_cost.rs)
cargo run --release --example prove_cost      # benchmark cases tagged `quick`; ~20 seconds

# What solve_path's options do to the benchmark's paths, each path checked (examples/path_options.rs)
BUMP=4 cargo run --release --example path_options   # limits raised by 4; ~1 minute

# Whether a case's path is a mate, trying every defence (examples/verify_path.rs)
cargo run --release --example verify_path -- benches/cases/vct_black.txt [path]
```

Always run tests in `--release`; the debug build is an order of magnitude
slower and some cases time out.

## Layout

- `src/board/` — board representation. `Point`/`Points` (15x15, `A1`..`O15`,
  encoded to a single `u8` for the wasm boundary), `Line`/`Grid` (bit-packed
  lines in 4 directions), `Segment` (five cells of a line plus one on
  each side: where a five can be made, and how close each player is),
  `Row`/`RowKind` (three, four, five, overline..., each one or
  two segments), `forbidden.rs` (Renju forbidden-move detection for Black),
  `zobrist.rs` (hashing for transposition tables), `error.rs`
  (`ParseError`, what every `FromStr` / `TryFrom` of the API fails with),
  `area.rs` (`Area`, a
  bitset of points, e.g. the zone a failed VCF search reports) and
  `shape.rs` (`Shape`, what a stone at an empty point would make on one
  line — two, three, four... — `Board::shape_at`).
  `Board` is the facade over them.
- `src/feature/` — search-side caches the solver states keep in step with
  the moves: `shape.rs` (`ShapeMap`, the `Shape` of every point on each
  line, for VCT move ordering, weighed in `VCTState::priority`),
  `sword.rs` (`SwordMap`, a lazily updated cache of each line's swords for
  VCF) and `stale.rs` (`StaleLines`, the lines those two lazy maps have yet
  to recompute).
- `src/mate/` — the solvers. `solve.rs` is the entry point (`solve`,
  `prove`, `SolveMode`) and also holds the integration tests.
  `outcome.rs` is what a search concludes (`Outcome`: proven / disproven /
  unknown; `Proof`, the answer without the line), and `path.rs` trims
  a proven path for a reader (`solve_path`, `PathOptions`: shortest,
  without redundant fours); `attack.rs` asks for a mate that starts with
  a given attack (`solve_attack`). `solver.rs` is the
  `Solver` trait every solver implements (`clear` / `advance_generation` /
  `memo_len`, with `solve` and `prove` provided on top; sealed: the state
  type and `search_path` are in the crate-private `sealed::Search`),
  `game.rs`/`state.rs` are the crate-private search-state types, `mate.rs`
  the result, and `memo.rs` is the generational memo the
  solvers keep between searches.
  - `vcf/` — Victory by Continuous Fours (DFS and IDDFS). Each solver's
    `search` is the raw recursion; `Solver::solve` wraps it in a generation.
  - `vct/` — Victory by Continuous Threats: one `VCTSolver<P>` (`solver`)
    whose DFS / PNS / df-pn variants differ only in the `threshold` policy;
    its methods are split across `searcher` (search and child selection),
    `generator` (move generation), `extractor` (path recovery), `tree`
    (`ProofTree`, the whole proof, checked on other positions), `auto`
    (`solve_auto`, a search with only a node budget) and `report`
    (`RootReport`, what the last search knew about each root move), with
    `nested_vcf` (`NestedVCF`, the per-side VCF sub-search) and `proof`
    (proof/disproof numbers) as the things they use.
- `src/wasm.rs` — the `#[wasm_bindgen]` surface (`solve`, `solve_vcf`,
  `solve_vct`, `solve_vct_dfpn`, `solve_vct_auto`, each answering a
  `Solution` of `Verdict`, path and nodes; `encode_xy`/`decode_x`/`decode_y`).
  A private module built only for `wasm32` (and natively for its tests):
  not part of the Rust API, and `wasm-bindgen` is a wasm-only dependency.
- `examples/solve.rs` — CLI wrapper over `mate::solve`; `examples/proof_tree.rs`
  measures `VCTSolver::proof_tree` and `proves` on the benchmark cases, and
  `examples/prove_cost.rs` what `Solver::prove` saves against `solve`, and
  `examples/path_options.rs` what `solve_path`'s options do to the paths;
  `examples/verify_path.rs` checks that a case's path is a mate without
  trusting the solver's defences (its tests run with `cargo test`).
- `benches/` — the solver benchmark: `solvers.rs` (runner, `harness = false`)
  over the positions in `cases/*.txt`, which it also checks the answers of.
  `scripts/bench-compare.sh` runs it on a git ref and on the working tree.
  `.github/workflows/bench.yml` runs that against every PR's base; it is
  separate from CI and not a required check, so it never blocks a merge.
- `docs/` — reference documentation for humans and AI agents: the Renju
  rules (`docs/01-renju-rules.en.md`), how `src/board/` implements them
  (`docs/02-board-implementation.en.md`), how to call the solvers
  (`docs/03-solver-api.en.md`), and how `src/mate/` and `src/feature/`
  work inside (`docs/04-solver-framework.en.md` for the shared pieces,
  `docs/05-solver-vcf.en.md` and `docs/06-solver-vct.en.md` for the two
  searches), the benchmark (`docs/07-benchmarks.en.md`), and the
  performance history: each PR's effect, what was tried and what is left
  (`docs/08-performance.en.md`). Read these before touching rule logic
  (rows, forbidden moves) or the search code, and keep them in sync when
  changing it.
  Every document has an English `*.en.md` and a Japanese `*.ja.md` version;
  always add or edit both together. How to write them (also in
  `docs/README.*.md`):
  - Be concise: short sentences, and split a long explanation into a
    bulleted list or a table.
  - Refer to code by its real identifiers, and draw boards in the ASCII
    test format.
  - Japanese files: do not hard-wrap paragraphs. In code blocks (pseudo
    code, diagrams, file trees), write everything in ASCII except a
    trailing comment at the end of a line, so full-width characters do
    not break the alignment.

## Conventions and constraints

- Everything under `src/` must stay compilable for `wasm32-unknown-unknown`:
  no threads, no filesystem, no `std::time` in library code, and be careful
  adding dependencies (check they are `no_std`/wasm friendly).
- The `SolveMode` numeric codes in `src/mate/solve.rs` (`0`, `1`, `10`, ...)
  and the wasm function signatures are a public API consumed by JS. Do not
  renumber or change them without a matching consumer change.
- Point encoding (`Point -> u8`) is also part of the public API.
- The public Rust API is the board (`board`: `Board`, `Point`, rows,
  forbidden moves, `Shape`, `Area`, read-only `Line`/`Segment`) and the
  solvers (`mate`: `solve`/`prove`, the kept solvers and their states,
  `RootReport`, `ProofTree`). Everything else is `pub(crate)`: `src/lib.rs`
  warns on `unreachable_pub`, and `feature/` is a private module. Making
  an item public is a decision about the API, not a convenience.
- A public enum that may gain variants, and a public struct with public
  fields, is `#[non_exhaustive]` (a struct then needs a constructor), so
  that adding one later is not a breaking change.
- Performance matters: this is a search engine. Prefer bit operations and
  fixed-size arrays over allocation in hot paths; avoid `clone()` of boards
  and states in the search loop.
- Tests are inline `#[cfg(test)] mod tests` in each file. Solver regression
  tests use ASCII boards parsed with `.parse::<Board>()` and assert the exact
  solution path string. When fixing a solver bug, add such a case to
  `src/mate/solve.rs`.
- When changing a solver, run the benchmark before and after
  (`scripts/bench-compare.sh main`) and report the node counts: they are
  deterministic, so any change in them is caused by the change in code. Time
  is only comparable between runs on the same machine. A position that is
  slow or that a change is about goes into `benches/cases/`.
- Formatting is `rustfmt` default. Keep `cargo fmt --check` clean.
- In a module header, write the `mod` declarations first and the `use`
  re-exports after them. Within each, order from the widest visibility to
  the narrowest (`pub`, then `pub(crate)` / `pub(super)`, then private),
  one group per visibility separated by a blank line: rustfmt sorts only
  within a group and ignores visibility.
- Commit messages and PR titles follow
  [Conventional Commits](https://www.conventionalcommits.org/):
  `<type>[(scope)][!]: <short English imperative phrase>`, e.g.
  `fix(vcf): stop missing forbidden fours`, `perf(vct): skip known attacks`,
  `refactor!: rename SolveMode codes`. PRs are squash-merged, so the PR title
  becomes the commit on `main` (with `(#N)` appended): get it right.
  release-plz reads these to choose the next version and write
  `CHANGELOG.md` (see "Releases"), so pick the type by what users of the
  crate or the npm package see:
  - `feat`: new public API or behavior; `fix`: a wrong answer or a bug.
  - `perf`: faster or smaller, same answers; `refactor`: no visible change.
  - `docs`, `test`; `ci` for `.github/`; `build` for `Cargo.toml` and
    dependencies; `chore` for the rest (e.g. benchmark cases, scripts).
  - Breaking change (public Rust API, wasm signatures, `SolveMode` codes,
    point encoding): add `!` after the type and a `BREAKING CHANGE:` footer.
  - Scopes are optional; use the area: `board`, `vcf`, `vct`, `path`,
    `wasm`, `bench`, `docs`.

## Releases

- Do not edit `version` in `Cargo.toml` by hand, and do not create `vX.Y.Z`
  tags or GitHub releases: release-plz does both.
  Running `.github/workflows/release-plz.yml` by hand on `main` opens or
  updates a release PR with the commits since the last tag (config in
  `release-plz.toml`); pushes to `main` do not. Merging it tags and releases,
  and then starts `.github/workflows/wasm-pack-release.yml`, which publishes
  to npm.
- `wasm-pack-release.yml` keeps its name: npm trusted publishing is tied to
  it.
- The crate and the npm package share one version: a breaking change to
  either API is a major release of both. The crate is not on crates.io.
- `.github/workflows/semver.yml` runs `scripts/semver-check.sh` on every
  PR: `cargo-semver-checks` against the base, failing when the Rust API
  breaks and the PR title has no `!`. It does not see the JS API, so a
  breaking change to `src/wasm.rs` needs the `!` all the same.
- `rust-version` in `Cargo.toml` is the MSRV (let chains need 1.88), and
  the `msrv` job in `ci.yml` builds with it. Raise it only when a change
  needs a newer Rust, and say so in the PR.

## Glossary

- **VCF** — Victory by Continuous Fours: a forced win using only "four"
  threats.
- **VCT** — Victory by Continuous Threats: forced win using fours and threes.
- **Forbidden move** — under Renju rules Black may not play double-three,
  double-four or overline; White has no such restriction.
- **PNS / df-pn** — proof-number search / depth-first proof-number search,
  best-first AND/OR tree search used by the VCT solvers.
- **limit / threat_limit** — max depth for the attacker's sequence, and max
  depth of the nested VCF search used to evaluate threats.
