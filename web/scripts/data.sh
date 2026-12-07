#!/bin/sh
# Sources: ENABLE word list; wordfreq Zipf values (CC BY-SA 4.0).
set -eu
cd "$(dirname "$0")/.."
freq=../data/freq.tsv
[ -f "$freq" ] || { echo "missing $freq: run scripts/fetch-data.sh at the repo root" >&2; exit 1; }
mkdir -p src/data
awk -F '\t' 'length($1) >= 3 && length($1) <= 6' "$freq" > src/data/words.tsv
wc -l < src/data/words.tsv
