use anyhow::{bail, ensure, Context, Result};
use clap::{Parser, Subcommand, ValueEnum};
use std::io::{BufRead, Write};
use std::num::NonZeroU32;
use std::ops::{Range, RangeInclusive};
use std::path::{Path, PathBuf};
use std::time::Instant;
use wordladder::analysis::{self, DifficultySetup, Item, Models, Target};
use wordladder::game::{self, GenSpec, Pair, Tier};
use wordladder::graph::Graph;
use wordladder::ledger::Ledger;
use wordladder::lexicon::{Filter, Lexicon, WordId, Zipf};
use wordladder::report::{f, pct, Table};
use wordladder::rules::Rules;
use wordladder::search::{Algo, Searcher};
use wordladder::sim::PERSONAS;

const DATA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/data");
const PLAY_TRIALS: NonZeroU32 = NonZeroU32::new(32).unwrap();
const LEDGER: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/docs/holdout-ledger.md");

#[derive(Parser)]
#[command(about = "Explore the word ladder game: solve, generate, simulate, benchmark and study.")]
struct Cli {
    /// Word list, one word per line. Non a–z entries are skipped.
    #[arg(long, global = true, default_value_t = format!("{DATA}/enable1.txt"))]
    dict: String,
    /// Tab-separated `word<TAB>zipf` frequencies. Missing words get Zipf 0.
    #[arg(long, global = true, default_value_t = format!("{DATA}/freq.tsv"))]
    freq: String,
    /// Allowed moves: comma list of sub, indel, swap (or `edit` = sub,indel; `all`).
    #[arg(long, global = true, default_value = "sub")]
    rules: Rules,
    /// Drop dictionary words rarer than this Zipf frequency.
    #[arg(long, global = true, default_value = "0")]
    min_zipf: Zipf,
    /// Word lengths to load, e.g. `3-8` or `5`.
    #[arg(long, global = true, default_value = "1-25")]
    lens: Lens,
    #[arg(long, global = true, default_value_t = 1)]
    seed: u64,
    /// Print JSON instead of tables.
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Clone, Debug)]
struct Lens(RangeInclusive<usize>);

impl std::str::FromStr for Lens {
    type Err = anyhow::Error;
    fn from_str(s: &str) -> Result<Self> {
        let (a, b) = s.split_once('-').unwrap_or((s, s));
        let (a, b): (usize, usize) = (a.parse()?, b.parse()?);
        ensure!(1 <= a && a <= b, "bad length range `{s}`");
        Ok(Lens(a..=b))
    }
}

impl Lens {
    /// The loaded lengths that a study supports, or an error naming the supported range.
    fn within(&self, lo: usize, hi: usize) -> Result<Vec<usize>> {
        let out: Vec<usize> = (*self.0.start().max(&lo)..=*self.0.end().min(&hi)).collect();
        ensure!(
            !out.is_empty(),
            "this command needs word lengths within {lo}–{hi}; --lens gave {}–{}",
            self.0.start(),
            self.0.end()
        );
        Ok(out)
    }
}

