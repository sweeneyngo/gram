#!/usr/bin/env bash
# Needs data/ from scripts/fetch-data.sh.
set -euo pipefail
cd "$(dirname "$0")/.."

tracked=$(git ls-files data | grep -vx 'data/README.md' || true)
if [ -n "$tracked" ]; then
  echo "data files must not be committed (licences, size): $tracked" >&2
  exit 1
fi

cargo fmt --all --check
cargo clippy --release --workspace --all-targets -- -D warnings
cargo test --release --workspace -- --include-ignored
python3 -I scripts/mutants.py
