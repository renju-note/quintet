#!/usr/bin/env bash
# Runs the given binaries in turn, ROUNDS times each, so that drift of the
# machine hits all alike: the best and the median of the rounds' medians.
#   ROUNDS=15 PASSES=41 ./compare.sh BIN...
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
rounds=${ROUNDS:-15} passes=${PASSES:-41}
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
for ((n = 0; n < rounds; n++)); do
  for ((b = 1; b <= $#; b++)); do
    "$(realpath "${!b}")" "$here/positions.txt" "$passes" 2>&1 >"$tmp/out.$b" | awk '{print $4}' >>"$tmp/t.$b"
  done
done
printf '%-46s %9s %9s  %s\n' binary best_us median_us 'output (md5)'
for ((b = 1; b <= $#; b++)); do
  sort -n "$tmp/t.$b" | awk -v n="${!b}" -v m="$(md5sum <"$tmp/out.$b" | cut -c1-8)" \
    '{a[NR]=$1} END {printf "%-46s %9d %9d  %s\n", n, a[1], a[int((NR+1)/2)], m}'
done
