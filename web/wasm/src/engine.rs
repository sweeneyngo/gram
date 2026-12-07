use gram::game::{self, Features, GenSpec, Pair, Tier};
use gram::graph::{ComponentId, Graph};
use gram::lexicon::{Filter, Lexicon, WordId, Zipf};
use gram::rules::Rules;
use gram::search::{distances, Searcher};
use gram::word::Code;
use rustc_hash::FxHashMap;
use serde::Serialize;
use std::cell::RefCell;
use std::num::NonZeroU32;
use std::rc::Rc;

const FAMILIAR: Zipf = Zipf::of(3.0);
const ENDPOINT: Zipf = Zipf::of(3.5);
const COMMON: Zipf = Zipf::of(4.0);
const LAYER_CAP: usize = 10;
const TRIALS: NonZeroU32 = NonZeroU32::new(32).unwrap();
const THRESHOLDS: [f32; 17] = [
    0.0, 0.25, 0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0, 2.25, 2.5, 2.75, 3.0, 3.25, 3.5, 3.75, 4.0,
];

struct View {
    lex: Lexicon,
    graph: Graph,
}

impl View {
    fn find(&self, word: &str) -> Result<WordId, String> {
        let code = Code::encode(word.trim())
            .ok_or_else(|| format!("“{word}” isn't a word of a–z letters"))?;
        self.lex
            .find(code)
            .ok_or_else(|| format!("“{word}” isn't in the dictionary"))
    }
}

pub struct Engine {
    full: Lexicon,
    views: RefCell<FxHashMap<(Rules, u32), Rc<View>>>,
}

#[derive(Serialize)]
pub struct Node {
    word: String,
    zipf: Zipf,
    on_example: bool,
}

#[derive(Serialize)]
pub struct Dag {
    layers: Vec<Vec<Node>>,
    cut: Vec<usize>,
    edges: Vec<[usize; 3]>,
}

#[derive(Serialize)]
pub struct Found {
    features: Features,
    example: Vec<String>,
    dag: Dag,
}

#[derive(Serialize)]
pub struct Solved {
    letters: Option<u32>,
    found: Option<Found>,
}

#[derive(Serialize)]
pub struct Puzzle {
    start: String,
    target: String,
    steps: u32,
    letters: u32,
    tier: Tier,
    solve_rate: f32,
    example: Vec<String>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MoveCheck {
    Ok,
    Unknown,
    Same,
    NotAMove,
}

#[derive(Serialize)]
pub struct Point {
    t: f32,
    words: usize,
    connected: f64,
}

#[derive(Serialize)]
pub struct Curve {
    len: usize,
    endpoints: usize,
    points: Vec<Point>,
}

fn tier(name: &str) -> Result<Tier, String> {
    match name {
        "easy" => Ok(Tier::Easy),
        "medium" => Ok(Tier::Medium),
        "hard" => Ok(Tier::Hard),
        "expert" => Ok(Tier::Expert),
        other => Err(format!("unknown tier “{other}”")),
    }
}

fn dag(v: &View, pair: Pair, example: &[WordId]) -> Dag {
    let (da, db) = (
        distances(&v.graph, pair.start()),
        distances(&v.graph, pair.target()),
    );
    let steps = da.get(pair.target()).unwrap_or_default();
    let mut layers: Vec<Vec<WordId>> = vec![Vec::new(); usize::from(steps) + 1];
    da.iter()
        .filter(|&(w, x)| db.get(w).is_some_and(|y| x + y == steps))
        .for_each(|(w, x)| layers[usize::from(x)].push(w));
    let cut = layers
        .iter()
        .map(|l| l.len().saturating_sub(LAYER_CAP))
        .collect();
    for layer in &mut layers {
        layer.sort_by(|&x, &y| {
            (!example.contains(&x))
                .cmp(&!example.contains(&y))
                .then(v.lex.zipf(y).get().total_cmp(&v.lex.zipf(x).get()))
        });
        layer.truncate(LAYER_CAP);
    }
    let edges = layers
        .windows(2)
        .enumerate()
        .flat_map(|(k, pair)| {
            let next: FxHashMap<WordId, usize> =
                pair[1].iter().enumerate().map(|(j, &w)| (w, j)).collect();
            let mut out = Vec::new();
            for (i, &u) in pair[0].iter().enumerate() {
                out.extend(
                    v.graph
                        .neighbors(u)
                        .iter()
                        .filter_map(|w| next.get(w))
                        .map(|&j| [k, i, j]),
                );
            }
            out
        })
        .collect();
    let node = |w: WordId| Node {
        word: v.lex.word(w),
        zipf: v.lex.zipf(w),
        on_example: example.contains(&w),
    };
    Dag {
        layers: layers
            .into_iter()
            .map(|l| l.into_iter().map(node).collect())
            .collect(),
        cut,
        edges,
    }
}

fn connected_share(g: &Graph, ends: &[WordId]) -> f64 {
    let mut per: FxHashMap<ComponentId, u64> = FxHashMap::default();
    ends.iter()
        .for_each(|&w| *per.entry(g.component(w)).or_default() += 1);
    let n = ends.len() as u64;
    let linked: u64 = per.values().map(|c| c * (c - 1)).sum();
    if n < 2 {
        0.0
    } else {
        linked as f64 / (n * (n - 1)) as f64
    }
}

impl Engine {
    pub fn new(tsv: &str) -> Engine {
        Engine {
            full: Lexicon::parse_tsv(tsv, &Filter::default()),
            views: RefCell::default(),
        }
    }

