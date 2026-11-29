# `src/mate/` の内側: 探索の骨格

## 読む順序

1. [部品の関係](#section-1)
2. [Game](#section-2)
3. [状態とキー](#section-3)
4. [ソルバーの入口](#section-4)

メモの保持と予算切れの規則は [§5](#section-5)、ノードの数え方は [§6](#section-6) を参照すること。

`src/mate/` を変更する前に、このページを読むこと。すべてのソルバーが共有する部品（`Game`、`State`、`Memo`、`Solver` トレイト）と、その部品が守る規則を説明する。個々の探索方法は、次のページで説明する。

- 四追い（VCF）: [05](05-solver-vcf.ja.md)
- 追い詰め（VCT）: [06](06-solver-vct.ja.md)

### 前提

- [03](03-solver-api.ja.md): 問いの形、`limit`、`NodeBudget`。
- [02](02-board-implementation.ja.md) の用語: `Four`、`Sword`、`eyes()`、禁手、`zobrist_hash`。

<a id="section-1"></a>

## 1. 構成

```
src/mate.rs          module root: re-exports, the overview doc comment
src/mate/
├── solve.rs         solve, prove, SolveMode, SolveLimits, SolveResult, trivial_result
├── outcome.rs       Outcome (proven / disproven / unknown), Proof
│                    + the solver regression tests
├── solver.rs        trait Solver                      (§4)
├── game.rs          Game, Event, End                  (§2)
├── state.rs         trait State, Key                  (§3)
├── memo.rs          Memo<V>: generational memo        (§5)
├── budget.rs        NodeBudget                        (§6)
├── mate.rs          Mate: the result
├── vcf.rs, vcf/     the VCF solver                    (05)
└── vct.rs, vct/     the VCT solver                    (06)
src/feature/shape.rs       ShapeMap: the Shape of every point, for VCT move ordering (06 §8)
src/feature/stale.rs       StaleLines: the lines ShapeMap and SwordMap have yet to recompute
src/feature/sword.rs       SwordMap: cached swords for VCF (02 §7, 05)
```

### 部品の関係

下から上へ積み上がっている。

```
Board  ──►  Game  ──►  State (VCFState | VCTState)  ──►  Solver::solve(state, budget) ──► Outcome<Mate>
            stones,    + attacker, remaining limit,       reads and writes Memo<V>s
            moves,     + Key for the memos                 keyed by State::key()
            turn
```

- **`Game`**: 盤面と、探索中に打った手。
- **`State`**: `Game` と探索に必要な情報を持つ。探索する側、攻め手の残り手数、（追い詰めの場合は）手の並べ替えに使う形のマップなど。
- **`Solver`**: `State` を探索する。問いをまたいで生きる **`Memo`** を持つ。キーはすべて `State` の **`Key`**。
- **`NodeBudget`**: 1 つの問い（または一連の問い）の仕事量の上限。

<a id="section-2"></a>

## 2. `Game`: 探索中の盤面

```rust
pub struct Game { board: Board, moves: Vec<Option<Point>>, pub turn: Player }
```

`Game::new(&board, turn)` で盤面を 1 回だけクローンする。以後、探索中はクローンしない。

- `play(m)`: 石を置き、`turn` を反転する。
- `undo()`: それを戻す。
- `with_move(m, f)`: play → `f(self)` → undo を行い、`f` の結果を返す。すべてのソルバーはこれで木を歩く。

手は `Option<Point>` で表す。`play(None)` は**パス**で、手番だけを反転し、盤面はそのままにする。連珠のルールにもパスはあるが、ソルバーは対局中のパスを探索しない。ここでのパスは、追い手の判定で「何もしなければ相手はどうできるか」を調べるための仮想的な操作だ。

### `check_event`: 盤上にすでにある四

各ノードは、手を生成する前に `Game::check_event()` を呼ぶ。これは「直前に打った側の四は、これから打つ側にとって何を意味するか」を返す。

| 相手の四の勝ち点 | `Event` | これから打つ側にとって |
| --- | --- | --- |
| 異なる 2 点 `p1`、`p2` | `Defeated(Fours(p1, p2))` | 負け。1 手では両方を止められない。 |
| 1 点 `p`。ただし自分の禁手 | `Defeated(Forbidden(p))` | 負け。唯一の止めが打てない。 |
| 1 点 `p` | `Forced(p)` | `p` を打つしかない。 |
| なし | `None` | 自由。 |

- 見るのは直前の手を通る四だけ。それより古い四は、すでに応手を強いているはず。
  - `rows_on(last_move, opponent, Four)` の眼を見る。全ノードで呼ばれるので、`Board::four_eyes_on` が連を組み立てずに、各線のビットマスクから読む。
- パスの後は直前の手がないので、相手のすべての四を見る。
- 棒四は眼の異なる 2 つの `Four` として現れる。四四と同じ 2 点判定（`first_two_distinct`）で扱う。

`End` は `Defeated` の中身で、`Mate` の末尾になる（[03 §5](03-solver-api.ja.md#section-5)）。

<a id="section-3"></a>

## 3. `State`: limit とキー

```rust
pub trait State {
    fn game(&self) -> &Game;        fn game_mut(&mut self) -> &mut Game;
    fn attacker(&self) -> Player;
    fn limit(&self) -> u8;          fn set_limit(&mut self, limit: u8);
    // provided:
    fn play(&mut self, m: Option<Point>);   fn undo(&mut self);   fn with_move(..);
    fn attacking(&self) -> bool;    // turn == attacker
    fn key(&self) -> Key;           fn zobrist_hash(&self) -> u64;
    fn after_play(..) / after_undo(..)      // フック。状態が持つマップを手に合わせて更新する
}
```

`VCFState` と `VCTState` がこのトレイトを実装する。`State::play` は、`Game::play` に `limit` の管理を足したものだ。覚える規則は 1 つだけだ。

> `limit` は攻め方が残り何手打てるかを表す。受けの手の後、手番が攻め方に**戻ったとき**に 1 減る。したがって、受け方のノードでは直前の攻め手も手数に含まれる。

例: 根（攻め方の手番）で `limit = 3`。

1. 攻め手の後も `3`。
2. 受けの後は `2`。
3. 攻め手の後も `2`。
4. …と続き、`0` になると攻め方はもう打てない。

盤面つきの例は [05 §4](05-solver-vcf.ja.md#section-4) の `test_vcf_counter` を参照。

### `Key`: すべてのメモのキー

```rust
pub struct Key { pub position: u64, pub limit: u8 }
```

`State::key()` は、全ソルバーの全メモが使うキーだ。

- `position`: 次の 3 つを 1 つの Zobrist ハッシュにまとめたもの。
  - 石（`Board::zobrist_hash`）
  - 手番（`apply_turn`）。パスは石を動かさずに手番を変えるので必要。
  - **攻め方**（`apply_attacker`）
- `limit`: 残り limit。

攻め方がキーに入るのは、1 つのソルバーで両方の色について問えるようにするためだ。同じ石・同じ手番でも、「黒は詰む」と「白は詰まない」は別の問いだ。エントリを共有してはならない（`test_zobrist_hash_separates_the_attacker`）。

`VCTState` は `key()` を上書きし、4 つ目として **`threat_limit`**（`apply_threat_limit`）も混ぜる。`threat_limit` が違えば追い手と数える手が違うので、同じ局面でも別のノードになる。これにより、1 つの追い詰めソルバーに複数の `threat_limit` で問える（`test_key_separates_the_threat_limit`、[06 §2](06-solver-vct.ja.md#section-2)）。

`position` と `limit` を分けるのは、覚え方が違うからだ。

- **決着**（証明済み / 反証済み）は、特定の limit だけでなく、limit をまたぐ*範囲*で成り立つ。
  - `limit` 以内の詰みは、それより大きい limit でも詰み。
  - `limit` 以内で詰みなしなら、それより小さい limit でもなし。
  - だから `position` だけをキーにし、limit はデータとして持つ。
    - `DFSSolver::dead_ends`: 四追いがないと分かった最大 limit。
    - `ProofTable::decided`: 証明された最小 limit と、反証された最大 limit。
- **決着していない情報**（証明数、候補手リスト）は、1 つの limit の木についてだけ成り立つ。だから両方を合わせた `Key::hash()` をキーにする（`ProofTable::estimates`、候補手キャッシュ）。

範囲が正確に成り立つ条件は次のとおり。

- 四追いでは、生成する手が `limit` を読まないので、この範囲は正確に成り立つ。
- 追い詰めでは、`transfer_from` 以上で成り立つ（[06 §4](06-solver-vct.ja.md#section-4)）。
- `test_verdict_is_monotone_in_limit`（`--ignored`）が、limit を増やしても「詰み」が「詰みなし」に戻らないことを確認している。

<a id="section-4"></a>

## 4. `Solver`: 1 つの問い、1 つの世代

```rust
pub trait Solver: sealed::Search {
    fn solve(&mut self, state: &mut Self::State, budget: &mut NodeBudget) -> Outcome<Mate>;   // provided
    fn prove(&mut self, state: &mut Self::State, budget: &mut NodeBudget) -> Outcome<Proof>;  // provided
    fn clear(&mut self);
    fn advance_generation(&mut self);
    fn memo_len(&self) -> usize;
}

pub(crate) mod sealed {
    pub trait Search {
        type State: State;
        fn search_path(&mut self, state: &mut Self::State, budget: &mut NodeBudget) -> Option<Mate>;
    }
}
```

`Search` は非公開モジュールの中の公開トレイトなので、実装できるのはこのクレートのソルバーだけで、`Solver` は外部から実装できない（sealed）。`State`、`Game`、`Key` もクレート内だけのもので、呼び出し側は `from_board`（または `VCTState::defending`）で状態を作る。

どのソルバーにも `solve` と `search` の 2 つの入口があり、役割分担は共通している。

| | `solve` / `prove` | `search` |
| --- | --- | --- |
| 何か | 1 つの問いの全体 | 探索そのもの |
| すること | `trivial_result` → `advance_generation()` → `search_path`（追い詰めは `search` の後に `extract`。`prove` は初手だけを読む） | 再帰。メモの管理はしない |
| 誰が呼ぶか | 外部（`mate::solve`、エンジン） | 他のソルバー（`IDDFSSolver` → `DFSSolver::search`、追い詰め → 内部四追いの `search`） |

入口を分ける理由は、ソルバーが別のソルバーの中に入ることがあるからだ。

- 追い詰めソルバーは、1 回の探索で内部の四追いソルバーを何百回も呼ぶ。
- そのたびに世代を開くと、内部のメモが絶えず捨てられてしまう。
- 世代の区切りは、一番外側の問いだけが決める。

`clear()` はすべて忘れ、`memo_len()` は保持数を返す。どちらも呼び出し側向けで、ソルバー内部では使わない。

<a id="section-5"></a>

## 5. `Memo`: 探索をまたいで覚える

```rust
pub struct Memo<V> { entries: HashMap<u64, Entry<V>>, generation: u32, carry_capacity: usize }
```

ソルバーの表はすべて `Memo`、またはその 2 つ組（`ProofTable`）だ。何を入れ、いつ捨てるかの規則は 3 つある。

### 規則 1: 入っているものは常に正しい

- エントリはキーについての事実（行き止まり、証明、反証、証明数の見積もり）。
- キーは、その事実が依存するすべてを含む（[§3](#section-3)）。
- だから無効化は不要で、大きさを抑えるだけでよい。

### 規則 2: 世代で大きさを抑える

- `solve` ごとに `advance_generation()` が新しい世代を開く。
- メモが `carry_capacity` を超えていれば、**直前の世代より古い**エントリをすべて捨てる。
- 直前の探索は常に残す。同じ問いの繰り返しを安くすることが、使い回しの本当の利点だから。
- 結果、メモは何回問うても、探索 2 回分程度で安定する。`DEFAULT_CARRY_CAPACITY` はメモあたり `1 << 16`。
- 世代が更新されるのは書いたときだけで、読んだときは更新されない。そのため、証明が残ってもその下のエントリは捨てられていることがある。VCT の抽出は、そうしたノードを探索し直す（[06 §6](06-solver-vct.ja.md#section-6)）。

### 規則 3: 探索の途中では捨てない

`carry_capacity` は固い上限ではない。

- df-pn のノードは、子の証明数が表に入って初めて進む。
- 探索中に捨てると、展開ループが同じ子で回り続けかねない。
- 1 回の探索の中では、ノード予算が上限になる。

### 入れないものの規則（`NodeBudget` から来る）

**予算切れで未完了になった結果は書かない。**

- 予算が尽きると、`None`（不明）が呼び出し元へ伝わり、途中の挿入はすべてスキップされる。
  - `DFSSolver` の行き止まりも、`ProofTable` のノードも、候補手キャッシュのリストも書かない。
- 予算切れになる前に完了した部分木の結果は残る。探索全体の打ち切りで、それらを取り消すことはない。
  - 未完了の結果をメモすると、推測が事実として残ってしまうため。
- 各挿入の前にある `!budget.is_exhausted()` がこの検査になる。

<a id="section-6"></a>

## 6. `NodeBudget`: 仕事量を数える

- `NodeBudget::consume()` が 1 ノードを数え、上限を超えると `false` を返す。尽きた状態は `reset()` まで続く。
- 呼ぶのは各探索関数（`DFSSolver::search`、`search_attacks`、`search_defences`）の先頭だけ。つまり 1 ノード = これらの 1 回の呼び出しで、内部の四追い探索も含む。
- `src/` 以下に時計はない。クレートは `wasm32-unknown-unknown` でコンパイルできる必要がある。

`VCTSolver::solve` は `extract` を、`VCTSolver::prove` はその最初の一歩 `first_move` を、無制限の予算で走らせる。根が証明できたなら、手順の復元は手順の長さで抑えられる。予算不足で証明を捨てるのは無意味だからだ。

<a id="section-7"></a>

## 7. チートシート

| 知りたいこと | 見る場所 |
| --- | --- |
| ソルバーとは何か | `solver.rs` の `Solver`。`solve` = `trivial_result` + `advance_generation` + 各ソルバーの `search_path`。`prove` は手順なしの同じもの |
| 探索が深さ N で止まった理由 | `limit` は攻め手数。受けの手ごとに `State::play` が 1 減らす |
| ハッシュに攻め方が入る理由 | `State::key`。1 つのソルバーで両方の色に答えるため |
| ハッシュに `threat_limit` が入る理由 | `VCTState::key`。1 つの追い詰めソルバーで複数の `threat_limit` に答えるため（[06 §2](06-solver-vct.ja.md#section-2)） |
| 決着のキーに limit がない理由 | 決着は limit にまたがる範囲（[§3](#section-3)）。`DFSSolver::dead_ends`、`ProofTable::decided` |
| メモが育たない理由 | `Memo::advance_generation` が `carry_capacity` 超えで直前の世代以外を捨てる |
| メモされない理由 | 予算切れで未完了の結果は書かない。完了済みの部分木は残る。`!budget.is_exhausted()` のガード |
| 1 ノードとは | `DFSSolver::search` / `search_attacks` / `search_defences` の 1 回の呼び出し |
| 盤上の四の検出 | `Game::check_event` → `Defeated` / `Forced` |
| パスの表現 | `Game::play(None)`。手番だけ反転し、盤面はそのまま |
| 回帰テストの追加 | `solve.rs` のテストに、ASCII 盤面と期待する手順文字列を書く。関係する `SolveMode` ごとに 1 アサーション |
