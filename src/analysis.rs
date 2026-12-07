use crate::game::{features, Features};
use crate::graph::{Builder, Graph};
use crate::lexicon::{Filter, Lexicon, Zipf};
use crate::report::{f, mean, ols, pct, predict, quantile, r2, spearman, Table};
use crate::rules::Rules;
use crate::search::{distances, fold_sources, Algo, Searcher, UNREACHED};
use crate::sim::{mean_solve_rate, simulate, Persona, PERSONAS};
use rand::seq::SliceRandom;
use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;
use rayon::prelude::*;
use serde::Serialize;
use std::time::Instant;

pub fn pool(lex: &Lexicon, len: Option<usize>, min_zipf: Zipf) -> Vec<u32> {
    (0..lex.len() as u32)
        .filter(|&v| {
            len.is_none_or(|l| lex.codes[v as usize].len() == l) && lex.zipf_of(v) >= min_zipf
        })
        .collect()
}

fn pairs_from(pool: &[u32], n: usize, rng: &mut ChaCha8Rng) -> Vec<(u32, u32)> {
    if pool.len() < 2 {
        return Vec::new();
    }
    (0..n)
        .map(|_| loop {
            let (a, b) = (
                *pool.choose(rng).unwrap_or(&0),
                *pool.choose(rng).unwrap_or(&0),
            );
            if a != b {
                break (a, b);
            }
        })
        .collect()
}

pub fn same_length_pairs(
    lex: &Lexicon,
    lens: &[usize],
    min_zipf: Zipf,
    per_len: usize,
    seed: u64,
) -> Vec<(u32, u32)> {
    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    lens.iter()
        .flat_map(|&l| pairs_from(&pool(lex, Some(l), min_zipf), per_len, &mut rng))
        .collect()
}

/// Per word length: size, degree, isolation, largest component share, and the hop-distance profile.
pub fn stats(lex: &Lexicon, g: &Graph, lens: &[usize], max_sources: usize, seed: u64) -> Table {
    let mut t = Table::new(
        format!(
            "Graph structure ({} rules, {} words, {} edges)",
            g.rules,
            lex.len(),
            g.edges()
        ),
        &[
            "len",
            "words",
            "mean degree",
            "isolated",
            "largest comp.",
            "mean steps",
            "p90 steps",
            "longest ladder (≥)",
            "example",
        ],
    );
    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    for &l in lens {
        let ids = pool(lex, Some(l), f32::NEG_INFINITY);
        if ids.is_empty() {
            continue;
        }
        let mut per_comp = rustc_hash::FxHashMap::default();
        ids.iter()
            .for_each(|&v| *per_comp.entry(g.component[v as usize]).or_insert(0usize) += 1);
        let (&big, &big_n) = per_comp
            .iter()
            .max_by_key(|(&c, &n)| (n, std::cmp::Reverse(c)))
            .unwrap_or((&0, &0));
        let members: Vec<u32> = ids
            .iter()
            .copied()
            .filter(|&v| g.component[v as usize] == big)
            .collect();
        let mut sources = members.clone();
        sources.shuffle(&mut rng);
        sources.truncate(max_sources);
        let is_len = |v: usize| lex.codes[v].len() == l;
        let (hist, far) = fold_sources(
            g,
            &sources,
            || (vec![0u64; 64], (0u16, 0u32, 0u32)),
            |(mut h, mut far), s, d| {
                for (v, &x) in d.iter().enumerate() {
                    if x != UNREACHED && x > 0 && is_len(v) {
                        h[(x as usize).min(63)] += 1;
                        if x > far.0 {
                            far = (x, s, v as u32);
                        }
                    }
                }
                (h, far)
            },
            |(a, fa), (b, fb)| {
                (
                    a.iter().zip(&b).map(|(x, y)| x + y).collect(),
                    if fb.0 > fa.0 { fb } else { fa },
                )
            },
        );
        let total: u64 = hist.iter().sum();
        let mean_steps = hist
            .iter()
            .enumerate()
            .map(|(d, &c)| d as f64 * c as f64)
            .sum::<f64>()
            / total.max(1) as f64;
        let mut acc = 0;
        let p90 = hist.iter().position(|&c| {
            acc += c;
            acc as f64 >= 0.9 * total as f64
        });
        let exact = sources.len() == members.len();
        t.row(vec![
            l.to_string(),
            ids.len().to_string(),
            f(
                mean(&ids.iter().map(|&v| g.degree(v) as f64).collect::<Vec<_>>()),
                1,
            ),
            pct(ids.iter().filter(|&&v| g.degree(v) == 0).count() as f64 / ids.len() as f64),
            pct(big_n as f64 / ids.len() as f64),
            f(mean_steps, 2),
            p90.map_or("–".into(), |p| p.to_string()),
            format!("{}{}", far.0, if exact { "" } else { " (sampled)" }),
            format!("{} → {}", lex.word(far.1), lex.word(far.2)),
        ]);
    }
    t.note(format!(
        "Distances are between words of the same length inside that length's largest component, from up to {max_sources} BFS sources per length; \"(sampled)\" marks a lower bound."
    ));
    t
}

