# gram

A terminal workbench for the **word ladder** game: turn one word into another by changing one letter at a time, where every step must be a real word (cold → cord → card → ward → warm). The name comes from *laddergram* and *metagram*, two old names for the puzzle.

It solves ladders, measures how far apart two words *really* are against how many letters need changing, generates puzzles at a difficulty tier, simulates players, benchmarks search algorithms, and runs experiments on what makes the game easy or hard. It is written in Rust, has no UI, and does everything through one CLI.

## Quick start

```sh
scripts/fetch-data.sh                   # ENABLE word list + wordfreq frequencies into data/ (not committed)
cargo build --release
alias gram=./target/release/gram

gram solve cold warm                    # shortest ladder, letters to change, puzzle features
gram solve ape man --rules edit         # allow inserting/deleting a letter too
gram neighbors cat --min-zipf 3         # one-move words, most common first
gram gen --tier hard --len 5 --count 5  # puzzles at a simulated difficulty tier
gram rate cold warm                     # how the simulated players do on a puzzle
gram play --tier medium                 # play in the terminal (`?` hint, `<` undo, `q` quit)
gram stats --lens 3-8                   # graph structure per word length
gram bench                              # builders and search algorithms, timed
gram study frequency|rules|anatomy|difficulty
```

Global flags: `--rules sub|sub,swap|edit|all` (`edit` = substitute + insert/delete), `--min-zipf` (drop rarer words), `--lens 3-8`, `--dict`/`--freq` (bring your own lists), `--seed`, `--json`.

## In the browser

