use std::num::NonZeroU32;
use wordladder::analysis::{self, DifficultySetup, Models};
use wordladder::game::{self, features, GenSpec, Pair};
use wordladder::graph::Graph;
use wordladder::ledger::Ledger;
use wordladder::lexicon::{Filter, Lexicon, Zipf};
use wordladder::rules::Rules;
use wordladder::word::Code;

fn lex(words: &[&str]) -> Lexicon {
    Lexicon::from_words(words)
}

#[test]
fn a_pair_needs_two_different_words() {
    let l = lex(&["cat"]);
    let cat = l.id_of("cat").unwrap();
    assert_eq!(Pair::new(cat, cat), None);
}

#[test]
fn swaps_make_detour_negative_not_inflated() {
    let l = lex(&["opts", "post", "pots", "tops", "spot", "stop"]);
    let g = Graph::build(&l, "swap".parse().unwrap());
    let p = Pair::new(l.id_of("opts").unwrap(), l.id_of("post").unwrap()).unwrap();
    let x = features(&g, &l, p, Zipf::UNSEEN).unwrap();
    assert_eq!((x.steps, x.letters, x.detour), (2, 4, -2));
}

#[test]
fn generate_never_targets_an_unconnected_word() {
    let common =
        ["cat", "cot", "cog", "dig", "dug"].map(|w| (Code::encode(w).unwrap(), Zipf::of(6.0)));
    let l = Lexicon::from_entries(common, &Filter::default());
    let g = Graph::build(&l, Rules::CLASSIC);
    let spec = GenSpec {
        len: 3,
        tier: None,
        endpoint_zipf: Zipf::NEVER,
        familiar: Zipf::UNSEEN,
        steps: 1..=u32::MAX,
        trials: NonZeroU32::new(4).unwrap(),
        max_attempts: 1,
    };
    for seed in 0..40 {
        let p = game::generate(&g, &l, &spec, seed)
            .expect("one attempt suffices when only reachable targets are drawn");
        assert!((1..=2).contains(&p.features.steps), "{p:?}");
    }
}

#[test]
fn stats_marks_a_single_word_component_as_empty() {
    let l = lex(&["cat", "cot", "zebra"]);
    let g = Graph::build(&l, Rules::CLASSIC);
    let t = analysis::stats(&l, &g, &[5], 10, 1);
    assert_eq!(t.rows[0][5..9], ["–", "–", "–", "–"]);
}

#[test]
fn studies_refuse_empty_inputs() {
    let l = lex(&["cat", "cot"]);
    let g = Graph::build(&l, Rules::CLASSIC);
    assert!(analysis::study_rules(&l, &[], 10, 1).is_err());
    assert!(analysis::study_frequency(&l, Rules::CLASSIC, &[], 10, 1).is_err());
    let setup = DifficultySetup::new(Zipf::of(3.0), NonZeroU32::new(4).unwrap());
    assert!(analysis::difficulty_items(&l, &g, 1..10, &setup).is_err());
    assert!(Models::fit(&[], |i| i.solve_rate).is_err());
    assert!(analysis::cross_validated(&[], |i| i.solve_rate).is_err());
}

#[test]
fn the_real_ledger_has_no_overlapping_reads() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/docs/holdout-ledger.md"
    ))
    .unwrap();
    let ledger = Ledger::parse(&text).unwrap();
    assert!(!ledger.reads().is_empty());
    for (i, r) in ledger.reads().iter().enumerate() {
        for other in &ledger.reads()[i + 1..] {
            assert!(
                !(r.start < other.end && other.start < r.end),
                "{r:?} overlaps {other:?}"
            );
        }
    }
}