/// How much does restricting the dictionary to common words change the game?
pub fn study_frequency(
    lex: &Lexicon,
    rules: Rules,
    lens: &[usize],
    per_len: usize,
    seed: u64,
) -> Table {
    const ENDPOINT_ZIPF: Zipf = 4.0;
    const THRESHOLDS: [Zipf; 8] = [0.0, 1.0, 2.0, 2.5, 3.0, 3.5, 4.0, 4.5];
    let mut t = Table::new(
        format!("Dictionary restricted to words with Zipf ≥ T ({rules} rules)"),
        &[
            "len",
            "T",
            "words",
            "mean degree",
            "isolated",
            "pairs connected",
            "mean steps",
            "extra steps vs full",
            "pairs lost vs full",
        ],
    );
    let pairs = same_length_pairs(lex, lens, ENDPOINT_ZIPF, per_len, seed);
    let full = Graph::build(lex, rules);
    let full_steps: Vec<u16> = pair_steps(&full, &pairs);
    for &l in lens {
        for &th in THRESHOLDS.iter().filter(|&&th| th <= ENDPOINT_ZIPF) {
            let sub = lex.filtered(Filter {
                min_zipf: th,
                ..Filter::default()
            });
            let g = Graph::build(&sub, rules);
            let ids = pool(&sub, Some(l), f32::NEG_INFINITY);
            let mapped: Vec<(usize, (u32, u32))> = pairs
                .iter()
                .enumerate()
                .filter(|(_, (a, _))| lex.codes[*a as usize].len() == l)
                .filter_map(|(i, &(a, b))| {
                    Some((
                        i,
                        (
                            sub.id(lex.codes[a as usize])?,
                            sub.id(lex.codes[b as usize])?,
                        ),
                    ))
                })
                .collect();
            let steps = pair_steps(&g, &mapped.iter().map(|x| x.1).collect::<Vec<_>>());
            let reach: Vec<(u16, u16)> = mapped
                .iter()
                .zip(&steps)
                .filter(|(_, &s)| s != UNREACHED)
                .map(|((i, _), &s)| (s, full_steps[*i]))
                .collect();
            let full_reach = mapped
                .iter()
                .filter(|(i, _)| full_steps[*i] != UNREACHED)
                .count();
            t.row(vec![
                l.to_string(),
                f(f64::from(th), 1),
                ids.len().to_string(),
                f(
                    mean(&ids.iter().map(|&v| g.degree(v) as f64).collect::<Vec<_>>()),
                    1,
                ),
                pct(ids.iter().filter(|&&v| g.degree(v) == 0).count() as f64
                    / ids.len().max(1) as f64),
                pct(reach.len() as f64 / mapped.len().max(1) as f64),
                f(
                    mean(&reach.iter().map(|r| f64::from(r.0)).collect::<Vec<_>>()),
                    2,
                ),
                f(
                    mean(
                        &reach
                            .iter()
                            .map(|r| f64::from(r.0 - r.1))
                            .collect::<Vec<_>>(),
                    ),
                    2,
                ),
                pct(1.0 - reach.len() as f64 / full_reach.max(1) as f64),
            ]);
        }
    }
    t.note(format!(
        "{per_len} random same-length pairs per length, both words Zipf ≥ {ENDPOINT_ZIPF} so every pair survives every threshold. Zipf 3 ≈ once per million words; 0 = absent from wordfreq."
    ));
    t
}

