# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.14.0](https://github.com/renju-note/quintet/compare/v0.13.3...v0.14.0) - 2026-12-13

### Added

- [**breaking**] prepare the public API for 1.0 ([#224](https://github.com/renju-note/quintet/pull/224))

### Fixed

- *(wasm)* answer 255, no point's code, from encode_xy off the board ([#227](https://github.com/renju-note/quintet/pull/227))
- *(vct)* stop reporting an open root as disproven when its numbers overflow ([#220](https://github.com/renju-note/quintet/pull/220))

### Other

- declare the MSRV and check API breaks on every PR ([#226](https://github.com/renju-note/quintet/pull/226))
- [**breaking**] tidy the Rust API for 1.0 ([#225](https://github.com/renju-note/quintet/pull/225))
- *(vct)* favour attacks near the last two moves ([#222](https://github.com/renju-note/quintet/pull/222))
- *(vct)* weak disproof numbers at OR nodes ([#221](https://github.com/renju-note/quintet/pull/221))

## [0.13.3](https://github.com/renju-note/quintet/compare/v0.13.2...v0.13.3) - 2026-12-09

### Added

- add solve_attack, the mate that starts with a given attack ([#218](https://github.com/renju-note/quintet/pull/218))

## [0.13.2](https://github.com/renju-note/quintet/compare/v0.13.1...v0.13.2) - 2026-12-07

### Added

- *(path)* drop the defender's redundant counter-fours too ([#216](https://github.com/renju-note/quintet/pull/216))

## [0.13.1](https://github.com/renju-note/quintet/compare/v0.13.0...v0.13.1) - 2026-12-06

### Added

- *(path)* add solve_path_with_budget ([#213](https://github.com/renju-note/quintet/pull/213))

### Other

- *(path)* call reshaping the path trimming, not shaping ([#214](https://github.com/renju-note/quintet/pull/214))
- *(board)* look Shape::at up in a table ([#212](https://github.com/renju-note/quintet/pull/212))

## [0.13.0](https://github.com/renju-note/quintet/compare/v0.12.0...v0.13.0) - 2026-12-01

### Added

- *(board)* add Board::shape_at and move Area and Shape into board ([#206](https://github.com/renju-note/quintet/pull/206))
- *(vct)* [**breaking**] try threat_limit 4 in VCTAUTO and weight its slices ([#205](https://github.com/renju-note/quintet/pull/205))
- *(path)* shorten the mate VCTAUTO finds with shortest ([#204](https://github.com/renju-note/quintet/pull/204))

### Other

- group mod and use declarations by visibility ([#210](https://github.com/renju-note/quintet/pull/210))
- *(vct)* [**breaking**] remove the defender_vcf_depth parameter ([#209](https://github.com/renju-note/quintet/pull/209))
- *(board)* [**breaking**] add Line::stone_mask and stop exposing Bits ([#208](https://github.com/renju-note/quintet/pull/208))
- [**breaking**] keep the public API to the board and the solvers ([#207](https://github.com/renju-note/quintet/pull/207))
- *(bench)* add a tool that checks a winning path is a mate ([#203](https://github.com/renju-note/quintet/pull/203))
- *(board)* check a straight four's ends are not overlines ([#201](https://github.com/renju-note/quintet/pull/201))
- open the release PR only when run by hand ([#202](https://github.com/renju-note/quintet/pull/202))

## [0.12.0](https://github.com/renju-note/quintet/compare/v0.0.0-dev...v0.12.0) - 2026-11-29

### Other

- set version to 0.12.0 for the first release-plz release ([#199](https://github.com/renju-note/quintet/pull/199))
- release v0.11.0 ([#198](https://github.com/renju-note/quintet/pull/198))
- release with release-plz ([#197](https://github.com/renju-note/quintet/pull/197))
- Find VCT attacks that make no two ([#196](https://github.com/renju-note/quintet/pull/196))
- Add caller stop signal to NodeBudget for time budgets ([#195](https://github.com/renju-note/quintet/pull/195))
- Add solve_path to report a shortest path without redundant fours ([#194](https://github.com/renju-note/quintet/pull/194))
- Report what a VCT search knew about each root move ([#193](https://github.com/renju-note/quintet/pull/193))
- Separate proving a mate from recovering its line ([#192](https://github.com/renju-note/quintet/pull/192))
- Add VCTSolver::solve_attacks ([#191](https://github.com/renju-note/quintet/pull/191))
- Fix false disproofs of forbidden attacks and lost proofs on reuse ([#190](https://github.com/renju-note/quintet/pull/190))
- Skip forbidden attacks the VCT table already has ([#189](https://github.com/renju-note/quintet/pull/189))
- Work out only the asked cell in Shape::at ([#188](https://github.com/renju-note/quintet/pull/188))
- Tell the kinds of four, dead cells and overlines apart in Shape ([#187](https://github.com/renju-note/quintet/pull/187))
- Make Area's points cheaper to walk from another crate ([#186](https://github.com/renju-note/quintet/pull/186))
- Add set difference and by-value iteration to Area ([#185](https://github.com/renju-note/quintet/pull/185))
- Expose trivial_result and extend Area for callers ([#184](https://github.com/renju-note/quintet/pull/184))
- Improve Japanese documentation readability ([#183](https://github.com/renju-note/quintet/pull/183))
- Restructure documentation with clearer section organization ([#182](https://github.com/renju-note/quintet/pull/182))
- Improve documentation readability ([#181](https://github.com/renju-note/quintet/pull/181))
- Add VCT search with only a node budget ([#177](https://github.com/renju-note/quintet/pull/177))
- Document Four rows sharing an eye and expose four_eyes_on ([#176](https://github.com/renju-note/quintet/pull/176))
- Make threat_limit part of the VCT state ([#175](https://github.com/renju-note/quintet/pull/175))
- Add VCT proof trees ([#173](https://github.com/renju-note/quintet/pull/173))
- Update README example and fix typo in Cargo.toml ([#172](https://github.com/renju-note/quintet/pull/172))
- Add performance history doc ([#171](https://github.com/renju-note/quintet/pull/171))
- Rename unnatural identifiers and rewrite docs ([#170](https://github.com/renju-note/quintet/pull/170))
- Cut constant factors in solver hot paths ([#169](https://github.com/renju-note/quintet/pull/169))
- Grow the VCT candidates caches to 65536 entries ([#168](https://github.com/renju-note/quintet/pull/168))
- Apply the 1 + epsilon trick to df-pn thresholds ([#167](https://github.com/renju-note/quintet/pull/167))
- Keep child numbers in VCT expansion loops ([#166](https://github.com/renju-note/quintet/pull/166))
- Reduce forbidden move checks in VCF and VCT solvers ([#165](https://github.com/renju-note/quintet/pull/165))
- Refactor solve API, shared helpers and VCT move ordering ([#164](https://github.com/renju-note/quintet/pull/164))
- Replace PotentialField with ShapeMap in VCT move ordering ([#163](https://github.com/renju-note/quintet/pull/163))
- Weight VCT attack proof numbers by the shapes they make ([#162](https://github.com/renju-note/quintet/pull/162))
- Rule out VCT attacks that cannot be threats ([#161](https://github.com/renju-note/quintet/pull/161))
- Order VCT candidates by the shapes a move makes ([#160](https://github.com/renju-note/quintet/pull/160))
- Add 100 VCT benchmark cases from played games ([#159](https://github.com/renju-note/quintet/pull/159))
- Refactor bit iteration with Bits iterator type ([#158](https://github.com/renju-note/quintet/pull/158))
- Rename Structure to Row ([#157](https://github.com/renju-note/quintet/pull/157))
- Introduce Segment and build Line on it ([#156](https://github.com/renju-note/quintet/pull/156))
- Move SwordMap from Board to feature and solver states ([#155](https://github.com/renju-note/quintet/pull/155))
- Rename Square to Grid and analysis to feature ([#154](https://github.com/renju-note/quintet/pull/154))
- Cache swords in Board for VCF move generation ([#153](https://github.com/renju-note/quintet/pull/153))
- Speed up VCT solver hot paths ([#152](https://github.com/renju-note/quintet/pull/152))
- Record why vct_unstable is slow ([#151](https://github.com/renju-note/quintet/pull/151))
- Add solver benchmark suite with case runner ([#149](https://github.com/renju-note/quintet/pull/149))
- Improve unit tests ([#147](https://github.com/renju-note/quintet/pull/147))
- Consolidate solve API and refactor internal code organization ([#146](https://github.com/renju-note/quintet/pull/146))
- Take three constant factors out of the search's hot path ([#145](https://github.com/renju-note/quintet/pull/145))
- Add Solver trait and NestedVCF, rewrite solver docs ([#143](https://github.com/renju-note/quintet/pull/143))
- Make a VCT solver reusable, and carry decisions between limits ([#141](https://github.com/renju-note/quintet/pull/141))
- Add line accessors to Square and Board ([#139](https://github.com/renju-note/quintet/pull/139))
- Add a node budget and expose the mate solvers ([#138](https://github.com/renju-note/quintet/pull/138))
