use crate::game::{features, Features, Pair};
use crate::graph::{Builder, Graph};
use crate::lexicon::{Filter, Lexicon, WordId, Zipf};
use crate::report::{f, mean, pct, quantile, r2, spearman, Linear, Table};
use crate::rules::Rules;
use crate::search::{distances, fold_sources, Algo, Distances, Searcher};
use crate::sim::{mean_solve_rate, simulate, LEXICON_PERSONA, PERSONAS};
use anyhow::{bail, ensure, Context, Result};
use rand::seq::SliceRandom;
use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;
use rayon::prelude::*;
use serde::Serialize;
use std::cmp::Reverse;
use std::num::NonZeroU32;
use std::ops::Range;
use std::time::Instant;

fn pairs_from(pool: &[WordId], n: usize, rng: &mut ChaCha8Rng) -> Vec<Pair> {
    if pool.len() < 2 {
        return Vec::new();
    }
    (0..n)
        .filter_map(|_| {
            let two = rand::seq::index::sample(rng, pool.len(), 2);
            Pair::new(pool[two.index(0)], pool[two.index(1)])
        })
        .collect()
}

pub fn same_length_pairs(
    lex: &Lexicon,
    lens: &[usize],
    min_zipf: Zipf,
    per_len: usize,
    seed: u64,
) -> Vec<Pair> {
    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    lens.iter()
        .flat_map(|&l| pairs_from(&lex.words_of_len(l, min_zipf), per_len, &mut rng))
        .collect()
}

fn share(n: usize, of: usize) -> Option<f64> {
    (of > 0).then(|| n as f64 / of as f64)
}

fn mean_degree(g: &Graph, ids: &[WordId]) -> Option<f64> {
    mean(&ids.iter().map(|&v| g.degree(v) as f64).collect::<Vec<_>>())
}

fn isolated(g: &Graph, ids: &[WordId]) -> Option<f64> {
    share(ids.iter().filter(|&&v| g.degree(v) == 0).count(), ids.len())
}

#[derive(Clone, Copy)]
struct Far {
    steps: u16,
    from: WordId,
    to: WordId,
}

fn farther(x: Option<Far>, y: Option<Far>) -> Option<Far> {
    match (x, y) {
        (Some(a), Some(b)) => Some(if b.steps > a.steps { b } else { a }),
        (a, b) => a.or(b),
    }
}

/// Per word length: size, degree, isolation, largest component share, and the hop-distance profile.
pub fn stats(lex: &Lexicon, g: &Graph, lens: &[usize], max_sources: usize, seed: u64) -> Table {
    let mut t = Table::new(
        format!(
            "Graph structure ({} rules, {} words, {} edges)",
            g.rules(),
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
            "longest shortest ladder",
            "example",
        ],
    );
    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    for &l in lens {
        let ids = lex.words_of_len(l, Zipf::NEVER);
        let mut per_comp = rustc_hash::FxHashMap::default();
        ids.iter()
            .for_each(|&v| *per_comp.entry(g.component(v)).or_insert(0usize) += 1);
        let Some((&big, &big_n)) = per_comp.iter().max_by_key(|(&c, &n)| (n, Reverse(c))) else {
            continue;
        };
        let members: Vec<WordId> = ids
            .iter()
            .copied()
            .filter(|&v| g.component(v) == big)
            .collect();
        let mut sources = members.clone();
        sources.shuffle(&mut rng);
        sources.truncate(max_sources);
        let (hist, far) = fold_sources(
            g,
            &sources,
            || (vec![0u64; 64], None::<Far>),
            |(mut h, mut far), s, d: &Distances| {
                for (v, x) in d.iter().filter(|&(v, x)| x > 0 && lex.code(v).len() == l) {
                    h[(x as usize).min(63)] += 1;
                    far = farther(
                        far,
                        Some(Far {
                            steps: x,
                            from: s,
                            to: v,
                        }),
                    );
                }
                (h, far)
            },
            |(a, fa), (b, fb)| {
                (
                    a.iter().zip(&b).map(|(x, y)| x + y).collect(),
                    farther(fa, fb),
                )
            },
        );
        let total: u64 = hist.iter().sum();
        let mean_steps = (total > 0).then(|| {
            hist.iter()
                .enumerate()
                .map(|(d, &c)| d as f64 * c as f64)
                .sum::<f64>()
                / total as f64
        });
        let mut acc = 0;
        let p90 = (total > 0)
            .then(|| {
                hist.iter().position(|&c| {
                    acc += c;
                    acc as f64 >= 0.9 * total as f64
                })
            })
            .flatten();
        let exact = sources.len() == members.len();
        t.row(vec![
            l.to_string(),
            ids.len().to_string(),
            f(mean_degree(g, &ids), 1),
            pct(isolated(g, &ids)),
            pct(share(big_n, ids.len())),
            f(mean_steps, 2),
            p90.map_or("–".into(), |p| p.to_string()),
            far.map_or("–".into(), |x| {
                format!("{}{}", x.steps, if exact { "" } else { " (sampled)" })
            }),
            far.map_or("–".into(), |x| {
                format!("{} → {}", lex.word(x.from), lex.word(x.to))
            }),
        ]);
    }
    t.note(format!(
        "Distances are between words of the same length inside that length's largest component, from up to {max_sources} BFS sources per length; \"(sampled)\" marks a lower bound; unmarked values are exact."
    ));
    t
}