    pub fn words(&self) -> usize {
        self.full.len()
    }

    fn view(&self, rules: Rules, min_zipf: Zipf) -> Rc<View> {
        let key = (rules, min_zipf.get().to_bits());
        let build = || {
            let lex = self.full.filtered(&Filter {
                min_zipf,
                ..Filter::default()
            });
            let graph = Graph::build(&lex, rules);
            Rc::new(View { lex, graph })
        };
        Rc::clone(self.views.borrow_mut().entry(key).or_insert_with(build))
    }

    pub fn solve(
        &self,
        from: &str,
        to: &str,
        rules: Rules,
        min_zipf: Zipf,
    ) -> Result<Solved, String> {
        let v = self.view(rules, min_zipf);
        let pair = Pair::new(v.find(from)?, v.find(to)?).ok_or("pick two different words")?;
        let letters = rules.letters_to_change(v.lex.code(pair.start()), v.lex.code(pair.target()));
        let found = game::features(&v.graph, &v.lex, pair, FAMILIAR).map(|features| {
            let ladder =
                Searcher::new(&v.graph, &v.lex).familiar_shortest(pair.start(), pair.target());
            let ids = ladder
                .as_ref()
                .map(|l| l.words().to_vec())
                .unwrap_or_default();
            Found {
                features,
                example: ladder.map(|l| l.spelled(&v.lex)).unwrap_or_default(),
                dag: dag(&v, pair, &ids),
            }
        });
        Ok(Solved { letters, found })
    }

    pub fn puzzle(&self, tier_name: &str, len: usize, seed: u64) -> Result<Option<Puzzle>, String> {
        let v = self.view(Rules::CLASSIC, Zipf::NEVER);
        let spec = GenSpec {
            len,
            tier: Some(tier(tier_name)?),
            endpoint_zipf: ENDPOINT,
            familiar: FAMILIAR,
            steps: 3..=10,
            trials: TRIALS,
            max_attempts: 300,
        };
        Ok(
            game::generate(&v.graph, &v.lex, &spec, seed).map(|p| Puzzle {
                start: p.features.start,
                target: p.features.target,
                steps: p.features.steps,
                letters: p.features.letters,
                tier: p.tier,
                solve_rate: p.solve_rate,
                example: p.example,
            }),
        )
    }

    pub fn check_move(&self, current: &str, next: &str) -> MoveCheck {
        let v = self.view(Rules::CLASSIC, Zipf::NEVER);
        match (v.find(current), v.find(next)) {
            (_, Err(_)) | (Err(_), _) => MoveCheck::Unknown,
            (Ok(a), Ok(b)) if a == b => MoveCheck::Same,
            (Ok(a), Ok(b)) if Rules::CLASSIC.is_move(v.lex.code(a), v.lex.code(b)) => MoveCheck::Ok,
            _ => MoveCheck::NotAMove,
        }
    }

