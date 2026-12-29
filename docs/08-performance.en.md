# Performance history

Read the [summary](#section-1) for the overall improvement and
[§6](#section-6) for the next tuning opportunities. Effects by change
are in [§2](#section-2), rejected ideas in [§5](#section-5), and detailed
experiments in [§8](#section-8). Measurements refer to the stated revisions.

How fast the solvers got, what made them so, and what is left.

- A record of the work from [#149](https://github.com/renju-note/quintet/pull/149) (2026-09-23) to [#170](https://github.com/renju-note/quintet/pull/170) (2026-09-28), measured
  against the 2024 version.
- For the next person tuning the solvers: what has been tried, and where the
  time goes now.

Prerequisites: [07](07-benchmarks.en.md) (the benchmark, nodes against
time), [06](06-solver-vct.en.md) (the VCT search).

<a id="section-1"></a>

## 1. Summary

All 121 cases of `benches/cases/` (`--all`), at four points:

| Point | Commit | Time, all | VCT default (99) | VCT `heavy` (16) | Nodes, all |
| --- | --- | --- | --- | --- | --- |
| 2024-03, [#120](https://github.com/renju-note/quintet/pull/120) | `d8bdf3c` | 498.3 s | 106.4 s | 391.9 s | — |
| 2026-09-23, [#149](https://github.com/renju-note/quintet/pull/149) | `bef47e5` | 433.5 s | 90.4 s | 343.1 s | 309.4M |
| 2026-09-27, [#165](https://github.com/renju-note/quintet/pull/165) | `a34e0c8` | 82.6 s | 24.1 s | 58.4 s | 137.3M |
| 2026-09-28, [#169](https://github.com/renju-note/quintet/pull/169) | `f73f4c5` | 49.6 s | 16.4 s | 33.2 s | 92.3M |

- Time: 10.0 times faster than 2024 in total; 6.5 times on the default set,
  11.8 times on `heavy`.
- Per case: 6.5 times faster as a geometric mean, 8.1 times as a median
  (over the 95 cases that took 1 ms or more in 2024).
- The 6 VCF cases: 1.25 ms → 0.36 ms in total.
- Every case gives the same verdict at all four points, and none timed out.
- [#120](https://github.com/renju-note/quintet/pull/120) has no `solve_with_stats`, so its nodes cannot be counted.

How it was measured:

- On one Apple Silicon Mac, one case per process, one point after another.
  The load average was about 2.
- The default set is the median of 3 runs; `heavy` is 1 run.
- The times are only comparable with each other. The node counts hold on
  any machine.

Cases that changed the most:

| Case | 2024 | Now | Faster |
| --- | --- | --- | --- |
| `vct_unstable` | 164.3 s | 11.0 s | 15× |
| `vct_black_long_short` | 31.8 s | 2.8 s | 11× |
| `vct_game_black_l09_3` | 16.0 s | 0.8 s | 20× |
| `vct_small_but_long` | 23.4 s | 6.4 s | 3.6× (the least) |

<a id="section-2"></a>

## 2. What made the difference

Each merged commit from [#149](https://github.com/renju-note/quintet/pull/149) to [#170](https://github.com/renju-note/quintet/pull/170), run with the current `benches/`
([§7](#section-7)). [#159](https://github.com/renju-note/quintet/pull/159) only adds cases.

Changes to the search (nodes, all 121 cases):

| PR | What | Nodes, all | Default set | `heavy` | Details |
| --- | --- | --- | --- | --- | --- |
| [#160](https://github.com/renju-note/quintet/pull/160) | Order VCT candidates by the shapes a move makes | 309.4M → 285.6M (−8%) | −16% | −6% | [06 §8](06-solver-vct.en.md#section-8) |
| [#161](https://github.com/renju-note/quintet/pull/161) | Rule out attacks that cannot be threats (the VCF zone) | → 221.2M (−23%) | −32% | −20% | [06 §3](06-solver-vct.en.md#section-3) |
| [#162](https://github.com/renju-note/quintet/pull/162) | Lower the proof-number estimates of fours and threes | → 137.4M (−38%) | +6% | −47% | [06 §5](06-solver-vct.en.md#section-5) |
| [#163](https://github.com/renju-note/quintet/pull/163) | `ShapeMap` replaces `PotentialField` | → 137.0M (−0.3%) | −1% | 0% | [06 §8](06-solver-vct.en.md#section-8) |
| [#165](https://github.com/renju-note/quintet/pull/165) | Fewer forbidden move checks | → 137.3M (+0.2%) | 0% | +0.3% | [06 §5](06-solver-vct.en.md#section-5) |
| [#167](https://github.com/renju-note/quintet/pull/167) | 1 + ε in the df-pn threshold | → 99.4M (−28%) | −19% | −31% | [06 §5](06-solver-vct.en.md#section-5) |
| [#168](https://github.com/renju-note/quintet/pull/168) | Candidates caches to 65536 entries | → 92.3M (−7%) | −2% | −9% | [06 §3](06-solver-vct.en.md#section-3) |

- The other PRs leave every case's nodes as they were.
- [#162](https://github.com/renju-note/quintet/pull/162)'s +6% on the default set is `vct_small_but_long` (5.8M → 16.7M);
  the rest of the set went down 26%. `vct_unstable` went 109.5M → 41.6M.
- [#165](https://github.com/renju-note/quintet/pull/165) changes nodes a little: a forbidden attack is now found only when it
  is first searched, so it counts in its parent's numbers until then.

Time, every PR (the default set, 105 cases, one run each, one commit after
another on one cloud machine):

| PR | What | Time | Change |
| --- | --- | --- | --- |
| [#149](https://github.com/renju-note/quintet/pull/149) | (start) | 188.7 s | |
| [#151](https://github.com/renju-note/quintet/pull/151) | Docs and case files | 184.4 s | −2% |
| [#152](https://github.com/renju-note/quintet/pull/152) | Child keys by XOR, identity hashing, lazy potentials | 124.7 s | −32% |
| [#153](https://github.com/renju-note/quintet/pull/153) | Cache swords for VCF move generation | 118.3 s | −5% |
| [#154](https://github.com/renju-note/quintet/pull/154) | Rename | 115.0 s | −3% |
| [#155](https://github.com/renju-note/quintet/pull/155) | Move `SwordMap` into the solver states | 112.2 s | −2% |
| [#156](https://github.com/renju-note/quintet/pull/156) | `Segment` and `Line` built on it | 107.6 s | −4% |
| [#157](https://github.com/renju-note/quintet/pull/157) | Rename | 109.1 s | +1% |
| [#158](https://github.com/renju-note/quintet/pull/158) | `Bits` iterator, bit operations for forbidden moves | 100.3 s | −8% |
| [#160](https://github.com/renju-note/quintet/pull/160) | Order by shapes | 94.0 s | −6% |
| [#161](https://github.com/renju-note/quintet/pull/161) | Rule out non-threats | 68.8 s | −27% |
| [#162](https://github.com/renju-note/quintet/pull/162) | Proof-number estimates | 69.5 s | +1% |
| [#163](https://github.com/renju-note/quintet/pull/163) | `ShapeMap` replaces `PotentialField` | 54.5 s | −22% |
| [#164](https://github.com/renju-note/quintet/pull/164) | Refactor | 53.5 s | −2% |
| [#165](https://github.com/renju-note/quintet/pull/165) | Fewer forbidden move checks | 45.8 s | −14% |
| [#166](https://github.com/renju-note/quintet/pull/166) | Read children's numbers once | 43.7 s | −5% |
| [#167](https://github.com/renju-note/quintet/pull/167) | 1 + ε | 36.2 s | −17% |
| [#168](https://github.com/renju-note/quintet/pull/168) | Larger candidates caches | 35.8 s | −1% |
| [#169](https://github.com/renju-note/quintet/pull/169) | Four constant factors | 33.4 s | −7% |
| [#170](https://github.com/renju-note/quintet/pull/170) | Rename | 33.4 s | 0% |

- The renames ([#154](https://github.com/renju-note/quintet/pull/154), [#157](https://github.com/renju-note/quintet/pull/157), [#170](https://github.com/renju-note/quintet/pull/170)) show the noise: about ±3%.
- [#163](https://github.com/renju-note/quintet/pull/163) cut time far more than nodes: keeping `PotentialField` in step with
  the board took about a fifth of the search's time ([06 §8](06-solver-vct.en.md#section-8)).
- The default set is mostly small cases. Changes aimed at the large ones
  show little here: [#168](https://github.com/renju-note/quintet/pull/168) is −1% (−2% nodes) against −9% nodes on `heavy`.
- On this machine the 2024 version takes 190.4 s on the same set: 5.7
  times the current one (6.5 times on the Mac of §1).

In short:

- Search (nodes): ruling out attacks that cannot be threats ([#161](https://github.com/renju-note/quintet/pull/161)), move
  ordering and estimates by shapes ([#160](https://github.com/renju-note/quintet/pull/160), [#162](https://github.com/renju-note/quintet/pull/162)), the 1 + ε threshold ([#167](https://github.com/renju-note/quintet/pull/167))
  and larger candidates caches ([#168](https://github.com/renju-note/quintet/pull/168)).
- Cost per node (time at the same nodes): child keys by XOR ([#152](https://github.com/renju-note/quintet/pull/152)), bit
  operations ([#156](https://github.com/renju-note/quintet/pull/156), [#158](https://github.com/renju-note/quintet/pull/158)), dropping `PotentialField` ([#163](https://github.com/renju-note/quintet/pull/163)), fewer
  forbidden checks ([#165](https://github.com/renju-note/quintet/pull/165)), and the smaller ones in [#153](https://github.com/renju-note/quintet/pull/153), [#166](https://github.com/renju-note/quintet/pull/166) and [#169](https://github.com/renju-note/quintet/pull/169).

<a id="section-3"></a>

## 3. Cases that got slower

8 cases are slower than in 2024. All are small, under 70 ms (the default
set on the cloud machine of §2, median of 3 runs):

| Case | 2024 | Now | Nodes at [#149](https://github.com/renju-note/quintet/pull/149) → now |
| --- | --- | --- | --- |
| `vct_game_black_l04_1` | 0.7 ms | 1.3 ms | 189 → 1,056 |
| `vct_game_black_l05_2` | 1.5 ms | 7.7 ms | 633 → 6,932 |
| `vct_game_black_l10_1` | 23 ms | 63 ms | 8,711 → 54,123 |
| `vct_game_white_l04_2` | 0.9 ms | 1.1 ms | 230 → 851 |
| `vct_game_white_l05_1` | 1.5 ms | 1.9 ms | 266 → 1,703 |
| `vct_game_white_l06_1` | 1.3 ms | 2.1 ms | 548 → 1,990 |
| `vct_game_white_l06_2` | 14 ms | 28 ms | 6,105 → 25,089 |
| `vct_game_white_l10_1` | 7.4 ms | 18 ms | 4,012 → 19,643 |

- The cost per node fell; the nodes grew 4 to 11 times.
- All eight grew at [#162](https://github.com/renju-note/quintet/pull/162), by 1.7 to 9 times. Its estimates send the search
  after fours and threes first. On these positions that is the longer way.
- The other PRs moved them less, but for [#160](https://github.com/renju-note/quintet/pull/160) on `vct_game_white_l10_1`
  (2.3 times).
- Together they cost under 0.1 s more than in 2024, against over 150 s saved
  on the same set.
- On the Mac of §1 there were 9. Cases of a millisecond or two cross over
  with the noise.

<a id="section-4"></a>

## 4. Where the time goes now

A profile of the whole benchmark on `main` just before [#169](https://github.com/renju-note/quintet/pull/169):

| Part | Share |
| --- | --- |
| Nested VCF searches (`DFSSolver`, via `NestedVCF`) | about 55% |
| `check_event` | about 16% |
| `SwordMap::sync` | about 11% |
| `ShapeMap::sync` | about 10% |
| Allocation and freeing | about 5–10% |

(The parts overlap: the nested VCF searches call `check_event` and
`SwordMap::sync` too.)

- [#169](https://github.com/renju-note/quintet/pull/169) then took about 5% of the whole off `check_event`, about 4% off
  `ShapeMap::sync`, and 5 to 6% off allocation (each expansion's `Vec` of
  children, and the move history cloned for every nested search).
- The nested VCF searches are still over half. Most of them answer "is this
  a threat?" (`attacker_vcf.threat`) or "does the attacker have a VCF?".

<a id="section-5"></a>

## 5. Tried and left out

| Idea | Result | Why it stays out |
| --- | --- | --- |
| ε = 1/4 to 1/2 in the df-pn threshold | `vct_unstable` +47% (1/4), +41% (1/2) nodes | Better on the default set, but unstable on the long cases. 1/8 does well on both ([06 §5](06-solver-vct.en.md#section-5)). |
| Sync the `SwordMap` only for the attacker | −0.6% time | Within the noise. |
| Always expand the best attack once ([#108](https://github.com/renju-note/quintet/pull/108)) | `vct_unstable` 345× cheaper, default set 39% dearer | Depends too much on the position ([06 §5](06-solver-vct.en.md#section-5), issue [#148](https://github.com/renju-note/quintet/issues/148)). |
| A candidates cache over 65536 entries | 262144: −8% nodes, 100 MB | Little more for 4 times the memory ([06 §3](06-solver-vct.en.md#section-3)). |
| `ShapeMap` from the `Shape::at` table, one look-up per empty cell | `line_shapes` +30% instructions in a search (callgrind), though 35% faster on random lines | On a search's sparse lines the bit operations skip most shapes at once. Only `Shape::at` reads the table ([06 §8](06-solver-vct.en.md#section-8)). |

<a id="section-6"></a>

## 6. What is left to try

- Fewer or cheaper nested VCF searches. They are over half the time, so
  anything that avoids asking them (as [#161](https://github.com/renju-note/quintet/pull/161) did for non-threats) pays
  most.
- `check_event`, still about a tenth of the time after [#169](https://github.com/renju-note/quintet/pull/169).
- The small cases in §3: estimates that keep [#162](https://github.com/renju-note/quintet/pull/162)'s gains on the large
  cases without its losses on those.
- `vct_small_but_long` gained the least (3.6×). Its search is a long line of
  fours, where the order of expansion matters most.
- Quiet attacks. Attacks are generated from the VCF zone, not only from the
  points making a two, so that a mate starting with a move that makes no
  two is found ([06 §3](06-solver-vct.en.md#section-3), `vct_quiet_attack`). That cost the default set 11%
  more nodes, nearly all of it in disproving quiet moves that are no
  threat, and about 35% more time: the longer candidate lists also cost
  more to order, copy out of the cache and select from. Two ways to win
  it back, neither tried:
  - Look up a VCF dead end one stone away: a position that is a dead end
    but for a stone outside the dead end's zone is a dead end too. A quiet
    move's nested VCF search would then cost little.
  - Search with the twos first, and add the quiet moves only to search
    again when that finds no mate. A proven position then costs nothing
    more.

<a id="section-7"></a>

## 7. Reproducing it

Nodes of a commit (any machine):

1. Check the commit out into a `git worktree`, and replace its `benches/`
   with the current one (as `scripts/bench-compare.sh` does, [07 §3](07-benchmarks.en.md#section-3)).
2. In the copied cases, change every `expect:` line that is a move list to
   `expect: proven`. An older solver may find another winning line; only the
   verdict is checked.
3. Run `cargo bench --bench solvers -- --all --runs 1 --save <commit>.tsv`.

Time: run the commits one after another on the same machine, with nothing
else running. The table in §2 is `--runs 1` over the default set.

The 2024 version ([#120](https://github.com/renju-note/quintet/pull/120)) needs more:

- Its API is `solve(mode, limit, board, attacker, threat_limit) ->
  Option<Mate>`, with no `solve_with_stats` and no node counts.
- Time it with a small temporary example that reads a case file and calls
  that function, one case per process.

<a id="section-8"></a>

## 8. Tuning experiments

These measurements were made while evaluating each change. Each comparison
uses its own baseline; these are not measurements of the current HEAD. See
[06](06-solver-vct.en.md) for the current algorithm.

<a id="cache-capacity"></a>

### Candidate cache capacity

Why so large:

- df-pn comes back to the same nodes over and over. With 1000 entries, a
  third of the lookups at attack nodes and over half at defence nodes
  missed. Each miss generates the moves anew, nested VCF searches and all.
- Most misses are positions met for the first time, which no capacity
  saves.
- An entry takes about 280 bytes in the attacks cache (48 for the entry, 34
  for its table slot, and some 30 moves of 8 bytes; a sixth are `Terminal`
  with none), and about 110 in the defences cache (some 6 moves; over half
  are `Terminal`).

On the benchmark (07), all 121 cases:

| Capacity | Both caches full | Nodes | Time |
| --- | --- | --- | --- |
| 1000 | 0.4 MB | | |
| 4096 | 1.6 MB | −5% | −4% |
| 16384 | 6 MB | −3% | −6% |
| **65536** | **25 MB** | **−7%** | **−10%** |
| 262144 | 100 MB | −8% | −10% |
| 1048576 | 400 MB (220 MB at most, on `vct_unstable`) | −8% | −12% |

- At 65536 the caches fill in 18 of the 121 cases. All are over a million
  nodes, where the process already takes 75 MB to 1 GB without them.
- The caches start empty and grow as they fill (`candidates_cache`), so a
  small search pays nothing for the capacity. `LruCache::with_hasher` would
  allocate the whole table up front.
- A larger cache also changes some lines, not only the node count. What the
  generators produce can depend on what the nested VCF memos hold (a dead
  end hands back the zone of the search that stored it). So a node whose
  moves are generated again may see other moves than the first time.

<a id="initial-estimates"></a>

### Initial proof-number estimates

What was tried on the benchmark (07), against the sibling count alone:

- Favouring fours is most of the gain, and also its one cost.
  - Without it (threes only at half), the `heavy` cases got 17% dearer.
  - With it, `vct_small_but_long` gets about three times dearer, whatever
    the other weights: at `limit` 255 nothing stops the search from
    following fours ever deeper.
- Raising the other attacks' estimates above the sibling count (to 1.5×)
  paid before the non-threat attacks were ruled out, and only costs since.
- Proof numbers are compared across nodes, so the scale matters as well as
  the ratio: halving every estimate alike makes the search dearer.
- Weighting defences by the fours and threes they make did not pay.

Result with these weights:

- The whole set, `heavy` included: 38% fewer nodes.
- The `heavy` cases: 47% fewer (`vct_unstable` 109.5M → 41.6M).
- The default set: 6% more in total because of `vct_small_but_long`
  (5.8M → 16.7M); without it, 26% fewer.

<a id="first-expansion"></a>

### Threshold check before the first expansion

The threshold is checked before the first expansion too:

- A node whose seeded numbers already cross it returns at once, having only
  generated its moves. Its parent learns its numbers that way.
- From #108 to #110 (2022) `expand_attacks` skipped that first check and
  always expanded its best attack once. Whether that pays depends a lot on
  the position. On the benchmark (07):
  - `vct_unstable`: 345 times cheaper (119.5M nodes → 346k).
  - The default set: 39% dearer (24.4M → 34.0M).
  - `vct_black_long_short`: 53% dearer (17.4M → 26.7M).
- So it stays out (issue #148).

<a id="dfpn-margin"></a>

### Comparing df-pn margins

- On the benchmark (07), the whole set (`heavy` included) went from 137.3M
  nodes to 99.4M (−28%):
  - −19% on the default set, −27% on the other `heavy` cases.
  - `vct_unstable`: 40.2M → 25.4M.
  - Three cases got 6 to 14% dearer, none over 170k nodes.

The other ε tried, as the change in nodes:

| ε | whole set | default set | `vct_small_but_long` | `vct_unstable` |
| --- | --- | --- | --- | --- |
| 1/16 | −14% | −8% | +5% | −7% |
| 1/8 | −28% | −19% | −14% | −37% |
| 1/6 | −20% | −18% | −9% | −7% |
| 1/4 | −8% | −25% | −25% | +47% |
| 1/3 | −25% | −11% | +11% | −23% |
| 1/2 | −10% | −25% | −22% | +41% |

- From 1/4 up, the cases other than those two gain a little more (about
  −32% against −26% at 1/8).
- But those two swing widely. Their search follows a long line of fours,
  where any change to the order of expansion sends it down another.
- 1/8 does well on both.

<a id="defender-vcf-depth"></a>

### Defender's VCF depth

`DEFENDER_VCF_DEPTH` bounds the defender's nested VCF (06 §3). It used to
be a parameter, `SolveLimits::defender_vcf_depth` (default 2). It only
decides how early a counter-VCF is noticed, never the verdict, so the
parameter was removed and the depth fixed at its old default, 2.

On the benchmark (07), against 2:

| Depth | Verdicts changed | Nodes, default set | Nodes, `--all` |
| --- | --- | --- | --- |
| 0 | none | +15% | |
| 1 | none | −9% geomean; +5% in total | −9% without `vct_unstable`; +49% with it |
| **2** | | | |
| 255 (no bound) | none | +20% | |

- 0 and 255 were measured on the default set only, over the cases whose
  line did not change (93 and 100). On those same cases 1 took 6% fewer.
- At 1, 94 of the cases took fewer nodes and 12 more. The total is
  driven by the two cases that follow long lines of fours (see
  [Comparing df-pn margins](#dfpn-margin)):
  - `vct_small_but_long`: 17.5M → 20.4M (+16%).
  - `vct_unstable`: 31.6M → 70.6M (+124%).
- Every depth changed some lines (11 to 18 cases). Each new line passed
  `examples/verify_path.rs`, which tries every defence.
- 1 was not taken for the doubled `vct_unstable`. Keeping 2 leaves every
  node count and line as it was.
- Deeper is dearer twice over: the defender's VCF costs more to search, and
  `transfer_floor` (`DEFENDER_VCF_DEPTH + 1`) keeps decisions from carrying
  between limits below it (06 §4).

<a id="weak-dn"></a>

### Weak disproof numbers at OR nodes

An OR node's dn was the sum of its children's. It is now `WeakSum`
(06 §4): the largest child's dn plus one per other open child, the rule
of weak proof-number search (Ueda et al., 2008).

Why: the sum counts a position once for every path to it. In
`vct_auto_long` the root's dn reached `u32::MAX` with no child decided
(one child alone had 2.9 × 10⁹).

Where to use it, on `vct_long_later` (`vct_dfpns`, limit 10):

| OR dn | AND pn | Nodes |
| --- | --- | --- |
| sum | sum | 6.0M |
| weak | weak | not proven within 30M |
| sum | weak | not proven within 30M |
| **weak** | **sum** | 6.3M |

On the benchmark (07), against the sums (expected lines replaced by
`proven`, so that cases whose line changed count too):

| Set | Nodes | Time |
| --- | --- | --- |
| Default set without `auto` (108 cases) | −35.4% | −39% |
| `--all` but `vct_auto_long` and `vct_long` (129 cases) | −3.9% | −5.7% |
| `vct_auto_long` | 484M → 304M (−37%) | |

- Most of the gain is on the larger cases: `vct_small_but_long` −63%,
  `vct_auto_fukumi` −57%, `vct_game_white_l11_2_short` −51%.
- Slower: `vct_unstable` 31.6M → 48.5M (+54%), which takes back most of
  the gain on `--all`; `vct_auto_game_black_l08_2` +48%; `vct_long`
  98M → 135M (+37%).
- 22 cases found another line. Each passed `examples/verify_path.rs`.
- The df-pn child threshold changed with it (06 §5): the textbook
  `threshold.dn - node.dn + best_child.dn` sends a child back too soon
  when another child's dn is the largest.

<a id="locality"></a>

### Locality

The estimate of an attack far from the last two moves is multiplied
(06 §5, `localize`). Why: when the board has another area where the
attacker can threaten without a mate, its threats look as easy to prove
as the mate, and each of their defences makes the search prove the mate
again.

What a separate area costs, before the change (positions made for it):

- Each proven case of the benchmark, with a cluster of stones added in a
  free corner, in which neither side has a VCT on its own. Kept were the
  82 where the line stayed out of the cluster and as long.
- With a cluster rich in threats (500 nodes or more to disprove alone, 22
  positions), the nodes went up 2.9 times (geometric mean), 6.5 times in
  total. 74 to 91% of the nodes of the worst ones were under an attack in
  the cluster.
  - `vct_game_white_l05_1`: 1,703 → 15,632, the same line.
  - `vct_game_white_l09_3`: 620k → 2.30M, the same line.
- When neither area mates, the cost is near the product of the two, not
  the sum: 11k and 93k nodes alone, 11.8M together, in one case.

`LOCALITY_DISTANCE` (D, rows and columns) and `LOCALITY_FACTOR` (K) tried,
as the change in nodes on the default set (113 cases; geometric means
over the 86 of 1,000 nodes or more; expected lines replaced by verdicts):

| D | K | Total | Geomean | Proven | Disproven | Dearer cases |
| --- | --- | --- | --- | --- | --- | --- |
| 2 | 2 | −1% | −10% | −17% | +3% | 24 |
| 3 | 2 | +34% | −5% | −9% | +3% | 22 |
| 3 | 8 | −26% | −5% | −10% | +6% | 25 |
| 4 | 2 | −23% | −7% | −12% | +1% | 15 |
| 4 | 4 | −12% | −10% | −16% | +2% | 16 |
| **4** | **8** | **−26%** | **−15%** | **−25%** | **+4%** | **17** |
| 4 | 16 | −29% | −16% | −26% | +4% | 18 |
| 4 | 64 | −36% | −18% | −28% | +4% | 19 |
| 5 | 8 | +2% | −9% | −14% | +1% | 15 |

- The totals swing with a few large cases that follow long lines of
  fours (`vct_small_but_long`, the `auto` cases). The geometric means
  are steadier.
- It helps proofs: the mate near the last moves is tried first.
  Disproofs cost a little more: every attack has to be searched anyway.

On the `heavy` cases (18):

| | Nodes | Change |
| --- | --- | --- |
| Before | 520.4M | |
| K = 8 | 414.5M | −20% |
| K = 64 | 254.2M | −51% |

- K = 8: `vct_long` −41%, `vct_unstable` −21%,
  `vct_game_black_l07_4` −52%; dearer only
  `vct_game_white_l11_2_short` (+69%) and two by 1%.
- K = 64 is cheaper in total, but `vct_unstable` +57%,
  `vct_black_long_short` +17%. As with ε ([df-pn margins](#dfpn-margin)),
  the steadier setting was taken: D = 4, K = 8.
- All cases, `--all`: 564.4M → 447.0M nodes (−21%). No verdict changed.
- 31 cases found another line. Each passed `examples/verify_path.rs`;
  `vct_auto_long_later` only with `AUTO_MAX_NODES` raised to 30M (at 1M
  the `vct_auto` search for a defence off the path ran out).

<a id="threat-replay"></a>

### Threat replay across counter-fours

When the defender answers a threat with a counter-four and the attacker
plays the forced block, the parent's threatened VCF usually still stands.
Previously `compute_defences` re-ran `attacker_vcf.threat` from scratch at
the child defence node, and `compute_attacks` re-ran
`attacker_vcf.vcf_or_zone` even after a defence that left the threat
intact.

Passing the parent's `threat.path` (`DefenceCandidates`) down to child
nodes and replaying it first with `replay_vcf_len` (bounded by
`min(limit - 1, threat_limit)` at a defence node and
`min(limit, threat_limit)` at an attack node) avoids those nested VCF
searches whenever the threat still holds.

On the default set (113 cases, `--runs 1`):

- Total: 32.51M → 32.27M nodes (−0.7%), 35.91s → 34.06s (−5.1%).
- Quick set (76 cases): 1.41M → 1.36M nodes (−3.8%), 1.52s → 1.36s (−10.3%).
- Counter-four heavy cases benefit most: `vct_game_white_l14_1` −29.0%
  nodes / −56.0% time, `vct_white_long_short` −11.7% nodes / −32.0% time,
  `vct_game_black_l10_1_short` −9.4% nodes / −13.1% time,
  `vct_game_white_l10_1_short` −8.0% nodes / −29.1% time.
- 7 cases found another winning line; all 7 passed `examples/verify_path.rs`.

<a id="forbidden-eye-three-estimate"></a>

### Initial estimate for White threes with forbidden eyes

`VCTState::priority` already gives a White three with an eye where Black's
stone looks forbidden `+10`, because Black cannot answer there. Previously
`compute_attacks` still seeded such moves with `width / 2` (like a plain
three) instead of `width / 4` (like a four).

Computing the priority and the estimate divisor in one pass
(`attack_candidates_in` / `score_attack`) reuses the `forbidden_eyes`
look-up and gives a White three with a forbidden eye `width / 4`.

On the default set (113 cases, `--runs 1`):

- Total: 32.51M → 32.40M nodes (−0.3%), 35.91s → 34.79s (−3.1%).
- Geometric mean (85 cases of 1,000+ nodes): −1.75% overall, −3.69% across
  the 40 White cases (6 improved by >2%, 1 regressed).
- Notable White cases: `vct_game_white_l08_2` −61.9%, `vct_white_long`
  −22.2%, `vct_white_long_short` −15.5%, `vct_game_white_l09_2` −9.8%,
  `vct_game_white_l15_1_short` −8.3%.
- 1 case (`vct_game_white_l09_4`) found another winning line, verified
  with `examples/verify_path.rs`.

