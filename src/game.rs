use crate::graph::Graph;
use crate::lexicon::{Lexicon, WordId, Zipf};
use crate::search::{distances, Searcher};
use crate::sim::{mean_solve_rate, simulate, Outcome, PERSONAS};
use rand::seq::SliceRandom;
use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;
use rustc_hash::FxHashSet;
use serde::Serialize;
use std::num::NonZeroU32;
use std::ops::RangeInclusive;

/// A start and a different target word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pair {
    start: WordId,
    target: WordId,
}

impl Pair {
    pub fn new(start: WordId, target: WordId) -> Option<Pair> {
        (start != target).then_some(Pair { start, target })
    }

    pub fn start(self) -> WordId {
        self.start
    }

    pub fn target(self) -> WordId {
        self.target
    }
}

/// Puzzle features computed from the graph and word frequencies, without simulated players.
#[derive(Clone, Debug, Serialize)]
pub struct Features {
    pub start: String,
    pub target: String,
    pub len: usize,
    /// Fewest moves (shortest ladder length).
    pub steps: u32,
    /// Letters to change ignoring the dictionary (see `Rules::letters_to_change`).
    pub letters: u32,
    /// `steps - letters`: extra moves the dictionary forces. Negative when swaps beat letter-by-letter changes.
    pub detour: i32,
    /// Number of distinct shortest ladders.
    pub optimal_ladders: f64,
    /// Distinct intermediate words that lie on some shortest ladder.
    pub optimal_words: u32,
    /// Best achievable rarest-word Zipf over the shortest ladders (`None`: one-step puzzle, no intermediate word).
    pub bottleneck_zipf: Option<Zipf>,
    /// Fewest moves when every intermediate word is at or above the familiar threshold (`None` if impossible).
    pub familiar_steps: Option<u32>,
    /// Mean degree of the words on shortest ladders: how many options each step offers.
    pub branching: f32,
    pub start_zipf: Zipf,
    pub target_zipf: Zipf,
}

fn max_bottleneck(x: Option<Zipf>, y: Option<Zipf>) -> Option<Zipf> {
    match (x, y) {
        (Some(p), Some(q)) => Some(if q > p { q } else { p }),
        _ => None,
    }
}

/// `None` when no ladder connects the pair.
pub fn features(g: &Graph, lex: &Lexicon, pair: Pair, familiar: Zipf) -> Option<Features> {
    let (a, b) = (pair.start(), pair.target());
    let da = distances(g, a);
    let db = distances(g, b);
    let steps = da.get(b)?;
    let letters = g.rules().letters_to_change(lex.code(a), lex.code(b))?;
    let mut layers: Vec<Vec<WordId>> = vec![Vec::new(); steps as usize + 1];
    for v in g.ids() {
        if let (Some(x), Some(y)) = (da.get(v), db.get(v)) {
            if x + y == steps {
                layers[x as usize].push(v);
            }
        }
    }
    let mut count = vec![0f64; g.n()];
    let mut best: Vec<Option<Zipf>> = vec![None; g.n()];
    count[a.index()] = 1.0;
    for (k, layer) in layers.iter().enumerate().skip(1) {
        for &v in layer {
            let preds: Vec<WordId> = g
                .neighbors(v)
                .iter()
                .copied()
                .filter(|&u| da.get(u) == Some(k as u16 - 1) && count[u.index()] > 0.0)
                .collect();
            count[v.index()] = preds.iter().map(|u| count[u.index()]).sum();
            let reach = preds
                .iter()
                .map(|u| best[u.index()])
                .reduce(max_bottleneck)
                .flatten();
            best[v.index()] = match (v == b, reach) {
                (true, r) => r,
                (false, Some(r)) if r < lex.zipf(v) => Some(r),
                (false, _) => Some(lex.zipf(v)),
            };
        }
    }
    let on_path: Vec<WordId> = layers.iter().flatten().copied().collect();
    Some(Features {
        start: lex.word(a),
        target: lex.word(b),
        len: lex.code(a).len(),
        steps: u32::from(steps),
        letters,
        detour: i32::from(steps) - letters as i32,
        optimal_ladders: count[b.index()],
        optimal_words: on_path.len().saturating_sub(2) as u32,
        bottleneck_zipf: best[b.index()],
        familiar_steps: restricted_distance(g, pair, |v| lex.zipf(v) >= familiar),
        branching: on_path.iter().map(|&v| g.degree(v) as f32).sum::<f32>() / on_path.len() as f32,
        start_zipf: lex.zipf(a),
        target_zipf: lex.zipf(b),
    })
}

