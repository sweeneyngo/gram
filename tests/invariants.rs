use proptest::prelude::*;
use wordladder::game::{features, Pair};
use wordladder::graph::{Builder, Graph};
use wordladder::lexicon::{Filter, Lexicon, Zipf};
use wordladder::rules::Rules;
use wordladder::search::{distances, Algo, Landmarks, Searcher};
use wordladder::word::Code;

const ALGOS: [Algo; 5] = [Algo::Bfs, Algo::Bidir, Algo::Astar, Algo::Alt, Algo::Oracle];

fn all_strings(alphabet: &str, max_len: usize) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut layer = vec![String::new()];
    for _ in 0..max_len {
        layer = layer
            .iter()
            .flat_map(|p| alphabet.chars().map(move |c| format!("{p}{c}")))
            .collect();
        out.extend(layer.iter().cloned());
    }
    out.retain(|s| !s.is_empty());
    out
}

fn check_lexicon(lex: &Lexicon, rules: Rules) {
    check_targets(lex, rules, 1);
}

fn check_targets(lex: &Lexicon, rules: Rules, stride: usize) {
    let g = Graph::build(lex, rules);
    for builder in [Builder::Buckets, Builder::Pairwise] {
        let other = Graph::build_with(lex, rules, builder);
        for v in g.ids() {
            assert_eq!(
                g.neighbors(v),
                other.neighbors(v),
                "{builder:?} disagrees at {}",
                lex.word(v)
            );
        }
    }
    let mut s = Searcher::new(&g, lex).with_landmarks(3);
    let lm = Landmarks::select(&g, 3);
    for v in g.ids() {
        for &w in g.neighbors(v) {
            assert!(g.neighbors(w).contains(&v), "graph not symmetric");
            for t in g.ids() {
                let (hv, hw) = (
                    rules.lower_bound(lex.code(v), lex.code(t)),
                    rules.lower_bound(lex.code(w), lex.code(t)),
                );
                if let (Some(hv), Some(hw)) = (hv, hw) {
                    assert!(hv.abs_diff(hw) <= 1, "edit bound not consistent");
                }
            }
        }
    }
    for b in g.ids().step_by(stride) {
        let truth = distances(&g, b);
        for a in g.ids() {
            let d = truth.get(a);
            let h = rules.lower_bound(lex.code(a), lex.code(b));
            if let Some(d) = d {
                let h = h.expect("bound says impossible but a ladder exists");
                assert!(h <= u32::from(d), "edit bound {h} > distance {d}");
                assert!(
                    lm.bound(a, b) <= u32::from(d),
                    "landmark bound inadmissible"
                );
            }
            for algo in ALGOS {
                for check_components in [true, false] {
                    s.check_components = check_components;
                    let out = s.solve(algo, a, b);
                    if let (Algo::Oracle, Some(d)) = (algo, d) {
                        assert_eq!(
                            out.expanded,
                            u64::from(d),
                            "perfect heuristic must expand only the path"
                        );
                    }
                    match (d, &out.ladder) {
                        (None, None) => {}
                        (None, Some(_)) => panic!("{algo:?} found a ladder where none exists"),
                        (Some(_), None) => {
                            panic!("{algo:?} missed {} -> {}", lex.word(a), lex.word(b))
                        }
                        (Some(d), Some(l)) => {
                            let p = l.words();
                            assert_eq!(l.steps(), u32::from(d), "{algo:?} not shortest");
                            assert_eq!((p[0], p[p.len() - 1]), (a, b));
                            for step in p.windows(2) {
                                assert!(rules.is_move(lex.code(step[0]), lex.code(step[1])));
                            }
                        }
                    }
                }
            }
            let cheap = s.cheapest(a, b, |_| 1).map(|(_, c)| c);
            assert_eq!(cheap, d.map(u32::from));
        }
    }
}

#[test]
fn complete_lexicon_distance_equals_edit_distance() {
    let words = all_strings("abc", 3);
    let refs: Vec<&str> = words.iter().map(String::as_str).collect();
    let lex = Lexicon::from_words(&refs);
    for rules in Rules::ALL.into_iter().filter(|r| !r.swap()) {
        let g = Graph::build(&lex, rules);
        for b in g.ids() {
            let truth = distances(&g, b);
            for a in g.ids() {
                let h = rules.lower_bound(lex.code(a), lex.code(b));
                assert_eq!(
                    h,
                    truth.get(a).map(u32::from),
                    "{rules} {} -> {}",
                    lex.word(a),
                    lex.word(b)
                );
                if rules.sub() {
                    assert_eq!(
                        rules.letters_to_change(lex.code(a), lex.code(b)),
                        h,
                        "letters to change is the ladder distance on a complete lexicon"
                    );
                }
            }
        }
    }
}

