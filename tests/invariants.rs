use proptest::prelude::*;
use wordladder::graph::{Builder, Graph};
use wordladder::lexicon::Lexicon;
use wordladder::rules::{Rules, INF};
use wordladder::search::{distances, Algo, Landmarks, Searcher, UNREACHED};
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
        for v in 0..g.n() as u32 {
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
    for v in 0..g.n() as u32 {
        for &w in g.neighbors(v) {
            assert!(g.neighbors(w).contains(&v), "graph not symmetric");
            let t = lex.codes[0];
            let (hv, hw) = (
                rules.edit_lower_bound(lex.codes[v as usize], t),
                rules.edit_lower_bound(lex.codes[w as usize], t),
            );
            assert!(
                hv >= INF || hw >= INF || hv.abs_diff(hw) <= 1,
                "edit bound not consistent"
            );
        }
    }
    let unit = vec![1; g.n()];
    for b in (0..g.n() as u32).step_by(stride) {
        let truth = distances(&g, b);
        for a in 0..g.n() as u32 {
            let d = truth[a as usize];
            let h = rules.edit_lower_bound(lex.codes[a as usize], lex.codes[b as usize]);
            if d != UNREACHED {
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
                    if algo == Algo::Oracle && d != UNREACHED {
                        assert_eq!(
                            out.expanded,
                            u64::from(d),
                            "perfect heuristic must expand only the path"
                        );
                    }
                    match (d, &out.path) {
                        (UNREACHED, None) => {}
                        (UNREACHED, Some(_)) => panic!("{algo:?} found a path where none exists"),
                        (_, None) => panic!("{algo:?} missed {} -> {}", lex.word(a), lex.word(b)),
                        (_, Some(p)) => {
                            assert_eq!(p.len() - 1, d as usize, "{algo:?} not shortest");
                            assert_eq!((p[0], *p.last().unwrap()), (a, b));
                            for step in p.windows(2) {
                                assert!(rules.is_move(
                                    lex.codes[step[0] as usize],
                                    lex.codes[step[1] as usize]
                                ));
                            }
                        }
                    }
                }
            }
            let cheap = s.cheapest(a, b, &unit).map(|(p, c)| (p.len() - 1, c));
            assert_eq!(cheap.map(|x| x.1), (d != UNREACHED).then_some(u32::from(d)));
        }
    }
}

#[test]
fn complete_lexicon_distance_equals_edit_distance() {
    let words = all_strings("abc", 3);
    let refs: Vec<&str> = words.iter().map(String::as_str).collect();
    let lex = Lexicon::from_words(&refs);
    for rules in Rules::ALL.into_iter().filter(|r| !r.swap) {
        let g = Graph::build(&lex, rules);
        for b in 0..g.n() as u32 {
            let truth = distances(&g, b);
            for a in 0..g.n() as u32 {
                let h = rules.edit_lower_bound(lex.codes[a as usize], lex.codes[b as usize]);
                let d = match truth[a as usize] {
                    UNREACHED => INF,
                    x => u32::from(x),
                };
                assert_eq!(h, d, "{rules} {} -> {}", lex.word(a), lex.word(b));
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
        wordladder::lexicon::Filter {
            min_len: 2,
            max_len: 3,
            ..Default::default()
        },
    )
    .unwrap();
    for rules in [Rules::CLASSIC, "edit".parse().unwrap()] {
        check_targets(&lex, rules, 97);
    }
}