#[derive(Subcommand)]
enum Cmd {
    /// Shortest ladder between two words, with the letters to change and puzzle features.
    Solve {
        from: String,
        to: String,
        #[arg(long, value_enum, default_value = "bidir")]
        algo: Algo,
        /// Words at or above this Zipf count as familiar.
        #[arg(long, default_value = "3")]
        familiar: Zipf,
    },
    /// Every word one move away.
    Neighbors { word: String },
    /// Graph structure per word length.
    Stats {
        #[arg(long, default_value_t = 4000)]
        sources: usize,
    },
    /// Generate puzzles at a difficulty tier (tiers come from simulated players).
    Gen {
        #[arg(long, value_enum)]
        tier: Option<Tier>,
        #[arg(long, default_value_t = 4)]
        len: usize,
        #[arg(long, default_value_t = 5)]
        count: usize,
        /// Start and target must be at least this familiar.
        #[arg(long, default_value = "3.5")]
        endpoint_zipf: Zipf,
        /// Words at or above this Zipf count as familiar.
        #[arg(long, default_value = "3")]
        familiar: Zipf,
        #[arg(long, default_value_t = 3)]
        min_steps: u32,
        #[arg(long, default_value_t = 10)]
        max_steps: u32,
        #[arg(long, default_value = "32")]
        trials: NonZeroU32,
    },
    /// Simulate players on a specific puzzle.
    Rate {
        from: String,
        to: String,
        #[arg(long, default_value = "200")]
        trials: NonZeroU32,
        #[arg(long, default_value = "3")]
        familiar: Zipf,
    },
    /// Play a puzzle in the terminal. Give two words, or let it generate one.
    Play {
        words: Vec<String>,
        #[arg(long, value_enum, default_value = "medium")]
        tier: Tier,
        #[arg(long, default_value_t = 4)]
        len: usize,
    },
    /// Benchmark graph builders and search algorithms.
    Bench {
        #[arg(long, default_value_t = 200)]
        pairs: usize,
        #[arg(long, default_value_t = 16)]
        landmarks: usize,
        /// Rule sets to benchmark, separated by `;`.
        #[arg(long, default_value = "sub;edit;all")]
        rule_sets: String,
    },
    /// Run an experiment and print its table.
    Study {
        #[arg(value_enum)]
        study: Study,
        #[arg(long, default_value_t = 400)]
        pairs: usize,
        #[arg(long, default_value = "3")]
        familiar: Zipf,
        /// Difficulty study: which puzzle seeds to use. `holdout` refuses seeds that overlap any logged read.
        #[arg(long, value_enum, default_value = "dev")]
        split: Split,
        #[arg(long, default_value_t = 800)]
        puzzles: u64,
        #[arg(long, default_value_t = 1_000_000)]
        holdout_base: u64,
        #[arg(long, default_value = "48")]
        trials: NonZeroU32,
        /// Write per-puzzle rows (JSON lines) here.
        #[arg(long)]
        out: Option<PathBuf>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
enum Study {
    Frequency,
    Rules,
    Anatomy,
    Difficulty,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
enum Split {
    Dev,
    Holdout,
}

fn pair(lex: &Lexicon, from: &str, to: &str) -> Result<Pair> {
    Pair::new(lex.id_of(from)?, lex.id_of(to)?).context("start and target must be different words")
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let start = Instant::now();
    let freq = PathBuf::from(&cli.freq);
    let lex = Lexicon::load(
        cli.dict.as_ref(),
        freq.exists().then_some(freq.as_path()),
        &Filter {
            min_zipf: cli.min_zipf,
            lens: cli.lens.0.clone(),
        },
    )
    .context("run scripts/fetch-data.sh first, or pass --dict")?;
    ensure!(
        !lex.is_empty(),
        "no dictionary words match --lens and --min-zipf"
    );
    let g = Graph::build(&lex, cli.rules);
    if !cli.json {
        eprintln!(
            "{} words, {} edges ({} rules), loaded in {} ms",
            lex.len(),
            g.edges(),
            cli.rules,
            start.elapsed().as_millis()
        );
    }
    let emit = |tables: Vec<Table>| -> Result<()> {
        match cli.json {
            true => println!("{}", serde_json::to_string_pretty(&tables)?),
            false => tables.iter().for_each(|t| println!("{}", t.markdown())),
        }
        Ok(())
    };
    match cli.cmd {
        Cmd::Solve {
            ref from,
            ref to,
            algo,
            familiar,
        } => solve(&lex, &g, pair(&lex, from, to)?, algo, familiar, cli.json),
        Cmd::Neighbors { ref word } => {
            let mut ns: Vec<(String, Zipf)> = g
                .neighbors(lex.id_of(word)?)
                .iter()
                .map(|&w| (lex.word(w), lex.zipf(w)))
                .collect();
            ns.sort_by(|a, b| b.1.get().total_cmp(&a.1.get()));
            match cli.json {
                true => println!("{}", serde_json::to_string(&ns)?),
                false => {
                    println!("{word}: {} neighbours (most common first)", ns.len());
                    ns.iter().for_each(|(w, z)| println!("  {w:<12} zipf {z}"));
                }
            }
            Ok(())
        }
        Cmd::Stats { sources } => emit(vec![analysis::stats(
            &lex,
            &g,
            &cli.lens.within(1, 25)?,
            sources,
            cli.seed,
        )]),
        Cmd::Gen {
            tier,
            len,
            count,
            endpoint_zipf,
            familiar,
            min_steps,
            max_steps,
            trials,
        } => {
            ensure!(
                min_steps <= max_steps,
                "--min-steps must not exceed --max-steps"
            );
            let spec = GenSpec {
                len,
                tier,
                endpoint_zipf,
                familiar,
                steps: min_steps..=max_steps,
                trials,
                max_attempts: 400,
            };
            let puzzles: Vec<game::Puzzle> = (0..count as u64)
                .filter_map(|i| {
                    game::generate(&g, &lex, &spec, cli.seed.wrapping_mul(1_000_003) + i)
                })
                .collect();
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&puzzles)?);
                return Ok(());
            }
            let mut t = Table::new(
                format!("Generated {len}-letter puzzles"),
                &[
                    "tier",
                    "start → target",
                    "steps",
                    "letters to change",
                    "optimal ladders",
                    "solve rate",
                    "novice / casual / expert",
                    "example",
                ],
            );
            for p in &puzzles {
                t.row(vec![
                    format!("{:?}", p.tier).to_lowercase(),
                    format!("{} → {}", p.features.start, p.features.target),
                    p.features.steps.to_string(),
                    p.features.letters.to_string(),
                    f(p.features.optimal_ladders, 0),
                    pct(f64::from(p.solve_rate)),
                    p.personas
                        .iter()
                        .map(|o| pct(f64::from(o.solve_rate)))
                        .collect::<Vec<_>>()
                        .join(" / "),
                    p.example.join(" "),
                ]);
            }
            if puzzles.len() < count {
                t.note(format!("Only {} of {count} found within the attempt budget; try other --len/--min-steps/--max-steps.", puzzles.len()));
            }
            emit(vec![t])
        }
        Cmd::Rate {
            ref from,
            ref to,
            trials,
            familiar,
        } => {
            let spec = GenSpec {
                len: 0,
                tier: None,
                endpoint_zipf: Zipf::NEVER,
                familiar,
                steps: 1..=u32::MAX,
                trials,
                max_attempts: 1,
            };
            let p = game::rate(&g, &lex, pair(&lex, from, to)?, &spec, cli.seed)
                .with_context(|| format!("no ladder from {from} to {to}"))?;
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&p)?);
                return Ok(());
            }
            let mut t = Table::new(
                format!(
                    "{from} → {to}: {:?}, mean solve rate {}",
                    p.tier,
                    pct(f64::from(p.solve_rate))
                ),
                &["persona", "solve rate", "mean moves when solved"],
            );
            for o in &p.personas {
                t.row(vec![
                    o.persona.into(),
                    pct(f64::from(o.solve_rate)),
                    f(o.mean_moves_when_solved.map(f64::from), 1),
                ]);
            }
            t.note(format!(
                "Shortest ladder: {} steps, e.g. {}",
                p.features.steps,
                p.example.join(" → ")
            ));
            emit(vec![t])
        }
        Cmd::Play {
            ref words,
            tier,
            len,
        } => play(&lex, &g, words, tier, len, cli.seed),
        Cmd::Bench {
            pairs,
            landmarks,
            ref rule_sets,
        } => {
            let sets = rule_sets
                .split(';')
                .map(str::parse)
                .collect::<Result<Vec<Rules>>>()?;
            emit(analysis::bench(
                &lex,
                &sets,
                &cli.lens.within(3, 8)?,
                pairs / 6 + 1,
                landmarks,
                cli.seed,
            ))
        }
        Cmd::Study {
            study,
            pairs,
            familiar,
            split,
            puzzles,
            holdout_base,
            trials,
            ref out,
        } => match study {
            Study::Frequency => emit(vec![analysis::study_frequency(
                &lex,
                cli.rules,
                &cli.lens.within(3, 6)?,
                pairs,
                cli.seed,
            )?]),
            Study::Rules => {
                let lens = cli.lens.within(3, 8)?;
                emit(vec![analysis::study_rules(
                    &lex,
                    &lens,
                    pairs / lens.len() + 1,
                    cli.seed,
                )?])
            }
            Study::Anatomy => emit(vec![analysis::study_anatomy(
                &lex,
                &g,
                &cli.lens.within(3, 8)?,
                pairs,
                familiar,
                cli.seed,
            )]),
            Study::Difficulty => {
                let setup = DifficultySetup::new(familiar, trials);
                let dev_seeds = 1..puzzles + 1;
                let dev = analysis::difficulty_items(&lex, &g, dev_seeds.clone(), &setup)?;
                match split {
                    Split::Dev => {
                        let tables = difficulty_dev(&dev)?;
                        write_items(out.as_deref(), &dev)?;
                        emit(tables)
                    }
                    Split::Holdout => {
                        let seeds = holdout_base..holdout_base + puzzles;
                        ensure!(
                            seeds.start >= dev_seeds.end,
                            "holdout seeds {seeds:?} overlap the dev seeds {dev_seeds:?}"
                        );
                        let ledger = Ledger::parse(
                            &std::fs::read_to_string(LEDGER)
                                .context("reading the holdout ledger")?,
                        )?;
                        if let Some(spent) = ledger.overlap(&seeds) {
                            bail!("holdout seeds {seeds:?} overlap the spent read {spent:?} in docs/holdout-ledger.md; pick a fresh --holdout-base");
                        }
                        let held = analysis::difficulty_items(&lex, &g, seeds.clone(), &setup)?;
                        let tables = difficulty_holdout(&dev, &held, cli.seed)?;
                        log_read(&seeds, cli.rules, &setup)?;
                        write_items(out.as_deref(), &held)?;
                        emit(tables)
                    }
                }
            }
        },
    }
}

