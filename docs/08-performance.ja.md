# 性能の記録

## このページの読み方

- 全体の改善は [要約](#section-1)。
- 次の調整候補は [§6](#section-6)。
- 変更ごとの効果は [§2](#section-2)。
- 採用しなかった案は [§5](#section-5)。
- 詳細な調整実験は [§8](#section-8)。

測定値は、記載した時点のものである。

このページでは、ソルバーがどれだけ速くなったか、効果があった変更は何か、今後の課題は何かを記録する。

- 対象: [#149](https://github.com/renju-note/quintet/pull/149)（2026-09-23）から [#170](https://github.com/renju-note/quintet/pull/170)（2026-09-28）までの変更を、2024 年版と比較する。
- 次にソルバーを調整する人のために、何を試したか、今どこに時間がかかっているかを残す。

前提: [07](07-benchmarks.ja.md)（ベンチマーク、ノード数と時間）、[06](06-solver-vct.ja.md)（追い詰め探索）。

<a id="section-1"></a>

## 1. 要約

`benches/cases/` の全 121 ケース（`--all`）を、4 時点で測った。

| 時点 | コミット | 時間、全件 | VCT 既定（99） | VCT `heavy`（16） | ノード数、全件 |
| --- | --- | --- | --- | --- | --- |
| 2024-03、[#120](https://github.com/renju-note/quintet/pull/120) | `d8bdf3c` | 498.3 s | 106.4 s | 391.9 s | — |
| 2026-09-23、[#149](https://github.com/renju-note/quintet/pull/149) | `bef47e5` | 433.5 s | 90.4 s | 343.1 s | 309.4M |
| 2026-09-27、[#165](https://github.com/renju-note/quintet/pull/165) | `a34e0c8` | 82.6 s | 24.1 s | 58.4 s | 137.3M |
| 2026-09-28、[#169](https://github.com/renju-note/quintet/pull/169) | `f73f4c5` | 49.6 s | 16.4 s | 33.2 s | 92.3M |

結果の要点は次のとおり。

- 時間: 全体で 2024 年の 10.0 倍速い。既定の集合で 6.5 倍、`heavy` で 11.8 倍。
- ケースごと: 幾何平均で 6.5 倍、中央値で 8.1 倍（2024 年に 1 ms 以上かかった 95 ケース）。
- VCF の 6 ケース: 合計 1.25 ms → 0.36 ms。
- どのケースも 4 時点で判定が同じで、タイムアウトしたものはない。
- [#120](https://github.com/renju-note/quintet/pull/120) には `solve_with_stats` がないので、ノード数は数えられない。

測り方は次のとおり。

- 1 台の Apple Silicon の Mac で、1 ケース 1 プロセス。時点を 1 つずつ順に測った。負荷平均は約 2。
- 既定の集合は 3 回の中央値、`heavy` は 1 回。
- 時間はこの表の中でだけ比べられる。ノード数はどのマシンでも同じ。

改善幅が大きかったケースは次のとおり。

| ケース | 2024 | 今 | 倍率 |
| --- | --- | --- | --- |
| `vct_unstable` | 164.3 s | 11.0 s | 15× |
| `vct_black_long_short` | 31.8 s | 2.8 s | 11× |
| `vct_game_black_l09_3` | 16.0 s | 0.8 s | 20× |
| `vct_small_but_long` | 23.4 s | 6.4 s | 3.6×（最小） |

<a id="section-2"></a>

## 2. 何が効いたか

[#149](https://github.com/renju-note/quintet/pull/149) から [#170](https://github.com/renju-note/quintet/pull/170) までの各マージコミットを、今の `benches/` で走らせた（[§7](#section-7)）。[#159](https://github.com/renju-note/quintet/pull/159) はケースを足しただけである。

### 探索の変更（ノード数、全 121 ケース）

| PR | 内容 | ノード数、全件 | 既定の集合 | `heavy` | 詳細 |
| --- | --- | --- | --- | --- | --- |
| [#160](https://github.com/renju-note/quintet/pull/160) | 追い詰めの候補を、手が作る形で並べる | 309.4M → 285.6M（−8%） | −16% | −6% | [06 §8](06-solver-vct.ja.md#section-8) |
| [#161](https://github.com/renju-note/quintet/pull/161) | 追い手になりえない攻め手を除く（VCF のゾーン） | → 221.2M（−23%） | −32% | −20% | [06 §3](06-solver-vct.ja.md#section-3) |
| [#162](https://github.com/renju-note/quintet/pull/162) | 四と三の証明数の見積もりを下げる | → 137.4M（−38%） | +6% | −47% | [06 §5](06-solver-vct.ja.md#section-5) |
| [#163](https://github.com/renju-note/quintet/pull/163) | `ShapeMap` が `PotentialField` に代わる | → 137.0M（−0.3%） | −1% | 0% | [06 §8](06-solver-vct.ja.md#section-8) |
| [#165](https://github.com/renju-note/quintet/pull/165) | 禁手判定を減らす | → 137.3M（+0.2%） | 0% | +0.3% | [06 §5](06-solver-vct.ja.md#section-5) |
| [#167](https://github.com/renju-note/quintet/pull/167) | df-pn の閾値に 1 + ε | → 99.4M（−28%） | −19% | −31% | [06 §5](06-solver-vct.ja.md#section-5) |
| [#168](https://github.com/renju-note/quintet/pull/168) | 候補手キャッシュを 65536 件に | → 92.3M（−7%） | −2% | −9% | [06 §3](06-solver-vct.ja.md#section-3) |

補足は次のとおり。

- ほかの PR では、どのケースのノード数も変わらない。
- [#162](https://github.com/renju-note/quintet/pull/162) の既定の集合での +6% は、`vct_small_but_long`（5.8M → 16.7M）によるもの。残りは 26% 減った。`vct_unstable` は 109.5M → 41.6M。
- [#165](https://github.com/renju-note/quintet/pull/165) はノード数を少し変える。禁手の攻め手は、初めて探索するときに見つかるので、それまでは親の数値に数えられる。

### 時間（全 PR）

既定の集合 105 ケースを、各 1 回、1 台のクラウドのマシンで、コミットを 1 つずつ順に測った。

| PR | 内容 | 時間 | 変化 |
| --- | --- | --- | --- |
| [#149](https://github.com/renju-note/quintet/pull/149) | （起点） | 188.7 s | |
| [#151](https://github.com/renju-note/quintet/pull/151) | ドキュメントとケースファイル | 184.4 s | −2% |
| [#152](https://github.com/renju-note/quintet/pull/152) | 子のキーを XOR で、恒等ハッシュ、ポテンシャルの遅延更新 | 124.7 s | −32% |
| [#153](https://github.com/renju-note/quintet/pull/153) | VCF の手の生成のために剣をキャッシュ | 118.3 s | −5% |
| [#154](https://github.com/renju-note/quintet/pull/154) | 改名 | 115.0 s | −3% |
| [#155](https://github.com/renju-note/quintet/pull/155) | `SwordMap` をソルバーの状態へ移す | 112.2 s | −2% |
| [#156](https://github.com/renju-note/quintet/pull/156) | `Segment` と、その上に作った `Line` | 107.6 s | −4% |
| [#157](https://github.com/renju-note/quintet/pull/157) | 改名 | 109.1 s | +1% |
| [#158](https://github.com/renju-note/quintet/pull/158) | `Bits` イテレータ、禁手のビット演算 | 100.3 s | −8% |
| [#160](https://github.com/renju-note/quintet/pull/160) | 形で並べる | 94.0 s | −6% |
| [#161](https://github.com/renju-note/quintet/pull/161) | 追い手でない手を除く | 68.8 s | −27% |
| [#162](https://github.com/renju-note/quintet/pull/162) | 証明数の見積もり | 69.5 s | +1% |
| [#163](https://github.com/renju-note/quintet/pull/163) | `ShapeMap` が `PotentialField` に代わる | 54.5 s | −22% |
| [#164](https://github.com/renju-note/quintet/pull/164) | リファクタリング | 53.5 s | −2% |
| [#165](https://github.com/renju-note/quintet/pull/165) | 禁手判定を減らす | 45.8 s | −14% |
| [#166](https://github.com/renju-note/quintet/pull/166) | 子の数値を一度だけ読む | 43.7 s | −5% |
| [#167](https://github.com/renju-note/quintet/pull/167) | 1 + ε | 36.2 s | −17% |
| [#168](https://github.com/renju-note/quintet/pull/168) | 候補手キャッシュを大きく | 35.8 s | −1% |
| [#169](https://github.com/renju-note/quintet/pull/169) | 4 つの定数倍の改善 | 33.4 s | −7% |
| [#170](https://github.com/renju-note/quintet/pull/170) | 改名 | 33.4 s | 0% |

補足は次のとおり。

- 改名（[#154](https://github.com/renju-note/quintet/pull/154)、[#157](https://github.com/renju-note/quintet/pull/157)、[#170](https://github.com/renju-note/quintet/pull/170)）の変化が、ノイズの幅を示している。約 ±3%。
- [#163](https://github.com/renju-note/quintet/pull/163) は、ノード数よりずっと多く時間を減らした。`PotentialField` を盤面に合わせ続けるのに、探索の時間の約 5 分の 1 がかかっていた（[06 §8](06-solver-vct.ja.md#section-8)）。
- 既定の集合はほとんどが小さいケースなので、大きいケースを狙った変更は、ここではあまり表れない。[#168](https://github.com/renju-note/quintet/pull/168) は、ここで −1%（ノード数 −2%）、`heavy` ではノード数 −9%。
- このマシンでは、2024 年版は同じ集合に 190.4 s かかる。今の 5.7 倍（[§1](#section-1) の Mac では 6.5 倍）。

### まとめ

- 探索（ノード数）
  - 追い手になりえない攻め手を除く（[#161](https://github.com/renju-note/quintet/pull/161)）。
  - 形による並べ替えと見積もり（[#160](https://github.com/renju-note/quintet/pull/160)、[#162](https://github.com/renju-note/quintet/pull/162)）。
  - 1 + ε の閾値（[#167](https://github.com/renju-note/quintet/pull/167)）。
  - 大きな候補手キャッシュ（[#168](https://github.com/renju-note/quintet/pull/168)）。
- 1 ノードのコスト（ノード数が同じで、時間だけ変わるもの）
  - 子のキーを XOR で（[#152](https://github.com/renju-note/quintet/pull/152)）。
  - ビット演算（[#156](https://github.com/renju-note/quintet/pull/156)、[#158](https://github.com/renju-note/quintet/pull/158)）。
  - `PotentialField` をやめる（[#163](https://github.com/renju-note/quintet/pull/163)）。
  - 禁手判定を減らす（[#165](https://github.com/renju-note/quintet/pull/165)）。
  - それより小さいもの（[#153](https://github.com/renju-note/quintet/pull/153)、[#166](https://github.com/renju-note/quintet/pull/166)、[#169](https://github.com/renju-note/quintet/pull/169)）。

<a id="section-3"></a>

## 3. 遅くなったケース

2024 年より遅いケースが 8 つある。どれも 70 ms 未満の小さいケースだ（[§2](#section-2) のクラウドのマシンで既定の集合、3 回の中央値）。

| ケース | 2024 | 今 | ノード数 [#149](https://github.com/renju-note/quintet/pull/149) → 今 |
| --- | --- | --- | --- |
| `vct_game_black_l04_1` | 0.7 ms | 1.3 ms | 189 → 1,056 |
| `vct_game_black_l05_2` | 1.5 ms | 7.7 ms | 633 → 6,932 |
| `vct_game_black_l10_1` | 23 ms | 63 ms | 8,711 → 54,123 |
| `vct_game_white_l04_2` | 0.9 ms | 1.1 ms | 230 → 851 |
| `vct_game_white_l05_1` | 1.5 ms | 1.9 ms | 266 → 1,703 |
| `vct_game_white_l06_1` | 1.3 ms | 2.1 ms | 548 → 1,990 |
| `vct_game_white_l06_2` | 14 ms | 28 ms | 6,105 → 25,089 |
| `vct_game_white_l10_1` | 7.4 ms | 18 ms | 4,012 → 19,643 |

- 1 ノードのコストは下がったが、ノード数が 4〜11 倍に増えた。
- 8 つとも、[#162](https://github.com/renju-note/quintet/pull/162) で 1.7〜9 倍に増えた。その見積もりは、探索に四と三を先に追わせる。これらの局面では、それが遠回りになる。
- ほかの PR による変化は、それより小さい。ただし `vct_game_white_l10_1` は、[#160](https://github.com/renju-note/quintet/pull/160) で 2.3 倍になった。
- 合わせても、2024 年より 0.1 s 未満の増加で、同じ集合で 150 s 以上減ったのに比べれば小さい。
- §1 の Mac では 9 つだった。1〜2 ms のケースは、ノイズで入ったり出たりする。

<a id="section-4"></a>

## 4. 今どこに時間がかかっているか

[#169](https://github.com/renju-note/quintet/pull/169) の直前の `main` で、ベンチマーク全体をプロファイルした結果は次のとおり。

| 部分 | 割合 |
| --- | --- |
| 内部の四追い探索（`NestedVCF` から呼ぶ `DFSSolver`） | 約 55% |
| `check_event` | 約 16% |
| `SwordMap::sync` | 約 11% |
| `ShapeMap::sync` | 約 10% |
| メモリの確保と解放 | 約 5〜10% |

（各部分は重なる。内部の四追い探索も `check_event` と `SwordMap::sync` を呼ぶため。）

- その後 [#169](https://github.com/renju-note/quintet/pull/169) では、全体に占める次の処理コストを削減した。
  - `check_event` から約 5%。
  - `ShapeMap::sync` から約 4%。
  - 確保から 5〜6%（展開ごとの子の `Vec` と、内部の探索ごとに複製していた着手履歴）。
- 内部の四追い探索は、今も半分を超える。その多くは「これは追い手か」（`attacker_vcf.threat`）か、「攻め方に四追いがあるか」に答えている。

<a id="section-5"></a>

## 5. 試して入れなかったもの

| 案 | 結果 | 入れない理由 |
| --- | --- | --- |
| df-pn の閾値で ε = 1/4〜1/2 | `vct_unstable` のノード数 +47%（1/4）、+41%（1/2） | 既定の集合ではよいが、長いケースで不安定。1/8 は両方でよい（[06 §5](06-solver-vct.ja.md#section-5)）。 |
| `SwordMap` を攻め方の分だけ同期 | 時間 −0.6% | ノイズの範囲。 |
| 最有望の攻め手を必ず 1 回展開（[#108](https://github.com/renju-note/quintet/pull/108)） | `vct_unstable` は 345 倍安く、既定の集合は 39% 高い | 局面による差が大きすぎる（[06 §5](06-solver-vct.ja.md#section-5)、issue [#148](https://github.com/renju-note/quintet/issues/148)）。 |
| 候補手キャッシュを 65536 件より大きく | 262144 件: ノード数 −8%、100 MB | 4 倍のメモリで得るものが少ない（[06 §3](06-solver-vct.ja.md#section-3)）。 |
| `ShapeMap` を `Shape::at` の表で埋める（空点ごとに 1 回引く） | 探索中の `line_shapes` は命令数 +30%（callgrind）。ランダムな線では 35% 速い | 探索中の石の少ない線では、ビット演算がほとんどの形をすぐに飛ばす。表は `Shape::at` だけが使う（[06 §8](06-solver-vct.ja.md#section-8)）。 |

<a id="section-6"></a>

## 6. 残りの改善候補

- **内部の四追い探索を減らすか、軽くする。** 実行時間の半分以上を占めるため、呼び出しを避ける工夫が最も効果的である。[#161](https://github.com/renju-note/quintet/pull/161) は、追い手でない手についてこれを実現した。
- **`check_event`。** [#169](https://github.com/renju-note/quintet/pull/169) の後も、時間の約 1 割。
- **§3 の小さいケース。** 大きいケースでの [#162](https://github.com/renju-note/quintet/pull/162) の得を保ちつつ、これらでの損をなくす見積もり。
- **`vct_small_but_long`。** 伸びが最も小さい（3.6 倍）。探索が長い四の連続をたどるので、展開の順序が最も効く。
- **静かな攻め手。** 二を作る手から始まらない詰みも見つかるように、攻め手を二を作る点だけでなく四追いの関連領域から生成している（[06 §3](06-solver-vct.ja.md#section-3)、`vct_quiet_attack`）。その分、既定の集合のノード数が 11%、時間が約 35% 増えた。ノードのほぼすべては、追い手でない静かな手の反証にかかる分である。時間は、長くなった候補リストの並べ替え、キャッシュからのコピー、子の選択にもかかる。取り戻す方法として次の 2 つがあるが、どちらも試していない。
  - 1 石違いの四追い行き止まりを引く。行き止まりの関連領域の外の 1 石だけが違う局面も行き止まりなので、静かな手の内部四追い探索が安くなる。
  - まず二を作る手で探し、詰みが見つからないときだけ静かな手を加えて探し直す。詰む局面では追加のコストがない。

<a id="section-7"></a>

## 7. 再現方法

### コミットのノード数（どのマシンでもよい）

1. コミットを `git worktree` に展開し、その `benches/` を今のものに置き換える（`scripts/bench-compare.sh` と同じ。[07 §3](07-benchmarks.ja.md#section-3)）。
2. コピーしたケースで、着手列になっている `expect:` 行をすべて `expect: proven` に変える。古いソルバーは別の詰み手順を見つけうるので、判定だけを検査するため。
3. `cargo bench --bench solvers -- --all --runs 1 --save <commit>.tsv` を走らせる。

### 時間

同じマシンで、ほかに何も走らせずに、コミットを 1 つずつ順に走らせる。[§2](#section-2) の表は、既定の集合を `--runs 1` で測ったもの。

### 2024 年版（[#120](https://github.com/renju-note/quintet/pull/120)）の場合

手間がかかる。

- API は `solve(mode, limit, board, attacker, threat_limit) -> Option<Mate>` で、`solve_with_stats` もノード数もない。
- ケースファイルを読んでこの関数を呼ぶ小さな example を一時的に作り、1 ケース 1 プロセスで時間を測る。

<a id="section-8"></a>

## 8. 調整実験の詳細

以下は、各変更を評価した時点の測定結果である。表ごとに記載した基準版との比較であり、現在の HEAD で測った値ではない。現在のアルゴリズムについては [06](06-solver-vct.ja.md) を参照すること。

<a id="cache-capacity"></a>

### 候補手キャッシュの容量

大きくした理由は次のとおり。

- df-pn は同じノードに何度も戻ってくる。容量 1000 では、攻め方ノードでの参照の 3 分の 1、受け方ノードでの参照の半分以上がミスした。
  - ミスのたびに、内部四追いも含めて手を生成し直す。
- ミスの多くは初めて出会う局面で、これはどんな容量でも防げない。
- 1 エントリの大きさは次のとおり。
  - 攻め手のキャッシュ: 約 280 バイト（エントリ 48、表のスロット 34、約 30 手 × 8 バイト。6 分の 1 は `Terminal` で手を持たない）。
  - 受け手のキャッシュ: 約 110 バイト（約 6 手。半分以上が `Terminal`）。

ベンチマーク（[07](07-benchmarks.ja.md)）の全 121 ケースでの結果は次のとおり。

| 容量 | 2 つとも満杯のとき | ノード数 | 時間 |
| --- | --- | --- | --- |
| 1000 | 0.4 MB | — | — |
| 4096 | 1.6 MB | −5% | −4% |
| 16384 | 6 MB | −3% | −6% |
| **65536** | **25 MB** | **−7%** | **−10%** |
| 262144 | 100 MB | −8% | −10% |
| 1048576 | 400 MB（実際は `vct_unstable` の 220 MB が最大） | −8% | −12% |

- 65536 で満杯になるのは、121 ケース中 18 ケース。どれも 100 万ノードを超え、キャッシュなしでもプロセスが 75 MB〜1 GB を使う。
- キャッシュは空で始まり、埋まるにつれて大きくなる（`candidates_cache`）。小さな探索は、容量の分を払わない。`LruCache::with_hasher` だと、表全体を最初に確保してしまう。
- キャッシュを大きくすると、ノード数だけでなく手順が変わるケースもある。生成器の結果は、内部四追いのメモの中身に左右されうるため（行き止まりは、それを記録した探索の関連領域を返す）。そのため、手を生成し直したノードは、最初と違う手を見ることがある。

<a id="initial-estimates"></a>

### 証明数の初期見積もり

ベンチマーク（[07](07-benchmarks.ja.md)）で、兄弟の数だけの場合と比べて試したことは次のとおり。

- 効果の大半は四の優遇によるもので、唯一の代償もそこから来る。
  - 優遇しない（三だけ半分にする）と、`heavy` のケースが 17% 高くついた。
  - 優遇すると、ほかの重みによらず `vct_small_but_long` が約 3 倍高くつく。`limit` 255 では、探索が四をどこまでも深く追うのを止めるものがないため。
- それ以外の攻め手の見積もりを、兄弟の数より上げる（1.5 倍）のは、追い手になりえない攻め手を除く前は得だったが、除いてからは損になるだけ。
- 証明数はノードをまたいで比べられるので、比だけでなく尺度も効く。すべての見積もりを一律に半分にすると、探索は高くつく。
- 受け手を、それが作る四や三で重み付けしても得にならなかった。

この重みでの結果は次のとおり。

- `heavy` を含む全ケース: ノード数 38% 減。
- `heavy` のケース: 47% 減（`vct_unstable` 109.5M → 41.6M）。
- 既定の集合: `vct_small_but_long`（5.8M → 16.7M）のために合計 6% 増。このケースを除けば 26% 減。

<a id="first-expansion"></a>

### 最初の展開前の閾値検査

閾値は、最初の展開の前にも確かめる。

- 初期値の時点で閾値を超えているノードは、手を生成しただけで戻る。親はそれで自分の数値を知る。
- #108 から #110 まで（2022 年）の `expand_attacks` は、この最初の確認を飛ばし、最有望の攻め手を必ず 1 回展開していた。得になるかは局面によって大きく違う。ベンチマーク（[07](07-benchmarks.ja.md)）では次のとおり。
  - `vct_unstable`: 345 分の 1（119.5M ノード → 346k）。
  - 既定の集合: 39% 増（24.4M → 34.0M）。
  - `vct_black_long_short`: 53% 増（17.4M → 26.7M）。
- そのため、採用していない（issue #148）。

<a id="dfpn-margin"></a>

### df-pn の ε の比較

- ベンチマーク（[07](07-benchmarks.ja.md)）では、`heavy` を含む全ケースが 137.3M ノードから 99.4M（−28%）になった。
  - 既定の集合で −19%、ほかの `heavy` で −27%。
  - `vct_unstable`: 40.2M → 25.4M。
  - 6〜14% 重くなったケースが 3 つあるが、どれも 170k ノード以下。

ほかに試した ε（ノード数の変化）は次のとおり。

| ε | 全ケース | 既定の集合 | `vct_small_but_long` | `vct_unstable` |
| --- | --- | --- | --- | --- |
| 1/16 | −14% | −8% | +5% | −7% |
| 1/8 | −28% | −19% | −14% | −37% |
| 1/6 | −20% | −18% | −9% | −7% |
| 1/4 | −8% | −25% | −25% | +47% |
| 1/3 | −25% | −11% | +11% | −23% |
| 1/2 | −10% | −25% | −22% | +41% |

- 1/4 以上では、この 2 つ以外のケースがもう少し減る（1/8 の約 −26% に対して約 −32%）。
- しかし、この 2 つは大きく振れる。どちらも探索が長い四の連続をたどるケースで、展開の順序が変わるだけで別の手順に入ってしまう。
- 両方でよいのが 1/8 である。

<a id="defender-vcf-depth"></a>

### 受け方の四追いの深さ

`DEFENDER_VCF_DEPTH` は、受け方の内部四追いの深さの上限である（06 §3）。以前は `SolveLimits::defender_vcf_depth`（既定 2）というパラメータだった。これが決めるのは逆襲四追いにどれだけ早く気づくかだけで、結論は変わらない。そこでパラメータを削除し、深さを以前の既定値 2 に固定した。

ベンチマーク（07）で、2 と比べた結果は次のとおり。

| 深さ | 結論の変化 | ノード数（既定の集合） | ノード数（`--all`） |
| --- | --- | --- | --- |
| 0 | なし | +15% | |
| 1 | なし | 幾何平均 −9%、合計 +5% | `vct_unstable` を除くと −9%、含めると +49% |
| **2** | | | |
| 255（上限なし） | なし | +20% | |

- 0 と 255 は既定の集合だけで、手順が変わらなかったケース（93 件と 100 件）について測った。同じケースで、1 は 6% 少なかった。
- 1 では、94 ケースでノード数が減り、12 ケースで増えた。合計を動かしているのは、長い四の連続をたどる 2 ケースである（[df-pn の ε の比較](#dfpn-margin)を参照）。
  - `vct_small_but_long`: 17.5M → 20.4M（+16%）。
  - `vct_unstable`: 31.6M → 70.6M（+124%）。
- どの深さでも、いくつかのケース（11〜18 件）で手順が変わった。新しい手順はすべて、あらゆる受けを試す `examples/verify_path.rs` で詰みと確かめた。
- `vct_unstable` が倍増するため、1 は採らなかった。2 のままなら、ノード数も手順もすべて変わらない。
- 深くすると二重に高くつく。受け方の四追いの探索が重くなるうえ、`transfer_floor`（`DEFENDER_VCF_DEPTH + 1`）より小さい limit では、決着が limit をまたいで効かなくなる（06 §4）。

<a id="weak-dn"></a>

### OR ノードの弱い反証数

OR ノードの dn は子の dn の和だった。いまは `WeakSum`（06 §4）で、子の dn の最大値に、ほかの未決着の子 1 つにつき 1 を足す。weak proof-number search（Ueda ら, 2008）の規則である。

理由: 和は、ある局面をそこへの経路の数だけ数える。`vct_auto_long` では、決着した子が一つもないまま根の dn が `u32::MAX` に達した（子 1 つだけで 2.9 × 10⁹）。

どこに使うか（`vct_long_later`、`vct_dfpns`、limit 10）:

| OR の dn | AND の pn | ノード数 |
| --- | --- | --- |
| 和 | 和 | 6.0M |
| 弱 | 弱 | 30M 以内に証明できず |
| 和 | 弱 | 30M 以内に証明できず |
| **弱** | **和** | 6.3M |

ベンチマーク（07）で、和と比べた結果（手順が変わったケースも数えるため、期待する手順を `proven` に置き換えた）:

| 集合 | ノード数 | 時間 |
| --- | --- | --- |
| `auto` を除く既定の集合（108 ケース） | −35.4% | −39% |
| `vct_auto_long` と `vct_long` を除く `--all`（129 ケース） | −3.9% | −5.7% |
| `vct_auto_long` | 484M → 304M（−37%） | |

- 効果の大半は大きいケースにある: `vct_small_but_long` −63%、`vct_auto_fukumi` −57%、`vct_game_white_l11_2_short` −51%。
- 遅くなったもの: `vct_unstable` 31.6M → 48.5M（+54%）。これが `--all` での効果の大半を打ち消す。ほかに `vct_auto_game_black_l08_2` +48%、`vct_long` 98M → 135M（+37%）。
- 22 ケースで手順が変わった。どれも `examples/verify_path.rs` を通る。
- df-pn の子の閾値もあわせて変えた（06 §5）。教科書の `threshold.dn - node.dn + best_child.dn` では、ほかの子の dn が最大のとき、子が早く戻りすぎる。

<a id="locality"></a>

### 局所性

直前の 2 手から遠い攻め手の見積もりを何倍かにする（06 §5、`localize`）。理由: 攻め方が追い手を打てるが詰みのない領域が盤上に別にあると、その追い手は詰みと同じくらい易しく見え、その受けごとに詰みを証明し直すことになる。

変更前に、別の領域がどれだけ高くつくかを調べた（そのために作った局面）:

- ベンチマークの詰む局面それぞれの空いた隅に、どちらの側にも単独ではVCTのない石の塊を置いた。手順が塊の外のままで長さも変わらない 82 局面を使った。
- 追い手の多い塊（単独の反証に 500 ノード以上、22 局面）では、ノード数が 2.9 倍（幾何平均）、合計で 6.5 倍になった。最も悪いものでは、ノードの 74〜91% が塊の中の攻め手の下にあった。
  - `vct_game_white_l05_1`: 1,703 → 15,632、同じ手順。
  - `vct_game_white_l09_3`: 620k → 2.30M、同じ手順。
- どちらの領域も詰まないときは、和ではなく積に近い。ある局面では、単独で 11k と 93k ノード、合わせて 11.8M ノードだった。

`LOCALITY_DISTANCE`（D、縦横の路数）と `LOCALITY_FACTOR`（K）を試した。既定の集合（113 ケース。幾何平均は 1,000 ノード以上の 86 ケース。期待する手順は結論に置き換え）でのノード数の変化:

| D | K | 合計 | 幾何平均 | 詰む | 詰まない | 悪化したケース |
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

- 合計は、長い四の連続をたどる少数の大きいケース（`vct_small_but_long`、`auto` のケース）で大きく振れる。幾何平均のほうが安定している。
- 効くのは証明である。直前の手の近くの詰みを先に試すからである。反証は少し高くなる。どのみちすべての攻め手を探索する必要があるからである。

`heavy` のケース（18）:

| | ノード数 | 変化 |
| --- | --- | --- |
| 変更前 | 520.4M | |
| K = 8 | 414.5M | −20% |
| K = 64 | 254.2M | −51% |

- K = 8: `vct_long` −41%、`vct_unstable` −21%、`vct_game_black_l07_4` −52%。悪化は `vct_game_white_l11_2_short`（+69%）と、1% のものが 2 つだけ。
- K = 64 は合計では安いが、`vct_unstable` +57%、`vct_black_long_short` +17%。ε（[df-pn の ε の比較](#dfpn-margin)）と同じく、安定するほうを採った: D = 4、K = 8。
- 全ケース（`--all`）: 564.4M → 447.0M ノード（−21%）。結論の変わったケースはない。
- 31 ケースで手順が変わった。どれも `examples/verify_path.rs` を通る。ただし `vct_auto_long_later` は `AUTO_MAX_NODES` を 30M に上げたとき（1M では、手順外の受けに対する `vct_auto` の探索が予算切れになった）。

<a id="threat-replay"></a>

### ノリ手をまたぐ追い手の再生

受け方が追い手に対してノリ手（四）を打ち、攻め方が強制ブロックを返した後でも、親ノードで見つけた追い手四追いはそのまま残っていることが多い。以前は子の受け方ノードで `attacker_vcf.threat` を一からやり直し、また追い手を止められていない受けに対しても子の攻め方ノードで `attacker_vcf.vcf_or_zone` を毎回呼び直していた。

親の受け方ノードの `threat.path` を `DefenceCandidates` に保持して子へ渡し、まず `replay_vcf_len` で再生する（受け方ノードでは `min(limit - 1, threat_limit)`、攻め方ノードでは `min(limit, threat_limit)` を上限とする）。追い手がまだ成立していれば内部四追い探索を省ける。

既定の集合（113 ケース、`--runs 1`）での変化:

- 合計: 32.51M → 32.27M ノード（−0.7%）、35.91s → 34.06s（−5.1%）。
- `quick`（76 ケース）: 1.41M → 1.36M ノード（−3.8%）、1.52s → 1.36s（−10.3%）。
- ノリ手の多いケースほど効果が大きい: `vct_game_white_l14_1` ノード −29.0% / 時間 −56.0%、`vct_white_long_short` ノード −11.7% / 時間 −32.0%、`vct_game_black_l10_1_short` ノード −9.4% / 時間 −13.1%、`vct_game_white_l10_1_short` ノード −8.0% / 時間 −29.1%。
- 7 ケースで手順が変わった。どれも `examples/verify_path.rs` を通る。

<a id="forbidden-eye-three-estimate"></a>

### 禁手眼を持つ白の三の初期見積もり

`VCTState::priority` は、黒に禁手に見える眼を持つ白の三に `+10` を与えていた（黒はその眼に打てないため）。しかし以前は `compute_attacks` の初期証明数見積もりが普通の三と同じ `width / 2` のままで、四並みの `width / 4` になっていなかった。

優先度と見積もりの除数を 1 回の走査で求めるようにし（`attack_candidates_in` / `score_attack`）、`forbidden_eyes` の結果を共有して、禁手眼を持つ白の三に `width / 4` を与えるようにした。

既定の集合（113 ケース、`--runs 1`）での変化:

- 合計: 32.51M → 32.40M ノード（−0.3%）、35.91s → 34.79s（−3.1%）。
- 幾何平均（1,000 ノード以上の 85 ケース）: 全体 −1.75%、白番 40 ケースで −3.69%（2% 以上の改善が 6 ケース、悪化が 1 ケース）。
- 主な白番ケース: `vct_game_white_l08_2` −61.9%、`vct_white_long` −22.2%、`vct_white_long_short` −15.5%、`vct_game_white_l09_2` −9.8%、`vct_game_white_l15_1_short` −8.3%。
- 1 ケース（`vct_game_white_l09_4`）で手順が変わった。`examples/verify_path.rs` を通る。

