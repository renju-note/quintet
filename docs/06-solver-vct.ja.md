# 追い詰め（VCT）探索（`src/mate/vct/`）

## 読む順序

初めて読む場合は、次の順に読むと全体像をつかみやすい。

1. [追い手と AND/OR 木](#section-1)
2. [手順例](#section-7)
3. [証明数](#section-4)
4. [探索](#section-5)

その他の場所は次のとおり。

- 手の生成を変更する場合: [§2](#section-2)・[§3](#section-3)
- 手の並べ替え: [§8](#section-8)
- 証明の再利用: [§6](#section-6)
- 性能実験: [08](08-performance.ja.md#section-8) にまとめている。

**追い詰め**（VCT: victory by continuous threats）は、攻め手がすべて**追い手**になる手順である。追い手には、四や三のほか、「受け方が何もしなければ攻め方に四追いが生じる手」も含まれる。

- 四追いと違い、受け方は応手を選べる。そのため木は本物の AND/OR 木になる。
- ソルバーはこれを**証明数**で探索する。
- このドキュメントでは、その探索と、手の並べ替えに使う `ShapeMap` を説明する。

### 前提

- [04](04-solver-framework.ja.md) と [05](05-solver-vcf.ja.md)。
- 特に、`State`、`Key`、`Memo`、`Solver` トレイト、`DFSSolver`。

<a id="section-1"></a>

## 1. 追い手と AND/OR 木

ある手が**追い手**であるとは、受け方がパスした局面で、攻め方に `threat_limit` 手以内の四追いがあることをいう。

| `threat_limit` | 追い手と認識されるもの |
| --- | --- |
| 0 | 四だけ。内部四追いの深さが 0 なので、追い手の判定は常に失敗する。`Forced`（四を止めるしかない）受け方ノードだけが先へ進む。 |
| 1 | 加えて三。パスの後、達四点が 1 手の四追いになる。 |
| 2 | 加えて、四 2 つの四追いを準備する手（四三を用意する手など）。 |
| 3 以上 | さらに深い含み手。`test_vct_fukumi_move` は 3 が必要。 |

受け方は、狙われた四追いを止める手なら何でも打てる。ノリ手や、受け方自身の逆襲四追いも含む。

木には 2 種類のノードが交互に現れる。

- **OR ノード**（攻め方の手番）: 勝つ攻め手が *1 つ*あればよい。
- **AND ノード**（受け方の手番）: *すべての*受けが負ける必要がある。

<details>
<summary>ファイル構成と探索の呼び出し関係</summary>

### 実装の見取り図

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

### 探索の全体像

`solve` は根を証明し、次に証明をたどって手順を読み取る。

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

- 証明数（[§4](#section-4)）が、`select_*` の選ぶ子を決める。
- 閾値ポリシー（[§5](#section-5)）が、`expand_*` がその子に留まってから親へ戻るまでの長さを決める。
- DFS / PNS / df-pn の違いは、このポリシーだけ。

</details>

<a id="section-2"></a>

## 2. `VCTState` と内部の四追い探索

```rust
pub struct VCTState {
    game: Game, attacker: Player, limit: u8, threat_limit: u8,
    shapes: ShapeMap, swords: SwordMap,
}
```

### `threat_limit` は問いの一部

- `threat_limit` も `limit` と同じく、探索する問いの一部である。`VCTState::from_board(&board, attacker, limit, threat_limit)` に渡す。
- `key()` はそれを局面に混ぜる（`apply_threat_limit`、[04 §3](04-solver-framework.ja.md#section-3)）。
  - だから証明数表と候補手キャッシュは、`threat_limit` ごとに別エントリを持つ。
  - `threat_limit` が違えば追い手と数える手が違い、別の木になる。
- これにより、1 つの `VCTSolver` が、どの `threat_limit` でも、どの順で問われても答えられる（`test_reused_solver_matches_fresh_across_threat_limits`）。

### `ShapeMap` と `SwordMap`

- `shapes` は両プレイヤーの `ShapeMap`（[§8](#section-8)）。
  - `after_play` / `after_undo` は、着手の線に「古い」印を付けるだけ。
  - 次に読むとき（`sorted_attacks` / `sorted_defences`）に計算し直す。読むのは候補手キャッシュがミスしたときだけ。
- `next_key(m)` は、`m` を実際に打たず、盤面の Zobrist ハッシュを XOR して、着手後の子の `key()` を計算する。そのため、未展開の子も効率よく表引きできる。
- `swords` は `SwordMap`（[02 §7](02-board-implementation.ja.md#section-7)）で、同じように印を付ける。
  - `vcf_state` / `threat_state` は、それを同期してから、クローンを内部の `VCFState` に渡す。
  - 内部の四追いは同期済みの状態から始まり、次の四追いはこの計算を再利用できる。

### 派生する 2 つの `VCFState`

追い詰め探索では、「この局面に四追いがあるか」を繰り返し調べる。`VCTState` は、次の 2 種類の問いに応じて四追い状態を作る。

| メソッド | 局面 | 四追いの攻め方 | 四追いの limit | 問い |
| --- | --- | --- | --- | --- |
| `vcf_state(max)` | そのまま | 手番側 | `min(limit, max)` | 手番側は今すぐ四追いで勝てるか。 |
| `threat_state(max)` | 手番側がパスした後 | 相手側 | 攻め方の手番なら `min(limit − 1, max)`、そうでなければ `min(limit, max)` | 何もしなければ相手に四追いがあるか。 |

### `NestedVCF`: 各側に 1 つ

`nested_vcf.rs` は、四追いソルバーと深さの上限、それがどちら側の探索用かをまとめる。

```rust
pub struct NestedVCF { solver: IDDFSSolver, depth: Option<u8>, for_attacker: bool }
impl NestedVCF {
    pub fn vcf(&mut self, state: &mut VCTState, budget) -> Option<Mate>;     // この側の手番で、今すぐ四追いがあるか
    pub fn vcf_or_zone(&mut self, state: &mut VCTState, budget) -> Result<Mate, Area>; // 同じ問い。なければ、どこに石を置けば生まれうるか
    pub fn threat(&mut self, state: &mut VCTState, budget) -> Option<Mate>;  // 相手がパスしたら、この側に四追いがあるか
}
```

`VCTSolver` は `attacker_vcf` と `defender_vcf` を持つ。

| | 作り方 | 深さ |
| --- | --- | --- |
| `attacker_vcf` | `NestedVCF::attacker` | 状態の `threat_limit`（`depth: None`） |
| `defender_vcf` | `NestedVCF::defender` | `DEFENDER_VCF_DEPTH`（2）。`solver.rs` の定数 |

- メモのキーは、四追い状態自身の limit（問われた深さ）であり、`threat_limit` ではない。だから、ソルバーが問われるどの `threat_limit` でも共有できる。
- `defender_vcf` はどの `threat_limit` でも同じ問いを受けるので、最もよく共有される。

2 つの側 × 2 種類の問い = 4 つの呼び出しで、生成器が使う。

| 呼び出し | 手番 | 問い |
| --- | --- | --- |
| `attacker_vcf.vcf` | 攻め方 | 攻め方は今すぐ四追いで勝てるか。 |
| `defender_vcf.threat` | 攻め方 | 攻め方がパスしたら受け方に四追いがあるか。（この攻め手は、何を同時に受ける必要があるか。） |
| `attacker_vcf.threat` | 受け方 | 受け方がパスしたら攻め方に四追いがあるか。（直前の攻め手は追い手か。） |
| `defender_vcf.vcf` | 受け方 | 受け方は今すぐ四追いで勝てるか。（受け方が先に勝つか。） |

- `vcf` は自分の側の手番であること、`threat` は相手の手番であることを assert する。逆向きの呼び出しは探索のバグであり、問いではない。
- 中身は `IDDFSSolver`（`limits = [1]`）で、`search` で呼ぶ。そのため、行き止まりメモ（[04 §5](04-solver-framework.ja.md#section-5)）は、追い詰め探索の間ずっと、そして探索をまたいでも残る。ノードは同じ `NodeBudget` から消費する。

<a id="section-3"></a>

## 3. 手の生成（`generator.rs`）

`generate_attacks` と `generate_defences` は `Candidates` を返す。

```rust
pub enum Candidates {
    Moves(Vec<Candidate>),  // 内部ノード: 試す手、良い順
    Terminal(PnDn),         // 展開せずに決着: PnDn::proven または PnDn::disproven
}
pub struct Candidate { pub point: Point, pub estimate: u32 }
```

`Candidate` の `estimate` は、表にまだ何もない間にその子が始める数値である。攻め手なら証明数、受け手なら反証数になる（[§5](#section-5)「選択」）。

### 候補手のキャッシュ

- 生成結果は、生成器ごとに 65,536 エントリの `LruCache` に保存する。
- キーは `zobrist_hash()`（局面 + limit）。
  - 内部四追いの深さが `min(limit, depth)` なので、limit が要る。
  - 局面には、内部四追いが何を見つけるかを決める `threat_limit` も入っている（[§2](#section-2)）。
- 予算切れのときは入れない。

容量は、生成し直すコストとメモリ使用量のバランスを見て決めている。キャッシュは空の状態から必要に応じて増えるため、小さな探索で最大容量分を先に確保することはない。比較結果は [08 の容量実験](08-performance.ja.md#cache-capacity) を参照。

### `compute_attacks`（攻め方の手番）

0. 親の受け方ノードから四追い手順（`threat_hint`）が渡されていれば、まず `min(limit, threat_limit)` 手以内で再生する（`replay_vcf_len`）。親の追い手を壊していない受けなら、内部四追い探索を走らせずに即座に `Terminal(proven)` を返す。
1. `attacker_vcf.vcf_or_zone` を呼ぶ。
   - 今すぐ四追いがあれば `Terminal(proven)`。
     - 正しさには不要（本探索でも `Forced` を 1 手ずつたどれば四は見つかる）だが、大幅に速くなる。
   - なければ、その探索の関連領域（[05 §2](05-solver-vcf.ja.md#section-2)）を返す。攻め方がもう 1 石置けば四追いが生まれうる点の集合である。
2. `defender_vcf.threat` を呼ぶ。
   - 攻め方がパスすると受け方に四追いがあるなら、攻め手はそれも受ける必要がある。そこで候補を `threat_defences(threat)` に絞る。
3. 候補は、追い手になりうる点（`sorted_attacks_in(only, zone)`。判定は `may_threaten` と同じ）を、`priority`（[§8](#section-8)）の順に並べたもの。
   - 関連領域にある、または
   - 攻め方の石をすでに 2 つ含むセグメントにある（`ShapeMap` でどれかの線が `Sword` 以上。[§8](#section-8)）。関連領域が呼び出し側に任せる部分である。
   - それ以外の手は、パスされても攻め方に四追いを生まないので、追い手ではない。
   - 自分で `Two` を作る手に限らない。静かな手でも、その線を後から四が埋める四追いを狙える。例は中村茂『中村シェフのおいしい詰連珠』第 88 問で、黒の N4 は二を作らないが、四 L4・O4・K4 で 4 路が四になる（`test_vct_quiet_attack`、`vct_quiet_attack`）。
   - 予算切れのときは関連領域が不完全なので、代わりに `Two` 以上を作る点を使う。このとき生成結果はキャッシュしない。
   - 候補が空なら `Terminal(disproven)`。
4. `width` は、攻め方が `Two` 以上を作る点（`only` があればその中）の数。候補を選ぶ途中で数える。
5. 各候補に見積もりを付ける。見積もりは `priority` の計算と同じ走査で決まる（`attack_candidates_in` / `score_attack`）。
   - 四、または黒に禁手に見える眼を持つ白の三なら `width / 4`（黒はその眼に打てず、応手が四並みに絞られるため）。
   - その他の三なら `width / 2`。
   - それ以外は `width`（[§5](#section-5)「選択」）。
   - キャッシュするのはこの見積もり。展開ごとに、直前の 2 手から遠い手の見積もりを引き上げる（`localize`、[§5](#section-5)）。

補足は次のとおり。

- ここでは、候補が追い手かどうかを調べない。1 手先の受け方ノードで判定し、追い手でなければその場で反証する。この判定ごとに内部四追い探索と 1 ノードを要する。
  - 関連領域は、ベンチマークで追い手でない手のおよそ半分について、この反証を省く。
- `width` が候補ではなく二の数なのは、それが未展開の子の証明数の初期値になるため（[§5](#section-5)）。追い手でない手は反証されるだけで、兄弟の証明を易しくはしない。候補の数を初期値にすると、探索が別の手順に傾く。静かな手を加えたとき、ベンチマークのノード数は、候補の数では 27%、二の数では 11% 増えた。

### `compute_defences`（受け方の手番）

1. 追い手判定: 親の受け方ノードから、受け方のノリ手と攻め方の強制ブロックを経由して四追い手順（`threat_hint`）が渡されていれば、まずパス後に `min(limit - 1, threat_limit)` 手以内で再生する（`replay_vcf_len`）。そのまま成立するなら内部四追い探索を呼ばずに再利用し、崩れていれば `attacker_vcf.threat` を呼ぶ。パス後に四追いがなければ、直前の攻め手は追い手ではない。→ `Terminal(disproven)`。
2. `defender_vcf.vcf` を呼ぶ。受け方自身に（`DEFENDER_VCF_DEPTH` 以内の）四追いがあれば、受け方が先に勝つ。→ `Terminal(disproven)`。
3. 候補は `threat_defences(threat)` を `priority`（[§8](#section-8)）の順に並べ（`sorted_defences`）、禁手を除いたもの。空なら `Terminal(proven)`。追い手に応手がない。
4. 各候補の見積もりは、候補の数 `n`。また `threat.path` も `defences_cache`（`DefenceCandidates`）に併せて保持し、直下の子やノリ手経由の子で再生できるようにする。

ステップ 2 は近道であり、正しい答えには要らない。

- ステップ 3 の候補には、受け方が今作れる四がすべて入る（下の `four_moves`）。だから `DEFENDER_VCF_DEPTH` より長い逆襲四追いも、ノリ手と攻め方の強制ブロックを 1 手ずつ進めて探索される。
- ノリ手で追い手が消えるか、`limit` を使い切れば、その受けは成功とみなす。どちらでも「詰みなし」の側に倒れる。
- `compute_attacks` の `defender_vcf.threat` も同じで、攻め手を絞るだけである。
- だから深さが変えるのは探索量だけで、結論は変わらない。ベンチマーク（07）では、試したどの深さ（0、1、2、255）でも結論は同じだった（[08 §8](08-performance.ja.md#defender-vcf-depth)）。

### `threat_defences`

`VCTState::threat_defences(&threat)` は、狙われた四追いを止められそうな手をヒューリスティックに集めたリストである。候補は次の順に並ぶ。

| 部分 | 点 |
| --- | --- |
| 手順 | 四追い手順のすべての石（攻め方の四と受け方の止め）。どれかを占めれば手順が崩れる。 |
| `end_breakers(end)` | `Fours(p1, p2)` なら 2 つの勝ち点。`Forbidden(p)` なら `p` と、4 本の線に沿って 5 以内のすべての空点（`neighbors(p, 5, true)`）。近くの石で `p` の禁手判定が変わりうるため。 |
| `counter_defences(threat)` | パスの後で四追い手順を再生し、受け方の各止めについて、その止めを通る受け方の `Sword` の眼を集める。手順の途中で受け方が四を作れる点で、今打てばノリ手になりうる。 |
| `four_moves()` | 受け方が今持っている四を作る手（`Sword` の眼）。攻め方に応手を強いるノリ手。 |

同じ点が重複しうる。`sorted_defences` は、最初の 1 つだけを残す。

<a id="section-4"></a>

## 4. 証明数（`proof.rs`）

```rust
pub struct PnDn { pub pn: u32, pub dn: u32, pub limit: u8 }
pub const INF: u32 = u32::MAX;
pub const MAX_OPEN: u32 = INF - 1;
```

- `pn`（**証明数**）: 攻め方がこのノードを証明するために、少なくともあと何個の葉を勝つ必要があるかを表す。
- `dn`（**反証数**）: 攻め方の勝ちを反証するために必要な葉の数を、同様に表す。
- `pn == 0` で証明済み、`dn == 0` で反証済み。

| コンストラクタ | `(pn, dn)` | 意味 |
| --- | --- | --- |
| `PnDn::unknown()` | `(INF, INF)` | 表にない局面。 |
| `PnDn::no_threshold()` | `(INF, INF)` | 決して超えない閾値（決着まで探索）。`unknown` と同じ値だが、役割が違う。 |
| `PnDn::proven(limit)` | `(0, INF)` | 攻め方の勝ち。 |
| `PnDn::disproven(limit)` | `(INF, 0)` | `limit` 以内に攻め方は勝てない。 |
| `PnDn::unexpanded_defence(n, limit)` | `(n, 1)` | OR ノードの未展開の子（受け方の手番）の初期値。`n` = その攻め手の見積もり（[§3](#section-3)）。 |
| `PnDn::unexpanded_attack(n, limit)` | `(1, n)` | AND ノードの未展開の子（攻め方の手番）の初期値。`n` = その受け手の見積もり。 |

子の合成は 2 通りである（どちらも `MAX_OPEN` で頭打ち）。

- **OR** ノード（`select_attack`）: 証明のコストは最も安い子の分（pn の最小）。反証にはすべての子の反証が必要で、dn は `WeakSum`、つまり子の dn の最大値に、ほかの未決着の子 1 つにつき 1 を足したもの。
- **AND** ノード: `min_dn_sum_pn`。dn の最小と pn の和。
- dn を和にしない理由: 和は、ある局面をそこへの経路の数だけ数える。同じ局面には攻め手の順序を変えて何通りも着くので、和は数十億に膨らんだ（`vct_auto_long`）。`WeakSum` は weak proof-number search（Ueda ら, 2008）の規則である。何が変わったかは [08](08-performance.ja.md#weak-dn) を参照。
- AND 側は和のまま: そこで弱い証明数を使うと、得より損がはるかに大きかった。
- `INF` は決着を意味するので、未決着のノードの数値が `INF` に届いてはならない。決着したノードには選択器が自分で `INF` を入れる（[§5](#section-5)）。
- 理由: 和は実際に届く。`vct_auto_long` では、決着した子が一つもないまま根の反証数の和が `INF` に達した。根の閾値は `INF` なので探索はそこで止まり、呼び出し側は未決着の根を反証と読んだ。そのため `vct_auto` はその `threat_limit` を二度と試さなかった。

根から、OR ノードでは最小の `pn`、AND ノードでは最小の `dn` の子をたどると、結果が根を最も動かす葉（**最有望ノード**）に着く。選択器はこれをたどる（[§5](#section-5)）。

`limit` は子の最小値として伝わる。これは、部分木が決着した地点に残っていた limit の最小値で、手順の復元に使う（[§6](#section-6)）。

### `ProofTable`

ソルバーは 2 つの表を持つ。

- `attacker_table`: 攻め手で到達したノード（受け方の手番）。
- `defender_table`: 受け手で到達したノード（攻め方の手番）。

それぞれが `ProofTable` で、中身は `Memo` 2 つである。

| フィールド | キー | 持つもの |
| --- | --- | --- |
| `estimates: Memo<PnDn>` | `Key::hash()`（局面 + limit） | 挿入されたすべてのノードをそのまま。決着前の証明数は、それを計算した limit に属する。 |
| `decided: Memo<Decided>` | `Key::position` のみ | その局面で証明された最小 limit と、反証された最大 limit。 |

- `insert(state, node)`: `estimates` には常に書く。証明済み・反証済みなら、`decided` にも書く。
- `lookup_next(state, m)`: `m` の後の子を `next_key` で引く。まず `estimates`、次に `decided` を引く。
  - `decided` では、より小さい limit での証明や、より大きい limit での反証も答えになる（[04 §3](04-solver-framework.ja.md#section-3)）。
  - これにより、limit 5 の探索は limit 4 で決着したものを再利用できる。また、ある根で見つけた証明は、別の根の下でもそれ以上の limit で使える。
- `lookup_children(state, candidates)`: 候補それぞれへの `lookup_next`。展開はここから始まる（[§5](#section-5)「展開」）。

#### `transfer_from`: `decided` を使い始める limit

- 生成器は内部四追いを `min(limit, depth)` の深さで問う。それより小さい limit では、候補リストが limit で変わり、limit ごとに別の木になる。
- `transfer_from` の値は `max(threat_limit, DEFENDER_VCF_DEPTH + 1, 2)`、つまり `max(threat_limit, 3)`。
  - `VCTSolver::with_carry_capacity` は、動かない部分 `max(DEFENDER_VCF_DEPTH + 1, 2)`（`transfer_floor`）を設定する。
  - `ProofTable::transfer_from` が、それを状態の `threat_limit` まで引き上げる。
- `decided` のキーの局面には `threat_limit` が入っているので、決着が `threat_limit` をまたいで効くことはない。
- それより小さい limit では、`decided` に書きも読みもしない。

<a id="section-5"></a>

## 5. 探索（`searcher.rs`、`threshold.rs`、`solver.rs`）

### ノード関数

`VCTSolver::search(state, budget)` は `limit == 0` を検査した後、`search_attacks(state, PnDn::no_threshold(), budget).is_proven()` を返す。root が受け方の手番なら（`VCTState::defending`、下の「root の報告」）`search_defences` を呼ぶ。2 つのノード関数は互いを呼び合う。

```
search_attacks(state, threshold):              # OR ノード、攻め方の手番
    budget.consume() or → unknown
    Defeated(_)  → disproven(limit)
    Forced(p)    → expand_attacks([p])
    otherwise    → generate_attacks: Terminal(n) → n | Moves(a) → expand_attacks(a)

search_defences(state, threshold):             # AND ノード、受け方の手番
    budget.consume() or → unknown
    Defeated(_)  → proven(limit)                # 攻め方の勝ち
    limit ≤ 1    → disproven(limit)             # この受けの後、攻め手が残らない
    Forced(p)    → expand_defences([p])
    otherwise    → generate_defences: Terminal(n) → n | Moves(d) → expand_defences(d)
```

### 選択

`select_attack(limit, attacks, children)` は何も展開しない。攻め方の表にある子の数値（下の展開が持つ `children`）を読んで、`Selection` を返す。

| フィールド | 内容 |
| --- | --- |
| `node` | このノード自身の数値。子の pn の最小と、`WeakSum` の dn（[§4](#section-4)）。表にない子は `unexpanded_defence(estimate)` とみなす（[§3](#section-3)。強制手なら `1`）。 |
| `best` | `pn` が最小の子（最有望の子）。候補の中での位置。 |
| `unvisited` | `best` がまだ表にないか。一度も探索されていない。 |
| `best_child`、`second_child` | 最良と 2 番目の子の数値。 |
| `rest` | `best` 以外の子がノードの dn に足す分（`WeakSum::rest`: ほかの未決着の子 1 つにつき 1）。AND ノードでは、pn の和から `best` の分を引いたもの。 |

- 証明済みの子があれば、`node` はその場で `(0, INF)` になる。
- `select_defence` は、その鏡像である。最小の `dn` を選び、`min_dn_sum_pn` を使う。表にない子は `unexpanded_attack(estimate)` とみなす。`node.limit` は `limit − 1`。

見積もり（[§3](#section-3)）は、意図的な仕掛けである。

- 兄弟の数から始めるので、候補の少ないノードほど易しく見え、探索は強制的な手順を好む。
- 攻め手の見積もりは、その手が受け方の応手をどれだけ絞るかで、さらに下げる。
  - 四は応手を 1 つにするので、兄弟の数の 4 分の 1 から始める。
  - 三は応手を数手にするので、半分から始める。
- こうして探索は、候補の並び順のどこにあっても、四と三を先に深く追ってから静かな攻め手に移る。

四と三の優遇は、重い局面では有効だが、長い四の連続を深追いする局面では遠回りになる。比較と代償は [08 の見積もり実験](08-performance.ja.md#initial-estimates) にまとめている。

### 局所性（`localize`）

`search_attacks` は、候補を展開する前に、その写しを `VCTState::localize` に渡す。

- 攻め方の直前の手と受け方の応手の両方から、縦横とも `LOCALITY_DISTANCE`（4）路より離れた攻め手は、見積もりを `LOCALITY_FACTOR`（8）倍にする。
- ルートには直前の手がないので、見積もりは生成したままである。
- `compute_attacks` ではなく、キャッシュの後で行う。局面に至った手順で変わるが、キャッシュの鍵は局面だからである。

理由は次のとおり。盤上には、攻め方が追い手を打てる領域がいくつもあることが多い。

- 別の領域の追い手は、その領域で受けられ、こちらの詰みはそのまま残る。そのため証明数は詰みと同じくらい小さく見え、そこの四や三は見積もりがさらに小さい。
- しかし受けの 1 つ 1 つが別の局面になるので、詰みをその下でそれぞれ証明し直すことになる。
- どちらも詰まない領域が 2 つあるとさらに悪い。局面は両領域の状態のすべての組になる。

倍率は遠い手を後回しにするだけで、近い手の証明数が大きくなれば遠い手も探索する。[08 の局所性の実験](08-performance.ja.md#locality) を参照。

### 展開

`expand_attacks` は 3 つのモードに共通のループである。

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
            children[s.best] = disproven                         # 表には入れない
            continue
        next = P::next_threshold_attack(s, threshold)
        with_move(s.best):
            result = search_defences(child, next)
            if budget not exhausted: attacker_table.insert(child, result)
        children[s.best] = result
```

子の数値は一度だけ読む。

- 展開の始めに一度だけ表から読み、その後のループは直前に探索した子だけを書き戻す。
- これは、表を読み直した場合とまったく同じ値になる。ある子を探索しても兄弟のエントリは変わらない。その子の下の局面はすべて、その子の石を含み、兄弟の局面は含まないからである（VCT の探索はパスしない）。
- 毎周すべての子を表から引いていた頃は、`vct_small_but_long` のプロファイルで表引きが時間の 1 割を占めていた。一度だけ読むようにすると、ノード数は同じで、ベンチマーク全体の時間が 4%（既定の集合では 5%）減った。

禁手の攻め手は次のように扱う。

- `compute_attacks` は、禁手を候補から除かない。禁手は少なく（ベンチマークでおよそ 300 に 1 つ）、ほとんどの候補は一度も探索されないため。
- 攻め手が禁手かどうかは、初めて探索しようとするときだけ確かめる。禁手なら、ノードを使わず反証済みにする。
- 反証は表ではなく、手をキーにして `forbidden_attacks` に残す。表のキーは局面なので、別の手順で、その点がまだ禁手でなかったときに打って同じ局面に来ることがある。反証を表に残すと、その手順の勝ちを消してしまう。表に残していた頃は、ベンチマークの 3 ケースで、合法な攻め手がこうした反証を 52 回読んでいた。どれも 1 回の探索の中だった。
- `VCTState::move_key(a)` は、`next_key(a)` に `a` の反対の色の石も加えたもの。実在しない局面なので、同じ局面に着く 2 つの手を区別できる。表のキーと同じく、limit と `threat_limit` を含む。
- 展開は、表に無い子について、数値を取る前に `forbidden_attacks` を引く。そうしないと、禁手の子は展開のたびに未展開に戻り、ノードの数値が前回残したものと食い違う。すると df-pn が 2 つの間を行き来して終わらなくなることがある。
- それまでは、ほかの未展開の子と同じく、親の数値に数える。そのため探索は、禁手を事前に除いていたときとは違う手順をたどる。
- すでに表にある子は、反証済みでなければ、展開を始めるときに確かめる。表のキーは局面なので、同じ局面に別の手順で、その点がまだ禁手でなかったときに打った経路から来ていることがある（同じ探索でも、同じソルバーの前の探索でも）。その証明はその局面では正しいが、ここでは成り立たない。証明済みの子は、上の確認より前に、その場で親を証明してしまう。抽出も同じ理由で禁手の攻め手を飛ばす。

`expand_defences` は、`select_defence`、`defender_table`、`P::next_threshold_defence`、`search_attacks` で同じことをする。

- ノードは、自分の数値が親から渡された閾値を超えるまで、最有望の子を展開し続ける。
- 根の閾値は `no_threshold` なので、根は決着するまでループする。

閾値は、最初の展開の前にも確かめる。初期値がすでに閾値を超えていれば、手を生成しただけで戻る。常に 1 回展開する案は、局面による損得が大きいので採用していない（[08 の比較](08-performance.ja.md#first-expansion)）。

### 閾値ポリシー

`P: ThresholdPolicy` は `VCTSolver<P>` の型パラメータである。3 つのポリシーはサイズ 0 の型で、`DFSVCTSolver`、`PNSVCTSolver`、`DFPNSVCTSolver` がそのエイリアスになっている。

| ポリシー | 子の閾値 | 効果 |
| --- | --- | --- |
| `DFSThreshold` | `no_threshold` | 選んだ子を決着まで探索してから、親が次の子を見る。素朴な深さ優先探索で、証明数は手の並べ替えにだけ使う。 |
| `PNSThreshold` | `(best_child.pn + 1, best_child.dn + 1)` | 子の数値が変わるとすぐ戻るので、展開のたびに全階層で最有望の子を選び直す。再帰で書いた最良優先の証明数探索。 |
| `DFPNSThreshold` | 下記の式 | 最良の子に余裕を持って留まる。親の閾値は超えない。 |

df-pn（Nagai & Imai, 2002）の OR ノードの子の閾値は次の式である。

```text
pn = min(threshold.pn, second_child.pn + 1 + second_child.pn / 8)
dn = threshold.dn - rest
```

AND ノードでは、`pn` と `dn` を入れ替える。

- `rest` は `Selection::rest`、ほかの子が足す分である。
- 和なら、`threshold.dn - rest` は教科書どおりの `threshold.dn - node.dn + best_child.dn` と同じ。
- `WeakSum` では、子が最大になればノードの dn は `best_child.dn + rest` なので、子は `threshold.dn - rest` まで伸ばせる。教科書の式では、ほかの子の dn のほうが大きいあいだ、子が早く戻りすぎる。

`second_child.pn / 8` の余裕は、ε = 1/8 の「1 + ε トリック」（Pawlewicz & Lew, 2006）である。

- 素の df-pn では、最良の子は 2 番目より 1 大きくなるまでしか探索されない。両者が近いと、探索は 2 つの間を行き来し、そのたびに親まで戻ってまた降りる。
- 余裕を持たせると、今いる子にもう少し長く留まる。

ε = 1/8 は、既定の集合と、長い四の連続をたどる局面の両方で効果があった。[08 の ε の比較](08-performance.ja.md#dfpn-margin) を参照。

### ソルバーの構造体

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

- `children` は、進行中のすべての展開が共有する 1 本のスタックである。各展開は親の上に積まれる（[§5](#section-5)「展開」）。
- 上のメソッドは、段階ごとに 1 ファイルずつ、この型への `impl` ブロックとして書かれている。

`Solver`（[04 §4](04-solver-framework.ja.md#section-4)）の実装は次のとおり。

- `solve`: 両方の表、`forbidden_attacks`、両方の内部ソルバーに `advance_generation` → `search` を行い、成功なら無制限の予算で `extract` する（`search_path`）。
- `prove`: 同じく、`extract` の代わりに `first_move` を行う。root の証明済みの攻め手（`attack_proof`、または受けの四で決まる手）か、攻め方の四追いの初手を返す。
- `clear`: 表、内部ソルバー、キャッシュを空にする。
- `memo_len`: `forbidden_attacks` を含む 5 つのメモの合計を返す（キャッシュはもともと有界）。

### root の報告（`report.rs`）

`root_report()` は、最後の `search` が終わったときに root と root の各手について知っていたこと（`RootReport`）を返す。証明・反証・打ち切りのどれで終わっても返す。表は読まない。探索が進みながら記録する。

- `search` が `root_next` を立てる。その後の最初の `expand_attacks` / `expand_defences` が root の展開である（root のノード関数は、ほかのどのノードよりも先に展開する）。この展開が旗を取り、子ごとに下で使ったノード数を `root_nodes` に数える。
- root の展開が終わると、候補と、`children` にあるその数値を報告に写す。探索が最後に見た数値であり、打ち切られた子の数値（どの表にもない）も含む。反証された攻め手のうち禁手のもの（`forbidden_attacks` にあるか、いま禁手）は `Forbidden` にする。
- 展開せずに決まった root（四追い、五、試す手がない、limit 0）には手がなく、報告は root の数値だけになる。
- `search` は root の数値と、使ったノード数も記録する。
- ソルバーへのどの問い方も `search` を通るので、報告は最後の問いのものになる。`solve_auto` では最後の回のもの。

| `MoveStatus` | 子の数値 |
| --- | --- |
| `Unexpanded` | なし。読んでおらず、表にもない |
| `Open { pn, dn }` | どちらも 0 でない |
| `Proven` | `pn == 0`。その手の後、攻め方が勝つ |
| `Disproven` | `dn == 0` |
| `Forbidden` | `dn == 0` で、黒が打てない攻め手 |

- 受け方の手番では、手は受けの候補（`compute_defences`）。候補にない点では追い手を止められない。攻め方の手番では、候補にない点は追い手ではない。
- 記録はノードを使わない。使い回したソルバーの `prove` では、1 回あたり 0.5 マイクロ秒ほど増える（`examples/prove_cost.rs`）。

### 予算だけで解く（`auto.rs`）

`VCTSolver::solve_auto(board, attacker, budget)` は、`limit` も `threat_limit` も取らない。探索を縛るのは予算だけである。`prove_auto` は同じ探索で、`extract` の代わりに `first_move` で終わる。`SolveMode::VCTAUTO`（コード 17）と `wasm::solve_vct_auto` がこれを呼ぶ。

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

#### limit は使わない

- 255 で探索し、どこまで深く読むかは証明数に任せる。
- limit は木を切るだけ。1 ずつ深めると、詰みより浅い limit での反証が一番高くつく。反証は、下の limit にしか引き継げないからである（[§4](#section-4)）。
  - `quick` のケースで limit を 1 から深めると、正しい limit で 1 回探索する場合の、中央値 1.9 倍、最大 26 倍かかった。
  - 255 での探索は、正しい limit とほぼ同じコスト（中央値 1.0 倍）で、多くはより長い手順を見つける。

#### `threat_limit` は複数試す

- どれが安いかは局面によって大きく違い、`t` の大小とも揃わない。
  - `vct_game_black_l07_3`: 3 では 1.6k ノード、2 では 47k。
  - `vct_game_black_l05_2`: 2 では 17k、1 では 785k。
  - `vct_fukumi` は 3 でしか詰まない。
  - `vct_game_black_l08_2` は 1 で見つかり、2 だけでは 5M ノードで終わらない。
  - `vct_quiet_attack` は 4 でしか見つからない。
- 割り当ては均等にしない。多くの局面を証明する 2 に最も多く、必要な局面が少ない 4 に最も少なく割り当てる（下の調整を参照）。

#### 回を分けても損は小さい

- 予算を使い切った回も、終えた部分木は表に残る。次の回はその続きから探索する。
- `threat_limit` はすべてのキーに入っている（[§2](#section-2)）。そのため、ある `threat_limit` の回が別の `threat_limit` の表を読むことはない。内部四追いのメモは共有する。
- 世代は呼び出し全体で 1 つ。回ごとに開くと、ほかの `threat_limit` の回が見つけたものを、メモが捨ててしまうからである。

#### 答えの意味

- `Some(mate)`: 追い詰め。最短とは限らない。`shortest` を指定した `solve_path` は、同じ `threat_limit` で最短を探す（下）。
- `None` で予算が残っている: `AUTO_THREAT_LIMITS` のどれでも、長さに関係なく追い詰めはない。
- `None` で予算切れ: 不明。

#### ベンチマークでの結果

`heavy` を除く `vct` タグのベンチマークのケースで、各 5M ノードまで（105 局面）を解いた結果である。`_short` は証明側のケースと同じ局面なので、より長い詰みがあり、ここでは証明される。

| 指標 | 結果 |
| --- | --- |
| 証明 | 103。`vct_small_but_long` と `vct_game_white_l15_1_short` 以外。 |
| ノード数。ケース自身の `limit` と `threat_limit` での `vct_dfpns` と比べて（両方が証明した 61 局面） | 中央値 1.00 倍、合計 1.88 倍。 |
| ノード数。`limit` 255、`threat_limit` 2 だけの場合と比べて（両方が証明した 96 局面） | 中央値 1.00 倍、合計 1.29 倍。ほかに 7 局面を証明。 |
| 手順。ケース自身の `limit` と比べて | 平均 2.1 手長い。61 中 15 は同じ。 |

#### スケジュールの調整

同じ 105 局面で、各 5M ノードまで、以前のスケジュール（2、3、1 を均等なスライスで 1000 ノードから倍々）と比べた。ノード数は、両方が証明した 101 局面で比べる。

| スケジュール | 証明 | ノード数、以前と比べて: 中央値、合計 |
| --- | --- | --- |
| 2、3、1、均等（以前） | 101 | 1.00、1.00 |
| 別の順番: 2、1、3 / 3、2、1 / 1、2、3 | 101 | 1.00、1.02 / 1.08、1.14 / 1.02、1.10 |
| 1 なし: 2、3 | 99（`vct_game_black_l08_2` を失う） | 0.98、0.76 |
| 最初のスライス 250 / 500 / 2000 / 4000 / 10000 | 101 | 1.00、0.99〜1.18 |
| 倍率 1.5 / 3 / 4 | 101 | 1.00、1.11 / 1.10 / 0.97 |
| 配分 2、2、1 / 3、2、1 | 101 | 0.99、0.88 / 1.00、0.87 |
| 2、3、1、4、均等 | 103 | 1.19、1.32 |
| 2、3、1、4、配分 4、4、2、1 / 6、4、2、1 / 9、6、3、1 | 103 | 1.00、0.96 / 1.00、0.93 / 1.00、1.03 |

- 4 は `vct_quiet_attack`（とその `_short`）を証明する。ほかの `threat_limit` では 5M ノード以内に証明できない。
- 配分 6、4、2、1（`AUTO_SLICE_SHARES`）は、4 を残すスケジュールの中で最も安い。近い配分もほとんど変わらないので、鋭い最適点ではない。
- 費用は 1 でしか証明できない局面に移る。`vct_game_black_l08_2` は 349k ノードから 780k になる。1 の配分が 13 のうち 2 だからである。
- 大きい `threat_limit` が反証されたら小さいほうをやめる案: ここでは 5M ノード以内に反証を終える局面がないので、何も変わらない。木が入れ子になっていないため、3 での反証は 2 での反証を厳密には意味しない（#180）。
- 根の証明数が下がった `threat_limit` に次のスライスを多く与える案: 試していない。

#### 最短の詰み（`shortest` を指定した `solve_path`）

`shortest` を指定した `solve_path(VCTAUTO, ..)` は、詰みを証明した `threat_limit` のもとで、0 と `AUTO_LIMIT` の間を二分探索して、証明できる最小の limit を探す。予算は同じものを使う（[03 §2](03-solver-api.ja.md#section-2)）。

`heavy` を除く `vct` タグのケースで、各 5M ノードまで（105 局面、103 を証明）:

| | そのまま | `shortest` |
| --- | --- | --- |
| 攻め手の合計 | 947 | 716 |
| 手順の長さ、ケース自身の `limit` と比べて（61 局面） | 平均 2.1 手長い。同じは 15 | 同じは 51。少ないのが 9、多いのが 1 |
| ノード数、そのままと比べて | | 中央値 4.2 倍、合計 2.7 倍、最大 94 倍 |

- ケースの `limit` より少ない・多いのは、ケースと違う `threat_limit` で詰みを証明したため。`vct_game_black_l08_2` は 1 で証明され、その最短は 10 手（ケースの 2 では 8 手）。
- 5 局面では、`shortest` のほうが攻め手が多い（`vct_fukumi`: 7 と 5）。そのままの手順は、より深い詰みの 1 本の枝を示しているだけで、その 5 手はどの受けにも成り立つわけではない。7 はこのケースの既知の最短。
- 最も費用がかかるのは、もっと短い詰みがないことの証明。3 局面（`vct_black_long`、`vct_game_white_l08_4`、`vct_game_white_l09_4`）では先に予算が尽き、それまでに見つけた最短の手順を返す。
- どんな詰みでも速く欲しい呼び出し側は、オプションなしで問う。

<a id="section-6"></a>

## 6. 手順の復元（`extractor.rs`）

`search` が証明するのは、勝ちが存在することだけである。`extract` は表をたどり、実際の手順を復元する。

```
extract_attacks(state):                        # 攻め方の手番
    Forced(p)  → play p, extract_defences
    else       → the first empty point, not forbidden, whose attacker_table entry is proven: play it, extract_defences
    none       → attacker_vcf.vcf(state)      # compute_attacks の四追いショートカットで証明された。その手順が末尾
    no VCF     → search_attacks(state), then the first proven point again   # 子が表から消えていた

extract_defences(state):                       # 受け方の手番
    Defeated(end) → Mate { end, path: [] }
    Forced(p)     → play p, extract_attacks
    else          → among the legal threat_defences(attacker_vcf.threat(state)), the proven child with the smallest PnDn::limit
    none proven   → search_defences(state), then the same again           # 子が表から消えていた
    still none    → Mate { end: NoDefence, path: [] } # 合法な受けがなくて証明された
```

証明済みのノードの子が、表に無いことがある。

- 同じソルバーの前の探索から引き継いだ証明は、その下のエントリーより長く残ることがある。メモは最後の 1 回より前の探索が書いたものを捨て（[04 §5](04-solver-framework.ja.md#section-5)）、エントリーを読んだだけの探索はそれを書き直さないからだ。
- すると根は証明されるが、手順をたどれない。抽出がそうしたノードを探索し直すようにする前は、`solve` が `None` を返していた。
- 探索し直すと、子が表に戻る。新しいソルバーでは起きない。
- 禁手の受けは、禁手の攻め手と同じく飛ばす。別の手順から来た証明済みの子が、表にあることがあるからだ。

証明済みの受けのうち `limit` が最小のものは、攻め方に最も多くの手数を使わせた受けである。そのため、報告する手順は最も粘る受けに対するものになる。

### 証明全体（`tree.rs`）

`proof_tree` は同じ表をたどるが、枝をすべて残して `ProofTree` にする。多くの受けを比べたい呼び出し側が、「この手のあとも証明は成り立つか」を、1 手ずつ探索し直さずに問えるようにするためである。

```
tree_attacks(state):                           # 攻め方の手番
    Forced(p)  → p (none if forbidden), its child searched if missing
    else       → the first empty point, not forbidden, whose attacker_table entry is proven
    none       → attacker_vcf.vcf(state): a VCF leaf
    no VCF     → search_attacks(state), then the first proven point again   # extract_attacks と同じ

tree_defences(state):                          # 受け方の手番
    Defeated   → Won
    Forced(p)  → p
    else       → threat = attacker_vcf.threat; every legal point of threat_defences(threat),
                 each proven in defender_table (searched if missing)
```

- **合流した局面は 1 ノード。** 表と同じく `State::zobrist_hash`（局面と limit）で引くので、木は DAG になる。展開すると、攻め手 10 手以上の証明は数千万の手順になりうる。
- **禁手の攻め手は飛ばす。** 表がその子を証明済みとしていても飛ばす。表のキーは局面なので、同じ局面に別の手順で、その点がまだ禁手でなかったときに打った経路から来ていることがあるからだ。
- **表に無い受けは探索する。** 訊き直した追い手が、探索が受けの候補を作ったときのものと違うことがある。探索が試さなかった受けは、探索自身の追い手を止めないので、すぐ証明される。

#### `proves` による確認

`proves(state, tree)` は、別の局面（ふつうは受け方の石を 1 つ足した局面）で木を確かめる。[§5](#section-5) のノード関数をなぞり、次の内容を確かめる。

| ノード | 確かめること |
| --- | --- |
| 攻め方、攻め手 | まだ空点で、禁手でない。受け方に四があれば、その止めである。 |
| 攻め方、四追いの葉 | 手順が四追いとして打ち直せる。 |
| 受け方、`Forced` | 止めが木にある。 |
| 受け方、追い手 | 保存した追い手が、パスのあと四追いとして打ち直せる。受け方に四追いが無い（`defender_vcf.vcf`、唯一の探索）。この局面の `threat_defences` の合法な点がすべて木にある。 |

各ノードは、何本の手順から来ても 1 度だけ確かめる。`true` は、探索自身のものと同じだけ確かな証明である。`false` は、この証明が持ち越せないことしか意味しない。

#### `ProofTree::zone`

`ProofTree::zone` は、受け方の石によって証明木が崩れる可能性のある点を表す。木をたどりながら、次の点を集める。

- 証明が打つすべての点と、その中の四追いの手。
- 攻め方の各手のまわり。各線 4 マス（黒は 5 マス）。
- 各四追いの詰め上がり（五の点 2 つ、または禁点のまわり 5 マス）。
- 禁手で外した受けのまわり 5 マス。
- 受け方の各手のあと、受け方の石を 2 つ含む Segment に加わる点（受けや勝ちに使える新しい四）。
- 受け方の手番の各ノードで、`defender_vcf.vcf_or_zone` の関連領域（[05 §2](05-solver-vcf.ja.md#section-2)）。

それ以外の点に石を置いても、`proves` の結果は真のままである。禁点の周辺の扱いは、`search_zone` や `threat_defences` と同じ近似である。`test_proof_tree_zone_and_proves` が、ベンチマークの証明済みの `quick` ケースすべての全点で確かめている。

その 43 ケースでの効きは次のとおり（`examples/proof_tree.rs`）。

| 指標 | 結果 |
| --- | --- |
| zone の外の点（確かめ不要） | 受け方の合法な点の 31% |
| zone の中で `proves` が通る点 | 57% |
| zone の中の 1 点あたりの `proves` | 中央値 67 ノード（探索し直すと 6,572 ノード） |
| `proof_tree`、直前の解く探索との比 | 中央値 8%。DAG は 78 局面。 |
| `proves` が通さないが追い詰めが残る点 | 2,501 点中 513（別の証明がある） |

<a id="section-7"></a>

## 7. 手順を追う

`test_vct_black`（岡部寛氏の五手詰め問題 No. 02）、黒番である。

座標で読む場合: 黒 `H10,H9,J9,H8,I7`、白 `I11,I9,G8,J8,H7`。図は最上段が 15 行目、左端が A 列。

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

`solve(VCTDFS, &board, Black, SolveLimits::new(4).with_threat_limit(1))` は、手順 `F10,G9,I10,G10,H11,H12,G12`、詰め上がり `Fours(F13, K8)` で証明する。`VCTPNS` と `VCTDFPNS` も同じ結果になる。`limit = 3` では `Disproven` である。

| 手 | なぜ追い手 / 強制か | その後の `limit` |
| --- | --- | --- |
| `F10`（黒） | 三 `F10,_,H8,I7`。パスの後 `G9` で棒四 = 1 手の四追い。 | 4 |
| `G9`（白） | `threat_defences` に含まれる。狙われた四追いの手順上の点。 | 3 |
| `I10`（黒） | 三 `F10,_,H10,I10`。 | 3 |
| `G10`（白） | 止め。 | 2 |
| `H11`（黒） | 四 `H8..H11`。 | 2 |
| `H12`（白） | `Forced`。 | 1 |
| `G12`（黒） | `G12,H11,I10,J9`。`F13` と `K8` が空いた `Fours`。 | 1 |

根で `generate_attacks` は候補を `priority`（[§8](#section-8)）の順に並べる。

- `H11`（10: 四と二で 5、四で +5）、`H12`（9）、`F10`（6: 三と二で 4、三で +2）、`G9`、`J6`、`K5`（各 5）、…
- 深さ優先モードはまず `H11` を試す。白の `H12` は必然で、その四を使った黒には残り 3 手の追い詰めがない。よって `H11` は反証される。
- 反証は `attacker_table` に入り、`select_attack` は次に進む。`H12` も実らず、`F10` が証明される。

<a id="section-8"></a>

## 8. 手の並べ替え（`src/feature/`、`VCTState::priority`）

見積もり（[§3](#section-3)）が同じ候補の中では、並び順によって最初に展開する子が決まる。各点の特徴は `src/feature/` のキャッシュで表し、`VCTState::priority` で重み付けする。

### `ShapeMap`（`src/feature/shape.rs`）

`ShapeMap` は、プレイヤーごと・空点ごとに、そこに石を置くと通る 4 本の線それぞれに何ができるか（`Shape`。`src/board/shape.rs` にあり、`Board::shape_at` が返すものと同じ）を持つ。

| `Shape` | `rank` | その点は | 求め方（[02 §5.1](02-board-implementation.ja.md#section-5-1)） |
| --- | --- | --- | --- |
| `Five` | 5 | `Four` の眼 | `row_eyes(r, Four)` |
| `Overline` | 0 | 黒のみ。`Overlining` の眼、または五の隣 | `row_eyes(Black, Overlining)`、`count_mask(Black, 5)` |
| `Straight` | 4 | `Three` の眼 | `row_eyes(r, Three)` |
| `DoubleFour` | 4 | 剣先の眼で、それらの剣先の残りの眼が 2 マス以上 | 剣先の眼を組ごとに見る |
| `Four` | 4 | 剣先の眼で、それらの剣先の残りの眼が 1 マス | 同上 |
| `Three` | 3 | `Two` の眼 | `row_eyes(r, Two)` |
| `Sword` | 2 | 石を 2 つ含むセグメントの中 | `eyes_of(score_mask(r, 2), ..)` |
| `Two` | 1 | 石を 1 つ含む開いたセグメント対の共有マス | `eyes_of(open_starts(r, 1), ..)` |
| `Nothing` | 0 | 上のどれでもない、または石がある | |
| `Dead` | 0 | 相手の石の無い 5 マスが 1 つも通らない | 相手の石を 5 マスに広げる |

- 当てはまるもののうち、表の上にあるものを取る。
- `Shape::at(line, j, r)` は、マップを持たずに線の 1 マスについて同じものを返す。数マスだけを問う使い手向け（`Board::shape_at`）。
  - プレイヤーごとの表を、そのマスの両側 5 マスずつで引く。形はそれ以外のマスによらない。キーはその 10 マスを 3 進数にしたもの（3^10 = 59,049 項目、各 1 バイト）。線の外のマスは相手の石として読む。どちらも `r` の五を作らせず、黒の五を長連にもしないからである。
  - 表は初めて使うときに `Shape::scan` で埋める（約 10 ms）。`Shape::scan` は 11 マスの線の真ん中のマスを、強い形から順に調べる。
  - 5〜11 マスのすべての線と、ランダムな長い線で、表を `Shape::scan` と突き合わせるテストがある。石を置いて連を直接読んだ答えと、マップの線の答えの両方と、ランダムな線で突き合わせるテストもある。
  - マップは表を使わない。探索中の石の少ない線では、上のビット演算がほとんどの形をすぐに飛ばすので、空点ごとに表を引くより命令数が少ない。
- `SwordMap`（[02 §7](02-board-implementation.ja.md#section-7)）と同じく線ごとに持ち、着手で古い印を付けて、`sync` で計算し直す。線・プレイヤーごとに、数回のビット演算と、四の種類を分けるための剣先のループで済む。

手の並べ替えは、形を `rank`（五までの近さ）で読む。四の 3 種類は同じ格、`Dead` と `Overline` は `Nothing` と同じ格である。格は、表がこれらを分ける前に返していた値とマスごとに一致する（ランダムな線で確かめるテストがある）。そのため、探索は変わらない。`get(p, r)` は 4 方向分を `Shapes` で返す。`Shapes` の操作は、どれも格で比べる。

- 数える（`count`。`count(Four)` は四をどの種類も数える。`count_at_least`）。
- 合計する（`total`: `Two` の 1 から `Five` の 5 まで）。
- いちばん高いものを取る（`best`）。
- 1 方向を除く（`except`）。
- 黒がそこに打てなさそうかを推測する（`looks_forbidden`: 方向ごとに数えて、四 2 つか三 2 つで、五がない）。`DoubleFour` は四 1 つと数え、`Overline` は数えず、三が偽であることは見ない。

`forbidden_eyes(board, p, r)` は、`r` が `p` に打って作る四・三のうち、黒の石が禁手に見える点に眼が残るものを数える。

- 白にとっては、黒が止められない四と、止め方が減る三。
- 黒にとっては、そこで棒四にできない三。
- `p` の石は、眼を通る線のうち連の線にしか乗らないので、ほかの線の黒の形はそのまま読める。

### `priority`

`sorted_attacks` / `sorted_defences` は、`VCTState::priority(p)` の高い順に並べる。同じ値は元の順を保つ。値は、手番側にとってその手が作るものを表し、人が手を見積もるやり方にならっている。

| 項 | 値 | 理由 |
| --- | --- | --- |
| 攻めのみ: 各方向の形の格 | `Shapes::total` | 次の追い手は、二や剣先からも作られる。 |
| `Four` 1 つごと | +5 | 相手の応手を 1 つに絞る。 |
| `Three` 1 つごと | +2 | 相手の応手を数手に絞る。 |
| `Sword` 以上になる方向、2 つ目から 1 つごと | +5 | 複数の線で同時に脅かす（四三、両狙い）。 |
| 白: 黒が禁手に見える点に眼がある四 / 三 1 つごと | +20 / +10 | 黒はそこで受けられない。 |
| 黒: 達四点が禁手に見える三 1 つごと | −2 | その三は偽かもしれない。 |
| 黒: その点自体が `looks_forbidden` | −20 | 本当に禁手なら黒は打てない。それが分かるのは初めて探索するとき（[§5](#section-5)）。禁手でなければ、三は見かけより少ない。 |

- 受けでは最初の項を除く。ここでの受けは、どれも何らかの形で追い手を止める（`threat_defences`）。
  - それらを、攻め方がその点をどれだけ欲しいか（そこでの石や形）で並べると、ベンチマーク（[07](07-benchmarks.ja.md)）では、これらの項だけより探索が大きくなった。
- 重みもベンチマークで調整した。
- 最初の項は、以前 `PotentialField` を置き換えたもの（点ごとに、そこを通る生きたセグメントにある攻め方の石の数）。以前は受けもこれで並べていた。
  - 上の四・三の項がある今では、攻め手の順序をほとんど変えない。
  - 受けは、ないほうがよかった。
  - また、盤面に合わせた更新に探索時間の約 5 分の 1 を使っていた。

<a id="section-9"></a>

## 9. チートシート

| 知りたいこと | 見る場所 |
| --- | --- |
| 探索が深さ N で止まった理由 | `limit` は攻め手数。`search_defences` は `limit ≤ 1` で `disproven`。 |
| 追い手として認識されない | `compute_defences` のステップ 1（`attacker_vcf.threat`、深さ `threat_limit`）。内部四追いは `Sword` の眼しか見ない。 |
| 受けが見つからない | `VCTState::threat_defences`: 手順、`end_breakers`、`counter_defences`、`four_moves`。 |
| 攻め手が見つからない | どれかの線に `Two` 以上（`sorted_attacks`）、次に `DFSSolver::search_zone` の関連領域に対する `VCTState::may_threaten`（[05 §2](05-solver-vcf.ja.md#section-2)）。 |
| 逆襲による反証が見つからない | `defender_vcf.vcf` が見る深さは `DEFENDER_VCF_DEPTH`（2）だけ。より長い逆襲四追いは、`threat_defences` のノリ手（`four_moves`）を通じて `limit` の範囲で探索される（[§3](#section-3)）。 |
| 手の並べ替え | `ShapeMap` の上の `VCTState::priority`（[§8](#section-8)）。攻め手の候補は、どれかの線に `Two` 以上。 |
| モードごとの違い | `threshold.rs` の `ThresholdPolicy`。それ以外は共通。 |
| 置換表 | `attacker_table` / `defender_table`（`ProofTable`）、2 つの `LruCache`、内部ソルバーの `dead_ends`。キーはすべて `State::key()`、決着は局面のみ。 |
| 決着が limit をまたいで効くのが一定の深さ以上である理由 | `ProofTable` の `transfer_from`（[§4](#section-4)）。 |
| 予算だけで解く | `auto.rs` の `solve_auto`（[§5](#section-5)）。 |
| 手順の復元 | `extract`。`End::NoDefence` は、たどれる合法な受けがなかったことを表す。 |
| 証明がどの受けのあとも成り立つか | `proof_tree` のあと `ProofTree::zone` と `proves`（[§6](#section-6)）。 |
| 回帰テストの追加 | `solve.rs` に ASCII 盤面と期待する手順。関係する `SolveMode` ごとに 1 アサーション。 |

---

*来歴*: 追い手の判定を本探索に織り込む実験的な「lazy」追い詰めソルバー（`vct_lazy/`、長井歩 GPW 2011 に基づく）が、かつて `vct/` の隣にあった。[renju-note/quintet#133](https://github.com/renju-note/quintet/pull/133) で削除した。当時の状態と、削除の根拠になった計測は、その PR にある。
