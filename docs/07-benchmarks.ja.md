# ソルバーのベンチマーク

## 目的別の入口

- 普段の確認: `cargo bench --bench solvers -- --tag quick`
- 変更前後を比べる: [§3](#section-3)
- 局面を追加する: [§4](#section-4)
- 各列の読み方: [§1](#section-1)
- オプション一覧: [§2](#section-2)

このページでは、ソルバーの変更によって探索が速くなったかを確かめる方法を説明する。

- ベンチマークは、局面の集合 `benches/cases/*.txt` と、それを解くランナー `benches/solvers.rs` からなる。
- ランナーは各局面を解いて答えを検証し、探索コストを報告する。

前提: [03](03-solver-api.ja.md)（`solve_with_stats`、`SolveLimits`、`SolveResult`）。

```
benches/
├── solvers.rs              the runner (`harness = false`)                (§2)
└── cases/*.txt             one position per file                         (§4)
scripts/bench-compare.sh    the runner on a git ref and on the working tree (§3)
examples/verify_path.rs     checks that a case's path is a mate             (§4.2)
```

<a id="section-1"></a>

## 1. 何を測るか

| 列 | 内容 | 決定的か |
| --- | --- | --- |
| `nodes` | 訪れたノード数。`SolveStats::nodes` で、`NodeBudget` と同じ数え方（[03 §3](03-solver-api.ja.md#section-3)）。内部の四追い探索も含む。 | はい |
| `memo` | 探索後にソルバーのメモに残るエントリ数。`SolveStats::memo_len`。探索に必要だったメモリの目安。 | はい |
| `time` | `solve_with_stats` の実時間。`--runs` 回の中央値。 | いいえ |

変更の比較にはノード数を使う。

- ノード数はマシンにも負荷にもよらない。差があればコードの変更によるもので、マシンをまたいでも CI でも比べられる。
- 測るのは探索の量であり、1 ノードのコストではない。
  - 1 ノードを安くする変更（ビット演算の工夫、アロケーションの削減、手の生成の高速化）では、ノード数は変わらず、時間にだけ表れる。
- 時間は、同じマシンで続けて走らせたもの同士でしか比べられない。

ランナーは、同じケースを何回走らせても判定と数値が同じことを確かめる。違えば、そのケースを失敗として報告する。

<a id="section-2"></a>

## 2. 実行方法

```sh
cargo bench --bench solvers -- [OPTIONS] [NAME_FILTER...]
```

`cargo bench` は release プロファイルでビルドする。`--` の後の引数はランナーに渡る。

| オプション | 効果 |
| --- | --- |
| `NAME_FILTER...` | 名前にこのいずれかを含むケースだけ。 |
| `--tag TAG` | `TAG` の付いたケースだけ。複数指定でき、すべてを持つケースが選ばれる。 |
| `--skip-tag TAG` | `TAG` の付いたケースを除く。複数指定できる。 |
| `--all` | `heavy` の付いたケースも走らせる。これか `--tag heavy` がなければ、`heavy` は除かれる。 |
| `--mode MODE` | 各ケースを自身のモードではなく `MODE`（`vcf`、`vct`、`vct_pns`、`vct_dfpns`、`vct_auto`）で解く。判定は検査するが、手順は検査しない。追い詰めのモードごとに報告する詰み手順が違いうるため（[03 §2](03-solver-api.ja.md#section-2)）。 |
| `--runs N` | 各ケースを `N` 回計測し、中央値を報告する。既定は 3。 |
| `--save PATH` | 結果を TSV で書き出す。 |
| `--baseline PATH` | `--save` で書いたファイルと比べる。各行にノード数・メモのエントリ数・時間の増減が付き、最後に合計が出る。 |
| `--cases DIR` | `benches/cases` の代わりに `DIR` からケースを読む。 |

答えが異なるケースは、期待値と実際の結果を添えて `FAILED` と表示され、ランナーは 0 以外の終了コードで終了する。つまりベンチマークは、`cargo test` で実行するには重すぎる局面のテストも兼ねている。

よく使う形は次のとおり。

```sh
cargo bench --bench solvers -- --tag quick          # 数秒
cargo bench --bench solvers                         # heavy 以外すべて。数分
cargo bench --bench solvers -- --tag vct --tag disproven
cargo bench --bench solvers -- --mode vct_pns --tag vct   # 同じ局面を PNS で
```

<a id="section-3"></a>

## 3. 2 つの版を比べる

```sh
scripts/bench-compare.sh main                   # 作業ツリーと main を比べる
scripts/bench-compare.sh HEAD~1 --tag vct       # ランナーのオプションはそのまま渡る
```

スクリプトは次のことを行う。

1. ref を一時的な `git worktree` に展開し、その `benches/` を作業ツリーのものに置き換える。
2. そこで `--save` 付きでベンチマークを走らせる。
3. 作業ツリーで `--baseline` 付きで走らせる。

補足は次のとおり。

- 両側で同じランナーと同じケースを使うので、違いはソルバーだけになる。
- ref は `target/bench-base` でビルドする。次回の比較で最初からビルドし直さずに済むよう、その成果物は残す。
- ref には `solve_with_stats` が必要。

手で同じことをするなら、次のとおり。

```sh
git stash
cargo bench --bench solvers -- --save base.tsv
git stash pop
cargo bench --bench solvers -- --baseline base.tsv
```

### GitHub での自動実行

GitHub では **Bench** ワークフロー（`.github/workflows/bench.yml`）が、プルリクエストごとにこれを行う。

- 既定の集合を `--runs 1` で、PR のベースに対して `scripts/bench-compare.sh` で比べ、表をジョブのサマリーに載せる。
- `main` へのプッシュや、ベンチマークが入る前のベースに対しては、比較せずにベンチマークだけ走らせる。
- CI とは別で、必須チェックでもない。そのため、実行中でも失敗してもマージを妨げない。ただし、ケースの答えが違えば失敗し、赤く表示される。
- 時間は共有ランナーでの値なので目安。ノード数は正確。

ソルバーを変更する PR には、比較結果を説明に貼ること。

- アルゴリズムの変更なら、レビューで見るのはノード数の列。
- 定数倍の最適化なら、時間の列を見る。ノード数は `=` のまま、時間が減っているはず。
- 時間を狙っていない PR で、ノード数が `=` なのに時間が目立って変わったら、比較をやり直してから判断する。

<a id="section-4"></a>

## 4. ケース

1 ファイルに 1 局面を書く。ファイル名から `.txt` を除いたものがケース名になる。

```
# Anything after `#` on a line of its own is a comment.
mode: vct_dfpns
attacker: o
limit: 4
threat_limit: 1
tags: vct proven quick
expect: F10,G9,I10,G10,H11,H12,G12
board:
. . . . . . . . . . . . . . .
. . . . . . . . x . . . . . .
...
```

キーは次のとおり。

| キー | 必須 | 意味 |
| --- | --- | --- |
| `mode` | はい | `SolveMode` の CLI 名（[03 §2](03-solver-api.ja.md#section-2)）。ソルバーが知らないモードのケースは、失敗ではなく `SKIPPED` と表示する。これは `bench-compare.sh` が、新しいケースを古い ref でも走らせられるようにするため。 |
| `attacker` | はい | `o`（黒）か `x`（白）。 |
| `limit` | はい | `SolveLimits::limit`。 |
| `threat_limit` | いいえ | `SolveLimits::with_threat_limit`。既定は 0。 |
| `max_nodes` | いいえ | `SolveLimits::with_max_nodes`。既定は無制限。 |
| `tags` | いいえ | 空白区切りのタグ（下記）。 |
| `expect` | はい | カンマ区切りの詰み手順。または `proven`（手順は問わない）、`disproven`、`aborted`。 |
| `board` | はい | 最後のキー。次の行からテストと同じ形式（`o` = 黒、`x` = 白、最上段が 15 行目）で盤面を書くか、同じ行に着手列（`H8,I9,...`）を書く。 |

使っているタグは次のとおり。

| タグ | 意味 |
| --- | --- |
| `vcf` / `vct` | どちらの探索を試すケースか。 |
| `proven` / `disproven` | 期待する判定。詰みなしの証明は、詰みの証明と同じくらい重要である。エンジンが問う局面の多くには詰みがなく、詰みなしを示すには木全体を探索する必要がある。 |
| `quick` | 1 秒よりずっと短い。変更のたびに走らせる集合。 |
| `slow` | 数秒から数十秒。 |
| `heavy` | 既定の集合には重すぎるもの。1 分以上、または `game` のケースでは 3 秒以上。指定しない限り除かれる。 |
| `game` | 実戦の棋譜から取った局面（[§4.1](#section-4-1)）。 |
| `auto` | モード `vct_auto`。ノード予算だけで解く（[06 §5](06-solver-vct.ja.md#section-5)）。`limit` は必須だが無視される。 |

### ケースの追加

- 変更の対象となった局面、ユーザーが遅いと感じた局面、リグレッションはここに追加する。適切なベンチマーク集合で実行されるよう、タグも付ける。
- `expect` の手順は、ソルバーがどの詰み手順を見つけるかまで固定する。検査として役立つが、手の並べ替えを変えると、正当に別の手順が見つかることがある。
  - そのときは、新しい手順が詰みであることを `examples/verify_path.rs`（[§4.2](#section-4-2)）で確かめてファイルを更新し、PR にその旨を書く。
- 出典の分かる局面を使い、出典（詰め連珠の作者と番号、リンクなど）をコメントに書く。
- `quick` は速く保つ。既定の集合（`heavy` 以外すべて）は、Bench ワークフローがプルリクエストごとに走らせるので、数分に収める。

<a id="section-4-1"></a>

### 4.1 実戦の局面（`vct_game_*`）

上の詰め連珠は、難しい詰みが 1 つあるように作られた局面である。`game` のケースは、実戦に現れた局面である。

- **出どころ。** Rapfi（classical）と開発中のエンジン quintet-ai の約 2,400 局から取った、追い詰めの 100 局面。
- **選び方。**
  - 五で終わった対局は、詰みで終わっている。
  - 各局を終局から 2 手ずつ、勝った側の手番の局面について遡った。
  - 四追いがある局面は飛ばした。それ以外は、1 つの df-pn ソルバーを使い回して limit 1, 2, 3, ... と問い、最短の追い詰めの limit `L` を求めた（`threat_limit` 2）。
  - limit 20 以内に追い詰めがない局面で、遡るのをやめた。
- **名前。** `vct_game_{black|white}_lLL_N` は、最短の limit `LL` で詰み。`..._short` は同じ局面を `LL - 1` で問うもので、詰みなし。2 つで、詰みの長さを両側から挟んでいる。
- **散らばり。** 1 色 50 問。
  - 詰みが 30 問。limit の帯 3–4、5–6、7–8、9–10、11–12、13 以上に、5、6、7、6、3、3 問ずつ。各帯の中は、df-pn のノード数で易しいものから難しいものまで散らした。
  - うち 20 問には `_short` の対がある。
  - 1 つの帯の詰みのケースは、別々の対局から取った（2 つの帯に 1 問ずつ出した対局が 4 局ある）。
  - 最長は limit 17（黒）と 18（白）。
- **検査。** どの判定も `vct_dfpns` と `vct_pns` で改めて解いて得られ、`vct` とも食い違わない（`vct` は 29 問で 2,000 万ノードの予算を使い切った）。`LL` で詰み、`LL - 1` で詰みなしなので、`LL` が最短の limit である。
- **コスト。** 100 問を 1 回解くと、Apple M1 で約 140 秒。3 秒以上の 14 問に `heavy` を付けたので、既定の集合に入るのは約 40 秒。全部を走らせるには `--tag game --all`。
- 各ファイルのコメントに、対局者と局面までの手順を書いた。

<a id="section-4-2"></a>

### 4.2 手順が詰みかを確かめる（`verify_path`）

```sh
cargo run --release --example verify_path -- benches/cases/vct_black.txt
cargo run --release --example verify_path -- benches/cases/vct_black.txt F10,G9,I10,G10,H11,H12,G12
cargo run --release --example verify_path -- benches/cases/*.txt
```

- 入力: ケースファイル 1 つと、`expect` の代わりに確かめる手順。またはケースファイルを複数。`expect` が手順でないケースは飛ばす。
- 出力: `ok` と要した手間、または `FAIL` と、受けきれた最初の防手とそこまでの手順。失敗があれば終了コードは 1。
- 追い詰めソルバーの防手生成（`threat_defences`）は信用しない。受け方の手番では、受け方が打てる空点をすべて試す。

| 防手 | 判定 |
| --- | --- |
| 受け方が五を作る | 検査は失敗。 |
| 攻め方に五が残る | その場で負け。 |
| 手順の次の手 | 手順に沿って続ける。 |
| それ以外 | 残りの limit 内での勝ちが要る。四追い（`VCFDFS`）、なければ追い詰め（`VCTDFPNS`、ケースの `threat_limit`）。ソルバーの手順も同じように確かめる。 |

- 五を作らずに終わる手順（四々、禁点の四）も同じように最後まで確かめる。
- `limit` は五の前の攻め方の手数を数える。`vct_auto` のケースには上限がない（`AUTO_LIMIT`）。手順から外れた防手には、`vct_auto` 自身で、1 回あたり 1M ノードまで追い詰めを探す。
- `vcf` モードでは、攻め手はすべて四でなければならず、四追いだけを探す。
- 一度証明した局面は確かめ直さない。メモは Zobrist ハッシュと limit をキーにする。
- 手間: `heavy` 以外のケースはすべて通り、ほとんどは 1 秒以内に終わる。最も遅いのは `vct_game_white_l14_1`（2.4M ノード、40 万回の探索で 18 秒）と `vct_game_white_l11_1`（104k ノードで 11 秒）。手順のある `heavy` のケースも、それぞれ 50 秒以内に通る。ただし `vct_auto_long` は例外で、手順外の `K8,H11` が `vct_auto` の 1M ノードでは足りない。その手順は、limit 15、`threat_limit` 2 の `vct_dfpns` のケースとしてなら通る。
- テスト（`cargo test --release --example verify_path`。`cargo test` でも走る）は、期待される手順が通り、壊した手順が失敗することを確かめる。

<a id="section-5"></a>

## 5. チートシート

| したいこと | 使うもの |
| --- | --- |
| 1 回の探索のノード数をコードで知る | `solve_with_stats`（[03 §2](03-solver-api.ja.md#section-2)） |
| 普段の集合を走らせる | `cargo bench --bench solvers` |
| 変更をすばやく確かめる | `cargo bench --bench solvers -- --tag quick` |
| `main` と比べる | `scripts/bench-compare.sh main` |
| 同じ局面で追い詰めの 2 つのモードを比べる | `--mode vct_pns --tag vct` と `--mode vct_dfpns --tag vct` |
| 結果を残して後で比べる | `--save PATH`、後で `--baseline PATH` |
| 実戦の局面を走らせる | `cargo bench --bench solvers -- --tag game --all`（[§4.1](#section-4-1)） |
| 局面を追加する | `benches/cases/NAME.txt` を新しく作る（[§4](#section-4)） |
| 新しい `expect` の手順が詰みか確かめる | `cargo run --release --example verify_path -- CASE.txt`（[§4.2](#section-4-2)） |
