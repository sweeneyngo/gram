#!/usr/bin/env bash
# Needs data/ from scripts/fetch-data.sh.
set -euo pipefail
cd "$(dirname "$0")/.."

tracked=$(git ls-files data | grep -vx 'data/README.md' || true)
if [ -n "$tracked" ]; then
  echo "data files must not be committed (licences, size): $tracked" >&2
  exit 1
fi
dupes=$(grep '^- difficulty study' docs/holdout-ledger.md | sed 's/, read at unix time.*//' | sort | uniq -d)
if [ -n "$dupes" ]; then
  echo "holdout read twice: $dupes" >&2
  exit 1
fi

cargo fmt --check
cargo clippy --release --all-targets -- -D warnings
cargo test --release -- --include-ignored
python3 -I scripts/mutants.py