fn solve(lex: &Lexicon, g: &Graph, p: Pair, algo: Algo, familiar: Zipf, json: bool) -> Result<()> {
    let (a, b) = (p.start(), p.target());
    let mut s = Searcher::new(g, lex);
    let start = Instant::now();
    let out = s.solve(algo, a, b);
    let us = start.elapsed().as_secs_f64() * 1e6;
    let letters = g.rules().letters_to_change(lex.code(a), lex.code(b));
    let penalty = |v: WordId| 100 + (100.0 * (familiar.get() - lex.zipf(v).get()).max(0.0)) as u32;
    let natural = s.cheapest(a, b, penalty).map(|(l, _)| l.spelled(lex));
    let feats = game::features(g, lex, p, familiar);
    let ladder = out.ladder.as_ref().map(|l| l.spelled(lex));
    if json {
        let v = serde_json::json!({
            "from": lex.word(a), "to": lex.word(b), "rules": g.rules().to_string(), "algo": algo,
            "letters_to_change": letters, "ladder": ladder, "expanded": out.expanded, "micros": us,
            "familiar_ladder": natural, "features": feats,
        });
        println!("{}", serde_json::to_string_pretty(&v)?);
        return Ok(());
    }
    match letters {
        Some(n) => println!("letters to change (ignoring the dictionary): {n}"),
        None => println!("letters to change: the words differ in length, which needs insert/delete (--rules edit)"),
    }
    let (Some(l), Some(x)) = (&ladder, &feats) else {
        println!("no ladder exists under {} rules", g.rules());
        return Ok(());
    };
    println!("shortest ladder: {} steps  {}", x.steps, l.join(" → "));
    println!("  {algo:?}: expanded {} words in {us:.0} µs", out.expanded);
    println!("  steps beyond the letters to change: {}", x.detour);
    println!(
        "  distinct shortest ladders: {}  (words on them: {})",
        x.optimal_ladders, x.optimal_words
    );
    if let Some(z) = x.bottleneck_zipf {
        println!("  rarest word on the most familiar shortest ladder: zipf {z}");
    }
    if let Some(n) = &natural {
        println!(
            "most familiar ladder (each word below zipf {familiar} costs extra): {} steps  {}",
            n.len() - 1,
            n.join(" → ")
        );
    }
    match x.familiar_steps {
        Some(k) => println!("shortest ladder using only zipf ≥ {familiar} words: {k} steps"),
        None => println!("no ladder uses only zipf ≥ {familiar} words"),
    }
    Ok(())
}