#[test]
fn every_rule_set_on_complete_small_lexicon() {
    let words = all_strings("abc", 3);
    let refs: Vec<&str> = words.iter().map(String::as_str).collect();
    let lex = Lexicon::from_words(&refs);
    Rules::ALL.into_iter().for_each(|r| check_lexicon(&lex, r));
}

#[test]
fn rules_parse_and_display() {
    for r in Rules::ALL {
        assert_eq!(r.to_string().parse::<Rules>().unwrap(), r);
    }
    assert!("bogus".parse::<Rules>().is_err());
}

fn lexicon_strategy() -> impl Strategy<Value = Vec<String>> {
    prop::collection::vec("[abcd]{1,4}", 1..48)
}

fn rules_strategy() -> impl Strategy<Value = Rules> {
    (0usize..7).prop_map(|i| Rules::ALL[i])
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]

    #[test]
    fn random_lexicons_keep_every_invariant(words in lexicon_strategy(), rules in rules_strategy()) {
        let refs: Vec<&str> = words.iter().map(String::as_str).collect();
        check_lexicon(&Lexicon::from_words(&refs), rules);
    }

    #[test]
    fn code_edits_match_string_edits(w in "[a-z]{1,24}", i in 0usize..24, c in 1u8..=26) {
        let code = Code::encode(&w).unwrap();
        let i = i % w.len();
        let ch = char::from(b'a' + c - 1);
        let mut s = w.clone();
        s.remove(i);
        if !s.is_empty() {
            prop_assert_eq!(code.delete(i).to_string(), s);
        }
        let mut s = w.clone();
        s.insert(i, ch);
        prop_assert_eq!(code.insert(i, c).to_string(), s);
        let mut s: Vec<char> = w.chars().collect();
        s[i] = ch;
        prop_assert_eq!(code.with_letter(i, c).to_string(), s.into_iter().collect::<String>());
    }
}

#[test]
#[ignore = "needs data/enable1.txt from scripts/fetch-data.sh"]
fn real_three_letter_words() {
    let lex = Lexicon::load(
        std::path::Path::new("data/enable1.txt"),
        None,
        &Filter {
            lens: 2..=3,
            ..Filter::default()
        },
    )
    .unwrap();
    for rules in [Rules::CLASSIC, "edit".parse().unwrap()] {
        check_targets(&lex, rules, 97);
    }
}

fn shortest_ladders(g: &Graph, p: Pair) -> Vec<Vec<wordladder::lexicon::WordId>> {
    let Some(d) = distances(g, p.start()).get(p.target()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut stack = vec![vec![p.start()]];
    while let Some(path) = stack.pop() {
        let last = path[path.len() - 1];
        if path.len() == d as usize + 1 {
            if last == p.target() {
                out.push(path);
            }
            continue;
        }
        for &w in g.neighbors(last) {
            let mut next = path.clone();
            next.push(w);
            stack.push(next);
        }
    }
    out
}

fn weighted_lexicon_strategy() -> impl Strategy<Value = Vec<(String, f32)>> {
    prop::collection::vec(("[abc]{1,3}", 0.0f32..6.0), 2..24)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn features_match_brute_force(entries in weighted_lexicon_strategy(), rules in rules_strategy(), familiar in 0.0f32..6.0) {
        let lex = Lexicon::from_entries(
            entries.iter().filter_map(|(w, z)| Some((Code::encode(w)?, Zipf::new(*z).ok()?))),
            &Filter::default(),
        );
        let g = Graph::build(&lex, rules);
        let familiar = Zipf::new(familiar).unwrap();
        for a in g.ids() {
            for b in g.ids() {
                let Some(p) = Pair::new(a, b) else { continue };
                let ladders = shortest_ladders(&g, p);
                let Some(x) = features(&g, &lex, p, familiar) else {
                    prop_assert!(ladders.is_empty());
                    continue;
                };
                prop_assert_eq!(x.optimal_ladders as usize, ladders.len());
                let rarest = |l: &Vec<_>| l[1..l.len() - 1].iter().map(|&v| lex.zipf(v).get()).reduce(f32::min);
                let best = ladders.iter().filter_map(rarest).reduce(f32::max);
                prop_assert_eq!(x.bottleneck_zipf.map(Zipf::get), best);
                prop_assert_eq!(i64::from(x.detour), i64::from(x.steps) - i64::from(x.letters));
            }
        }
    }
}