fn pair_steps(g: &Graph, pairs: &[(u32, u32)]) -> Vec<u16> {
    pairs
        .par_iter()
        .map_init(
            || None::<(u32, Vec<u16>)>,
            |cache, &(a, b)| {
                if !g.connected(a, b) {
                    return UNREACHED;
                }
                if cache.as_ref().is_none_or(|c| c.0 != a) {
                    *cache = Some((a, distances(g, a)));
                }
                cache.as_ref().map_or(UNREACHED, |c| c.1[b as usize])
            },
        )
        .collect()
}

/// Same pairs under each rule set: what do insertion, deletion and swaps buy?
pub fn study_rules(lex: &Lexicon, lens: &[usize], per_len: usize, seed: u64) -> Table {
    let mut t = Table::new(
        "Rule variants on the same word pairs",
        &[
            "rules",
            "build ms",
            "edges",
            "largest comp.",
            "same-len connected",
            "mean steps",
            "steps − letters differ",
            "steps saved vs sub",
            "cross-len connected",
            "cross-len mean steps",
        ],
    );
    let same = same_length_pairs(lex, lens, 4.0, per_len, seed);
    let mut rng = ChaCha8Rng::seed_from_u64(seed ^ 0x5eed);
    let familiar = pool(lex, None, 4.0);
    let cross: Vec<(u32, u32)> = pairs_from(&familiar, per_len * lens.len() * 4, &mut rng)
        .into_iter()
        .filter(|&(a, b)| {
            let (la, lb) = (lex.codes[a as usize].len(), lex.codes[b as usize].len());
            la != lb && la.abs_diff(lb) <= 2 && lens.contains(&la) && lens.contains(&lb)
        })
        .take(per_len * lens.len())
        .collect();
    let classic = pair_steps(&Graph::build(lex, Rules::CLASSIC), &same);
    let sets: Vec<Rules> = ["sub", "sub,swap", "edit", "all"]
        .iter()
        .filter_map(|s| s.parse().ok())
        .collect();
    for rules in sets {
        let start = Instant::now();
        let g = Graph::build(lex, rules);
        let ms = start.elapsed().as_secs_f64() * 1e3;
        let steps = pair_steps(&g, &same);
        let ok: Vec<usize> = (0..same.len()).filter(|&i| steps[i] != UNREACHED).collect();
        let detour: Vec<f64> = ok
            .iter()
            .map(|&i| {
                let (a, b) = same[i];
                let letters = Rules {
                    swap: false,
                    ..rules
                };
                f64::from(steps[i])
                    - f64::from(
                        letters.edit_lower_bound(lex.codes[a as usize], lex.codes[b as usize]),
                    )
            })
            .collect();
        let saved: Vec<f64> = ok
            .iter()
            .filter(|&&i| classic[i] != UNREACHED)
            .map(|&i| f64::from(classic[i]) - f64::from(steps[i]))
            .collect();
        let cs = pair_steps(&g, &cross);
        let cok: Vec<f64> = cs
            .iter()
            .filter(|&&s| s != UNREACHED)
            .map(|&s| f64::from(s))
            .collect();
        let giant = g.giant().map_or(0, |c| g.component_sizes[c as usize]);
        t.row(vec![
            rules.to_string(),
            f(ms, 0),
            g.edges().to_string(),
            pct(f64::from(giant) / g.n() as f64),
            pct(ok.len() as f64 / same.len() as f64),
            f(
                mean(&ok.iter().map(|&i| f64::from(steps[i])).collect::<Vec<_>>()),
                2,
            ),
            f(mean(&detour), 2),
            f(mean(&saved), 2),
            pct(cok.len() as f64 / cross.len().max(1) as f64),
            f(mean(&cok), 2),
        ]);
    }
    t.note(format!(
        "{} same-length and {} cross-length pairs (lengths differ by 1–2), all words Zipf ≥ 4. Letters differ = edit distance with substitution (and insert/delete where allowed) but no swaps, so swaps can make it negative. Build time is wall-clock on all cores.",
        same.len(),
        cross.len()
    ));
    t
}

