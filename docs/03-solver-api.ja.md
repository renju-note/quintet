# 詰みソルバーの使い方

このページは、ソルバーを**呼び出す**コード向けである。対象は次のとおり。

- `wasm.rs`
- CLI（`examples/solve.rs`）
- ソルバーを保持して何度も問い合わせる Rust コード

探索の中身は [04](04-solver-framework.ja.md)、[05](05-solver-vcf.ja.md)、[06](06-solver-vct.ja.md) で説明する。ここでは知らなくてよい。

- 前提: [01](01-renju-rules.ja.md) の用語（四、棒四、三、禁手）。
- Rust のソルバー API は `src/mate/` にあり、`quintet::mate` から使える。
- JS の入口は `src/wasm.rs`。

<a id="quick-start"></a>

## まず一度解く

Rust、CLI、JavaScript の例は、同じ局面の黒の追い詰めを解く。

- 攻め手は最大 5 手。
- 追い手判定の内部四追いは最大 3 手。
- 結果は `I8,G8,K7,H10,J6,E10,I7,K5,I6`。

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

リポジトリのルートで実行する。`o` は黒、`x` は白を表す。局面の文字列は、黒から交互に打った手を表す。

```sh
cargo run --release --example solve -- vct_dfpns 5 3 o H8,H7,I9,G7,J8,J9,G9,F10
```

### JavaScript

- `npm install @renju-note/quintet` で公開パッケージを導入し、WebAssembly を読み込める環境で実行する。
- 座標は 0 始まりで、`H8` は `(7, 7)`。
- 引数の `16` は df-pn、`true` は黒を攻め方にする指定。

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

### 結果の違い

- Rust の `Proven` は詰みあり、`Disproven` は指定した範囲で詰みなし、`Unknown` は不明。
- JS も同じ 3 値を `Solution.verdict`（`Verdict.Proven`・`Disproven`・`Unknown`）で受け取る。詰み手順は `Solution.path`（詰みのとき以外は空）、探索したノード数は `Solution.nodes`。
- `solve*` が `undefined` を返すのは、読めない入力（未知のモードコード、範囲外の点コード）のときだけ。
- `encode_xy` は盤外の点に対して、どの点のコードでもない `255` を返す。そのため盤外の石を渡しても `solve*` は `undefined` を返す。
- `Solution` は `wasm-bindgen` のクラス。ガベージコレクタが解放するが、`free()` を呼べばその場で解放できる。
- 上の JS 例にはノード予算がない。予算を指定するには `solve_vct_auto` を使う。

