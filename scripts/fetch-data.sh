#!/usr/bin/env bash
# Downloads the word list and builds the frequency table. Outputs are gitignored.
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p data
ENABLE_URL=https://raw.githubusercontent.com/dolph/dictionary/master/enable1.txt
ENABLE_SHA=3f16130220645692ed49c7134e24a18504c2ca55b3c012f7290e3e77c63b1a89
if [ ! -f data/enable1.txt ]; then
  curl -sSfL "$ENABLE_URL" | tr -d '\r' > data/enable1.txt
fi
echo "$ENABLE_SHA  data/enable1.txt" | sha256sum -c -
if [ ! -f data/freq.tsv ]; then
  [ -d .venv ] || python3 -m venv .venv
  .venv/bin/pip install -q 'wordfreq==3.1.1'
  .venv/bin/python -I scripts/freq.py data/enable1.txt > data/freq.tsv
fi
wc -l data/enable1.txt data/freq.tsv