/// Anatomy of shortest ladders: how often the dictionary forces detours, and how often an obscure word is needed.
pub fn study_anatomy(
    lex: &Lexicon,
    g: &Graph,
    lens: &[usize],
    per_len: usize,
    familiar: Zipf,
    seed: u64,
) -> Table {
    let mut t = Table::new(
        format!(
            "Shortest-ladder anatomy ({} rules, familiar = Zipf ≥ {familiar})",
            g.rules
        ),
        &[
            "len",
            "pairs",
            "mean steps",
            "detour 0",
            "detour 1",
            "detour 2",
            "detour ≥3",
            "optimal ladders (median)",
            "needs unfamiliar word",
            "extra steps if familiar-only",
            "no familiar ladder",
        ],
    );
    for &l in lens {
        let pairs: Vec<(u32, u32)> = same_length_pairs(lex, &[l], 4.0, per_len, seed)
            .into_iter()
            .filter(|&(a, b)| g.connected(a, b))
            .collect();
        let fs: Vec<Features> = pairs
            .par_iter()
            .filter_map(|&(a, b)| features(g, lex, a, b, familiar))
            .collect();
        if fs.is_empty() {
            continue;
        }
        let n = fs.len() as f64;
        let share =
            |p: &dyn Fn(&Features) -> bool| pct(fs.iter().filter(|x| p(x)).count() as f64 / n);
        let extra: Vec<f64> = fs
            .iter()
            .filter_map(|x| x.familiar_steps.map(|s| f64::from(s - x.steps)))
            .collect();
        t.row(vec![
            l.to_string(),
            fs.len().to_string(),
            f(
                mean(&fs.iter().map(|x| f64::from(x.steps)).collect::<Vec<_>>()),
                2,
            ),
            share(&|x| x.detour == 0),
            share(&|x| x.detour == 1),
            share(&|x| x.detour == 2),
            share(&|x| x.detour >= 3),
            f(
                quantile(
                    &fs.iter().map(|x| x.optimal_ladders).collect::<Vec<_>>(),
                    0.5,
                ),
                0,
            ),
            share(&|x| x.bottleneck_zipf < familiar),
            f(mean(&extra), 2),
            share(&|x| x.familiar_steps.is_none()),
        ]);
    }
    t.note("Pairs of Zipf ≥ 4 words that are connected. \"Needs unfamiliar word\": every shortest ladder passes through a word below the familiar threshold.");
    t
}

#[derive(Serialize)]
pub struct BenchRow {
    pub rules: String,
    pub algo: String,
    pub queries: usize,
    pub mean_expanded: f64,
    pub mean_us: f64,
}