/// Hop counts for each pair, reusing one BFS per run of pairs with the same start.
fn pair_steps(g: &Graph, pairs: &[Pair]) -> Vec<Option<u16>> {
    pairs
        .par_iter()
        .map_init(
            || None::<(WordId, Distances)>,
            |cache, &p| {
                if !g.connected(p.start(), p.target()) {
                    return None;
                }
                if cache.as_ref().is_none_or(|c| c.0 != p.start()) {
                    *cache = Some((p.start(), distances(g, p.start())));
                }
                cache.as_ref()?.1.get(p.target())
            },
        )
        .collect()
}

pub fn study_frequency(
    lex: &Lexicon,
    rules: Rules,
    lens: &[usize],
    per_len: usize,
    seed: u64,
) -> Result<Table> {
    const ENDPOINT_ZIPF: Zipf = Zipf::of(4.0);
    const THRESHOLDS: [f32; 7] = [0.0, 1.0, 2.0, 2.5, 3.0, 3.5, 4.0];
    ensure!(
        !lens.is_empty(),
        "no word lengths in range; the frequency study uses lengths 3–6"
    );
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
    let full_steps = pair_steps(&Graph::build(lex, rules), &pairs);
    for &l in lens {
        for th in THRESHOLDS.map(Zipf::of) {
            let sub = lex.filtered(&Filter {
                min_zipf: th,
                ..Filter::default()
            });
            let g = Graph::build(&sub, rules);
            let ids = sub.words_of_len(l, Zipf::NEVER);
            let mapped: Vec<(Option<u16>, Pair)> = pairs
                .iter()
                .zip(&full_steps)
                .filter(|(p, _)| lex.code(p.start()).len() == l)
                .filter_map(|(p, &full)| {
                    let a = sub.find(lex.code(p.start()))?;
                    let b = sub.find(lex.code(p.target()))?;
                    Some((full, Pair::new(a, b)?))
                })
                .collect();
            let steps = pair_steps(&g, &mapped.iter().map(|x| x.1).collect::<Vec<_>>());
            let reach: Vec<(u16, u16)> = mapped
                .iter()
                .zip(&steps)
                .filter_map(|((full, _), s)| Some(((*s)?, (*full)?)))
                .collect();
            let full_reach = mapped.iter().filter(|(full, _)| full.is_some()).count();
            t.row(vec![
                l.to_string(),
                f(f64::from(th.get()), 1),
                ids.len().to_string(),
                f(mean_degree(&g, &ids), 1),
                pct(isolated(&g, &ids)),
                pct(share(steps.iter().flatten().count(), mapped.len())),
                f(
                    mean(&reach.iter().map(|r| f64::from(r.0)).collect::<Vec<_>>()),
                    2,
                ),
                f(
                    mean(
                        &reach
                            .iter()
                            .map(|r| f64::from(r.0) - f64::from(r.1))
                            .collect::<Vec<_>>(),
                    ),
                    2,
                ),
                pct(share(reach.len(), full_reach).map(|s| 1.0 - s)),
            ]);
        }
    }
    t.note(format!(
        "{per_len} random same-length pairs per length, both words Zipf ≥ {ENDPOINT_ZIPF} so every pair survives every threshold. Zipf 3 ≈ once per million words; 0 = absent from wordfreq."
    ));
    Ok(t)
}

