use crate::graph::Graph;
use crate::lexicon::{Lexicon, Zipf};
use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;
use rustc_hash::FxHashSet;
use serde::Serialize;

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
        vocab_mid: 4.0,
        lookahead: false,
        noise: 0.6,
        patience: 20,
    },
    Persona {
        name: "casual",
        vocab_mid: 3.0,
        lookahead: false,
        noise: 0.3,
        patience: 25,
    },
    Persona {
        name: "expert",
        vocab_mid: 2.0,
        lookahead: true,
        noise: 0.1,
        patience: 30,
    },
];

#[derive(Clone, Copy, Debug, Default, Serialize)]
pub struct Play {
    pub solved: bool,
    pub moves: u32,
}

fn mix(mut x: u64) -> u64 {
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
    x ^ (x >> 31)
}

impl Persona {
    pub fn knows(&self, zipf: Zipf, word: u32, seed: u64) -> bool {
        let u = (mix(seed ^ mix(u64::from(word))) >> 11) as f32 / (1u64 << 53) as f32;
        u < 1.0 / (1.0 + (-(zipf - self.vocab_mid) / VOCAB_SLOPE).exp())
    }

    pub fn play(&self, g: &Graph, lex: &Lexicon, a: u32, b: u32, seed: u64) -> Play {
        let mut rng = ChaCha8Rng::seed_from_u64(seed);
        let t = lex.codes[b as usize];
        let h = |w: u32| g.rules.edit_lower_bound(lex.codes[w as usize], t) as f32;
        let known = |w: u32| w == b || self.knows(lex.zipf_of(w), w, seed);
        let mut visited = FxHashSet::from_iter([a]);
        let mut stack = vec![a];
        let mut moves = 0;
        while moves < self.patience {
            let Some(&cur) = stack.last() else { break };
            moves += 1;
            if g.neighbors(cur).contains(&b) {
                return Play {
                    solved: true,
                    moves,
                };
            }
            let score = |w: u32| match self.lookahead {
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
                        score(w) + self.noise * rng.gen::<f32>() - 0.01 * lex.zipf_of(w),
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
        Play {
            solved: false,
            moves,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Outcome {
    pub persona: &'static str,
    pub solve_rate: f32,
    pub mean_moves_when_solved: f32,
}

/// Plays `trials` games per persona, each with a different vocabulary sample and noise stream.
pub fn simulate(
    g: &Graph,
    lex: &Lexicon,
    a: u32,
    b: u32,
    personas: &[Persona],
    trials: u32,
    seed: u64,
) -> Vec<Outcome> {
    personas
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let plays: Vec<Play> = (0..trials)
                .map(|k| {
                    p.play(
                        g,
                        lex,
                        a,
                        b,
                        mix(seed ^ mix((i as u64) << 32 | u64::from(k))),
                    )
                })
                .collect();
            let solved: Vec<&Play> = plays.iter().filter(|x| x.solved).collect();
            Outcome {
                persona: p.name,
                solve_rate: solved.len() as f32 / trials as f32,
                mean_moves_when_solved: match solved.len() {
                    0 => f32::NAN,
                    n => solved.iter().map(|x| x.moves as f32).sum::<f32>() / n as f32,
                },
            }
        })
        .collect()
}

pub fn mean_solve_rate(outcomes: &[Outcome]) -> f32 {
    outcomes.iter().map(|o| o.solve_rate).sum::<f32>() / outcomes.len().max(1) as f32
}
