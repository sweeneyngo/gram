use crate::graph::Graph;
use crate::lexicon::{Lexicon, Zipf};
use crate::search::{distances, UNREACHED};
use crate::sim::{mean_solve_rate, simulate, Outcome, PERSONAS};
use rand::seq::SliceRandom;
use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;
use serde::Serialize;

/// Stand-in for "rarest intermediate word" when a ladder has no intermediate words.
pub const NO_INTERMEDIATE: Zipf = 8.0;

/// Puzzle features computed from the graph and word frequencies, without simulated players.
#[derive(Clone, Debug, Serialize)]
pub struct Features {
    pub start: String,
    pub target: String,
    pub len: usize,
    /// Fewest moves (shortest ladder length).
    pub steps: u32,
    /// Moves needed if every string were a word (a lower bound when swaps are allowed).
    pub edit: u32,
    /// `steps - edit`: extra moves the dictionary forces.
    pub detour: u32,
    /// Number of distinct shortest ladders.
    pub optimal_ladders: f64,
    /// Distinct intermediate words that lie on some shortest ladder.
    pub optimal_words: u32,
    /// Best achievable rarest-word Zipf over the shortest ladders (higher = an optimal ladder of common words exists).
    pub bottleneck_zipf: Zipf,
    /// Fewest moves when every intermediate word is at or above the familiar threshold (`None` if impossible).
    pub familiar_steps: Option<u32>,
    /// Mean degree of the words on shortest ladders: how many options each step offers.
    pub branching: f32,
    pub start_zipf: Zipf,
    pub target_zipf: Zipf,
}

pub fn features(g: &Graph, lex: &Lexicon, a: u32, b: u32, familiar: Zipf) -> Option<Features> {
    let da = distances(g, a);
    let db = distances(g, b);
    let steps = da[b as usize];
    if steps == UNREACHED {
        return None;
    }
    let mut layers: Vec<Vec<u32>> = vec![Vec::new(); steps as usize + 1];
    (0..g.n() as u32)
        .filter(|&v| da[v as usize] != UNREACHED && db[v as usize] != UNREACHED)
        .filter(|&v| da[v as usize] + db[v as usize] == steps)
        .for_each(|v| layers[da[v as usize] as usize].push(v));
    let mut count = vec![0f64; g.n()];
    let mut best = vec![f32::NEG_INFINITY; g.n()];
    count[a as usize] = 1.0;
    best[a as usize] = f32::INFINITY;
    for (k, layer) in layers.iter().enumerate().skip(1) {
        for &v in layer {
            let preds = g
                .neighbors(v)
                .iter()
                .filter(|&&u| da[u as usize] as usize == k - 1 && count[u as usize] > 0.0);
            let (c, bn) = preds.fold((0.0, f32::NEG_INFINITY), |(c, bn), &u| {
                (c + count[u as usize], bn.max(best[u as usize]))
            });
            count[v as usize] = c;
            best[v as usize] = if v == b { bn } else { bn.min(lex.zipf_of(v)) };
        }
    }
    let on_path: Vec<u32> = layers.iter().flatten().copied().collect();
    let familiar_steps = restricted_distance(g, a, b, |v| lex.zipf_of(v) >= familiar);
    let edit = g
        .rules
        .edit_lower_bound(lex.codes[a as usize], lex.codes[b as usize]);
    let steps = u32::from(steps);
    Some(Features {
        start: lex.word(a),
        target: lex.word(b),
        len: lex.codes[a as usize].len(),
        steps,
        edit,
        detour: steps - edit,
        optimal_ladders: count[b as usize],
        optimal_words: on_path.len().saturating_sub(2) as u32,
        bottleneck_zipf: match best[b as usize] {
            f32::INFINITY => NO_INTERMEDIATE,
            z => z,
        },
        familiar_steps,
        branching: on_path.iter().map(|&v| g.degree(v) as f32).sum::<f32>() / on_path.len() as f32,
        start_zipf: lex.zipf_of(a),
        target_zipf: lex.zipf_of(b),
    })
}

/// Fewest moves from `a` to `b` when every intermediate word satisfies `allowed`.
pub fn restricted_distance(
    g: &Graph,
    a: u32,
    b: u32,
    allowed: impl Fn(u32) -> bool,
) -> Option<u32> {
    let mut seen = rustc_hash::FxHashSet::from_iter([a]);
    let mut frontier = vec![a];
    let mut d = 0;
    while !frontier.is_empty() {
        if frontier.contains(&b) {
            return Some(d);
        }
        d += 1;
        let mut next = Vec::new();
        for &v in &frontier {
            for &w in g.neighbors(v) {
                if (w == b || allowed(w)) && seen.insert(w) {
                    next.push(w);
                }
            }
        }
        frontier = next;
    }
    None
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum, Serialize)]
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

#[derive(Clone, Copy, Debug)]
pub struct GenSpec {
    pub len: usize,
    pub tier: Option<Tier>,
    /// Start and target must be at least this familiar.
    pub endpoint_zipf: Zipf,
    /// Threshold for the familiar-only ladder feature.
    pub familiar: Zipf,
    pub min_steps: u32,
    pub max_steps: u32,
    pub trials: u32,
    pub max_attempts: u32,
}

pub fn rate(g: &Graph, lex: &Lexicon, a: u32, b: u32, spec: &GenSpec, seed: u64) -> Option<Puzzle> {
    let features = features(g, lex, a, b, spec.familiar)?;
    let personas = simulate(g, lex, a, b, &PERSONAS, spec.trials, seed);
    let solve_rate = mean_solve_rate(&personas);
    let mut s = crate::search::Searcher::new(g, lex);
    let example = s
        .familiar_shortest(a, b)
        .unwrap_or_default()
        .into_iter()
        .map(|v| lex.word(v))
        .collect();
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
    let pool: Vec<u32> = (0..lex.len() as u32)
        .filter(|&v| {
            lex.codes[v as usize].len() == spec.len
                && lex.zipf_of(v) >= spec.endpoint_zipf
                && g.degree(v) > 0
        })
        .collect();
    for _ in 0..spec.max_attempts {
        let &a = pool.choose(&mut rng)?;
        let da = distances(g, a);
        let targets: Vec<u32> = pool
            .iter()
            .copied()
            .filter(|&b| (spec.min_steps..=spec.max_steps).contains(&u32::from(da[b as usize])))
            .collect();
        let Some(&b) = targets.choose(&mut rng) else {
            continue;
        };
        let puzzle = rate(g, lex, a, b, spec, rng.gen())?;
        if spec
            .tier
            .map_or(puzzle.tier != Tier::Unfair, |t| t == puzzle.tier)
        {
            return Some(puzzle);
        }
    }
    None
}
