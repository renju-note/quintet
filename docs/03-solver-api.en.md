# Using the mate solvers

For code that *calls* the solvers: `wasm.rs`, the CLI in
`examples/solve.rs`, or Rust that keeps a solver across many questions.
How the search works is in [04](04-solver-framework.en.md),
[05](05-solver-vcf.en.md) and [06](06-solver-vct.en.md); none of it is
needed here.

- Terms from [01](01-renju-rules.en.md) are assumed: four, straight four,
  three, forbidden move.
- The Rust solver API is in `src/mate/`, re-exported from `quintet::mate`.
  The JS entry points are in `src/wasm.rs`.

<a id="quick-start"></a>

## Solve one position first

The Rust, CLI and JavaScript examples solve the same position for Black.
They allow five attacking moves and three moves in the nested VCF threat
check. The result is `I8,G8,K7,H10,J6,E10,I7,K5,I6`.

### Rust

```rust
use quintet::board::{Board, Player, Points};
use quintet::mate::{solve, SolveLimits, SolveMode, SolveResult};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let board: Board = "H8,H7,I9,G7,J8,J9,G9,F10".parse()?;
    let limits = SolveLimits::new(5)
        .with_threat_limit(3)
        .with_max_nodes(100_000);
    match solve(SolveMode::VCTDFPNS, &board, Player::Black, limits) {
        SolveResult::Proven(mate) => println!("{}", Points(mate.path)),
        SolveResult::Disproven => println!("No mate within these limits"),
        SolveResult::Unknown => println!("Unknown: budget exhausted"),
    }
    Ok(())
}
```

### CLI

Run from the repository root. `o` means Black and `x` means White. The
position string lists alternating moves, starting with Black.

```sh
cargo run --release --example solve -- vct_dfpns 5 3 o H8,H7,I9,G7,J8,J9,G9,F10
```

### JavaScript

Install the published package with `npm install @renju-note/quintet` and
run in an environment that can load WebAssembly. Coordinates start at zero:
`H8` is `(7, 7)`. `16` selects df-pn; `true` selects Black as the attacker.

```js
import init, { solve, Verdict, encode_xy, decode_x, decode_y } from "@renju-note/quintet";

await init();
const blacks = [[7, 7], [8, 8], [9, 7], [6, 8]].map(([x, y]) => encode_xy(x, y));
const whites = [[7, 6], [6, 6], [9, 8], [5, 9]].map(([x, y]) => encode_xy(x, y));
const solution = solve(16, 5, blacks, whites, true, 3);
if (solution?.verdict === Verdict.Proven) {
  console.log(Array.from(solution.path, p => [decode_x(p), decode_y(p)]));
}
solution?.free();
```

In Rust, `Proven` means a mate exists, `Disproven` means none within the
specified bounds, and `Unknown` means unknown. JS gets the same three as
`Solution.verdict` (`Verdict.Proven`, `Disproven`, `Unknown`), with the
winning line in `Solution.path` (empty unless proven) and the nodes the
search visited in `Solution.nodes`. Every `solve*` returns `undefined` only
for input it cannot read: an unknown mode code or a point code out of range.
`encode_xy` gives `255`, no point's code, for a point off the board, so a
stone placed off the board also makes `solve*` return `undefined`.
`Solution` is a `wasm-bindgen` class: the garbage collector frees it, and
`free()` frees it at once. The
JS example has no node budget; use `solve_vct_auto` to specify one.