/// Fewest moves from start to target when every intermediate word satisfies `allowed`.
pub fn restricted_distance(g: &Graph, pair: Pair, allowed: impl Fn(WordId) -> bool) -> Option<u32> {
    let (a, b) = (pair.start(), pair.target());
    let mut seen = FxHashSet::from_iter([a]);
    let mut frontier = vec![a];
    let mut d = 0;
    while !frontier.is_empty() {
        if frontier.contains(&b) {
            return Some(d);
        }
        d += 1;
        frontier = frontier
            .iter()
            .flat_map(|&v| g.neighbors(v))
            .copied()
            .filter(|&w| (w == b || allowed(w)) && seen.insert(w))
            .collect();
    }
    None
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "cli", derive(clap::ValueEnum))]
pub enum Tier {
    Easy,
    Medium,
    Hard,
    Expert,
    /// Almost no simulated player solves it. `gen` only produces these when asked.
    Unfair,
}

impl Tier {
    pub fn of(solve_rate: f32) -> Tier {
        match solve_rate {
            r if r >= 0.85 => Tier::Easy,
            r if r >= 0.6 => Tier::Medium,
            r if r >= 0.3 => Tier::Hard,
            r if r >= 0.1 => Tier::Expert,
            _ => Tier::Unfair,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Puzzle {
    pub tier: Tier,
    pub solve_rate: f32,
    pub features: Features,
    pub example: Vec<String>,
    pub personas: Vec<Outcome>,
}

#[derive(Clone, Debug)]
pub struct GenSpec {
    pub len: usize,
    pub tier: Option<Tier>,
    /// Start and target must be at least this familiar.
    pub endpoint_zipf: Zipf,
    /// Threshold for the familiar-only ladder feature.
    pub familiar: Zipf,
    pub steps: RangeInclusive<u32>,
    pub trials: NonZeroU32,
    pub max_attempts: u32,
}

/// Features, simulated panel and the most familiar shortest ladder; `None` when no ladder exists.
pub fn rate(g: &Graph, lex: &Lexicon, pair: Pair, spec: &GenSpec, seed: u64) -> Option<Puzzle> {
    let features = features(g, lex, pair, spec.familiar)?;
    let personas = simulate(g, lex, pair, &PERSONAS, spec.trials, seed);
    let solve_rate = mean_solve_rate(&personas)?;
    let example = Searcher::new(g, lex)
        .familiar_shortest(pair.start(), pair.target())?
        .spelled(lex);
    Some(Puzzle {
        tier: Tier::of(solve_rate),
        solve_rate,
        features,
        example,
        personas,
    })
}

/// Draws a familiar start word, then a familiar target within the step range, until the simulated tier
/// matches (any tier but Unfair if none is requested) or `max_attempts` runs out.
pub fn generate(g: &Graph, lex: &Lexicon, spec: &GenSpec, seed: u64) -> Option<Puzzle> {
    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    let pool: Vec<WordId> = lex
        .words_of_len(spec.len, spec.endpoint_zipf)
        .into_iter()
        .filter(|&v| g.degree(v) > 0)
        .collect();
    for _ in 0..spec.max_attempts {
        let &a = pool.choose(&mut rng)?;
        let da = distances(g, a);
        let targets: Vec<WordId> = pool
            .iter()
            .copied()
            .filter(|&b| {
                da.get(b)
                    .is_some_and(|d| spec.steps.contains(&u32::from(d)))
            })
            .collect();
        let Some(pair) = targets.choose(&mut rng).and_then(|&b| Pair::new(a, b)) else {
            continue;
        };
        let Some(puzzle) = rate(g, lex, pair, spec, rng.gen()) else {
            continue;
        };
        if spec
            .tier
            .map_or(puzzle.tier != Tier::Unfair, |t| t == puzzle.tier)
        {
            return Some(puzzle);
        }
    }
    None
}