**[ifuxyl.dev/gram](https://ifuxyl.dev/gram/)** runs the same Rust engine, compiled to WebAssembly, in a web worker:

- **play**: the daily puzzle (the same for everyone on a date) or practice at a chosen difficulty and length. Words are letter tiles; letters already matching the target turn blue, a bar tracks moves against the shortest ladder, and undo, hints and a reveal sit under the board.
- **explore**: any two words. Side cards pick the allowed moves and how common a word must be, and a "Surprise me" button draws a pair. Results are stat tiles (steps, letters to change, detour, number of shortest ladders), the most familiar shortest ladder as tiles, and a graph of every shortest ladder with rare words ringed. Below, the percolation curve for the chosen rules, computed exactly over every pair of common words rather than sampled.
- **findings**: the study results above as charts, each with a table view.

The site loads only 3–6 letter words (28,743), so it is about 330 KB of WebAssembly plus a 330 KB word list. To run it locally:

```sh
scripts/fetch-data.sh                   # once, at the repo root
cd web && pnpm install
pnpm data && pnpm wasm                  # word list and engine, both generated, not committed
pnpm dev                                # or: pnpm lint && pnpm test && pnpm build
pnpm preview & pnpm shots && pnpm flow  # screenshots of every page, then an end-to-end walk
```

UI changes follow [`web/UI-CHECKLIST.md`](web/UI-CHECKLIST.md), which applies birep's LLM UI Smells list to this site.

`web/wasm` is the browser-facing crate. It calls the library directly (the CLI's `clap` and study code sit behind the default `cli` feature), and its JSON replies are parsed by schemas in `web/src/engine/schema.ts`. A contract test runs the real engine in Node and checks every kind of reply against those schemas. `.github/workflows/deploy-build.yml` fetches the data, builds the engine and the site, runs lint and tests, and deploys to GitHub Pages on every push to `main`.

## How it works

- **Words** are packed 5 bits per letter into a `u128`, so substitutions, insertions, deletions and swaps are bit operations.
- **The graph** has one node per dictionary word and an edge for each legal move, stored in compressed sparse rows. It is built by generating every one-move variant of each word and looking it up in a hash map, in parallel: 0.11 s for all 172,820 ENABLE words under classic rules. Connected components are labelled once, so "no ladder exists" is O(1).
- **Search.** BFS, bidirectional BFS (the default), A* with the edit-distance bound, A* with landmark (ALT) bounds, and an *oracle* A* whose heuristic is the true distance, which gives the floor any heuristic could reach. Dijkstra finds the most familiar ladder.
- **Puzzle features.** Steps, letters to change, detour (steps − letters to change), number of distinct shortest ladders, branching, the rarest word on the most familiar shortest ladder, and the length of the shortest ladder that uses only familiar words.
- **Simulated players.** Novice, casual and expert personas with frequency-dependent vocabularies, greedy letter-matching with noise, backtracking and limited patience. A *lexicon* player who knows every word is the control. Difficulty tiers are bands of simulated solve rate.

[docs/HEURISTICS.md](docs/HEURISTICS.md) gives every heuristic, its justification, and the evidence for it.

## What the game teaches

All numbers use classic rules (substitution only) on ENABLE unless stated. "Common" means wordfreq Zipf ≥ 4 (roughly 10 per million words).

### Letters to change is a floor, and the dictionary decides the rest

| Length | Mean steps | No detour | Detour 1 | Detour 2 | Detour ≥ 3 | Every shortest ladder needs a word with Zipf < 3 |
|---|---|---|---|---|---|---|
| 3 | 3.33 | 56.4% | 30.0% | 10.3% | 3.3% | 21.2% |
| 4 | 4.98 | 28.6% | 36.7% | 18.6% | 16.1% | 56.4% |
| 5 | 8.24 | 5.5% | 11.6% | 14.3% | 68.7% | 95.4% |
| 6 | 10.98 | 2.1% | 5.7% | 10.6% | 81.6% | 98.6% |

(`gram study anatomy --lens 3-6`: the connected ones among 400 drawn pairs of common words per length, which leaves 397, 392, 329 and 141.) Detour is how many more steps the shortest ladder takes than there are letters to change. For 3-letter words the letter count is usually the answer. For 5 letters and up it almost never is, and the shortest ladder nearly always passes through an obscure word.

### Short words form one big graph, long words fall apart

| Length | Words | Mean degree | Isolated | Largest component | Mean steps | Longest shortest ladder |
|---|---|---|---|---|---|---|
| 3 | 972 | 16.1 | 0.5% | 99.5% | 3.54 | 9 (oxy → chi) |
| 4 | 3,903 | 10.8 | 1.7% | 97.5% | 5.24 | 17 (whoa → unau) |
| 5 | 8,636 | 5.8 | 8.6% | 85.6% | 8.01 | 30 (nylon → iller) |
| 6 | 15,232 | 3.3 | 21.3% | 55.2% | 11.18 | 39 (goyish → painch) |
| 7 | 23,109 | 2.1 | 33.7% | 33.1% | 17.55 | 52 (cabaret → anlagen) |
| 8 | 28,420 | 1.0 | 47.3% | 3.0% | 10.60 | 31 (girthing → quirking) |

(`gram stats --lens 3-8 --sources 10000`, exact all-pairs BFS within each length.) Mean degree falls by about half with each extra letter. Around 6–7 letters the graph passes a percolation threshold: the giant component dissolves, and the ladders that survive are long and winding. That is why the classic game uses 3–5 letter words.

### Word frequency matters a lot, as percolation

Restricting the dictionary to words at or above Zipf T, for 400 random pairs of common 5-letter words (`gram study frequency`):

| T | Words kept | Pairs still connected | Extra steps vs full dictionary |
|---|---|---|---|
| 0 (all) | 8,636 | 81.0% | 0 |
| 2 | 4,924 | 61.5% | +1.51 |
| 3 | 2,686 | 40.0% | +4.35 |
| 3.5 | 1,741 | 29.8% | +8.15 |
| 4 | 1,034 | 2.0% | — |

For 3-letter words the same restriction barely matters (91% still connected at T = 4). Obscure words are the bridges that hold longer-word graphs together. A "common words only" game is close to impossible at 5 letters and easy at 3. The "extra steps" column counts only pairs that are still connected, so it understates the effect.

### Insertion and deletion change the game; swaps don't

The same pairs of common words (Zipf ≥ 4, lengths 3–8) under each rule set (`gram study rules`):

| Rules | Same-length pairs connected | Mean steps | Steps saved vs classic | Pairs 1–2 letters apart in length connected |
|---|---|---|---|---|
| sub | 53.6% | 6.36 | — | 0% |
| sub,swap | 54.7% | 6.08 | 0.39 | 0% |
| sub,indel | 66.8% | 5.84 | 1.50 | 62.8% |
| sub,indel,swap | 67.1% | 5.82 | 1.53 | 63.0% |

Insert/delete cuts isolated 6-letter words from 21% to 3% and opens up cross-length puzzles. Adjacent swaps rarely apply, because few word pairs are one transposition apart.

### What makes a puzzle hard

`gram study difficulty` draws puzzles (3–6 letters, common endpoints, 2–10 steps), simulates 48 games per persona, and fits linear models of mean solve rate. They were fitted on 722 dev puzzles and scored once on 699 held-out puzzles, against decision rules written down beforehand ([docs/holdout-ledger.md](docs/holdout-ledger.md)):

| Model | Dev R² (5-fold CV) | Holdout R² |
|---|---|---|
| steps only | 0.743 | 0.720 |
| + structure (detour, ln #optimal ladders, branching, word length) | 0.845 | 0.841 |
| + frequency (rarest word on best ladder, familiar-only extra steps, endpoint Zipf) | 0.877 | 0.878 |

- **Ladder length dominates**, but structure adds 0.122 R² on the holdout [95% CI 0.095, 0.153], **confirmed**.
- **Word frequency adds a further 0.037 R²** [0.025, 0.049], **confirmed**: rare bridging words make puzzles harder for players with ordinary vocabularies.
- **Simpson's paradox: more solutions make a puzzle easier, but only once length is fixed.** Pooled over all puzzles, the number of shortest ladders is uncorrelated with solve rate (ρ = +0.03), because longer ladders have more of both solutions and difficulty. Within each ladder length, ρ = +0.42, **confirmed**.
- **Forced detours don't add difficulty for the persona panel** once length is fixed (within-length ρ ≈ 0); their pooled correlation (−0.81) is entirely ladder length. For the knows-every-word control player, detours do hurt a little (−0.18).
- **Frequency acts mainly through vocabulary, but not only through it. Not confirmed.** For the control player, frequency features fell to |ρ| ≈ 0.1–0.16 within length, but the pre-registered bar was < 0.1. The likely channel is the personas' tie-break towards common words; testing that needs a fresh holdout.

These are claims about the simulated players, not about people. The personas are deliberately simple and nothing here has been calibrated on human play.

## Performance

Measured on 16 cores (load average ≈ 4) with `gram bench --pairs 600`: 340–410 reachable pairs of words with Zipf ≥ 3, lengths 3–8, single-threaded queries.

| Rules | Algorithm | Words expanded | µs / query | vs BFS |
|---|---|---|---|---|
| sub | BFS | 2,121 | 161 | 1× |
| sub | **bidirectional BFS** | 143 | **21** | **7.7×** |
| sub | A* (edit bound) | 264 | 47 | 3.4× |
| sub | A* (ALT, 16 landmarks) | 209 | 56 | 2.9× |
| sub | oracle (true distance) | 6.4 | — | — |
| sub,indel | BFS | 9,991 | 969 | 1× |
| sub,indel | **bidirectional BFS** | 112 | **24** | **40×** |
| sub,indel | A* (edit bound) | 333 | 297 | 3.3× |
| sub,indel | A* (ALT) | 80 | 144 | 6.7× |

Bidirectional BFS wins because the heuristics are weak: the edit bound reaches only 0.72–0.80 of the true distance at the start, and ALT barely improves on it (0.74–0.81). The oracle's ~6 expansions show the remaining headroom; a precomputed per-length distance table would capture it. An allocation-free edit distance was tried and made no difference (50.0 → 48.8 µs), so it was reverted. Loading ENABLE and building the graph takes about 1.1 s, mostly parsing the frequency file. Times vary about 2× with machine load; the ratios are stable.

## Verifying it

`scripts/ci.sh` runs everything CI runs:

- `tests/invariants.rs` checks every source × target pair, under all 7 rule combinations, on the complete dictionary of strings up to 3 letters over {a, b, c}, on 96 random small dictionaries per run (proptest), and on sampled 2–3-letter ENABLE words. For each pair, every algorithm must return a valid ladder of exactly the BFS distance, or none when there is none. The three graph builders must agree, the graph must be symmetric, and the edit and landmark bounds must be admissible (and the edit bound consistent). The oracle must expand exactly *d* words, and the edit bound and letters to change must *equal* the ladder distance on the complete dictionary. A second proptest checks the puzzle features (number of shortest ladders, best bottleneck word, detour) against brute-force enumeration of every shortest ladder.
- `tests/regressions.rs` pins the review fixes: a puzzle can't start and end on the same word, swap detours are negative rather than inflated, `gen` never draws an unreachable target, empty inputs give errors instead of panics, and the real holdout ledger has no overlapping reads.
- `scripts/mutants.py` plants 13 deliberate bugs (an inflated heuristic, a bidirectional join that duplicates the meeting word, a bad bit shift, a bucket builder that skips a position, shallow-first A*, a bottleneck that keeps the commoner word, a ledger that misses an overlapping read, `gen` drawing unreachable targets, …) and fails if any survives. All 13 are caught.
- Clippy runs with every lint denied, the toolchain is pinned (`rust-toolchain.toml`), CI fails if any file under `data/` is committed. `gram study difficulty --split holdout` refuses seed ranges that overlap the dev seeds or any read already in the ledger, and logs the read (with its full setup) only after the computation succeeds.
- The code is type-first: word ids, Zipf values, component ids and pairs are newtypes; distances, bounds and bottlenecks are `Option` rather than sentinel numbers; a `Rules` value can't be empty; and a `Pair` can't have the same start and target.

## Data and licences

`data/` is filled by `scripts/fetch-data.sh` and never committed: ENABLE (public domain, sha256-pinned) and wordfreq 3.1.1 Zipf frequencies (data CC BY-SA 4.0). Words longer than 25 letters (3 in ENABLE) are skipped.
