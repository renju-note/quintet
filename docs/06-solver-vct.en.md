# VCT: the threat search (`src/mate/vct/`)

For a first reading, start with [threats and AND/OR nodes](#section-1),
then the [worked example](#section-7), [proof numbers](#section-4),
and [search](#section-5). For move generation, read [§2](#section-2)
and [§3](#section-3); for ordering, [§8](#section-8); for reusing a proof,
[§6](#section-6). Tuning experiments are collected in
[08](08-performance.en.md#section-8).

A **VCT** (victory by continuous threats) is a line in which every attacking
move is a *threat*: a four, a three, or any move after which the attacker
would have a VCF if the defender did nothing.

- Unlike VCF, the defender chooses among replies, so the tree is a real
  AND/OR tree.
- The solver searches it with **proof numbers**.
- This document covers that search and the `ShapeMap` that orders its
  moves.

Assumes [04](04-solver-framework.en.md) and [05](05-solver-vcf.en.md), in
particular `State`, `Key`, `Memo`, the `Solver` trait and `DFSSolver`.

<a id="section-1"></a>

## 1. Threats and the AND/OR tree

A move is a **threat** if, were the defender to pass, the attacker would
have a VCF of at most `threat_limit` fours.

| `threat_limit` | Recognised as threats |
| --- | --- |
| 0 | Fours only. The nested VCF has no depth, so the threat check always fails; only `Forced` defender nodes (blocking a four) go on. |
| 1 | Also threes: after a pass, the straight-four point is a one-move VCF. |
| 2 | Also moves that prepare a two-four VCF, such as one setting up a four-three. |
| 3+ | Deeper preparation. `test_vct_fukumi_move` needs 3. |

The defender may answer with any move that stops the threatened VCF,
including a counter-four or a counter-VCF of their own.

The tree alternates two kinds of node:

- **OR node**, attacker to move: *one* winning attack suffices.
- **AND node**, defender to move: *every* defence must lose.

<details>
<summary>Source layout and search calls</summary>

### Implementation map

```
src/mate/vct.rs         module doc: the algorithm in one page, re-exports, the three aliases
src/mate/vct/
├── state.rs            VCTState: Game + attacker + limit + threat_limit                      (§2, §3, §8)
│                       + ShapeMap + SwordMap; threat_defences,
│                       sorted_attacks / sorted_defences, priority
├── nested_vcf.rs       NestedVCF: one side's VCF sub-search                                  (§2)
├── generator.rs        generate_attacks / generate_defences → Candidates                     (§3)
├── proof.rs            PnDn (proof numbers), ProofTable (transposition table)                (§4)
├── searcher.rs         search_attacks / search_defences, expand_attacks / expand_defences,   (§5)
│                       select_attack / select_defence → Selection
├── threshold.rs        ThresholdPolicy: DFSThreshold, PNSThreshold, DFPNSThreshold           (§5)
├── solver.rs           VCTSolver<P>: the struct, Solver impl                                 (§5)
├── extractor.rs        extract: the winning line from the tables                             (§6)
├── tree.rs             ProofTree: the whole proof from the tables; proves, zone              (§6)
└── auto.rs             solve_auto: only a node budget, several threat_limits in turn         (§5)
src/feature/shape.rs       ShapeMap: what a stone would make, per point, player and direction    (§8)
```

The whole search on one screen. `solve` proves the root, then walks the
proof again to read off the line:

```
VCTSolver::solve = advance_generation; search; extract
VCTSolver::prove = advance_generation; search; first_move   (extract's first step)
│
├── search ──► search_attacks(root, no_threshold).is_proven()
│
│   search_attacks (OR node, attacker to move)                         §5
│   ├── check_event: Defeated → disproven; Forced(p) → attacks = [p]
│   ├── generate_attacks                                               §3
│   │     attacker_vcf.vcf      has a VCF?          → Terminal(proven), else its zone
│   │     defender_vcf.threat   must parry a threat? → only threat_defences
│   │     points the zone leaves as threats (in it, or a Sword), by priority §8
│   │     (twos instead when the budget cut the zone short)
│   └── expand_attacks: loop { select_attack; play best; search_defences; store in attacker_table }
│
│   search_defences (AND node, defender to move)
│   ├── check_event: Defeated → proven; limit ≤ 1 → disproven; Forced(p) → defences = [p]
│   ├── generate_defences                                              §3
│   │     attacker_vcf.threat   was that a threat?  → else Terminal(disproven)
│   │     defender_vcf.vcf      defender wins first? → Terminal(disproven)
│   │     threat_defences, by priority                                 §8
│   └── expand_defences: loop { select_defence; play best; search_attacks; store in defender_table }
│
└── extract ──► follow proven children through the tables               §6
```

- Proof numbers ([§4](#section-4)) decide which child `select_*` picks.
- The threshold policy ([§5](#section-5)) decides how long `expand_*` stays in it before
  returning to the parent.
- That policy is the only difference between the DFS, PNS and df-pn modes.

</details>

<a id="section-2"></a>

## 2. `VCTState` and the nested VCF searches

```rust
pub struct VCTState {
    game: Game, attacker: Player, limit: u8, threat_limit: u8,
    shapes: ShapeMap, swords: SwordMap,
}
```

- `threat_limit` is part of the question, like `limit`:
  `VCTState::from_board(&board, attacker, limit, threat_limit)`.
  - `key()` mixes it into the position (`apply_threat_limit`, [04 §3](04-solver-framework.en.md#section-3)), so
    the proof tables and candidate caches keep one entry per
    `threat_limit`. Under another one, other moves count as threats and
    the tree is another one.
  - So one `VCTSolver` answers under any `threat_limit`, in any order
    (`test_reused_solver_matches_fresh_across_threat_limits`).

- `shapes` is the `ShapeMap` ([§8](#section-8)) of both players.
  - `after_play` / `after_undo` only mark the move's lines stale.
  - They are recomputed when next read (`sorted_attacks` /
    `sorted_defences`), which happens only on a candidate-cache miss.
- `next_key(m)` is `key()` of the child after `m`, computed by XOR from the
  board's Zobrist hash without playing `m`. This keeps table lookups for
  unexpanded children cheap.
- `swords` is a `SwordMap` ([02 §7](02-board-implementation.en.md#section-7)), marked the same way.
  - `vcf_state` / `threat_state` sync it and hand a clone to the nested
    `VCFState`.
  - So each nested VCF starts in sync, and the next one reuses what this
    one computed.

### Two derived `VCFState`s

The VCT search constantly asks "is there a VCF here?". `VCTState` derives
the VCF state for two questions:

| Method | Position | VCF attacker | VCF limit | Question |
| --- | --- | --- | --- | --- |
| `vcf_state(max)` | as is | side to move | `min(limit, max)` | Does the side to move win by fours right now? |
| `threat_state(max)` | after a pass by the side to move | the other side | `min(limit − 1, max)` if the attacker is to move, else `min(limit, max)` | If I did nothing, would the other side have a VCF? |

### `NestedVCF`: one per side

`nested_vcf.rs` packages a VCF solver with its depth bound and the side it
belongs to:

```rust
pub struct NestedVCF { solver: IDDFSSolver, depth: Option<u8>, for_attacker: bool }
impl NestedVCF {
    pub fn vcf(&mut self, state: &mut VCTState, budget) -> Option<Mate>;     // this side, to move, has a VCF?
    pub fn vcf_or_zone(&mut self, state: &mut VCTState, budget) -> Result<Mate, Area>; // the same, or where a stone could give it one
    pub fn threat(&mut self, state: &mut VCTState, budget) -> Option<Mate>;  // this side would have one if the other passed?
}
```

`VCTSolver` holds `attacker_vcf` and `defender_vcf`:

| | Built by | Depth |
| --- | --- | --- |
| `attacker_vcf` | `NestedVCF::attacker` | the state's `threat_limit` (`depth: None`) |
| `defender_vcf` | `NestedVCF::defender` | `DEFENDER_VCF_DEPTH` (2), a constant in `solver.rs` |

- Their memos are keyed by the VCF state's own limit, the depth asked at,
  not by the `threat_limit`. So they serve every `threat_limit` the solver
  is asked under.
- `defender_vcf` asks the same questions under every `threat_limit`, so it
  shares the most.

Two objects × two questions give the four calls the generators make:

| Call | Side to move | Asks |
| --- | --- | --- |
| `attacker_vcf.vcf` | attacker | Can the attacker win by fours right now? |
| `defender_vcf.threat` | attacker | If the attacker passed, would the defender have a VCF? (What must this attack also parry?) |
| `attacker_vcf.threat` | defender | If the defender passed, would the attacker have a VCF? (Was the last attack a threat?) |
| `defender_vcf.vcf` | defender | Can the defender win by fours right now? (Does the defender win first?) |

- `vcf` asserts that its own side is to move, `threat` that the other side
  is. A call the other way round is a bug in the search, not a question.
- The solver inside is an `IDDFSSolver` with `limits = [1]`, called through
  `search`. So its dead-end memo ([04 §5](04-solver-framework.en.md#section-5)) lives for the whole VCT search and
  across searches, and its nodes are charged to the same `NodeBudget`.

<a id="section-3"></a>

## 3. Move generation (`generator.rs`)

`generate_attacks` and `generate_defences` return a `Candidates`:

```rust
pub enum Candidates {
    Moves(Vec<Candidate>),  // an inner node: the moves to try, best first
    Terminal(PnDn),         // decided here without expanding: PnDn::proven or PnDn::disproven
}
pub struct Candidate { pub point: Point, pub estimate: u32 }
```

A `Candidate`'s `estimate` is the number its child starts from while the
tables know nothing about it: the proof number of an attack, the disproof
number of a defence ([§5](#section-5), *Selection*).

### The candidate caches

- Results are cached in an `LruCache` of 65,536 entries per generator.
- The key is `zobrist_hash()`: position *and* limit, because the nested VCF
  depth is `min(limit, depth)`. The position includes the `threat_limit`
  ([§2](#section-2)), which decides what the nested VCF finds.
- Nothing is cached when the budget ran out.

The capacity balances regeneration cost and memory. Caches start empty;
small searches do not allocate the full capacity up front. See the
[capacity experiments in 08](08-performance.en.md#cache-capacity).

### `compute_attacks` (attacker to move)

0. If a parent defender node passed down its threat VCF (`threat_hint`),
   replay it first (`replay_vcf_len`) up to `min(limit, threat_limit)`.
   A defence that did not break the parent's threat is proven at once
   without running a nested VCF search.
1. `attacker_vcf.vcf_or_zone`: a VCF now? → `Terminal(proven)`.
   - Not needed for correctness (the main search would find the fours one
     `Forced` reply at a time), but much faster.
   - If not, it hands back the search's zone ([05 §2](05-solver-vcf.en.md#section-2)): the points where one
     more attacker stone could give the attacker a VCF.
2. `defender_vcf.threat`: would the defender have a VCF if the attacker
   passed? If so, the attack must also parry it: candidates are restricted
   to `threat_defences(threat)`.
3. Candidates are the points that may be threats
   (`sorted_attacks_in(only, zone)`, the test of `may_threaten`), in order
   of `priority` ([§8](#section-8)):
   - in the zone, or
   - in a segment already holding two attacker stones (at least a `Sword`
     along some line in the `ShapeMap`, §8), which the zone leaves to the
     caller.
   - Any other move leaves the attacker without a VCF after a pass, so it
     is no threat.
   - A move need not make a `Two` of its own. A quiet move can threaten a
     VCF whose fours fill its line later: problem 88 of Shigeru Nakamura's
     *中村シェフのおいしい詰連珠*, where Black's N4 makes no two, but the fours
     L4, O4, K4 make row 4 a four (`test_vct_quiet_attack`,
     `vct_quiet_attack`).
   - When the budget ran out the zone is incomplete. The points making at
     least a `Two` stand in for it then; nothing generated is cached.
   - None left → `Terminal(disproven)`.
4. The `width` is the number of points (of `only`, if given) where the
   attacker makes at least a `Two`, counted along the way.
5. Each gets its estimate in the same pass as `priority`
   (`attack_candidates_in` / `score_attack`): `width / 4` for a four or a
   White three with an eye where Black's stone looks forbidden (narrowing
   Black's replies like a four), `width / 2` for any other three, `width`
   for any other ([§5](#section-5), *Selection*).
   The cached candidates keep these estimates; each expansion then raises
   those far from the last two moves (`localize`, [§5](#section-5)).

Notes:

- Otherwise, candidates are *not* checked for being threats here. That
  happens one ply down at the defender node, where a non-threat is refuted
  at once, for a nested VCF search and a node each. The zone saves that
  for about half the non-threats on the benchmark.
- The `width` counts the twos, not the candidates, because it seeds the
  proof numbers of the unexpanded children ([§5](#section-5)). A move that is no threat
  would only be disproven, never make its siblings easier to prove.
  Seeding with the count of candidates tips the search towards other
  lines: when quiet moves were added, the benchmark's nodes went up 27%
  with that count, and 11% with the twos.

### `compute_defences` (defender to move)

1. Threat check: if a parent defender node passed down its threat VCF across
   a defender counter-four and the attacker's forced block (`threat_hint`),
   replay it after a pass (`replay_vcf_len`) up to
   `min(limit - 1, threat_limit)` first. If it still holds, reuse it
   without running a nested VCF search; otherwise call
   `attacker_vcf.threat`. If there is no VCF after a pass, the last attack
   was no threat → `Terminal(disproven)`.
2. `defender_vcf.vcf`: does the defender have a VCF of their own (within
   `DEFENDER_VCF_DEPTH`)? Then the defender wins first →
   `Terminal(disproven)`.
3. Candidates are `threat_defences(threat)` in order of `priority` ([§8](#section-8))
   (`sorted_defences`), minus forbidden moves. None left →
   `Terminal(proven)`: the threat cannot be answered.
4. Each gets the estimate `n`, the number of candidates, and `threat.path`
   is kept alongside them in `defences_cache` (`DefenceCandidates`) so
   children reached directly or through counter-fours can replay it.

Step 2 is a shortcut, not needed for a correct answer:

- The candidates of step 3 always include every four the defender can make
  (`four_moves`, below). So a counter-VCF longer than `DEFENDER_VCF_DEPTH`
  is still searched, one counter-four and the attacker's forced block at a
  time.
- If the counter-fours break the threat, or use up the `limit`, the defence
  holds. Either way the error is on the side of "no mate".
- The same holds for `defender_vcf.threat` in `compute_attacks`: it only
  narrows the attacks.
- So the depth changes how much is searched, never the verdict. On the
  benchmark (07) every depth tried (0, 1, 2, 255) gave the same verdicts
  ([08 §8](08-performance.en.md#defender-vcf-depth)).

### `threat_defences`

`VCTState::threat_defences(&threat)` is the heuristic list of moves that
might stop a threatened VCF, in this order:

| Part | Points |
| --- | --- |
| the path | Every stone of the threat — the attacker's fours and the defender's blocks. Occupying any of them breaks the sequence. |
| `end_breakers(end)` | For `Fours(p1, p2)`, the two winning points. For `Forbidden(p)`, `p` plus every empty point within 5 along its four lines (`neighbors(p, 5, true)`): a stone nearby can change whether `p` is forbidden. |
| `counter_defences(threat)` | Replay the threat after a pass. At each defender block in it, collect the eyes of the defender's `Sword`s through that block: points where the defender would get a four during the sequence, which played now may become a counter-four. |
| `four_moves()` | Every four-making move (`Sword` eye) the defender has now: counter-fours that force the attacker to answer. |

The list may repeat a point; `sorted_defences` keeps only the first.

<a id="section-4"></a>

## 4. Proof numbers (`proof.rs`)

```rust
pub struct PnDn { pub pn: u32, pub dn: u32, pub limit: u8 }
pub const INF: u32 = u32::MAX;
pub const MAX_OPEN: u32 = INF - 1;
```

- `pn`, the **proof number**: the fewest leaves still to be won to prove
  this node for the attacker.
- `dn`, the **disproof number**: the same for refuting it.
- `pn == 0` is proven, `dn == 0` disproven.

| Constructor | `(pn, dn)` | Meaning |
| --- | --- | --- |
| `PnDn::unknown()` | `(INF, INF)` | A position the tables know nothing about. |
| `PnDn::no_threshold()` | `(INF, INF)` | A threshold never exceeded: "search until decided". Same value as `unknown`, different role. |
| `PnDn::proven(limit)` | `(0, INF)` | The attacker wins. |
| `PnDn::disproven(limit)` | `(INF, 0)` | The attacker cannot win within `limit`. |
| `PnDn::unexpanded_defence(n, limit)` | `(n, 1)` | First guess for an unexpanded child of an OR node (defender to move); `n` = the attack's estimate ([§3](#section-3)). |
| `PnDn::unexpanded_attack(n, limit)` | `(1, n)` | First guess for an unexpanded child of an AND node (attacker to move); `n` = the defence's estimate. |

Children combine in two ways, each stopping at `MAX_OPEN`:

- At an **OR** node (`select_attack`): proving it costs as much as its
  cheapest child (min pn). Disproving it means disproving every child:
  `WeakSum`, the largest child's dn plus one for each other open child.
- `min_dn_sum_pn` at an **AND** node: min dn, and the sum of the pn.
- Why not the sum of the dn: it counts a position once for every path to
  it, and the same position is reached by many orders of the attacks. The
  sums grew into the billions (`vct_auto_long`). `WeakSum` is the rule of
  weak proof-number search (Ueda et al., 2008); see
  [08](08-performance.en.md#weak-dn) for what it changed.
- The AND side keeps the sum: weak numbers there cost far more than they
  saved.
- `INF` means decided, so an open node's number must not reach it. The
  selectors set `INF` themselves for a decided node ([§5](#section-5)).
- Why: the sums do reach it. In `vct_auto_long` the root's disproof
  number added up to `INF` with no child decided. Against the root's
  threshold, `INF`, the search stopped there, and the caller read the
  open root as a disproof. `vct_auto` then never asked that
  `threat_limit` again.

- From the root, taking the smallest `pn` at OR nodes and the smallest `dn`
  at AND nodes leads to the leaf whose result would change the root most:
  the *most-proving node*. The selectors follow it ([§5](#section-5)).
- `limit` rides along as the minimum over the children: the least budget
  left where the subtree was decided. The extractor uses it ([§6](#section-6)).

### `ProofTable`

The solver keeps two tables:

- `attacker_table`: nodes reached by an attack (defender to move).
- `defender_table`: nodes reached by a defence (attacker to move).

Each is a `ProofTable`, two `Memo`s under one roof:

| Half | Keyed by | Holds |
| --- | --- | --- |
| `estimates: Memo<PnDn>` | `Key::hash()`: position and limit | Every node inserted, as is. A proof number short of a decision belongs to the limit it was computed at. |
| `decided: Memo<Decided>` | `Key::position` alone | The smallest proven and the largest disproven limit seen for the position. |

- `insert(state, node)` always writes `estimates`, and writes `decided` when
  the node is proven or disproven.
- `lookup_next(state, m)` reads the child after `m` by `next_key`: first
  `estimates`, then `decided`, where a proof at a smaller limit or a
  disproof at a larger one still answers ([04 §3](04-solver-framework.en.md#section-3)).
  - Through `decided`, a search at limit 5 reuses what a search at limit 4
    settled, and a proof found from one root answers under another root at
    any deeper limit.
- `lookup_children(state, candidates)` is `lookup_next` for each candidate:
  what an expansion starts from ([§5](#section-5), *Expansion*).

`transfer_from` is where `decided` starts to apply.

- The generators ask the nested VCF solvers with `min(limit, depth)`. Below
  that depth the candidate lists still change with the limit, and two
  limits describe different trees.
- It is `max(threat_limit, DEFENDER_VCF_DEPTH + 1, 2)`, that is
  `max(threat_limit, 3)`.
  `VCTSolver::with_carry_capacity` sets the part that does not move,
  `max(DEFENDER_VCF_DEPTH + 1, 2)` (`transfer_floor`), and
  `ProofTable::transfer_from` raises it to the state's `threat_limit`.
- `decided` is keyed by a position that includes the `threat_limit`, so a
  decision never carries from one `threat_limit` to another.
- Below it, nothing is recorded in or read from `decided`.

<a id="section-5"></a>

## 5. Search (`searcher.rs`, `threshold.rs`, `solver.rs`)

### Node functions

`VCTSolver::search(state, budget)` checks `limit == 0`, then returns
`search_attacks(state, PnDn::no_threshold(), budget).is_proven()`, or
`search_defences` when the defender is to move at the root
(`VCTState::defending`, see *The root report* below). The two node
functions call each other:

```
search_attacks(state, threshold):              # OR node, attacker to move
    budget.consume() or → unknown
    Defeated(_)  → disproven(limit)
    Forced(p)    → expand_attacks([p])
    otherwise    → generate_attacks: Terminal(n) → n | Moves(a) → expand_attacks(a)

search_defences(state, threshold):             # AND node, defender to move
    budget.consume() or → unknown
    Defeated(_)  → proven(limit)                # the attacker has won
    limit ≤ 1    → disproven(limit)             # no attacking move left after this defence
    Forced(p)    → expand_defences([p])
    otherwise    → generate_defences: Terminal(n) → n | Moves(d) → expand_defences(d)
```

### Selection

`select_attack(limit, attacks, children)` expands nothing. It reads the
children's numbers as the attacker table has them (`children`, kept by the
expansion below) and returns a `Selection`:

| Field | |
| --- | --- |
| `node` | The node's own numbers: min pn and `WeakSum` dn over the children ([§4](#section-4)). A child not yet in the table counts as `unexpanded_defence(estimate)` ([§3](#section-3); `1` for a forced move). |
| `best` | The child with the smallest `pn` (the most-proving child), as an index into the candidates. |
| `unvisited` | Whether `best` is not in the table yet: it has never been searched. |
| `best_child`, `second_child` | The numbers of the best and second-best child. |
| `rest` | What the children other than `best` add to the node's dn (`WeakSum::rest`: one per other open child). At an AND node, the sum of the pn less `best`'s. |

- If a proven child turns up, `node` becomes `(0, INF)` at once.
- `select_defence` mirrors it: smallest `dn`, `min_dn_sum_pn`, unexpanded
  children count as `unexpanded_attack(estimate)`, and `node.limit` is
  `limit − 1`.

The estimates ([§3](#section-3)) are a deliberate trick:

- They start from the number of siblings, so narrow nodes look easier and
  the search prefers forcing lines.
- An attack's estimate is then lowered by how far the move narrows the
  defender's replies: a four leaves one and starts at a quarter of the
  sibling count; a three leaves a few and starts at half.
- So the search follows fours and threes further before it turns to quieter
  attacks, wherever they stand in the candidate order.

Favouring fours and threes helps on heavy cases, but can lead to detours
when the search follows long chains of fours. See the
[estimate experiments in 08](08-performance.en.md#initial-estimates).

### Locality (`localize`)

`search_attacks` hands its copy of the candidates to
`VCTState::localize` before expanding them:

- An attack more than `LOCALITY_DISTANCE` (4) rows or columns away from
  both the attacker's last move and the defender's reply has its estimate
  multiplied by `LOCALITY_FACTOR` (8).
- The root has no last move, so its estimates stay as generated.
- It is done after the cache, not in `compute_attacks`: it depends on the
  moves that led to the position, and the cache is keyed by the position.

Why: a board often has several areas where the attacker can threaten.

- A threat in another area is answered there and leaves the mate here
  standing. So its proof number looks as small as the mate's, and a four
  or a three there has the smaller estimate.
- But each of its defences is another position, so the mate is proven
  again under every one of them.
- Two such areas where neither mates make it worse: the positions are
  every pair of their states.

The factor only delays the far attacks; they are still searched once the
near ones grow dearer. See the [locality experiments in 08](08-performance.en.md#locality).

### Expansion

`expand_attacks` is one loop, shared by all three modes:

```
expand_attacks(state, attacks, threshold):
    children = attacker_table.lookup_children(state, attacks)
    children[a] = disproven for each a with no child, if forbidden_attacks has move_key(a)
    children[a] = disproven for each a with a child not disproven, if a is forbidden
    loop:
        s = select_attack(limit, attacks, children)
        if s.node.pn ≥ threshold.pn or s.node.dn ≥ threshold.dn: return s   # exceeds_threshold
        if budget exhausted:                                     return s
        if s.unvisited and s.best is forbidden:
            forbidden_attacks.insert(move_key(s.best))
            children[s.best] = disproven                         # not in the table
            continue
        next = P::next_threshold_attack(s, threshold)
        with_move(s.best):
            result = search_defences(child, next)
            if budget not exhausted: attacker_table.insert(child, result)
        children[s.best] = result
```

Children read once:

- The children's numbers are read from the table once, when the expansion
  starts. After that the loop writes back only the child it just searched.
- That is exactly what reading the table again would give. Searching one
  child cannot change a sibling's entry: every position under the child
  holds the child's stone, and no sibling's does (the VCT search never
  passes).
- When the loop read the table for every child at every step, the lookups
  were a tenth of the time in a profile of `vct_small_but_long`. Reading
  them once takes 4% off the whole benchmark (5% off the default set), with
  the same nodes.

Forbidden attacks:

- `compute_attacks` leaves forbidden moves among the candidates. Few are
  forbidden (about one in three hundred on the benchmark), and most
  candidates are never searched.
- An attack is only asked about when it is first about to be searched; a
  forbidden one is disproven without a node.
- The disproof is kept by the move, in `forbidden_attacks`, not in the
  table. The table is keyed by the position, and another order of the
  moves may reach the same position with the point played while it was
  not forbidden. A disproof stored there would deny that order its line.
  When it was stored there, legal attacks read such a disproof 52 times in
  three cases of the benchmark, each within one search.
- `VCTState::move_key(a)` is `next_key(a)` with a stone of the other
  colour also at `a`: no real position, so it tells apart two moves that
  lead to the same position. It has the limit and `threat_limit` in it, as
  the table's key does.
- An expansion reads `forbidden_attacks` for the children the table does
  not have, before it takes their numbers. Otherwise a forbidden child
  would count as unexpanded at every new expansion, the node's numbers
  would differ from the ones it was last left with, and df-pn could go
  back and forth between the two without end.
- Until then it counts in its parent's numbers like any other unexpanded
  child. So the search takes other lines than when forbidden moves were
  left out beforehand.
- A child already in the table is checked when the expansion starts, if it
  is not disproven. The table is keyed by the position, and the same
  position may have been reached by another order of the moves, one that
  played the point before it was forbidden (in this search, or in an
  earlier one on the same solver). Its proof holds there but not here, and
  a proven child would prove the parent at once, before the check above.
  The extractor skips forbidden attacks for the same reason.

`expand_defences` is the same with `select_defence`, the defender table,
`P::next_threshold_defence` and `search_attacks`.

- A node keeps expanding its most-proving child until its own numbers cross
  the threshold its parent handed down.
- The root's threshold is `no_threshold`, so the root loops until decided.

The threshold is checked before the first expansion too. A node whose
initial numbers already cross it returns after generating its moves.
Always expanding once has large, position-dependent tradeoffs and was
left out; see the [comparison in 08](08-performance.en.md#first-expansion).

### Threshold policies

`P: ThresholdPolicy` is the type parameter of `VCTSolver<P>`. The three
policies are zero-sized types; `DFSVCTSolver`, `PNSVCTSolver`,
`DFPNSVCTSolver` are the aliases.

| Policy | Child threshold | Effect |
| --- | --- | --- |
| `DFSThreshold` | `no_threshold` | The chosen child is searched to a decision before the parent looks at another: plain depth-first search, with proof numbers only for move ordering. |
| `PNSThreshold` | `(best_child.pn + 1, best_child.dn + 1)` | The child returns as soon as its numbers change, so the most-proving child is re-selected at every level after every expansion: best-first proof-number search inside a recursion. |
| `DFPNSThreshold` | Formula below | Stay in the best child with a margin, without crossing the parent threshold. |

The child threshold at an OR node in df-pn (Nagai & Imai, 2002):

```text
pn = min(threshold.pn, second_child.pn + 1 + second_child.pn / 8)
dn = threshold.dn - rest
```

At an AND node, exchange `pn` and `dn`.

- `rest` is `Selection::rest`: what the other children add.
- With sums, `threshold.dn - rest` is the textbook
  `threshold.dn - node.dn + best_child.dn`.
- With `WeakSum`, the node's dn is `best_child.dn + rest` once the child
  is the largest, so the child may grow to `threshold.dn - rest`. The
  textbook formula would send it back sooner whenever another child's dn
  is larger.

The margin `second_child.pn / 8` is the "1 + ε trick" (Pawlewicz & Lew,
2006) with ε = 1/8.

- Plain df-pn lets the best child grow only one past the second-best. When
  the two are close, the search keeps switching between them, going back up
  to the parent and down again each time.
- With the margin it stays a while longer in the one it is in.

ε = 1/8 helped both the default set and cases with long chains of fours.
See the [margin comparison in 08](08-performance.en.md#dfpn-margin).

### The solver struct

```rust
pub struct VCTSolver<P: ThresholdPolicy> {
    attacker_table: ProofTable,  defender_table: ProofTable,
    attacker_vcf: NestedVCF,     defender_vcf: NestedVCF,
    forbidden_attacks: Memo<()>,
    attacks_cache: CandidatesCache,  defences_cache: CandidatesCache,
    children: Vec<Option<PnDn>>,
    report: RootReport,  root_next: bool,  root_nodes: Vec<u64>,
    policy: PhantomData<P>,
}
```

- `children` is one stack for all the expansions under way, each on top of
  its parent's ([§5](#section-5), *Expansion*).
- The methods above are `impl` blocks on it, one file per phase.
- It implements `Solver` ([04 §4](04-solver-framework.en.md#section-4)):
  - `solve` is `advance_generation` on both tables, `forbidden_attacks`
    and both nested solvers, then `search`, then on success `extract` with
    an unlimited budget (`search_path`).
  - `prove` is the same, with `first_move` in place of `extract`: the
    root's proven attack (`attack_proof`, or the forced move), or the first
    move of the attacker's VCF.
  - `clear` empties the tables, nested solvers and caches.
  - `memo_len` sums the five memos, `forbidden_attacks` among them (the
    caches are bounded already).

### The root report (`report.rs`)

`root_report()` returns what the last `search` knew about its root and
each of the root's moves when it ended, proven, disproven or cut short
(`RootReport`). It reads nothing from the tables: the search records it as
it goes.

- `search` sets `root_next`. The first `expand_attacks` / `expand_defences`
  after that is the root's (the root's node function expands before any
  other node does), takes the flag, and counts the nodes under each child
  in `root_nodes`.
- When the root's expansion ends, its candidates and their entries in
  `children` are copied into the report: the numbers the search last saw,
  including those of a child cut short, which are in no table. A disproven
  attack that is forbidden (`forbidden_attacks`, or forbidden now) is
  `Forbidden`.
- A root decided without expanding (a VCF, a five, nothing to try, limit
  0) has no moves; the report then has only its numbers.
- `search` also stores the root's numbers and the nodes it used.
- Every way of asking the solver searches through `search`, so the report
  is of the last question asked: of the last round for `solve_auto`.

| `MoveStatus` | The child's numbers |
| --- | --- |
| `Unexpanded` | none: not searched, not in the tables |
| `Open { pn, dn }` | neither 0 |
| `Proven` | `pn == 0`: the attacker wins after the move |
| `Disproven` | `dn == 0` |
| `Forbidden` | `dn == 0`, and Black may not play the attack |

- With the defender to move, the moves are the defences
  (`compute_defences`); a point not among them does not stop the threat.
  With the attacker to move, a point not among them is no threat.
- Recording costs no nodes. On a reused solver's `prove` it adds about
  0.5 microseconds a call (`examples/prove_cost.rs`).

### Only a budget (`auto.rs`)

`VCTSolver::solve_auto(board, attacker, budget)` takes no `limit` and no
`threat_limit`; only the budget bounds it. `prove_auto` is the same search
ending in `first_move` instead of `extract`. `SolveMode::VCTAUTO` (code 17)
and `wasm::solve_vct_auto` call it.

```
solve_auto:
    advance_generation                       # once, for every round
    slice = AUTO_FIRST_SLICE (1000)
    loop:
        for t, share in AUTO_THREAT_LIMITS (2, 3, 1, 4), AUTO_SLICE_SHARES (6, 4, 2, 1), unless t is disproven:
            part = budget.slice(slice * share)
            search(VCTState(board, attacker, AUTO_LIMIT (255), t), part)
            budget.absorb(part)
            proven              -> extract (prove_auto: first_move), done
            finished unproven   -> t is disproven
        all disproven -> Disproven; budget out -> Unknown
        slice *= 2
```

- **No limit.** At 255 the proof numbers decide how deep to go.
  - A limit only cuts the tree. Deepening it one by one costs most in the
    disproofs at the limits below the mate, which carry downwards only
    ([§4](#section-4)).
  - Deepening `limit` from 1 on the `quick` cases cost 1.9 times one
    search at the right limit (median), and up to 26 times.
  - Searching at 255 cost about the same as at the right limit (median
    1.0), but finds a longer line on most.
- **Several `threat_limit`s.** What each costs varies widely from position
  to position, and not in step with `t`:
  - `vct_game_black_l07_3`: 1.6k nodes under 3, 47k under 2.
  - `vct_game_black_l05_2`: 17k under 2, 785k under 1.
  - `vct_fukumi` has a VCT under 3 only. `vct_game_black_l08_2` is found
    under 1, while 2 alone does not finish within 5M nodes.
    `vct_quiet_attack` is found under 4 only.
- **Unequal slices.** 2 proves most positions, so it gets the largest
  share; 4 is needed by few, so it gets the smallest (see the tuning
  below).
- **Rounds lose little.** A slice that runs out leaves its finished
  subtrees in the tables, and the next round goes on from them.
  - The `threat_limit` is in every key ([§2](#section-2)), so the rounds under one never
    read the tables of another. The nested VCF memos they share.
  - One generation for the whole call: one per slice would let the memos
    drop what the rounds under the other `threat_limit`s found.
- **What it answers.**
  - `Some(mate)`: a VCT, not the shortest. `solve_path` with `shortest`
    looks for the shortest under the same `threat_limit` (below).
  - `None`, budget left: no VCT of any length under any of
    `AUTO_THREAT_LIMITS`.
  - `None`, budget exhausted: unknown.

On the benchmark cases tagged `vct` but `heavy`, 5M nodes each (105
positions). A `_short` case is the same position as its proven case, so it
has a longer mate and is proven here.

| | |
| --- | --- |
| Proven | 103: all but `vct_small_but_long` and `vct_game_white_l15_1_short` |
| Nodes, against `vct_dfpns` at the case's own `limit` and `threat_limit` (61 positions proven by both) | median 1.00 times, total 1.88 times |
| Nodes, against `limit` 255 under `threat_limit` 2 alone (96 proven by both) | median 1.00 times, total 1.29 times; 7 more proven |
| Line, against the case's own `limit` | 2.1 attacks longer on average; the same on 15 of 61 |

#### Tuning the schedule

Measured on the same 105 positions, 5M nodes each, against the schedule
before: 2, 3, 1 with equal slices from 1000 nodes, doubling. Nodes are
compared on the 101 positions both prove.

| Schedule | Proven | Nodes against the one before: median, total |
| --- | --- | --- |
| 2, 3, 1, equal slices (before) | 101 | 1.00, 1.00 |
| Another order: 2, 1, 3 / 3, 2, 1 / 1, 2, 3 | 101 | 1.00, 1.02 / 1.08, 1.14 / 1.02, 1.10 |
| Without 1: 2, 3 | 99 (loses `vct_game_black_l08_2`) | 0.98, 0.76 |
| First slice 250 / 500 / 2000 / 4000 / 10000 | 101 | 1.00, 0.99 to 1.18 |
| Growth 1.5 / 3 / 4 | 101 | 1.00, 1.11 / 1.10 / 0.97 |
| Shares 2, 2, 1 / 3, 2, 1 | 101 | 0.99, 0.88 / 1.00, 0.87 |
| 2, 3, 1, 4, equal slices | 103 | 1.19, 1.32 |
| 2, 3, 1, 4, shares 4, 4, 2, 1 / 6, 4, 2, 1 / 9, 6, 3, 1 | 103 | 1.00, 0.96 / 1.00, 0.93 / 1.00, 1.03 |

- 4 proves `vct_quiet_attack` (and its `_short`), which no other
  `threat_limit` proves within 5M nodes.
- Shares 6, 4, 2, 1 (`AUTO_SLICE_SHARES`) is the cheapest schedule that
  keeps 4. Its neighbours cost little more, so it is not a sharp optimum.
- The cost moves to the positions only 1 proves: `vct_game_black_l08_2`
  takes 780k nodes against 349k, as 1 gets 2 shares in 13.
- Dropping a `threat_limit` once a larger one is disproven: no position
  here finishes a disproof within 5M nodes, so it would change nothing.
  The trees are not nested either, so a disproof under 3 does not
  strictly imply one under 2 (#180).
- A larger next slice for a `threat_limit` whose root proof number fell:
  not tried.

#### The shortest mate (`solve_path` with `shortest`)

`solve_path(VCTAUTO, ..)` with `shortest` takes the `threat_limit` the mate
was proven under, and bisects between 0 and `AUTO_LIMIT` for the smallest
limit with a proof, on the same budget ([03 §2](03-solver-api.en.md#section-2)).

On the benchmark cases tagged `vct` but `heavy`, 5M nodes each (105
positions, 103 proven):

| | Plain | `shortest` |
| --- | --- | --- |
| Attacks, total | 947 | 716 |
| Line, against the case's own `limit` (61 positions) | 2.1 attacks longer on average; the same on 15 | the same on 51; fewer on 9, more on 1 |
| Nodes, against plain | | median 4.2 times, total 2.7 times, up to 94 times |

- Fewer or more than the case's `limit`: the mate was proven under
  another `threat_limit` than the case's. `vct_game_black_l08_2` is
  proven under 1, where its shortest is 10 against 8 under the case's 2.
- On 5 positions `shortest` reports more attacks than the plain line
  (`vct_fukumi`: 7 against 5). The plain line shows one branch of a
  deeper mate: its 5 attacks do not hold against every defence. 7 is the
  case's known shortest.
- Proving that no shorter mate exists costs the most. On 3 positions
  (`vct_black_long`, `vct_game_white_l08_4`, `vct_game_white_l09_4`) the
  budget ran out first, and the shortest line found by then is reported.
- A caller who wants any mate fast asks without the option.

<a id="section-6"></a>

## 6. Extraction (`extractor.rs`)

`search` only proves that a win exists. `extract` walks the tables again to
recover the line:

```
extract_attacks(state):                        # attacker to move
    Forced(p)  → play p, extract_defences
    else       → the first empty point, not forbidden, whose attacker_table entry is proven: play it, extract_defences
    none       → attacker_vcf.vcf(state)      # proven by the VCF shortcut in compute_attacks: its path is the tail
    no VCF     → search_attacks(state), then the first proven point again   # its children were dropped

extract_defences(state):                       # defender to move
    Defeated(end) → Mate { end, path: [] }
    Forced(p)     → play p, extract_attacks
    else          → among the legal threat_defences(attacker_vcf.threat(state)), the proven child with the smallest PnDn::limit
    none proven   → search_defences(state), then the same again           # its children were dropped
    still none    → Mate { end: NoDefence, path: [] } # proven because no legal defence existed
```

A proven node's children may be missing from the tables:

- A proof carried over from an earlier search on the same solver can
  outlive the entries under it. A memo drops what the searches before the
  last one wrote ([04 §5](04-solver-framework.en.md#section-5)), and a
  search that only read an entry did not write it again.
- The root is then proven, but the line cannot be followed. Before the
  extractor searched such a node again, `solve` answered `None`.
- Searching it again puts its children back. A fresh solver never needs it.
- Forbidden defences are skipped, as forbidden attacks are: the table may
  have their child proven from another order of the moves.

The proven defence with the smallest `limit` is the one that made the
attacker use the most moves. So the reported line is against the most
stubborn defence.

### The whole proof (`tree.rs`)

`proof_tree` walks the same tables but keeps every branch: a `ProofTree`.
It answers, for a caller weighing many defences, "does the proof survive
this move?" without a new search each.

```
tree_attacks(state):                           # attacker to move
    Forced(p)  → p (none if forbidden), its child searched if missing
    else       → the first empty point, not forbidden, whose attacker_table entry is proven
    none       → attacker_vcf.vcf(state): a VCF leaf
    no VCF     → search_attacks(state), then the first proven point again   # as in extract_attacks

tree_defences(state):                          # defender to move
    Defeated   → Won
    Forced(p)  → p
    else       → threat = attacker_vcf.threat; every legal point of threat_defences(threat),
                 each proven in defender_table (searched if missing)
```

- **Transpositions are one node.** Nodes are keyed by `State::zobrist_hash`
  (position and limit), as in the tables, so the tree is a DAG. Unfolded,
  a proof of 10 or more attacks can have tens of millions of lines.
- **Forbidden attacks are skipped** even when the table has their child
  proven. The table is keyed by position, and the same position may have
  been reached by another order of the moves, one that played the point
  before it became forbidden.
- **Missing defences are searched.** The threat asked again may not be the
  one the search generated its defences from. A defence the search did not
  try leaves the search's own threat standing, so it proves quickly.

`proves(state, tree)` checks a tree on another position, typically one
with a defender's stone added. It mirrors the node functions of §5:

| Node | Checked |
| --- | --- |
| Attacker, attack | Still empty and not forbidden; the forced move if the defender has a four |
| Attacker, VCF leaf | Its path replays as a VCF |
| Defender, `Forced` | The reply is in the tree |
| Defender, threat | The stored threat replays as a VCF after a pass; the defender has no VCF (`defender_vcf.vcf`, the only search); every legal point of `threat_defences` on this position is in the tree |

Each node is checked once, however many lines reach it. `true` is a proof
as good as the search's own. `false` only says this proof does not carry
over.

`ProofTree::zone` is where a defender's stone may break the tree. It is
collected on the walk:

- every point the proof plays, and the moves of every VCF in it;
- around each attacker move, its lines up to 4 cells (5 for Black);
- the ends of each VCF (both fives, or 5 cells around a forbidden one);
- 5 cells around each defence left out as forbidden;
- the points where a defender's stone joins a segment holding two of the
  defender's stones, after each defender move (new fours to defend or win
  with);
- at each defender node, the zone of `defender_vcf.vcf_or_zone` ([05 §2](05-solver-vcf.en.md#section-2)).

A stone elsewhere leaves `proves` true. The forbidden rings are the same
approximation as in `search_zone` and `threat_defences`.
`test_proof_tree_zone_and_proves` checks this on every proven `quick` case
of the benchmark, at every point.

What it buys, on those 43 cases (`examples/proof_tree.rs`):

| | |
| --- | --- |
| Points outside the zone (free) | 31% of the defender's legal points |
| Points inside it that `proves` accepts | 57% |
| `proves`, per point inside the zone | median 67 nodes (a new search: 6,572) |
| `proof_tree`, against the solve before it | median 8% of its nodes; DAG of 78 positions |
| Points `proves` turns down that still have a VCT | 513 of 2,501 (another proof) |

<a id="section-7"></a>

## 7. Walk-through

`test_vct_black` (No. 02 of Hiroshi Okabe's five-move problems), Black to
move:

Coordinates: Black `H10,H9,J9,H8,I7`; White `I11,I9,G8,J8,H7`.
The top row is 15 and the left column is A.

```
 . . . . . . . . . . . . . . .
 . . . . . . . . . . . . . . .
 . . . . . . . . . . . . . . .
 . . . . . . . . . . . . . . .
 . . . . . . . . x . . . . . .
 . . . . . . . o . . . . . . .
 . . . . . . . o x o . . . . .
 . . . . . . x o . x . . . . .
 . . . . . . . x o . . . . . .
 . . . . . . . . . . . . . . .
 . . . . . . . . . . . . . . .
 . . . . . . . . . . . . . . .
 . . . . . . . . . . . . . . .
 . . . . . . . . . . . . . . .
 . . . . . . . . . . . . . . .
```

`solve(VCTDFS, &board, Black, SolveLimits::new(4).with_threat_limit(1))`
(and likewise `VCTPNS`, `VCTDFPNS`) proves it with the line
`F10,G9,I10,G10,H11,H12,G12`, ending `Fours(F13, K8)`. At `limit = 3` it
is `Disproven`.

| Move | Why it is a threat / forced | `limit` after |
| --- | --- | --- |
| `F10` (Black) | three `F10,_,H8,I7`: after a pass `G9` is a straight four, a one-move VCF | 4 |
| `G9` (White) | in `threat_defences`: the path of the threatened VCF | 3 |
| `I10` (Black) | three `F10,_,H10,I10` | 3 |
| `G10` (White) | blocks it | 2 |
| `H11` (Black) | four `H8..H11` | 2 |
| `H12` (White) | `Forced` | 1 |
| `G12` (Black) | `G12,H11,I10,J9` with `F13` and `K8` open: `Fours` | 1 |

At the root, `generate_attacks` orders the candidates by `priority` ([§8](#section-8)):

- `H11` (10: a four and a two, 5, plus 5 for the four), `H12` (9), `F10`
  (6: a three and a two, 4, plus 2 for the three), `G9`, `J6`, `K5` (5
  each), …
- So the depth-first mode tries `H11` first. White's `H12` is forced, and
  with that four spent Black has no VCT in the three attacks left: it is
  disproven.
- The refutation goes into `attacker_table`, and `select_attack` moves on.
  `H12` fares no better, and `F10` is proven.

<a id="section-8"></a>

## 8. Move ordering (`src/feature/`, `VCTState::priority`)

Among candidates with the same estimate ([§3](#section-3)), the order decides which child
the search expands first. A cache in `src/feature/` describes the points,
and `VCTState::priority` weighs them.

### `ShapeMap` (`src/feature/shape.rs`)

The `ShapeMap` says, per player and per empty point, what a stone there
would make on each of the four lines through it, a `Shape`
(`src/board/shape.rs`, the same as `Board::shape_at` answers):

| `Shape` | `rank` | The point is | From ([02 §5.1](02-board-implementation.en.md#section-5-1)) |
| --- | --- | --- | --- |
| `Five` | 5 | the eye of a `Four` | `row_eyes(r, Four)` |
| `Overline` | 0 | Black only: the eye of an `Overlining`, or next to a five | `row_eyes(Black, Overlining)`, `count_mask(Black, 5)` |
| `Straight` | 4 | an eye of a `Three` | `row_eyes(r, Three)` |
| `DoubleFour` | 4 | an eye of swords whose other eyes are two or more cells | the swords' eyes, pair by pair |
| `Four` | 4 | an eye of swords whose other eyes are one cell | the same |
| `Three` | 3 | an eye of a `Two` | `row_eyes(r, Two)` |
| `Sword` | 2 | in a segment holding two | `eyes_of(score_mask(r, 2), ..)` |
| `Two` | 1 | in the shared cells of an open pair of segments holding one | `eyes_of(open_starts(r, 1), ..)` |
| `Nothing` | 0 | none of the above, or occupied | |
| `Dead` | 0 | in no five cells free of the opponent | the opponent's stones, spread over five cells |

- A cell takes the strongest that applies, in the order of the table.
- `Shape::at(line, j, r)` gives the same for one cell of a line, without a
  map, for a caller that asks about a few cells (`Board::shape_at`).
  - It looks the cell up in a table, per player, by the five cells on each
    side of it: a shape depends on no other cell. The key is those ten
    cells in base 3 (3^10 = 59,049 entries, one byte each). A cell off the
    line reads as an opponent stone: neither holds a five of `r`'s, and
    neither makes Black's five an overline.
  - `Shape::scan` fills the table on first use (about 10 ms): it works out
    the middle cell of an 11-cell line, strongest shape first.
  - A test checks the table against `Shape::scan` on every line of 5 to 11
    cells, and on random longer ones. Another checks it against the rows
    read directly, after putting the stone, and against the map's lines,
    on random lines.
  - The map does not use the table: on the sparse lines of a search the
    bit operations above skip most shapes at once, and cost fewer
    instructions than a look-up per empty cell.
- It is kept like the `SwordMap` ([02 §7](02-board-implementation.en.md#section-7)): per line, marked stale on a move
  and recomputed on `sync`, a few bit operations per line and player, and
  a loop over the line's swords for the kinds of four.

The move ordering reads a shape by its `rank`, how far it is from a five:
the three kinds of four rank alike, and `Dead` and `Overline` rank with
`Nothing`. The ranks are what the map gave before it told those apart,
cell for cell (a test checks it on random lines), so the searches are as
they were. `get(p, r)` returns the four as `Shapes`, which, all by rank:

- counts them (`count`: `count(Four)` counts every kind of four;
  `count_at_least`);
- sums them (`total`: `Two` 1 up to `Five` 5);
- picks the highest (`best`);
- drops one direction (`except`);
- guesses whether Black may not play there (`looks_forbidden`: two fours or
  two threes and no five, by direction). It counts a `DoubleFour` as one
  four, leaves out an `Overline`, and does not see that a three is fake.

`forbidden_eyes(board, p, r)` counts the fours and threes `r` makes at `p`
that leave an eye where Black's stone looks forbidden:

- For White: a four Black cannot block, or a three Black has fewer ways to
  stop.
- For Black: a three that cannot become a straight four there.
- The stone at `p` is on no other line through the eye than the row's, so
  Black's shapes along the others are read as they are.

### `priority`

`sorted_attacks` / `sorted_defences` sort by `VCTState::priority(p)`,
highest first; ties keep their order. It scores what the move makes for the
side to move, the way a player sizes up a move:

| Term | Value | Why |
| --- | --- | --- |
| attack only: every direction, by its shape | `Shapes::total` | The next threats are made of twos and swords too. |
| each `Four` | +5 | Narrows the opponent's replies to one. |
| each `Three` | +2 | Narrows them to a few. |
| each direction at `Sword` or more, beyond the first | +5 | Threats along several lines at once (four-three, double threats). |
| White: each four / three with an eye Black looks forbidden at | +20 / +10 | Black cannot answer there. |
| Black: each three whose straight-four point looks forbidden | −2 | The three may be fake. |
| Black: the point itself `looks_forbidden` | −20 | Black cannot play it if it really is forbidden, which is found only when it is first searched ([§5](#section-5)). If it is not, the threes are fewer than they look. |

- For a defence the first term is left out. Every defence here stops the
  threat one way or another (`threat_defences`). Ordering them by how much
  the attacker wants the point (by its stones or its shapes there) made
  the search larger on the benchmark (07) than these terms alone.
- The weights were tuned on the benchmark too.
- The first term replaced a `PotentialField`: per point, the attacker's
  stones in the live segments through it, which also ordered the defences.
  With the fours and threes above, it barely changed the attacks' order,
  the defences did better without it, and keeping it in step with the
  board took about a fifth of the search's time.

<a id="section-9"></a>

## 9. Cheat sheet

| Question | Where to look |
| --- | --- |
| Why did the search stop at depth N? | `limit` counts attacker moves; `search_defences` returns `disproven` at `limit ≤ 1` |
| A threat is not recognised | `compute_defences` step 1, `attacker_vcf.threat` with depth `threat_limit`; the nested VCF sees only `Sword` eyes |
| A defence is missing | `VCTState::threat_defences`: path, `end_breakers`, `counter_defences`, `four_moves` |
| An attack is missing | A `Two` or more along some line (`sorted_attacks`), then `VCTState::may_threaten` over the zone of `DFSSolver::search_zone` ([05 §2](05-solver-vcf.en.md#section-2)) |
| A counter-attack refutation is missing | `defender_vcf.vcf` only looks `DEFENDER_VCF_DEPTH` (2) deep; a longer counter-VCF is searched through the counter-fours in `threat_defences` (`four_moves`), within the `limit` ([§3](#section-3)) |
| Move ordering | `VCTState::priority` over the `ShapeMap` ([§8](#section-8)); attack candidates need a `Two` or more along some line |
| Which mode does what | `ThresholdPolicy` in `threshold.rs`; everything else is shared |
| Transposition tables | `attacker_table` / `defender_table` (`ProofTable`), the two `LruCache`s, the nested solvers' `dead_ends`; all keyed by `State::key()`, decisions by position alone |
| Why do decisions carry between limits only from some depth? | `transfer_from` in `ProofTable` ([§4](#section-4)) |
| Solving with only a budget | `solve_auto` in `auto.rs` ([§5](#section-5)) |
| Path extraction | `extract`; `End::NoDefence` means no legal defence to follow |
| Which defences a proof survives | `proof_tree`, then `ProofTree::zone` and `proves` ([§6](#section-6)) |
| Adding a regression case | ASCII board + expected path in `solve.rs`, one assertion per relevant `SolveMode` |

*History.* An experimental "lazy" VCT solver (`vct_lazy/`, after 長井歩,
GPW 2011) that interleaved the threat check with the main search used to
live beside `vct/`. It was removed in
[renju-note/quintet#133](https://github.com/renju-note/quintet/pull/133),
which records its state and the measurements behind the removal.