fn play(
    lex: &Lexicon,
    g: &Graph,
    words: &[String],
    tier: Tier,
    len: usize,
    seed: u64,
) -> Result<()> {
    let p = match words {
        [x, y] => pair(lex, x, y)?,
        [] => {
            let spec = GenSpec {
                len,
                tier: Some(tier),
                endpoint_zipf: Zipf::of(3.5),
                familiar: Zipf::of(3.0),
                steps: 3..=10,
                trials: PLAY_TRIALS,
                max_attempts: 400,
            };
            let puzzle = game::generate(g, lex, &spec, seed)
                .context("could not generate a puzzle; try another --len or --tier")?;
            pair(lex, &puzzle.features.start, &puzzle.features.target)?
        }
        _ => bail!("give two words or none"),
    };
    let (a, b) = (p.start(), p.target());
    let mut s = Searcher::new(g, lex);
    let best = s
        .solve(Algo::Bidir, a, b)
        .ladder
        .context("no ladder exists")?
        .steps();
    println!(
        "{} → {}   (shortest: {best} moves; rules: {}; `?` hint, `<` undo, `q` quit)",
        lex.word(a),
        lex.word(b),
        g.rules()
    );
    let mut path = vec![a];
    let mut lines = std::io::stdin().lock().lines();
    while let Some(&cur) = path.last().filter(|&&c| c != b) {
        print!("{}> ", lex.word(cur));
        std::io::stdout().flush()?;
        let Some(line) = lines.next().transpose()? else {
            return Ok(());
        };
        match line.trim() {
            "q" => return Ok(()),
            "<" if path.len() > 1 => {
                path.pop();
            }
            "?" => match s.solve(Algo::Bidir, cur, b).ladder {
                Some(rest) => println!(
                    "  {} more moves from here; try {}",
                    rest.steps(),
                    lex.word(rest.words()[1])
                ),
                None => println!("  no ladder from here; `<` to undo"),
            },
            w => match lex.id_of(w) {
                Ok(v) if g.neighbors(cur).contains(&v) => path.push(v),
                Ok(_) => println!(
                    "  `{w}` is a word but not one move away under {} rules",
                    g.rules()
                ),
                Err(_) => println!("  `{w}` is not in the dictionary"),
            },
        }
    }
    let spelled: Vec<String> = path.iter().map(|&v| lex.word(v)).collect();
    println!(
        "solved in {} moves (shortest {best}). {}",
        path.len() - 1,
        spelled.join(" → ")
    );
    Ok(())
}