結果の読み方は [§5](#section-5)、探索前の特殊な局面は [§6](#section-6) を参照。通常の利用は [§1](#section-1) と [§2](#section-2) を読めばよい。ソルバーを保持して何度も問う場合だけ [§4](#section-4) に進む。

<a id="section-1"></a>

## 1. ソルバーが答える問い

すべての呼び出しは次の問いに答える。

> この `board` で `attacker` の手番のとき、攻め方は `limit` 手以内に**詰み**（必勝手順）を持つか？

用語は次のとおり。

- **攻め方（attacker）**: 手番側で、勝ちを証明したい側。相手は**受け方（defender）**。どちらの色でも攻め方になれる。
- **詰み**: 次の 2 種類。どちらを探すかは `SolveMode` で選ぶ。
  - **VCF（四追い）**: 攻め手がすべて四。
  - **VCT（追い詰め）**: 攻め手がすべて追い手（四、または放置すると四追いになる手）。
- **`limit`**: 攻め方の手数だけを数える。たとえば、攻め 4 手・受け 3 手の計 7 手の手順には `limit >= 4` が必要。

答えが「あり」なら [`Mate`](#section-5) が返る。詰み手順と、最後に受け方がなぜ負けているかを持つ。

<a id="section-2"></a>

## 2. 使い捨てで呼ぶ: `solve`

```rust
pub fn solve(mode: SolveMode, board: &Board, attacker: Player, limits: SolveLimits) -> SolveResult
```

- ソルバーを作って 1 回走らせ、捨てる。
- `limits` で深さと、任意でノード予算を指定する。
- 答えは 3 値。`wasm.rs` もこれ（`solve_with_stats`）を呼び、3 値を `Verdict` としてそのまま返す。

完全な呼び出し例は [冒頭の Rust 例](#quick-start) を参照。

### 詰みの有無だけを問う: `prove`

`prove` は、詰み手順を返さない同じ問いである。

```rust
pub fn prove(mode: SolveMode, board: &Board, attacker: Player, limits: SolveLimits) -> Outcome<Proof>
pub struct Proof { pub first_move: Point }
```

- 答えと、`solve` が返す手順の初手を、同じノード数で返す。エンジンが「この手で負けるか」を判断するときのように、答えだけが要るときに使う。
- 省くのは、追い詰めのソルバーが証明の後に表をたどって手順を復元する処理である。四追いのソルバーは探索しながら手順を作るので、省けるものはない。
- 新しいソルバーでは、復元は探索に比べて小さい。持ち越したソルバー（[§4](#section-4)）に一度答えた問いをもう一度問うと、証明はすぐ見つかり、復元が `solve` のほとんどを占める。`quick` の追い詰めのケースでは、そのとき `prove` の時間は `solve` の 16%（`examples/prove_cost.rs`）。

### 手順を整える: `solve_path`

```rust
pub fn solve_path(mode, board, attacker, limits, options: PathOptions) -> (SolveResult, SolveStats)
pub fn solve_path_with_budget(mode, board, attacker, limits, options, budget: &mut NodeBudget) -> SolveResult
PathOptions::new().with_shortest(true).with_drop_redundant_four(true)
```

ソルバーが返す手順は、探索がたまたま証明したものであり、人が読みたいものとは限らない。`solve_path` は、手順を整えた `solve_with_stats` である。答えは変わらない。`solve_path_with_budget` は、手順を整えた `solve_with_budget` である。停止判定（期限など）付きの `NodeBudget` を受け取り、手順を整える処理も同じ予算を使う。

| オプション | すること | 費用 |
| --- | --- | --- |
| `shortest` | ソルバーが詰みを証明できる最小の limit で証明した詰みを返す。受け方の最善の応手に対して攻め手が最も少ない詰み。0 と limit の間を二分探索し、最初は手順自身の攻め手数を試す。 | 追加の探索。答えの 1 つ下の limit での反証も含む |
| `drop_redundant_four` | 手順が必要としない四とその止めの組を抜く。まず追い手に対する受け方の反撃の四を最後から順に、次に攻め方の四を最初の攻め手から順に試す。抜いた後の手順を再生して成り立つときだけ残す(下)。追い手は抜かない。 | 四ごとの再生と、抜いた四より後の追い手ごとの追い詰めの探索 |

- 両方を指定できる。`shortest` が先に走る。
- 最小の limit の詰みが、最短の手順とは限らない。大きい limit の手順は、その 1 本の枝では攻め手が少なく見えても、別の受けにはもっと要ることがある。
- 反撃の四を試すのは、直前の攻め手が追い手で、その四の止めが四でないときだけ。このとき止めの後の受けはその追い手への受けであり、反撃の四の代わりに示される。
- 反撃の四は最後から順に試す。続けて打たれた反撃の四では、後の四が前の四があって初めて四になることがある。
- 再生した手順は、次のすべてを満たすとき成り立つ。
  - 決まった手(どちらかの四への受け)は、手順の手と一致する。
  - 手番側に、代わりに作れる五がない。
  - 抜いた四より後の追い手の後は、どの受けに対しても、limit から打った攻め手を引いた範囲で攻め方がなお勝つと証明される(追い詰めのモード)。抜いた四より前の追い手は盤面が変わらないので確かめ直さない。後ろに追い手がない四(手順を締める四追い)は、再生だけで確かめる。
  - 最後の攻め手で、すぐに勝つ。
- 示す受けは、元の手順のもの。追い手(四でない攻め手)の後では、証明が答える受けのうちの 1 つである。ソルバーは最も粘る受けを示し、それは反撃の四であることが多い。反撃の四を抜いた後は、その後に続いた受けを示す。
- `shortest` は別の詰みを選ぶ。`drop_redundant_four` は、手元の詰みの手順を縮めるだけ。両方を指定すると、手順が最も短い。
- この作業は同じ予算を使い、統計にも数える。予算が尽きるとオプションはそこで止まり、それまでの手順を返す。オプションのせいで証明を失うことはない。
- `VCTAUTO`: オプションは、詰みを証明した `threat_limit` のもとで働く。`shortest` は 0 と `AUTO_LIMIT`（255）の間を二分探索する。予約モードはオプションを無視する。
- `quick` のケースの limit を 4 上げると、攻め手の合計は、そのままで 587、`shortest` で 501、`drop_redundant_four` で 411、両方で 390。オプションが返した手順は、どれも成り立つ(`examples/path_options.rs`)。攻め方の四だけを抜いたときは 516 と 491 だった。

### 探索のコストも知る

`solve_with_stats` と `prove_with_stats` は同じ呼び出しで、探索のコストも返す。

```rust
let (result, stats) = solve_with_stats(SolveMode::VCTDFPNS, &board, Player::Black, limits);
stats.nodes      // 訪れたノード数。NodeBudget と同じ数え方（§3）
stats.memo_len   // 探索後にソルバーのメモに残るエントリ数（Solver::memo_len、§4）
```

どちらの数も決定的で、同じ引数なら実行ごと・マシンごとに同じ値になる。だから、ソルバーの変更はこれで比べる。ベンチマーク（[07](07-benchmarks.ja.md)）もそうしている。

### `Outcome` と `SolveResult`

```rust
pub enum Outcome<T> { Proven(T), Disproven, Unknown }
pub type SolveResult = Outcome<Mate>;
```

`Option<Mate>` では、詰みがない理由を区別できない。`Outcome` は区別する。`solve` は `Outcome<Mate>`（`SolveResult`）で、`prove` は `Outcome<Proof>` で答える。

- `Disproven`: 指定した上限の範囲内では詰みがない。
- `Unknown`: 予算が尽きた（予約モードでは探索しなかった）。詰みの有無は不明。
  - `Unknown` を「安全」と判断すると、詰みを見逃して詰まされる。
- アクセサ: `is_proven()`、`is_disproven()`、`is_unknown()`、`proven()`、`into_proven()`、`map(f)`。`Outcome<Mate>` には `mate()`、`into_mate()`、`to_proof()` もある。`Option::from(outcome)` は証明だけを残す。

### `SolveMode`

| `SolveMode` | コード | CLI 名 | 探索 |
| --- | --- | --- | --- |
| `VCFDFS` | 0 | `vcf` | 四追い、深さ優先。`threat_limit` は無視。 |
| `VCFIDDFS` | 1 | `vcf_iddfs` | 予約。`solve` は何も探索せず `Unknown` を返す。 |
| `VCTDFS` | 10 | `vct` | 追い詰め。証明数木を深さ優先でたどる。 |
| `VCTIDDFS` | 11 | `vct_iddfs` | 予約。`solve` は何も探索せず `Unknown` を返す。 |
| `VCTPNS` | 15 | `vct_pns` | 追い詰め、証明数探索。 |
| `VCTDFPNS` | 16 | `vct_dfpns` | 追い詰め、df-pn。**通常はこれを使う。** |
| `VCTAUTO` | 17 | `vct_auto` | 追い詰め、df-pn。ノード予算だけで解く。`limit` と `threat_limit` は無視（後述）。 |

- コードは wasm/JS 側の表現（`SolveMode::try_from(u8)`）で、公開 API である。番号を変えてはいけない。
- CLI 名は `SolveMode::from_str` で解釈する。
- 3 つの VCT モードは同じ木を違う順序で探索するので、結論は同じ。違うのは速さと、複数ある詰み手順のうちどれを返すか。

### `SolveLimits`: 探索の上限

```rust
SolveLimits::new(limit)
    .with_threat_limit(threat_limit)     // 既定 0
    .with_max_nodes(nodes)               // 既定: 無制限
```

| フィールド | 何の上限か | 対象 |
| --- | --- | --- |
| `limit` | 本手順の攻め手数。 | 全モード |
| `threat_limit` | 「この手は追い手か」を判定する内部四追いの攻め手数（[06 §2](06-solver-vct.ja.md#section-2)）。`0` では四だけ、`1` では四と三を対象にする。`2` 以上では、四三を準備する手など、さらに深い含み手も対象になる（`test_vct_fukumi_move` には `3` が必要）。 | VCT |
| `max_nodes` | 総仕事量（ノード数、[§3](#section-3)）。 | 全モード |

`SolveLimits` は `#[non_exhaustive]` なので、`new` と `with_*`（新しい値を返す）で組み立てる。後でフィールドが増えても呼び出し側は壊れない。使い捨ての呼び出しに停止判定付きの [`NodeBudget`](#section-3)（期限チェックなど）を渡したい場合は、`solve_with_budget`、`prove_with_budget`、`solve_path_with_budget` のいずれかを使う。

### 予算だけで解く: `VCTAUTO`

`VCTAUTO` は、`limit` も `threat_limit` も選ばずに追い詰めを問う。

- `with_max_nodes` を与えるか、`solve_with_budget` / `prove_with_budget` で時間予算付き `NodeBudget` を渡せば、ほかは関係ない。
- 中身は `DFPNSVCTSolver::solve_auto`（`prove` では `prove_auto`。[06 §5](06-solver-vct.ja.md#section-5)）。
- JS からは `solve_vct_auto(blacks, whites, black, max_nodes)` で呼ぶ。

```rust
let limits = SolveLimits::new(0).with_max_nodes(1_000_000);   // 0 は無視される
let result = solve(SolveMode::VCTAUTO, &board, Player::Black, limits);
```

- `AUTO_LIMIT` で探すので、手順の長さには事実上上限がない。`threat_limit` 2、3、1、4 の順に探索する。
- 各 `threat_limit` にはその回の予算の一部を割り当てる。最初の回は 6、4、2、1 千ノードで、割り当ては回ごとに倍にする。
- 結果の意味は次のとおり。
  - `Proven`: 追い詰め。最短より長いことが多い。長い詰みのほうが証明が安いことが多いため。`shortest` を指定した `solve_path` は、同じ `threat_limit` での最短を返す。ノード数は数倍になる（[06 §5](06-solver-vct.ja.md#section-5)）。
  - `Disproven`: 試したどの `threat_limit` でも、手数にかかわらず追い詰めはない。「N 手以内にはない」という意味ではない。
  - `Unknown`: いつもどおり不明。

<a id="section-3"></a>

## 3. 予算: `NodeBudget`

`src/` 以下は `wasm32-unknown-unknown` 向けにもコンパイルするため、クレート内部に時計は持たない。呼び出し側は、ノード上限・停止判定（`with_stop` で `std::time::Instant` や Wasm の `Date.now()` による期限チェックやキャンセルフラグを渡す）・またはその両方で探索を区切る。

```rust
let mut budget = NodeBudget::new(100_000);   // または NodeBudget::unlimited()
let mut timed = NodeBudget::unlimited().with_stop(&stop);
budget.is_exhausted();                       // 予算切れになったか
budget.nodes();                              // これまでのノード数
budget.reset();                              // 0 に戻す。上限と stop はそのまま
let part = budget.slice(1_000);              // 仕事の一部のための予算。stop も引き継ぐ
budget.absorb(&part);                        // その一部が使った分を数える
```

- 1 ノードは探索関数 1 回の呼び出しに相当する。内部の四追い探索も数える。
  - 四追いでは `DFSSolver::search`。
  - 追い詰めでは `search_attacks` / `search_defences`。
- `stop` は最初のノードと、その後 256 ノードごとに呼ばれる。`true` を返すと予算切れ（未証明なら `Outcome::Unknown`）になる。`slice` は親の `stop` を共有し、`stop` で止まった `slice` を `absorb` すると親も即座に予算切れになる。
- 尽きた予算は、`reset()` されるまで尽きたまま。1 つの予算を共有する複数の呼び出しは、全体としてそこで止まる。

予算を安全に使える理由は 2 つある。

- **証明は偽にならない。** 予算切れ直前に見つかった詰みも本物で、そのまま返る。
- **未完了の結果を再利用しない。** 予算切れで未完了の結果はメモに書かれない。完了済みの部分木の結果は残る（[04 §5](04-solver-framework.ja.md#section-5)）ので、同じソルバーをすぐ再利用できる。
  - `test_abort_leaves_no_wrong_memo` が、小さい予算で何度も打ち切った後も正しく答えることを確認している。

<a id="section-4"></a>

## 4. ソルバーを保持する: `Solver` トレイト

`solve` はソルバーを毎回捨てる。探索で埋めた表も一緒に消える。関連する問いを何度も投げる呼び出し側（対局エンジン、変化をたどる解析画面など）は、ソルバーを 1 つ持ち続けるほうがよい。

```rust
use quintet::mate::{DFPNSVCTSolver, NodeBudget, Outcome, Solver, VCTState};

let mut solver = DFPNSVCTSolver::new();
let budget = &mut NodeBudget::new(1_000_000);   // ループ全体の上限
for board in candidates {
    let state = &mut VCTState::from_board(&board, attacker, limit, threat_limit);
    match solver.prove(state, budget) {
        Outcome::Proven(proof) => {}            // 詰みあり。proof.first_move
        Outcome::Disproven => {}                // limit 以内に詰みなし
        Outcome::Unknown => break,              // 共有の予算が尽きた
    }
}
```

すべてのソルバーは `Solver`（`mate/solver.rs`）を実装する。実装するのはこのクレートだけである。状態の型と探索そのものは、外から見えない親トレイト（sealed）にある。

```rust
pub trait Solver {   // : sealed::Search, which gives Self::State
    fn solve(&mut self, state: &mut Self::State, budget: &mut NodeBudget) -> Outcome<Mate>;
    fn prove(&mut self, state: &mut Self::State, budget: &mut NodeBudget) -> Outcome<Proof>;
    fn clear(&mut self);
    fn advance_generation(&mut self);
    fn memo_len(&self) -> usize;
}
```

| ソルバー | `State` | コンストラクタ | 探すもの |
| --- | --- | --- | --- |
| `DFSSolver` | `VCFState` | `new()` | 四追い |
| `IDDFSSolver` | `VCFState` | `new(limits)` | 四追い。`limits` の各値で順に探す |
| `VCTSolver<P>`（エイリアス `DFSVCTSolver`、`PNSVCTSolver`、`DFPNSVCTSolver`） | `VCTState` | `new()` | 追い詰め |

状態は問いごとに作る。

- `VCFState::from_board(&board, attacker, limit)`
- `VCTState::from_board(&board, attacker, limit, threat_limit)`

持ち越すのはソルバーのほうである。

- `solve` と `prove` は、1 回だけの `solve` と同じく [§6](#section-6) の局面に探索せず答え、それから世代を進めて探索する。
- 追い詰めのソルバーには `VCTSolver::search(&mut state, budget) -> bool` もある。事前の検査も世代の更新もしない、探索だけの呼び出しである。受け方の手番の root（`VCTState::defending`）はこれで問う（下の「ほかに問えること」）。
- `prove` が効くのは持ち越したソルバーである（[§2](#section-2)）。

<details>
<summary>再利用の保証とメモの管理（実装の詳細）</summary>

使い回すと、次のことが得られる。

- **何をどの順で問ってもよい。** メモのキーは局面・手番・残り limit・**攻め方**。同じ盤面で黒の詰みと白の詰みを問っても混ざらない（`test_reused_solver_both_attackers`）。
  - 追い詰めソルバーのメモは、状態の `threat_limit` もキーにする。そのため、1 つのソルバーで複数の `threat_limit` に答えられる（`test_reused_solver_matches_fresh_across_threat_limits`）。
  - `threat_limit` をまたいで共有するのは内部四追いだけで、証明数表は共有しない（[06 §2](06-solver-vct.ja.md#section-2)）。
- **メモリは有界。** `solve` は毎回新しい**世代**を開く。メモが引き継ぎ容量を超えると、直前の探索より古いエントリを捨てる。メモは探索 2 回分程度で安定する（`test_reused_solver_memo_stays_bounded`）。
  - 閾値は各ソルバーの `with_carry_capacity(..)` で指定する。既定はメモあたり `1 << 16`。
  - 現在の保持数は `memo_len()` で得られる。
- **同じ問いの繰り返しはほぼ無料。** 探索し直さず、数ノードで済む（`test_reused_solver`）。
- **同じ局面を別の limit で問うと、決着を再利用できる。**
  - VCF では、すべての limit で有効。
  - VCT では、`transfer_from` 以上で有効（[06 §4](06-solver-vct.ja.md#section-4)）。
  - この範囲では、決着は limit をまたいで有効になる。4 手以内で詰みなら 5 手・6 手でも詰み。3 手以内で詰みなしなら 2 手・1 手でもなし。
  - 1 局面を limit 1〜6 で順に問うと、6 回別々に探索する場合の約 5 分の 1 で済む（`test_decisions_carry_between_limits`）。
- **別の局面どうしはあまり共有しない。** 残り limit がキーに入るため。同じ盤面に 2 つの根から到達しても、根からの距離が違えば別エントリになる。
- `clear()` はすべて忘れる。必須ではない。まっさらなソルバーを渡したいとき、メモリを返したいときに使う。
- `advance_generation()` は `solve` と `prove` が最初に呼ぶ。`VCTSolver::search` を自分で呼ぶ場合だけ必要になる（[04 §4](04-solver-framework.ja.md#section-4)）。

</details>

### ほかに問えること

- **この詰みをどう受けるか。** `VCTState::threat_defences(&mate)` が、見つかった詰みに対して試す価値のある受けを返す。内訳は、詰み手順の各点、詰め上がりを崩す点、ノリ手、受け方自身の四を作る手である。追い詰め探索も、受けの候補を同じリストから作る（[06 §3](06-solver-vct.ja.md#section-3)）。
- **どの手がこの追い詰めを止めるか。**
  - `VCTSolver` が局面を証明した直後に `proof_tree(&mut state, &mut budget)` を呼ぶと、表から証明全体を `ProofTree` として取り出せる。攻め方の手番では攻め手 1 つ、受け方の手番では試す価値のある受けすべてを持つ木になる。
  - 受け方の石を 1 つ足した局面で `proves(&mut state, &tree, &mut budget)` を呼ぶと、同じ証明が成り立つかをノードごとに確かめる。探索し直すより 100 分の 1 程度で済む。
  - `tree.zone()` の外の石なら、それも要らない。証明はそのまま成り立つ。
  - zone の外の手と、`proves` が通る手は追い詰めを止めない。探索し直すのは残りの手だけである（[06 §6](06-solver-vct.ja.md#section-6)）。
- **この攻め手から始まる詰みはあるか。** 詰み手順をたどる呼び出し側は、攻め方が別の手を打ったとき、その手でまだ勝てるかを問う。`solve_attack(mode, &board, attacker, attack, limits, options)`（と `solve_attack_with_budget`）は、初手が `attack` の詰みについて `solve_path` と同じように答える。手順は `attack` から始まり、`limit` はそれも数える。
  - 石のある点、黒の禁手、受け方に五を許す手は `Disproven`。五を作る手はその場で `Proven`。
  - それ以外は `attack` の後に受け方の手番で読む。VCT のモードは `VCTState::defending` を `VCTSolver::search` で読み（`VCTAUTO` は `solve_auto` のラウンドで）、`VCFDFS` は `attack` が作るべき四の止めと、その後の VCF を読む。
  - `options` が `attack` 自体を落とすことはない。
- **勝てる初手はどれか。** `solve` は勝てる攻め手を 1 つ見つけたところで止まる。`VCTSolver::solve_attacks(&mut state, nodes_each)` は、root の攻め手をそれぞれ `nodes_each` ノードまで、答えが出るまで読み、探索の順で返す。`Some(true)` は証明、`Some(false)` は反証（禁手も含む）、`None` は予算切れ。読みはソルバーの表を共有する。root に攻め手が要らない局面（四追いがあり、攻め手を作る前に root が証明される、受け方が五を作っている、limit が 0）では空になる。
- **打ち切った探索は何を知っているか。** どの探索の後でも、`VCTSolver::root_report()` は、決着したかどうかにかかわらず、root の証明数・反証数と、root の各手の状態（`Unexpanded`、`Open { pn, dn }`、`Proven`、`Disproven`、`Forbidden`）とその下で使ったノード数を返す（`RootReport` の `status()`、`nodes()`、`moves()`、`get(p)`。各 `RootMove` は `point()`、`status()`、`nodes()`）。読むのに費用はかからない。df-pn では、探索が兄弟の証明数をそろえるので、手を見分けるのは証明数より反証数とノード数である。受け方の側は、`VCTState::defending(&board, attacker, limit, threat_limit)`（受け方の手番。`limit` は受けの後の攻め手数）で root を作り、`VCTSolver::search` を呼ぶ。手は受けの候補になる（[06 §5](06-solver-vct.ja.md#section-5)「root の報告」）。
- **この手は追い手か。** 相手がパスしたら、その手を打った側に四追いがあるかを問う。`VCFState::from_board(&board, player, limit)` は直前に誰が打ったかによらず `player` の手番にするので、それに `DFSSolver::new().prove(..)` を呼ぶ。`test_threat_after_pass` が 1 手ずつ確認している。

<a id="section-5"></a>

## 5. `Mate` と `End`

```rust
pub struct Mate { pub end: End, pub path: Vec<Point> }
pub enum End { Fours(Point, Point), Forbidden(Point), Five, NoDefence }   // non_exhaustive
```

- `path`: 攻め方から始まり、攻めと受けが交互に並ぶ。
- `Mate::n_moves()` は長さ、`n_attacks()` は攻め手数を返す。
- `end`: 最後の手の後、受け方がなぜ負けているか。

| `End` | 受け方の状況 | 誰に起きるか |
| --- | --- | --- |
| `Fours(p1, p2)` | 勝ち点の異なる四が 2 つ（`p1`、`p2`）。1 手では止まらない。棒四（`Grid` は眼の異なる 2 つの `Four` として返す）または四四。 | どちらも。ただし攻め方が黒なら棒四だけ。四四は黒の禁手なので打たれない。 |
| `Forbidden(p)` | 四が 1 つで、唯一の止め `p` が禁手。 | 黒のみ。 |
| `Five` | なし。手順の最後の手が攻め方の五。攻め方にすでに四があった（[§6](#section-6)）か、`solve_attack` に渡した攻め手が五を作る。 | どちらも。 |
| `NoDefence` | 攻め方の脅威に対する合法な受けがない。止める手がすべて禁手（[06 §6](06-solver-vct.ja.md#section-6)）。 | 黒のみ。 |

<a id="section-6"></a>

## 6. 探索前の検査: `trivial_result`

`solve`、`prove`、`Solver::solve`、`Solver::prove` は、探索が扱わない局面に探索せず答える。1 回だけの呼び出しでは、予約モードはその前に盤面によらず `Unknown` を返す。

| 局面 | 結果 |
| --- | --- |
| どちらかにすでに `Five` がある | `Disproven` |
| 黒にすでに `Overlined` がある | `Disproven` |
| 攻め方にすでに `Four` がある | `Proven(Mate { end: Five, path: [p] })`。`p` で五になる。 |

検査は `mate::trivial_result(board, attacker)` としても公開している。要るのは、`VCTSolver::search` を自分で呼ぶ場合だけ。

<a id="section-7"></a>

## 7. チートシート

| したいこと | 使うもの |
| --- | --- |
| 1 回だけ問う | `solve` |
| 詰みの有無（と初手）だけを問う | `prove`、`Solver::prove` |
| 人が読む手順を得る(最短、無駄な四なし) | `PathOptions` を付けた `solve_path` |
| 探索のコストを知る | `solve_with_stats`、`prove_with_stats`。`SolveStats::nodes` と `memo_len` |
| 四追いだけ探す | `SolveMode::VCFDFS` |
| 追い詰めを探す | `SolveMode::VCTDFPNS`。追い手の範囲は `threat_limit` |
| ノード予算だけで追い詰めを探す | `SolveMode::VCTAUTO`、`VCTSolver::solve_auto`、`wasm::solve_vct_auto` |
| 長すぎる探索を止める | `SolveLimits::with_max_nodes`。`Unknown` は「不明」であって「安全」ではない |
| 多くの問いを安く投げる | `DFPNSVCTSolver` を保持し、問いごとに新しい `VCTState` を渡し、`NodeBudget` は 1 つを共有する |
| 両方の色について問う | 同じソルバーでよい。攻め方はキーに入っている |
| 受けの候補を知る | `VCTState::threat_defences(&mate)` |
| 勝てる初手をすべて知る | `VCTSolver::solve_attacks` |
| 指定の攻め手から始まる詰みを得る | `solve_attack`, `solve_attack_with_budget` |
| root の各手の pn・dn・ノード数を、決着の有無にかかわらず読む | 探索の後に `VCTSolver::root_report` |
| 同じことを受けの各手について読む | `VCTState::defending`、`VCTSolver::search`、`root_report` |
| どの手が追い詰めを止めるかを 1 手ずつ知る | 解いた直後に `VCTSolver::proof_tree`、手ごとに `ProofTree::zone` と `VCTSolver::proves` |
| 直前の手が追い手か知る | その手を打った側の手番で `VCFState::from_board` を作り、`DFSSolver::prove` を呼ぶ |
| JS から答えを読む | `wasm::solve` は `Solution` を返す。`verdict` と、`u8` の点コード（[02 §1](02-board-implementation.ja.md#section-1)）の `path`。`decode_x` / `decode_y` で読む（点でないコードには `undefined`） |
| モードを追加する | `SolveMode` と、その `TryFrom<u8>`、`FromStr`、`ask` の `match`（`solve.rs`、`attack.rs`） |