/// Times each search algorithm on the same reachable pairs, plus graph builders and the unreachable-pair shortcut.
pub fn bench(
    lex: &Lexicon,
    rule_sets: &[Rules],
    lens: &[usize],
    per_len: usize,
    landmarks: usize,
    seed: u64,
) -> Vec<Table> {
    let mut build = Table::new(
        "Graph construction (wall-clock)",
        &["rules", "builder", "ms", "edges"],
    );
    let mut search = Table::new(
        "Search algorithms on the same reachable pairs (single thread)",
        &[
            "rules",
            "algorithm",
            "queries",
            "mean expanded",
            "mean µs/query",
            "vs bfs",
            "start bound ÷ steps",
        ],
    );
    let mut unreachable = Table::new(
        "Unreachable pairs: cost of discovering there is no ladder",
        &[
            "rules",
            "pairs",
            "bfs µs (no component check)",
            "bidir µs (no component check)",
            "with component check µs",
        ],
    );
    for &rules in rule_sets {
        for builder in [Builder::Generate, Builder::Buckets] {
            let start = Instant::now();
            let g = Graph::build_with(lex, rules, builder);
            build.row(vec![
                rules.to_string(),
                format!("{builder:?}"),
                f(start.elapsed().as_secs_f64() * 1e3, 0),
                g.edges().to_string(),
            ]);
        }
        let g = Graph::build(lex, rules);
        let all = same_length_pairs(lex, lens, 3.0, per_len, seed);
        let (reach, unreach): (Vec<_>, Vec<_>) =
            all.into_iter().partition(|&(a, b)| g.connected(a, b));
        let start = Instant::now();
        let mut s = Searcher::new(&g, lex).with_landmarks(landmarks);
        search.note(format!(
            "{rules}: {landmarks} ALT landmarks selected in {} ms.",
            f(start.elapsed().as_secs_f64() * 1e3, 0)
        ));
        let mut bfs_us = f64::NAN;
        for algo in [Algo::Bfs, Algo::Bidir, Algo::Astar, Algo::Alt, Algo::Oracle] {
            let mut expanded = 0u64;
            let start = Instant::now();
            for &(a, b) in &reach {
                expanded += s.solve(algo, a, b).expanded;
            }
            let us = start.elapsed().as_secs_f64() * 1e6 / reach.len().max(1) as f64;
            if algo == Algo::Bfs {
                bfs_us = us;
            }
            let tightness: Vec<f64> = reach
                .iter()
                .filter_map(|&(a, b)| {
                    let steps = s.solve(Algo::Bidir, a, b).steps()? as f64;
                    let (ca, cb) = (lex.codes[a as usize], lex.codes[b as usize]);
                    let edit = f64::from(rules.edit_lower_bound(ca, cb));
                    let alt = s
                        .landmarks
                        .as_ref()
                        .map_or(0.0, |l| f64::from(l.bound(a, b)));
                    match algo {
                        Algo::Astar => Some(edit / steps),
                        Algo::Alt => Some(edit.max(alt) / steps),
                        _ => None,
                    }
                })
                .collect();
            let timed = algo != Algo::Oracle;
            search.row(vec![
                rules.to_string(),
                format!("{algo:?}").to_lowercase(),
                reach.len().to_string(),
                f(expanded as f64 / reach.len().max(1) as f64, 1),
                if timed { f(us, 1) } else { "–".into() },
                if timed {
                    format!("{}×", f(bfs_us / us, 1))
                } else {
                    "–".into()
                },
                match algo {
                    Algo::Oracle => "1.00".into(),
                    _ if tightness.is_empty() => "–".into(),
                    _ => f(mean(&tightness), 2),
                },
            ]);
        }
        let time = |s: &mut Searcher, algo: Algo, check: bool| {
            s.check_components = check;
            let start = Instant::now();
            unreach.iter().for_each(|&(a, b)| {
                s.solve(algo, a, b);
            });
            s.check_components = true;
            f(
                start.elapsed().as_secs_f64() * 1e6 / unreach.len().max(1) as f64,
                1,
            )
        };
        unreachable.row(vec![
            rules.to_string(),
            unreach.len().to_string(),
            time(&mut s, Algo::Bfs, false),
            time(&mut s, Algo::Bidir, false),
            time(&mut s, Algo::Bidir, true),
        ]);
    }
    search.note("Oracle uses the true distance as its heuristic; its expansion count is the floor for any A* heuristic and its time (which includes a full BFS) is not shown.");
    vec![build, search, unreachable]
}

#[derive(Clone, Debug, Serialize)]
pub struct Item {
    pub seed: u64,
    pub features: Features,
    pub solve_rate: f64,
    pub control_solve_rate: f64,
    pub personas: Vec<crate::sim::Outcome>,
}

/// A player who knows every word: the control for "does frequency matter beyond vocabulary?".
pub const LEXICON_PERSONA: Persona = Persona {
    name: "lexicon",
    vocab_mid: f32::NEG_INFINITY,
    lookahead: false,
    noise: 0.3,
    patience: 25,
};