fn model_table(title: &str, names: &[&str], cols: &[&str], rows: Vec<Vec<String>>) -> Table {
    let mut t = Table::new(title, &[&["model"], cols].concat());
    names.iter().zip(rows).for_each(|(n, mut r)| {
        r.insert(0, n.to_string());
        t.row(r);
    });
    t
}

fn difficulty_dev(dev: &[Item]) -> Result<Vec<Table>> {
    let targets: [(&str, Target); 2] = [
        ("mean persona solve rate", |i| i.solve_rate),
        ("lexicon player solve rate", |i| i.control_solve_rate),
    ];
    let mut tables = vec![analysis::correlation_table(dev)];
    for (label, target) in targets {
        let m = Models::fit(dev, target)?;
        let cv = analysis::cross_validated(dev, target)?;
        let fit = m.scores(dev, target);
        let rows = (0..3)
            .map(|k| vec![f(fit[k].0, 3), f(cv[k], 3), f(fit[k].1, 3)])
            .collect();
        let mut t = model_table(
            &format!("Dev models predicting {label} ({} puzzles)", dev.len()),
            &m.names,
            &["R² (fit)", "R² (5-fold CV)", "Spearman (fit)"],
            rows,
        );
        t.note(format!(
            "Features: steps only = [steps]; structure adds detour, ln optimal ladders, branching, len; + frequency adds bottleneck zipf, familiar extra steps, min endpoint zipf. Personas: {}.",
            PERSONAS.iter().map(|p| p.name).collect::<Vec<_>>().join(", ")
        ));
        tables.push(t);
    }
    Ok(tables)
}

fn difficulty_holdout(dev: &[Item], held: &[Item], seed: u64) -> Result<Vec<Table>> {
    let target: Target = |i| i.solve_rate;
    let m = Models::fit(dev, target)?;
    let scores = m.scores(held, target);
    let rows = (0..3)
        .map(|k| vec![f(scores[k].0, 3), f(scores[k].1, 3)])
        .collect();
    let mut t = model_table(
        &format!("Holdout: dev-fitted models on {} fresh puzzles", held.len()),
        &m.names,
        &["R²", "Spearman"],
        rows,
    );
    for (lo, hi) in [(0, 1), (1, 2)] {
        let gain = m
            .bootstrap_gain(held, target, lo, hi, seed)
            .context("holdout solve rates have no variance")?;
        t.note(format!(
            "R² gain {} → {}: {} [95% CI {}, {}]",
            m.names[lo],
            m.names[hi],
            f(gain.0, 3),
            f(gain.1, 3),
            f(gain.2, 3)
        ));
    }
    Ok(vec![analysis::correlation_table(held), t])
}

fn log_read(seeds: &Range<u64>, rules: Rules, setup: &DifficultySetup) -> Result<()> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_secs();
    let line = Ledger::entry(
        seeds,
        &rules.to_string(),
        &serde_json::to_string(setup)?,
        now,
    );
    let mut file = std::fs::OpenOptions::new().append(true).open(LEDGER)?;
    writeln!(file, "{line}")?;
    Ok(())
}

fn write_items(out: Option<&Path>, items: &[Item]) -> Result<()> {
    let Some(path) = out else { return Ok(()) };
    let mut w = std::io::BufWriter::new(std::fs::File::create(path)?);
    for i in items {
        writeln!(w, "{}", serde_json::to_string(i)?)?;
    }
    Ok(())
}