pub fn study_rules(lex: &Lexicon, lens: &[usize], per_len: usize, seed: u64) -> Result<Table> {
    ensure!(
        !lens.is_empty(),
        "no word lengths in range; the rules study uses lengths 3–8"
    );
    let mut t = Table::new(
        "Rule variants on the same word pairs",
        &[
            "rules",
            "build ms",
            "edges",
            "largest comp.",
            "same-len connected",
            "mean steps",
            "steps − letters to change",
            "steps saved vs sub",
            "cross-len connected",
            "cross-len mean steps",
        ],
    );
    let familiar = Zipf::of(4.0);
    let same = same_length_pairs(lex, lens, familiar, per_len, seed);
    let mut rng = ChaCha8Rng::seed_from_u64(seed ^ 0x5eed);
    let pool: Vec<WordId> = lex.ids().filter(|&v| lex.zipf(v) >= familiar).collect();
    let cross: Vec<Pair> = pairs_from(&pool, per_len * lens.len() * 4, &mut rng)
        .into_iter()
        .filter(|p| {
            let (la, lb) = (lex.code(p.start()).len(), lex.code(p.target()).len());
            la != lb && la.abs_diff(lb) <= 2 && lens.contains(&la) && lens.contains(&lb)
        })
        .take(per_len * lens.len())
        .collect();
    let classic = pair_steps(&Graph::build(lex, Rules::CLASSIC), &same);
    for rules in ["sub", "sub,swap", "edit", "all"].map(|s| s.parse::<Rules>()) {
        let rules = rules?;
        let start = Instant::now();
        let g = Graph::build(lex, rules);
        let ms = start.elapsed().as_secs_f64() * 1e3;
        let steps = pair_steps(&g, &same);
        let ok: Vec<(Pair, u16, Option<u16>)> = same
            .iter()
            .zip(&steps)
            .zip(&classic)
            .filter_map(|((&p, &s), &c)| Some((p, s?, c)))
            .collect();
        let detour: Vec<f64> = ok
            .iter()
            .filter_map(|&(p, s, _)| {
                let letters = rules.letters_to_change(lex.code(p.start()), lex.code(p.target()))?;
                Some(f64::from(s) - f64::from(letters))
            })
            .collect();
        let saved: Vec<f64> = ok
            .iter()
            .filter_map(|&(_, s, c)| Some(f64::from(c?) - f64::from(s)))
            .collect();
        let cross_steps: Vec<f64> = pair_steps(&g, &cross)
            .into_iter()
            .flatten()
            .map(f64::from)
            .collect();
        let giant = g.giant().map_or(0, |c| g.component_size(c));
        t.row(vec![
            rules.to_string(),
            f(ms, 0),
            g.edges().to_string(),
            pct(share(giant as usize, g.n())),
            pct(share(ok.len(), same.len())),
            f(
                mean(&ok.iter().map(|x| f64::from(x.1)).collect::<Vec<_>>()),
                2,
            ),
            f(mean(&detour), 2),
            f(mean(&saved), 2),
            pct(share(cross_steps.len(), cross.len())),
            f(mean(&cross_steps), 2),
        ]);
    }
    t.note(format!(
        "{} same-length and {} cross-length pairs (lengths differ by 1–2), all words Zipf ≥ 4. Letters to change = Hamming distance, or Levenshtein where insert/delete is allowed; swaps are not counted, so they can make the difference negative. Build time is wall-clock on all cores.",
        same.len(),
        cross.len()
    ));
    Ok(t)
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
            g.rules()
        ),
        &[
            "len",
            "pairs",
            "mean steps",
            "detour ≤ 0",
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
        let fs: Vec<Features> = same_length_pairs(lex, &[l], Zipf::of(4.0), per_len, seed)
            .into_par_iter()
            .filter_map(|p| features(g, lex, p, familiar))
            .collect();
        if fs.is_empty() {
            continue;
        }
        let rate = |p: &dyn Fn(&Features) -> bool| {
            pct(share(fs.iter().filter(|x| p(x)).count(), fs.len()))
        };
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
            rate(&|x| x.detour <= 0),
            rate(&|x| x.detour == 1),
            rate(&|x| x.detour == 2),
            rate(&|x| x.detour >= 3),
            f(
                quantile(
                    &fs.iter().map(|x| x.optimal_ladders).collect::<Vec<_>>(),
                    0.5,
                ),
                1,
            ),
            rate(&|x| x.bottleneck_zipf.is_some_and(|z| z < familiar)),
            f(mean(&extra), 2),
            rate(&|x| x.familiar_steps.is_none()),
        ]);
    }
    t.note("Pairs of Zipf ≥ 4 words that are connected. Detour = steps − letters to change. \"Needs unfamiliar word\": every shortest ladder passes through a word below the familiar threshold.");
    t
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
    let per_query =
        |start: Instant, n: usize| share(1, n).map(|s| start.elapsed().as_secs_f64() * 1e6 * s);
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
        let (reach, unreach): (Vec<Pair>, Vec<Pair>) =
            same_length_pairs(lex, lens, Zipf::of(3.0), per_len, seed)
                .into_iter()
                .partition(|p| g.connected(p.start(), p.target()));
        let start = Instant::now();
        let mut s = Searcher::new(&g, lex).with_landmarks(landmarks);
        search.note(format!(
            "{rules}: {landmarks} ALT landmarks selected in {} ms.",
            f(start.elapsed().as_secs_f64() * 1e3, 0)
        ));
        let mut bfs_us = None;
        for algo in [Algo::Bfs, Algo::Bidir, Algo::Astar, Algo::Alt, Algo::Oracle] {
            let start = Instant::now();
            let expanded: u64 = reach
                .iter()
                .map(|p| s.solve(algo, p.start(), p.target()).expanded)
                .sum();
            let us = per_query(start, reach.len());
            if algo == Algo::Bfs {
                bfs_us = us;
            }
            let tightness: Vec<f64> = reach
                .iter()
                .filter_map(|p| {
                    let (a, b) = (p.start(), p.target());
                    let steps = f64::from(s.solve(Algo::Bidir, a, b).ladder?.steps());
                    let edit = f64::from(rules.lower_bound(lex.code(a), lex.code(b))?);
                    let alt = f64::from(s.landmarks.as_ref()?.bound(a, b));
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
                f(share(expanded as usize, reach.len()), 1),
                if timed { f(us, 1) } else { "–".into() },
                match (timed, bfs_us, us) {
                    (true, Some(b), Some(u)) => format!("{}×", f(b / u, 1)),
                    _ => "–".into(),
                },
                match algo {
                    Algo::Oracle => "1.00".into(),
                    _ => f(mean(&tightness), 2),
                },
            ]);
        }
        let mut time = |algo: Algo, check: bool| {
            s.check_components = check;
            let start = Instant::now();
            unreach.iter().for_each(|p| {
                s.solve(algo, p.start(), p.target());
            });
            s.check_components = true;
            f(per_query(start, unreach.len()), 1)
        };
        unreachable.row(vec![
            rules.to_string(),
            unreach.len().to_string(),
            time(Algo::Bfs, false),
            time(Algo::Bidir, false),
            time(Algo::Bidir, true),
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

/// Everything that decides which puzzles a difficulty run produces and how they are scored.
#[derive(Clone, Debug, Serialize)]
pub struct DifficultySetup {
    pub lens: Vec<usize>,
    pub endpoint_zipf: Zipf,
    pub steps: (u32, u32),
    pub familiar: Zipf,
    pub trials: u32,
}

impl DifficultySetup {
    pub fn new(familiar: Zipf, trials: NonZeroU32) -> DifficultySetup {
        DifficultySetup {
            lens: (3..=6).collect(),
            endpoint_zipf: Zipf::of(3.5),
            steps: (2, 10),
            familiar,
            trials: trials.get(),
        }
    }
}

pub fn difficulty_items(
    lex: &Lexicon,
    g: &Graph,
    seeds: Range<u64>,
    setup: &DifficultySetup,
) -> Result<Vec<Item>> {
    let trials = NonZeroU32::new(setup.trials).context("trials must be positive")?;
    let pools: Vec<Vec<WordId>> = setup
        .lens
        .iter()
        .map(|&l| lex.words_of_len(l, setup.endpoint_zipf))
        .collect();
    ensure!(
        pools.iter().any(|p| p.len() >= 2),
        "the lexicon has no {}–{} letter words at Zipf ≥ {}; check --lens, --min-zipf and --freq",
        setup.lens[0],
        setup.lens[setup.lens.len() - 1],
        setup.endpoint_zipf
    );
    let steps = setup.steps.0..=setup.steps.1;
    Ok(seeds
        .into_par_iter()
        .filter_map(|seed| {
            let mut rng = ChaCha8Rng::seed_from_u64(seed);
            let p = &pools[rng.gen_range(0..pools.len())];
            let &a = p.choose(&mut rng)?;
            let da = distances(g, a);
            let targets: Vec<WordId> = p
                .iter()
                .copied()
                .filter(|&b| da.get(b).is_some_and(|d| steps.contains(&u32::from(d))))
                .collect();
            let pair = Pair::new(a, *targets.choose(&mut rng)?)?;
            let personas = simulate(g, lex, pair, &PERSONAS, trials, seed);
            let control = simulate(g, lex, pair, &[LEXICON_PERSONA], trials, seed);
            Some(Item {
                seed,
                features: features(g, lex, pair, setup.familiar)?,
                solve_rate: f64::from(mean_solve_rate(&personas)?),
                control_solve_rate: f64::from(mean_solve_rate(&control)?),
                personas,
            })
        })
        .collect())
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

/// Stand-in for the rarest-word feature on one-step puzzles, which have no intermediate word.
const NO_INTERMEDIATE: f64 = 8.0;
const MODEL_NAMES: [&str; 3] = ["steps only", "structure", "structure + frequency"];
const MODEL_WIDTHS: [usize; 3] = [1, 5, FEATURES.len()];
const FOLDS: usize = 5;
pub const MIN_ITEMS: usize = 2 * FOLDS;

pub fn feature_row(x: &Features) -> Vec<f64> {
    let endpoint = if x.start_zipf < x.target_zipf {
        x.start_zipf
    } else {
        x.target_zipf
    };
    vec![
        f64::from(x.steps),
        f64::from(x.detour),
        x.optimal_ladders.ln(),
        f64::from(x.branching),
        x.len as f64,
        x.bottleneck_zipf
            .map_or(NO_INTERMEDIATE, |z| f64::from(z.get())),
        f64::from(x.familiar_steps.map_or(6, |s| (s - x.steps).min(6))),
        f64::from(endpoint.get()),
    ]
}

fn columns(rows: &[Vec<f64>], k: usize) -> Vec<Vec<f64>> {
    rows.iter().map(|r| r[..k].to_vec()).collect()
}

fn design(items: &[Item], target: Target) -> (Vec<Vec<f64>>, Vec<f64>) {
    (
        items.iter().map(|i| feature_row(&i.features)).collect(),
        items.iter().map(target).collect(),
    )
}

pub struct Models {
    pub names: [&'static str; 3],
    fits: Vec<Linear>,
}

impl Models {
    pub fn fit(items: &[Item], target: Target) -> Result<Models> {
        ensure!(
            items.len() >= MIN_ITEMS,
            "need at least {MIN_ITEMS} puzzles to fit models, got {}",
            items.len()
        );
        let (rows, y) = design(items, target);
        let fits = MODEL_WIDTHS
            .iter()
            .zip(MODEL_NAMES)
            .map(|(&k, name)| {
                Linear::fit(&columns(&rows, k), &y)
                    .with_context(|| format!("`{name}` model is singular on these puzzles"))
            })
            .collect::<Result<_>>()?;
        Ok(Models {
            names: MODEL_NAMES,
            fits,
        })
    }

    fn predictions(&self, rows: &[Vec<f64>], m: usize) -> Vec<f64> {
        columns(rows, MODEL_WIDTHS[m])
            .iter()
            .map(|r| self.fits[m].predict(r))
            .collect()
    }

    /// (R², Spearman) of each model on `items`.
    pub fn scores(&self, items: &[Item], target: Target) -> Vec<(Option<f64>, Option<f64>)> {
        let (rows, y) = design(items, target);
        (0..self.fits.len())
            .map(|m| {
                let pred = self.predictions(&rows, m);
                (r2(&pred, &y), spearman(&pred, &y))
            })
            .collect()
    }

    /// R²(model `hi`) − R²(model `lo`) and its 95% bootstrap interval over puzzles, fitted models held fixed.
    pub fn bootstrap_gain(
        &self,
        items: &[Item],
        target: Target,
        lo: usize,
        hi: usize,
        seed: u64,
    ) -> Option<(f64, f64, f64)> {
        let (rows, y) = design(items, target);
        let (pl, ph) = (self.predictions(&rows, lo), self.predictions(&rows, hi));
        let gain = |idx: &[usize]| {
            let pick = |v: &[f64]| idx.iter().map(|&i| v[i]).collect::<Vec<_>>();
            let yy = pick(&y);
            Some(r2(&pick(&ph), &yy)? - r2(&pick(&pl), &yy)?)
        };
        let mut rng = ChaCha8Rng::seed_from_u64(seed);
        let mut gains: Vec<f64> = (0..2000)
            .filter_map(|_| {
                gain(
                    &(0..y.len())
                        .map(|_| rng.gen_range(0..y.len()))
                        .collect::<Vec<_>>(),
                )
            })
            .collect();
        gains.sort_by(f64::total_cmp);
        let point = gain(&(0..y.len()).collect::<Vec<_>>())?;
        Some((point, quantile(&gains, 0.025)?, quantile(&gains, 0.975)?))
    }
}

/// 5-fold cross-validated R² for each model, on the given items only.
pub fn cross_validated(items: &[Item], target: Target) -> Result<Vec<Option<f64>>> {
    ensure!(
        items.len() >= MIN_ITEMS,
        "need at least {MIN_ITEMS} puzzles to cross-validate, got {}",
        items.len()
    );
    let (rows, y) = design(items, target);
    MODEL_WIDTHS
        .iter()
        .map(|&k| {
            let x = columns(&rows, k);
            let mut pred = vec![0.0; y.len()];
            for fold in 0..FOLDS {
                let train: Vec<usize> = (0..y.len()).filter(|i| i % FOLDS != fold).collect();
                let Some(model) = Linear::fit(
                    &train.iter().map(|&i| x[i].clone()).collect::<Vec<_>>(),
                    &train.iter().map(|&i| y[i]).collect::<Vec<_>>(),
                ) else {
                    bail!("a cross-validation fold is singular");
                };
                (0..y.len())
                    .filter(|i| i % FOLDS == fold)
                    .for_each(|i| pred[i] = model.predict(&x[i]));
            }
            Ok(r2(&pred, &y))
        })
        .collect()
}

pub const MIN_STRATUM: usize = 25;

/// Spearman ρ inside each group of puzzles with the same ladder length, averaged with weights = group size.
pub fn within_steps_spearman(
    items: &[Item],
    x: impl Fn(&Item) -> f64,
    y: impl Fn(&Item) -> f64,
) -> Option<f64> {
    let mut groups: std::collections::BTreeMap<u32, Vec<&Item>> = Default::default();
    items
        .iter()
        .for_each(|i| groups.entry(i.features.steps).or_default().push(i));
    let (sum, n) = groups
        .values()
        .filter(|g| g.len() >= MIN_STRATUM)
        .filter_map(|g| {
            let rho = spearman(
                &g.iter().map(|&i| x(i)).collect::<Vec<_>>(),
                &g.iter().map(|&i| y(i)).collect::<Vec<_>>(),
            )?;
            Some((rho, g.len() as f64))
        })
        .fold((0.0, 0.0), |(s, n), (rho, w)| (s + rho * w, n + w));
    (n > 0.0).then(|| sum / n)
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