pub fn difficulty_items(
    lex: &Lexicon,
    g: &Graph,
    seeds: std::ops::Range<u64>,
    familiar: Zipf,
    trials: u32,
) -> Vec<Item> {
    let pools: Vec<(usize, Vec<u32>)> = (3..=6).map(|l| (l, pool(lex, Some(l), 3.5))).collect();
    seeds
        .into_par_iter()
        .filter_map(|seed| {
            let mut rng = ChaCha8Rng::seed_from_u64(seed);
            let (_, p) = &pools[rng.gen_range(0..pools.len())];
            let &a = p.choose(&mut rng)?;
            let da = distances(g, a);
            let targets: Vec<u32> = p
                .iter()
                .copied()
                .filter(|&b| (2..=10).contains(&da[b as usize]))
                .collect();
            let &b = targets.choose(&mut rng)?;
            let personas = simulate(g, lex, a, b, &PERSONAS, trials, seed);
            let control = simulate(g, lex, a, b, &[LEXICON_PERSONA], trials, seed);
            Some(Item {
                seed,
                features: features(g, lex, a, b, familiar)?,
                solve_rate: f64::from(mean_solve_rate(&personas)),
                control_solve_rate: f64::from(control[0].solve_rate),
                personas,
            })
        })
        .collect()
}

pub type Target = fn(&Item) -> f64;

pub const FEATURES: [&str; 8] = [
    "steps",
    "detour",
    "ln optimal ladders",
    "branching",
    "len",
    "bottleneck zipf",
    "familiar extra steps",
    "min endpoint zipf",
];
const STRUCTURE: usize = 5;

pub fn feature_row(x: &Features) -> Vec<f64> {
    vec![
        f64::from(x.steps),
        f64::from(x.detour),
        x.optimal_ladders.ln(),
        f64::from(x.branching),
        x.len as f64,
        f64::from(x.bottleneck_zipf),
        f64::from(x.familiar_steps.map_or(6, |s| (s - x.steps).min(6))),
        f64::from(x.start_zipf.min(x.target_zipf)),
    ]
}

