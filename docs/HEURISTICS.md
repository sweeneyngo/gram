# Heuristics and modelling choices

Each choice below says what it does, why it was made, and what the measurements say about it. Numbers come from the studies in the README, run on ENABLE with wordfreq frequencies.

## 1. "Letters to change" is a floor, not the answer

Two related measures ignore the dictionary. *Letters to change* (`Rules::letters_to_change`) is what a player counts: the Hamming distance, or the Levenshtein distance when insert/delete is allowed. Swaps are not counted, because a swap moves letters rather than changing them. *Detour* is steps − letters to change, so it can go negative when swaps beat letter-by-letter changes (`opts → post` is 2 swaps but 4 letters). Both are `None` when the rules can't connect the two lengths at all, never a sentinel number.

The search heuristic, `Rules::lower_bound`, is the fewest moves needed if every string were a word:

| Rules | Bound | Exact without a dictionary? |
|---|---|---|
| `sub` | Hamming distance (`None` if lengths differ) | yes |
| `sub,indel` | Levenshtein distance | yes |
| `indel` only | Levenshtein with substitution forbidden (a substitution costs delete + insert) | yes |
| any rule set with `swap` | max(⌈no-swap edit distance ÷ 2⌉, letter-multiset excess) | no, only a lower bound |

A swap changes two positions, so it can cut the no-swap distance by at most 2 per move, which is where the halving comes from. Swaps never change the letter multiset, and each substitution, insertion or deletion fixes at most one surplus letter. Both terms change by at most 1 per move, so their maximum is a *consistent* A* heuristic. The tests check admissibility on every pair in 96 random small dictionaries per run (proptest) and on 2–3-letter ENABLE words. On the complete dictionary of every string up to 3 letters over {a, b, c}, the test asserts that the bound equals the true ladder distance exactly for the no-swap rule sets.

Without swaps the two measures coincide, and the gap (*detour*) is the dictionary's contribution to the puzzle. On classic rules, 56% of 3-letter ladders between common words need no detour, but only 5.5% of 5-letter and 2% of 6-letter ones do.

## 2. Search: bidirectional BFS beats A* here

| Heuristic | What it is | Tightness at the start (bound ÷ true steps) |
|---|---|---|
| none (BFS, bidirectional BFS) | — | — |
| edit bound (A*) | §1 | 0.72 (`sub`), 0.80 (`sub,indel`) |
| ALT | max over 16 landmarks of \|d(L,v) − d(L,t)\|, maxed with the edit bound | 0.74, 0.81 |
| oracle | true distance via a BFS from the target | 1.00 |

A* expands far more words than bidirectional BFS (264 vs 143 on `sub`, 333 vs 112 on `sub,indel`). Word graphs have small branching factors and long detours, and a bound that misses 20–30% of the distance gives A* little to prune with. Bidirectional BFS, which grows whichever frontier is smaller, roughly halves the depth each side must reach. The oracle needs about 6 expansions, so a precomputed distance table per word length is the one change that would reach that floor. For 5-letter words that is 8,636² bytes ≈ 75 MB.

Two smaller optimisations matter in practice:

- **Component labels.** Labelling connected components once makes "no ladder exists" an O(1) answer. Without labels, BFS on an unreachable pair explores the whole component (≈120 µs on `sub`, ≈1.4 ms on `sub,indel`).
- **Graph construction by generate-and-lookup.** Words are packed 5 bits per letter into a `u128`, every one-move variant is generated arithmetically, and each variant is looked up in a hash map. This is 6× faster than the classic wildcard-bucket method (`c*ld`), whose buckets cost more to build than the lookups they save.

Bidirectional search returns at the first meeting. In layer-alternating BFS, a meeting found later in the same layer can't be shorter: it would need a node at a shallower depth on the other side, and that node would have met one expansion earlier. A mutant that tracks the best meeting over the whole layer survives every test, which is consistent with that argument.

## 3. Word frequency

Frequencies are wordfreq Zipf values: log₁₀ of occurrences per billion words. Zipf 3 is about once per million words, and 0 means absent from wordfreq. They are used in four places:

1. **Dictionary filter** (`--min-zipf`). Restricting the dictionary to common words breaks the word graph apart; see the frequency study. This is percolation: 5-letter pairs that can be linked fall from 81% to 40% at Zipf ≥ 3 and to 2% at Zipf ≥ 4.
2. **Endpoints.** `gen` only picks start and target words at or above `--endpoint-zipf` (default 3.5), because a puzzle whose endpoints you don't know is unfair regardless of structure.
3. **Example ladders** show the most familiar of the shortest ladders. Dijkstra charges each word 100,000 plus a rarity penalty of up to 800, so the path is always shortest and, among shortest, prefers common words.
4. **Player vocabulary** in the simulation (§4).

A caveat about the data: wordfreq counts a word regardless of capitalisation, so names that are also obscure ENABLE words look common ("vera", "khan").

## 4. Simulated players and difficulty

There's no human play data here, so difficulty is defined by a panel of model players, and every result about difficulty is a result about these models.

| Persona | Vocabulary midpoint (Zipf) | Look-ahead | Noise | Patience (moves) |
|---|---|---|---|---|
| novice | 4.0 | no | 0.6 | 20 |
| casual | 3.0 | no | 0.3 | 25 |
| expert | 2.0 | one extra move | 0.1 | 30 |
| lexicon (control) | knows every word | no | 0.3 | 25 |

A persona knows a word with probability `sigmoid((zipf − midpoint) / 0.5)`, sampled once per game by hashing (word, game seed). Each turn it scores every known, unvisited neighbour by letters still wrong (the §1 bound to the target), adds uniform noise, breaks ties towards the more common word (−0.01 × Zipf), and moves to the best one. At a dead end it backtracks, and it fails when patience runs out.

**Tiers** are bands of the mean solve rate over novice, casual and expert: easy ≥ 85%, medium ≥ 60%, hard ≥ 30%, expert ≥ 10%, and below that *unfair*. `gen` rejects unfair puzzles unless asked for them, because a puzzle nobody in the panel solves is not a good game.

The holdout found that the tie-break above is a plausible channel by which frequency reaches even the lexicon player (claim 4 in `holdout-ledger.md`). Removing it from the control is the next experiment, and it needs a fresh holdout.

## 5. Rule variants

| Variant | Effect on ladders between common words (Zipf ≥ 4, lengths 3–8) |
|---|---|
| `sub` (classic) | 53.6% of same-length pairs connected, mean 6.36 steps |
| `sub,swap` | +1.1 points connected, 0.39 steps saved where both connect |
| `sub,indel` | 66.8% connected, 1.50 steps saved; 63% of pairs whose lengths differ by 1–2 become playable |
| `sub,indel,swap` | almost nothing over `sub,indel` (+0.3 points, 0.03 more steps saved) |

Insertion and deletion are the variant that changes the game, mostly by rescuing longer words: the share of isolated 6-letter words drops from 21% to 3%. Swaps rarely help, because few word pairs differ by one adjacent transposition. Insert and delete always come together so the graph stays undirected.