Read [§5](#section-5) to interpret the line and [§6](#section-6) for special
input positions. For ordinary use, continue with [§1](#section-1) and
[§2](#section-2). Read [§4](#section-4) only when keeping a solver for
repeated queries.

<a id="section-1"></a>

## 1. The question a solver answers

Every call asks:

> On this `board`, with `attacker` to move, does the attacker have a
> **mate** — a forced win — within `limit` attacking moves?

- The *attacker* is the side to move, the side we try to prove a win for.
  The other side is the *defender*. Either colour can attack.
- A mate is one of two kinds, chosen by `SolveMode`:
  - **VCF** (victory by continuous fours): every attacking move is a four.
  - **VCT** (victory by continuous threats): every attacking move is a
    threat — a four, or a move that would otherwise become a VCF.
- `limit` counts attacker moves only. A 7-stone winning line (4 attacks,
  3 defences) needs `limit >= 4`.

A positive answer is a [`Mate`](#5-mate-and-end): the winning line, and why
the defender is lost at its end.

<a id="section-2"></a>

## 2. One-shot: `solve`

```rust
pub fn solve(mode: SolveMode, board: &Board, attacker: Player, limits: SolveLimits) -> SolveResult
```

- Builds a solver, runs it once, drops it.
- `limits` carries the depths and an optional node budget.
- The answer has three values. `wasm.rs` calls it too (`solve_with_stats`),
  and passes the three on as `Verdict`.

See the [Rust quick start](#quick-start) for a complete calling example.

`prove` is the same question without the winning line:

```rust
pub fn prove(mode: SolveMode, board: &Board, attacker: Player, limits: SolveLimits) -> Outcome<Proof>
pub struct Proof { pub first_move: Point }
```

- The answer, and the first move of the line `solve` would return, for the
  same nodes. Use it when only the answer is needed, as an engine deciding
  whether a move loses usually does.
- What it skips is the walk the VCT solvers take through their tables to
  recover the line after the proof (VCF solvers build the line as they
  search, so there it saves nothing). On a fresh solver that walk is small
  next to the search. On a kept solver ([§4](#section-4)) asked a question
  it has answered, the proof is found at once and the walk is most of
  `solve`: on the `quick` VCT cases, `prove` takes 16% of `solve`'s time
  there (`examples/prove_cost.rs`).

`solve_with_stats` and `prove_with_stats` are the same calls, plus what the
search cost:

```rust
let (result, stats) = solve_with_stats(SolveMode::VCTDFPNS, &board, Player::Black, limits);
stats.nodes      // nodes visited, as NodeBudget counts them (§3)
stats.memo_len   // entries left in the solver's memos (Solver::memo_len, §4)
```

Both numbers are deterministic: the same arguments give the same numbers on
every run and machine. So they are what solver changes are compared by, as
the benchmark does (07).

### Trimming the path: `solve_path`

```rust
pub fn solve_path(mode, board, attacker, limits, options: PathOptions) -> (SolveResult, SolveStats)
pub fn solve_path_with_budget(mode, board, attacker, limits, options, budget: &mut NodeBudget) -> SolveResult
PathOptions::new().with_shortest(true).with_drop_redundant_four(true)
```

The path a solver reports is the one its search happened to prove, not the
one a reader wants. `solve_path` is `solve_with_stats` with the path
trimmed; the answer is the same. `solve_path_with_budget` is
`solve_with_budget` with the path trimmed: it takes a `NodeBudget` that
may carry a stop signal (a deadline), and the trimming spends the same
budget.

| Option | What it does | Cost |
| --- | --- | --- |
| `shortest` | Reports the mate proven at the smallest limit the solver proves one: the fewest attacks against the defender's best replies. It bisects between 0 and the limit, asking the path's own length first. | Further searches, including a disproof one limit below the answer |
| `drop_redundant_four` | Drops each four the path does not need, with its block, keeping a drop only if the shorter path still holds when replayed (below): first the defender's counter-fours against threats, from the last on, then the attacker's fours, from the first on. Threats are kept. | A replay per four; a VCT search for each threat after a dropped four |

- Both may be set: `shortest` runs first.
- The smallest limit is not always the shortest path. A path from a larger
  limit can show fewer attacks along its one branch while another defence
  needs more.
- A counter-four is tried only when the attack before it is a threat and
  its block is not a four. The defence after the block then answers that
  threat, and is shown in its place.
- Counter-fours go from the last on: of a run of them, a later one may be
  a four only with the earlier ones on the board.
- A replayed path holds when:
  - every forced move (the block of either side's four) is the path's;
  - no side to move has a five to make instead;
  - after every threat later than the dropped four, the attacker is still
    proven to win against every defence within the limit, less the attacks
    played (VCT modes). Threats before it are played on the same board and
    are not checked again, and a four with no threat after it (a VCF
    closing the path) needs the replay alone;
  - the last attack wins at once.
- The defences shown are the path's own. After a threat they are one of the
  defences the proof answers: the solver shows the stubbornest, often a
  counter-four, and after a drop it is the defence that followed it.
- `shortest` picks another mate; `drop_redundant_four` only shortens the
  path of the one it has. Both together give the shortest paths.
- The work spends the same budget and is counted in the statistics. When the
  budget runs out the options stop, and the path reached so far is
  reported: a proof is never lost to them.
- `VCTAUTO`: the options act under the `threat_limit` its mate was proven
  under, and `shortest` bisects between 0 and `AUTO_LIMIT` (255). The
  reserved modes ignore the options.
- On the `quick` cases with their limits raised by 4, the attacks add up
  to 587 plain, 501 with `shortest`, 411 with `drop_redundant_four` and 390
  with both; every path they give still holds (`examples/path_options.rs`).
  Dropping only the attacker's fours gave 516 and 491.

### `Outcome` and `SolveResult`

```rust
pub enum Outcome<T> { Proven(T), Disproven, Unknown }
pub type SolveResult = Outcome<Mate>;
```

`Option<Mate>` cannot say *why* there is no mate; `Outcome` can. `solve`
answers with an `Outcome<Mate>` (`SolveResult`), `prove` with an
`Outcome<Proof>`.

- `Disproven`: there is no mate within the limits.
- `Unknown`: the budget ran out (or a reserved mode searched nothing). The
  position is still open. An engine that takes `Unknown` as "safe" walks
  into mates.
- Accessors: `is_proven()`, `is_disproven()`, `is_unknown()`, `proven()`,
  `into_proven()`, `map(f)`; for `Outcome<Mate>` also `mate()`,
  `into_mate()` and `to_proof()`. `Option::from(outcome)` keeps only a
  proof.

### `SolveMode`

| `SolveMode` | Code | CLI name | What it searches |
| --- | --- | --- | --- |
| `VCFDFS` | 0 | `vcf` | VCF, depth-first. `threat_limit` is ignored. |
| `VCFIDDFS` | 1 | `vcf_iddfs` | Reserved: `solve` searches nothing and returns `Unknown`. |
| `VCTDFS` | 10 | `vct` | VCT, depth-first over the proof-number tree. |
| `VCTIDDFS` | 11 | `vct_iddfs` | Reserved: `solve` searches nothing and returns `Unknown`. |
| `VCTPNS` | 15 | `vct_pns` | VCT, proof-number search. |
| `VCTDFPNS` | 16 | `vct_dfpns` | VCT, depth-first proof-number search (df-pn). **The one to use.** |
| `VCTAUTO` | 17 | `vct_auto` | VCT by df-pn with only the node budget: `limit` and `threat_limit` are ignored (below). |

- The codes are the wasm/JS form (`SolveMode::try_from(u8)`) and public
  API: never renumber them.
- The CLI names are `SolveMode::from_str`.
- The three VCT modes explore the same tree in different orders and reach
  the same verdict. They differ in speed, and in which of several winning
  lines they report.

### `SolveLimits`: how far a search may go

```rust
SolveLimits::new(limit)
    .with_threat_limit(threat_limit)     // default 0
    .with_max_nodes(nodes)               // default: unlimited
```

| Field | Bounds | Applies to |
| --- | --- | --- |
| `limit` | Attacker moves in the main line. | every mode |
| `threat_limit` | Attacker moves in the nested VCF that decides whether a move is a *threat* ([06 §2](06-solver-vct.en.md#section-2)). `0`: fours only. `1`: fours and threes. `2`+: also moves that set up a four-three, and deeper preparation (`test_vct_fukumi_move` needs `3`). | VCT |
| `max_nodes` | Total work, in nodes ([§3](#section-3)). | every mode |

`SolveLimits` is `#[non_exhaustive]`: build it with `new` and the `with_*`
methods, which return a new value, so that fields added later break no
caller. To pass a [`NodeBudget`](#section-3)
with a stop signal (such as a deadline) to a one-shot call, use
`solve_with_budget`, `prove_with_budget` or `solve_path_with_budget`.

### Only a budget: `VCTAUTO`

`VCTAUTO` asks a VCT with no `limit` or `threat_limit` to choose: give it
`with_max_nodes` (or pass a timed `NodeBudget` via `solve_with_budget` /
`prove_with_budget`) and nothing else matters. It is `DFPNSVCTSolver::solve_auto` (and `prove_auto`, for
`prove`; [06 §5](06-solver-vct.en.md#section-5)), and from JS
`solve_vct_auto(blacks, whites, black, max_nodes)`.

```rust
let limits = SolveLimits::new(0).with_max_nodes(1_000_000);   // the 0 is ignored
let result = solve(SolveMode::VCTAUTO, &board, Player::Black, limits);
```

- It searches at `AUTO_LIMIT` (no limit on the length, in practice) under
  the `threat_limit`s 2, 3, 1 and 4 in turn, a slice of the budget each,
  6, 4, 2 and 1 thousand nodes in the first round, the slices doubling
  every round.
- `Proven`: a VCT, often longer than the shortest. A longer one is often
  cheaper to prove. `solve_path` with `shortest` reports the shortest under
  the same `threat_limit`, for several times the nodes
  ([06 §5](06-solver-vct.en.md#section-5)).
- `Disproven`: no VCT of any length under any of those `threat_limit`s.
  It never says "none within N moves".
- `Unknown`: unknown, as usual.

<a id="section-3"></a>

## 3. Budgets: `NodeBudget`

Everything under `src/` compiles for `wasm32-unknown-unknown`, so there is
no built-in clock. A caller bounds a search by nodes, by a stop predicate
(`with_stop`, e.g. checking a deadline from `std::time::Instant` or
`Date.now()` in Wasm, or an atomic cancellation flag), or by both.

```rust
let mut budget = NodeBudget::new(100_000);   // or NodeBudget::unlimited()
let mut timed = NodeBudget::unlimited().with_stop(&stop);
budget.is_exhausted();                       // did a search run out?
budget.nodes();                              // nodes counted so far
budget.reset();                              // back to zero, same limit and stop
let part = budget.slice(1_000);              // a budget for part of the work, sharing stop
budget.absorb(&part);                        // count what that part spent
```

- One node is one visit of a search function, nested VCF searches
  included: `DFSSolver::search` in VCF, `search_attacks` /
  `search_defences` in VCT.
- `stop` is polled on the first node and every 256 nodes thereafter. When
  it returns `true`, the budget becomes exhausted (`Outcome::Unknown` if no
  mate was proved). A `slice` shares the parent's `stop`, and absorbing a
  slice stopped by `stop` exhausts the parent immediately.
- A budget stays exhausted until `reset()`. Calls sharing one budget stop
  as a whole, rather than each doing a little more.

Two guarantees make a budget safe:

- **A proof is never spurious.** A mate found just before the budget ran
  out is real, and is returned.
- **Incomplete results are not reused.** Results left incomplete by budget
  exhaustion are not written to the memos. Completed subtrees remain
  ([04 §5](04-solver-framework.en.md#section-5)), so the solver can be reused at once.
  `test_abort_leaves_no_wrong_memo` aborts one solver at a range of small
  budgets and checks it still answers right afterwards.

<a id="section-4"></a>

## 4. Keeping a solver: the `Solver` trait

`solve` throws its solver away, with the tables the search filled. A caller
asking many related questions (a game engine, an analysis view walking a
variation) should keep one solver:

```rust
use quintet::mate::{DFPNSVCTSolver, NodeBudget, Outcome, Solver, VCTState};

let mut solver = DFPNSVCTSolver::new();
let budget = &mut NodeBudget::new(1_000_000);   // bounds the whole loop
for board in candidates {
    let state = &mut VCTState::from_board(&board, attacker, limit, threat_limit);
    match solver.prove(state, budget) {
        Outcome::Proven(proof) => { /* proven; proof.first_move */ }
        Outcome::Disproven => { /* no mate within limit */ }
        Outcome::Unknown => break,   // the shared budget ran out
    }
}
```

Every solver implements `Solver` (`mate/solver.rs`). Only the crate
implements it: the state type and the search itself sit in a sealed
supertrait.

```rust
pub trait Solver {   // : sealed::Search, which gives Self::State
    fn solve(&mut self, state: &mut Self::State, budget: &mut NodeBudget) -> Outcome<Mate>;
    fn prove(&mut self, state: &mut Self::State, budget: &mut NodeBudget) -> Outcome<Proof>;
    fn clear(&mut self);
    fn advance_generation(&mut self);
    fn memo_len(&self) -> usize;
}
```

| Solver | `State` | Constructor | Searches for |
| --- | --- | --- | --- |
| `DFSSolver` | `VCFState` | `new()` | VCF |
| `IDDFSSolver` | `VCFState` | `new(limits)` | VCF, at each of `limits` in turn |
| `VCTSolver<P>` — aliased `DFSVCTSolver`, `PNSVCTSolver`, `DFPNSVCTSolver` | `VCTState` | `new()` | VCT |

Build a fresh state per question with `VCFState::from_board(&board,
attacker, limit)` or `VCTState::from_board(&board, attacker, limit,
threat_limit)`. The solver is what carries over.

- `solve` and `prove` answer the positions of [§6](#section-6) without
  searching, as the one-shot `solve` does, then open a generation and
  search.
- A VCT solver also has `VCTSolver::search(&mut state, budget) -> bool`:
  the search alone, with no check first and no generation opened. It is
  how a root with the defender to move (`VCTState::defending`) is asked;
  see *Other questions* below.
- A kept solver is where `prove` pays: see [§2](#section-2).

<details>
<summary>Reuse guarantees and memo management (implementation details)</summary>

What reuse gives:

- **Any question, in any order.** Every memo is keyed by the position, the
  turn, the remaining limit *and* the attacker. One solver can answer about
  Black's and White's mate on the same board without mixing them up
  (`test_reused_solver_both_attackers`).
  - A VCT solver's memos are also keyed by the state's `threat_limit`, so
    one solver answers under several
    (`test_reused_solver_matches_fresh_across_threat_limits`).
  - Only the nested VCF searches share across `threat_limit`s; the proof
    tables do not ([06 §2](06-solver-vct.en.md#section-2)).
- **Bounded memory.** Each `solve` opens a new *generation*. Once a memo
  has grown past its carry capacity, entries older than the previous search
  are dropped, so the memos settle at about two searches' worth
  (`test_reused_solver_memo_stays_bounded`).
  - `with_carry_capacity(..)` on each solver sets the threshold (default
    `1 << 16` entries per memo).
  - `memo_len()` reports what is held.
- **The same question again is nearly free**: a few nodes instead of the
  whole search (`test_reused_solver`).
- **Decisions can carry to another limit.** This holds at every limit for
  VCF, and from `transfer_from` up for VCT ([06 §4](06-solver-vct.en.md#section-4)). Within that range, a
  decision is a bound:
  a mate within 4 is a mate within 5 and 6; no mate within 3 is no mate
  within 2 and 1. Deepening one position over limits 1..6 costs about a
  fifth of six fresh searches (`test_decisions_carry_between_limits`).
- **Different positions share little**, since the remaining limit is in the
  key. The same board reached from two roots is two entries, unless the
  roots are the same distance from it.
- `clear()` forgets everything. Never required: use it to hand a solver on
  with a clean slate, or to give memory back.
- `advance_generation()` is what `solve` and `prove` call first. Only a caller driving
  `VCTSolver::search` by hand needs it ([04 §4](04-solver-framework.en.md#section-4)).

</details>

### Other questions a caller can ask

- **Which moves defend against this mate?**
  `VCTState::threat_defences(&mate)` lists the moves worth trying against a
  found mate: its own path, the points that break its end, counter-fours,
  and the defender's own four-making moves. The VCT search generates
  defences from the same list ([06 §3](06-solver-vct.en.md#section-3)).
- **Which moves stop this VCT?** Right after a `VCTSolver` proved a
  position, `proof_tree(&mut state, &mut budget)` reads the whole proof off
  its tables as a `ProofTree`: one attack where the attacker moves, every
  defence worth trying where the defender does. On the position with one
  more stone of the defender's, `proves(&mut state, &tree, &mut budget)`
  checks that same proof node by node, for about 1/100 of a new search. A
  stone outside `tree.zone()` needs not even that: the proof stands. So a
  move outside the zone, or one `proves` accepts, does not stop the VCT;
  the others are the moves to search again ([06 §6](06-solver-vct.en.md#section-6)).
- **Which first moves win?** `solve` stops at the first winning attack.
  `VCTSolver::solve_attacks(&mut state, nodes_each)` searches each of the
  root's attacks to its own answer, with `nodes_each` nodes apiece, and
  returns them in the search's order: `Some(true)` proven, `Some(false)`
  disproven (a forbidden one included), `None` out of budget. The searches
  share the solver's tables. It is empty when the root needs no attack: a
  VCF (which proves the root before attacks are generated), a five the
  defender has made, or a limit of 0.
- **Is there a mate that starts with this attack?** A caller walking a
  mate whose attacker plays another move asks whether that move still
  wins. `solve_attack(mode, &board, attacker, attack, limits, options)`
  (and `solve_attack_with_budget`) answers as `solve_path` does, for the
  mates whose first move is `attack`; the path starts with it, and
  `limit` counts it. An occupied point, a forbidden move of Black's or a
  move that leaves the defender a five is `Disproven`; a move that makes
  five is `Proven` at once. Otherwise the defender is to move after it,
  and the VCT modes search `VCTState::defending` with `VCTSolver::search`
  (`VCTAUTO` in the rounds of `solve_auto`), while `VCFDFS` takes the
  block of the four `attack` must make and a VCF after it. `options`
  never drop `attack` itself.
- **What does an unfinished search know?** After any search,
  `VCTSolver::root_report()` returns, decided or not, the root's proof and
  disproof numbers and, for each of the root's moves, its status
  (`Unexpanded`, `Open { pn, dn }`, `Proven`, `Disproven`, `Forbidden`)
  and the nodes spent under it (`RootReport`: `status()`, `nodes()`,
  `moves()` and `get(p)`; each `RootMove` has `point()`, `status()` and
  `nodes()`). It costs nothing to read.
  With df-pn the disproof numbers and the nodes tell the moves apart more
  than the proof numbers, which the search keeps close. For the defender's
  side, build the root with `VCTState::defending(&board, attacker, limit,
  threat_limit)` (the defender to move; `limit` counts the attacker's moves
  after the defence) and call `VCTSolver::search`: the moves are then the
  defences ([06 §5](06-solver-vct.en.md#section-5), *The root report*).
- **Is this move a threat?** Ask whether its player would have a VCF if
  the opponent passed: `VCFState::from_board(&board, player, limit)` puts
  `player` to move whoever moved last, then `DFSSolver::new().prove(..)`.
  `test_threat_after_pass` does it move by move.

<a id="section-5"></a>

## 5. `Mate` and `End`

```rust
pub struct Mate { pub end: End, pub path: Vec<Point> }
pub enum End { Fours(Point, Point), Forbidden(Point), Five, NoDefence }   // non_exhaustive
```

- `path` alternates attacker and defender moves, attacker first.
- `Mate::n_moves()` is its length; `n_attacks()` the attacker moves in it.
- `end` says why the defender is lost after the last move:

| `End` | The defender faces | Who can suffer it |
| --- | --- | --- |
| `Fours(p1, p2)` | Fours with two different winning points `p1`, `p2`: one block is not enough. A straight four (`Grid` reports two `Four`s with different eyes) or a double-four. | Either. An attacking Black gets it only from a straight four: a double-four is forbidden for Black and never played. |
| `Forbidden(p)` | A single four whose only block `p` is a forbidden move. | Black only. |
| `Five` | Nothing: the path's last move is the attacker's five. The attacker already had a four ([§6](#section-6)), or the attack asked of `solve_attack` makes five. | Either. |
| `NoDefence` | No legal defence against the attacker's threat: every move that would stop it is forbidden ([06 §6](06-solver-vct.en.md#section-6)). | Black only. |

<a id="section-6"></a>

## 6. What is checked before searching: `trivial_result`

`solve`, `prove`, `Solver::solve` and `Solver::prove` answer some positions
without searching, since the searches do not handle them. (In the one-shot
calls a reserved mode is checked first: it is `Unknown` whatever the
board.)

| Position | Result |
| --- | --- |
| Either colour already has a `Five` | `Disproven` |
| Black already has an `Overlined` | `Disproven` |
| The attacker already has a `Four` | `Proven(Mate { end: Five, path: [p] })`: `p` makes five |

The check is public too, `mate::trivial_result(board, attacker)`. Only a
caller driving `VCTSolver::search` by hand needs it.

<a id="section-7"></a>

## 7. Cheat sheet

| I want to… | Use |
| --- | --- |
| Get a yes/no/line once | `solve` |
| Get only yes/no (and the first move) | `prove`, `Solver::prove` |
| Get a path for a reader: shortest, without redundant fours | `solve_path` with `PathOptions` |
| Know what a search cost | `solve_with_stats`, `prove_with_stats`; `SolveStats::nodes` and `memo_len` |
| Find only VCFs | `SolveMode::VCFDFS` |
| Find VCTs | `SolveMode::VCTDFPNS`; `threat_limit` decides what counts as a threat |
| Find VCTs with only a node budget | `SolveMode::VCTAUTO`, `VCTSolver::solve_auto`, `wasm::solve_vct_auto` |
| Stop a search that takes too long | `SolveLimits::with_max_nodes`; treat `Unknown` as unknown, not safe |
| Ask many questions cheaply | Keep a `DFPNSVCTSolver`, give it a fresh `VCTState` per question, share one `NodeBudget` |
| Ask about both colours | The same solver; the attacker is part of every key |
| Know which defences to try | `VCTState::threat_defences(&mate)` |
| Know which moves stop a VCT, move by move | `VCTSolver::proof_tree` after the solve, then `ProofTree::zone` and `VCTSolver::proves` per move |
| Know every winning first move | `VCTSolver::solve_attacks` |
| Get the mate that starts with a given attack | `solve_attack`, `solve_attack_with_budget` |
| Read each root move's pn, dn and nodes, decided or not | `VCTSolver::root_report` after any search |
| Ask the same of each defence | `VCTState::defending`, `VCTSolver::search`, then `root_report` |
| Know whether the last move was a threat | `VCFState::from_board` with its player to move, then `DFSSolver::prove` |
| Read the answer from JS | `wasm::solve` returns a `Solution`: `verdict`, and `path` as `u8` point codes ([02 §1](02-board-implementation.en.md#section-1)); `decode_x` / `decode_y` (`undefined` for a code that is not a point) |
| Add a solve mode | `SolveMode`, its `TryFrom<u8>` and `FromStr`, and the `match`es in `ask` (`solve.rs`, `attack.rs`) |