pub struct Models {
    pub names: [&'static str; 3],
    pub betas: Vec<Vec<f64>>,
}

fn columns(rows: &[Vec<f64>], k: usize) -> Vec<Vec<f64>> {
    rows.iter().map(|r| r[..k].to_vec()).collect()
}

const MODEL_WIDTHS: [usize; 3] = [1, STRUCTURE, FEATURES.len()];

pub fn fit(items: &[Item], target: Target) -> Models {
    let rows: Vec<Vec<f64>> = items.iter().map(|i| feature_row(&i.features)).collect();
    let y: Vec<f64> = items.iter().map(target).collect();
    Models {
        names: ["steps only", "structure", "structure + frequency"],
        betas: MODEL_WIDTHS
            .iter()
            .map(|&k| ols(&columns(&rows, k), &y))
            .collect(),
    }
}

pub fn model_scores(models: &Models, items: &[Item], target: Target) -> Vec<(f64, f64)> {
    let rows: Vec<Vec<f64>> = items.iter().map(|i| feature_row(&i.features)).collect();
    let y: Vec<f64> = items.iter().map(target).collect();
    models
        .betas
        .iter()
        .zip(MODEL_WIDTHS)
        .map(|(beta, k)| {
            let pred: Vec<f64> = columns(&rows, k).iter().map(|r| predict(beta, r)).collect();
            (r2(&pred, &y), spearman(&pred, &y))
        })
        .collect()
}

/// 5-fold cross-validated R² for each model, on the given items only.
pub fn cross_validated(items: &[Item], target: Target) -> Vec<f64> {
    let rows: Vec<Vec<f64>> = items.iter().map(|i| feature_row(&i.features)).collect();
    let y: Vec<f64> = items.iter().map(target).collect();
    MODEL_WIDTHS
        .iter()
        .map(|&k| {
            let x = columns(&rows, k);
            let mut pred = vec![0.0; y.len()];
            for fold in 0..5 {
                let train: Vec<usize> = (0..y.len()).filter(|i| i % 5 != fold).collect();
                let beta = ols(
                    &train.iter().map(|&i| x[i].clone()).collect::<Vec<_>>(),
                    &train.iter().map(|&i| y[i]).collect::<Vec<_>>(),
                );
                (0..y.len())
                    .filter(|i| i % 5 == fold)
                    .for_each(|i| pred[i] = predict(&beta, &x[i]));
            }
            r2(&pred, &y)
        })
        .collect()
}

/// 95% bootstrap interval (over puzzles) of R²(model `hi`) − R²(model `lo`).
pub fn bootstrap_gain(
    models: &Models,
    items: &[Item],
    target: Target,
    lo: usize,
    hi: usize,
    seed: u64,
) -> (f64, f64, f64) {
    let rows: Vec<Vec<f64>> = items.iter().map(|i| feature_row(&i.features)).collect();
    let y: Vec<f64> = items.iter().map(target).collect();
    let pred = |m: usize| -> Vec<f64> {
        columns(&rows, MODEL_WIDTHS[m])
            .iter()
            .map(|r| predict(&models.betas[m], r))
            .collect()
    };
    let (pl, ph) = (pred(lo), pred(hi));
    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    let mut gains: Vec<f64> = (0..2000)
        .map(|_| {
            let idx: Vec<usize> = (0..y.len()).map(|_| rng.gen_range(0..y.len())).collect();
            let pick = |v: &[f64]| idx.iter().map(|&i| v[i]).collect::<Vec<_>>();
            let yy = pick(&y);
            r2(&pick(&ph), &yy) - r2(&pick(&pl), &yy)
        })
        .collect();
    gains.sort_by(f64::total_cmp);
    let point = r2(&ph, &y) - r2(&pl, &y);
    (point, gains[50], gains[1949])
}

/// Strata with fewer puzzles than this are left out of the within-steps correlation.
pub const MIN_STRATUM: usize = 25;

/// Spearman ρ inside each group of puzzles with the same ladder length, averaged with weights = group size.
pub fn within_steps_spearman(
    items: &[Item],
    x: impl Fn(&Item) -> f64,
    y: impl Fn(&Item) -> f64,
) -> f64 {
    let mut groups: std::collections::BTreeMap<u32, Vec<&Item>> = Default::default();
    items
        .iter()
        .for_each(|i| groups.entry(i.features.steps).or_default().push(i));
    let (sum, n) = groups
        .values()
        .filter(|g| g.len() >= MIN_STRATUM)
        .map(|g| {
            let rho = spearman(
                &g.iter().map(|&i| x(i)).collect::<Vec<_>>(),
                &g.iter().map(|&i| y(i)).collect::<Vec<_>>(),
            );
            (rho, g.len() as f64)
        })
        .filter(|(rho, _)| !rho.is_nan())
        .fold((0.0, 0.0), |(s, n), (rho, w)| (s + rho * w, n + w));
    sum / n
}

pub fn correlation_table(items: &[Item]) -> Table {
    let mut t = Table::new(
        format!(
            "Spearman correlation of each feature with simulated solve rate ({} puzzles)",
            items.len()
        ),
        &[
            "feature",
            "vs mean solve rate",
            "same, within equal steps",
            "vs lexicon player",
            "lexicon player, within equal steps",
        ],
    );
    let solve = |i: &Item| i.solve_rate;
    let control = |i: &Item| i.control_solve_rate;
    for (k, name) in FEATURES.iter().enumerate() {
        let x = |i: &Item| feature_row(&i.features)[k];
        let col: Vec<f64> = items.iter().map(x).collect();
        let pooled =
            |y: &dyn Fn(&Item) -> f64| spearman(&col, &items.iter().map(y).collect::<Vec<_>>());
        t.row(vec![
            name.to_string(),
            f(pooled(&solve), 3),
            f(within_steps_spearman(items, x, solve), 3),
            f(pooled(&control), 3),
            f(within_steps_spearman(items, x, control), 3),
        ]);
    }
    t.note(format!(
        "Mean solve rate averages the novice, casual and expert personas. \"Within equal steps\" is the size-weighted mean of ρ inside each ladder length with ≥ {MIN_STRATUM} puzzles, so it shows what a feature adds once length is fixed."
    ));
    t
}