    pub fn ladder(&self, from: &str, to: &str) -> Result<Option<Vec<String>>, String> {
        let v = self.view(Rules::CLASSIC, Zipf::NEVER);
        let (a, b) = (v.find(from)?, v.find(to)?);
        Ok(Searcher::new(&v.graph, &v.lex)
            .familiar_shortest(a, b)
            .map(|l| l.spelled(&v.lex)))
    }

    /// Per word length, the share of pairs of `COMMON` words still connected when the dictionary keeps only
    /// words at or above each of `THRESHOLDS`.
    pub fn percolation(&self, rules: Rules) -> Vec<Curve> {
        let lens: Vec<usize> = (3..=6)
            .filter(|&n| !self.full.words_of_len(n, COMMON).is_empty())
            .collect();
        let views: Vec<(f32, Rc<View>)> = THRESHOLDS
            .iter()
            .map(|&t| (t, self.view(rules, Zipf::of(t))))
            .collect();
        lens.into_iter()
            .map(|len| Curve {
                len,
                endpoints: self.full.words_of_len(len, COMMON).len(),
                points: views
                    .iter()
                    .map(|(t, v)| Point {
                        t: *t,
                        words: v.lex.words_of_len(len, Zipf::NEVER).len(),
                        connected: connected_share(&v.graph, &v.lex.words_of_len(len, COMMON)),
                    })
                    .collect(),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TSV: &str = "cold\t4.5\ncord\t4.2\ncard\t4.8\nward\t4.6\nwarm\t4.9\nworm\t4.3\nword\t5.5\nwold\t1.0\nzzzz\t0\n";

    #[test]
    fn solve_reports_ladder_dag_and_letters() {
        let e = Engine::new(TSV);
        let s = e
            .solve("cold", "warm", Rules::CLASSIC, Zipf::NEVER)
            .unwrap();
        assert_eq!(s.letters, Some(4));
        let f = s.found.unwrap();
        assert_eq!(f.features.steps, 4);
        assert_eq!(f.example.first().map(String::as_str), Some("cold"));
        assert_eq!(f.dag.layers.len(), 5);
        assert!(f.dag.layers.iter().all(|l| l.iter().any(|n| n.on_example)));
        for &[k, i, j] in &f.dag.edges {
            let (a, b) = (&f.dag.layers[k][i].word, &f.dag.layers[k + 1][j].word);
            assert_eq!(
                a.chars().zip(b.chars()).filter(|(x, y)| x != y).count(),
                1,
                "{a}->{b}"
            );
        }
    }

    #[test]
    fn unreachable_and_bad_input() {
        let e = Engine::new(TSV);
        assert!(e
            .solve("cold", "zzzz", Rules::CLASSIC, Zipf::NEVER)
            .unwrap()
            .found
            .is_none());
        assert!(e
            .solve("cold", "cold", Rules::CLASSIC, Zipf::NEVER)
            .is_err());
        assert!(e
            .solve("cold", "qqqq", Rules::CLASSIC, Zipf::NEVER)
            .is_err());
        assert!(e
            .solve("cold", "wold", Rules::CLASSIC, Zipf::of(3.0))
            .is_err());
        assert!(e.puzzle("brutal", 4, 1).is_err());
    }

    #[test]
    fn moves_are_checked_against_classic_rules() {
        let e = Engine::new(TSV);
        assert_eq!(e.check_move("cold", "cord"), MoveCheck::Ok);
        assert_eq!(e.check_move("cold", "card"), MoveCheck::NotAMove);
        assert_eq!(e.check_move("cold", "cold"), MoveCheck::Same);
        assert_eq!(e.check_move("cold", "colt"), MoveCheck::Unknown);
        assert_eq!(e.ladder("cold", "warm").unwrap().map(|l| l.len()), Some(5));
    }

    #[test]
    fn percolation_is_exact_on_a_small_dictionary() {
        let e = Engine::new(TSV);
        let curves = e.percolation(Rules::CLASSIC);
        assert_eq!(curves.len(), 1);
        let c = &curves[0];
        assert_eq!(c.endpoints, 7);
        assert_eq!(c.points[0].connected, 1.0);
        assert!(c.points.iter().all(|p| p.connected == 1.0));
        assert_eq!(c.points[0].words, 9);
        assert_eq!(c.points.last().unwrap().words, 7);
    }
}
