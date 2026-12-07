use crate::game::Pair;
use crate::graph::Graph;
use crate::lexicon::{Lexicon, WordId, Zipf};
use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;
use rustc_hash::FxHashSet;
use serde::Serialize;
use std::num::NonZeroU32;

/// A model player. It knows a word with probability `sigmoid((zipf - vocab_mid) / VOCAB_SLOPE)`,
/// steps to the known unvisited neighbour with the lowest edit bound to the target (optionally the best
/// one move further), plus `noise` × uniform minus a small bonus for common words; it backtracks at
/// dead ends, wins once the target is adjacent, and gives up after `patience` moves.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Persona {
    pub name: &'static str,
    pub vocab_mid: Zipf,
    pub lookahead: bool,
    pub noise: f32,
    pub patience: u32,
}

const VOCAB_SLOPE: f32 = 0.5;

pub const PERSONAS: [Persona; 3] = [
    Persona {
        name: "novice",
        vocab_mid: Zipf::of(4.0),
        lookahead: false,
        noise: 0.6,
        patience: 20,
    },
    Persona {
        name: "casual",
        vocab_mid: Zipf::of(3.0),
        lookahead: false,
        noise: 0.3,
        patience: 25,
    },
    Persona {
        name: "expert",
        vocab_mid: Zipf::of(2.0),
        lookahead: true,
        noise: 0.1,
        patience: 30,
    },
];

/// A player who knows every word: the control for "does frequency matter beyond vocabulary?".
pub const LEXICON_PERSONA: Persona = Persona {
    name: "lexicon",
    vocab_mid: Zipf::NEVER,
    lookahead: false,
    noise: 0.3,
    patience: 25,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Play {
    Solved { moves: u32 },
    GaveUp,
}

fn mix(mut x: u64) -> u64 {
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
    x ^ (x >> 31)
}

impl Persona {
    pub fn knows(&self, zipf: Zipf, word: WordId, seed: u64) -> bool {
        let u = (mix(seed ^ mix(word.index() as u64)) >> 11) as f32 / (1u64 << 53) as f32;
        u < 1.0 / (1.0 + (-(zipf.get() - self.vocab_mid.get()) / VOCAB_SLOPE).exp())
    }

    pub fn play(&self, g: &Graph, lex: &Lexicon, pair: Pair, seed: u64) -> Play {
        let (a, b) = (pair.start(), pair.target());
        let mut rng = ChaCha8Rng::seed_from_u64(seed);
        let t = lex.code(b);
        let h = |w: WordId| {
            g.rules()
                .lower_bound(lex.code(w), t)
                .map_or(f32::INFINITY, |x| x as f32)
        };
        let known = |w: WordId| w == b || self.knows(lex.zipf(w), w, seed);
        let mut visited = FxHashSet::from_iter([a]);
        let mut stack = vec![a];
        let mut moves = 0;
        while moves < self.patience {
            let Some(&cur) = stack.last() else { break };
            moves += 1;
            if g.neighbors(cur).contains(&b) {
                return Play::Solved { moves };
            }
            let score = |w: WordId| match self.lookahead {
                false => h(w),
                true => g
                    .neighbors(w)
                    .iter()
                    .filter(|&&x| !visited.contains(&x) && known(x))
                    .map(|&x| 1.0 + h(x))
                    .fold(h(w), f32::min),
            };
            let pick = g
                .neighbors(cur)
                .iter()
                .copied()
                .filter(|&w| !visited.contains(&w) && known(w))
                .map(|w| {
                    (
                        score(w) + self.noise * rng.gen::<f32>() - 0.01 * lex.zipf(w).get(),
                        w,
                    )
                })
                .min_by(|x, y| x.0.total_cmp(&y.0));
            match pick {
                Some((_, w)) => {
                    visited.insert(w);
                    stack.push(w);
                }
                None => {
                    stack.pop();
                }
            }
        }
        Play::GaveUp
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Outcome {
    pub persona: &'static str,
    pub solve_rate: f32,
    pub mean_moves_when_solved: Option<f32>,
}

/// Plays `trials` games per persona, each with a different vocabulary sample and noise stream.
pub fn simulate(
    g: &Graph,
    lex: &Lexicon,
    pair: Pair,
    personas: &[Persona],
    trials: NonZeroU32,
    seed: u64,
) -> Vec<Outcome> {
    personas
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let solved: Vec<u32> = (0..trials.get())
                .filter_map(|k| {
                    match p.play(
                        g,
                        lex,
                        pair,
                        mix(seed ^ mix((i as u64) << 32 | u64::from(k))),
                    ) {
                        Play::Solved { moves } => Some(moves),
                        Play::GaveUp => None,
                    }
                })
                .collect();
            Outcome {
                persona: p.name,
                solve_rate: solved.len() as f32 / trials.get() as f32,
                mean_moves_when_solved: (!solved.is_empty())
                    .then(|| solved.iter().map(|&m| m as f32).sum::<f32>() / solved.len() as f32),
            }
        })
        .collect()
}

/// Mean solve rate over the panel; `None` for an empty panel.
pub fn mean_solve_rate(outcomes: &[Outcome]) -> Option<f32> {
    (!outcomes.is_empty())
        .then(|| outcomes.iter().map(|o| o.solve_rate).sum::<f32>() / outcomes.len() as f32)
}
