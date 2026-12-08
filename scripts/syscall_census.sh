#!/usr/bin/env bash
# M1-pre (VIRTHUB-FEATURES-PLAN.md, REQ_seam_census_001): the syscall census —
# the klnk-daemon's strace summary becomes the syscall_mapping table's ground
# truth. Runs on a Linux host with the virthub repo built; the output feeds
# the seam round's ABI table.
set -euo pipefail
VIRTHUB_REPO="${VIRTHUB_REPO:-$1}"
if [ -z "${VIRTHUB_REPO:-}" ]; then
  echo "usage: scripts/syscall_census.sh <path-to-virthub-repo>" >&2
  exit 2
fi
CONFIG="${VIRTHUB_CONFIG:-$VIRTHUB_REPO/conf/virthub.toml}"
OUT="${CENSUS_OUT:-/tmp/klnk-census.txt}"
CENSUS_SECS="${CENSUS_SECS:-15}"
timeout "$CENSUS_SECS" strace -f -c -o "$OUT" \
  env VIRTHUB_CONFIG="$CONFIG" "$VIRTHUB_REPO/target/release/klnk-daemon" || true
echo "census written to $OUT"
tail -n +2 "$OUT" | sort -k2 -nr | head -40
