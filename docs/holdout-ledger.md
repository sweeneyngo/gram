# Holdout ledger

Every holdout read is appended here by `wordladder study difficulty --split holdout`, which refuses to read a seed range that is already listed. A spent holdout is never reused: confirming a later change needs a fresh `--holdout-base`.

## Round 1: what makes a ladder hard (pre-registered 2026-12-06, before the read)

**Setup.** Classic rules (`sub`), full ENABLE dictionary. Puzzles are drawn exactly as on dev: 3–6 letters, endpoints Zipf ≥ 3.5, shortest ladder 2–10 steps. Each puzzle gets 48 simulated games per persona (novice, casual, expert) plus 48 for the lexicon player. Models are fitted on dev puzzles 1–800 and scored on holdout puzzles 1000000–1000799. Noise floor: 95% bootstrap interval over puzzles, 2000 resamples.

**Dev numbers this rule was written against.** 722 puzzles. CV R²: steps only 0.743, structure 0.845, structure + frequency 0.877. Within-steps ρ(ln optimal ladders, solve rate) = +0.455; pooled ρ = −0.008. Lexicon player, within steps: bottleneck Zipf +0.016, familiar extra steps +0.020.

**Claims and the rule for each.** A claim goes in the README as confirmed only if its rule holds; otherwise the README reports it as not confirmed, with the holdout number.

1. *Structure predicts difficulty beyond ladder length.* Confirmed if the lower end of the 95% interval for R²(structure) − R²(steps only) is above 0.
2. *For players with a limited vocabulary, word frequency adds to structure.* Confirmed if the lower end of the 95% interval for R²(structure + frequency) − R²(structure) is above 0.
3. *Simpson's paradox: more optimal ladders make a puzzle easier only once length is fixed.* Confirmed if within-steps ρ(ln optimal ladders, solve rate) > 0.2 and pooled |ρ| < 0.15.
4. *Frequency matters only through vocabulary.* Confirmed if, for the lexicon player, within-steps |ρ| < 0.1 for both bottleneck Zipf and familiar extra steps.

Nothing in the shipped behaviour depends on these results: `gen` measures tiers by simulation. The holdout decides only what the README may claim.

## Reads
- difficulty study, seeds 1000000..1000800 rules sub, read at unix time 1796614941

### Round 1 result (699 holdout puzzles)

| Claim | Holdout number | Rule | Verdict |
|---|---|---|---|
| 1. Structure beyond length | R² gain 0.122 [0.095, 0.153] | CI low > 0 | **Confirmed** |
| 2. Frequency beyond structure (limited vocabulary) | R² gain 0.037 [0.025, 0.049] | CI low > 0 | **Confirmed** |
| 3. Simpson's paradox on optimal ladders | within-steps ρ +0.423, pooled ρ +0.032 | > 0.2 and < 0.15 | **Confirmed** |
| 4. Frequency only through vocabulary | lexicon player within-steps ρ: bottleneck +0.155, familiar extra −0.105 | both \|ρ\| < 0.1 | **Not confirmed** |

Holdout R²: steps only 0.720, structure 0.841, structure + frequency 0.878 (dev CV: 0.743, 0.845, 0.877).

Claim 4 failed narrowly on holdout after passing on dev (+0.016, +0.020), so the dev result was partly noise. One likely leak: every persona, the lexicon player included, breaks ties between equally promising words in favour of the more common one (`- 0.01 * zipf` in `sim.rs`), so frequency can reach even a player who knows every word. Testing that needs the tie-break removed for the control and a fresh holdout range. This one is spent.
