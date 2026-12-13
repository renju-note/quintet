#!/usr/bin/env bash
# Usage: scripts/semver-check.sh <baseline git ref> [<PR title>]
#
# Checks the public Rust API of the working tree against <baseline> with
# cargo-semver-checks. A breaking change passes only if <PR title> declares
# it with a `!` after the Conventional Commits type, e.g. `feat(wasm)!: ...`.
# Without a title, any breaking change fails.
#
# The release type asked for is the one a change without `!` gets: a patch
# release before 1.0 (where a minor release may break the API), a minor one
# from 1.0 on.
set -euo pipefail

baseline=${1:?usage: $0 <baseline git ref> [<PR title>]}
title=${2:-}

version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)
if [[ $version == 0.* ]]; then
  release_type=patch
else
  release_type=minor
fi

if cargo semver-checks --baseline-rev "$baseline" --release-type "$release_type"; then
  exit 0
fi

if [[ $title =~ ^[a-z]+(\([a-z0-9_-]+\))?!: ]]; then
  echo "::notice::The API breaks, as the PR title declares: $title"
  exit 0
fi

echo "::error::cargo-semver-checks found a breaking change (above), but the PR title has no '!': add it and a BREAKING CHANGE footer (see CLAUDE.md), or keep the API compatible."
exit 1
