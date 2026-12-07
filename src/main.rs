use anyhow::{bail, ensure, Context, Result};
use clap::{Parser, Subcommand, ValueEnum};
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::time::Instant;
use wordladder::analysis::{self, Item, Target};
use wordladder::game::{self, GenSpec, Tier};
use wordladder::graph::Graph;
use wordladder::lexicon::{Filter, Lexicon, Zipf};
use wordladder::report::{f, pct, Table};
use wordladder::rules::Rules;
use wordladder::search::{Algo, Searcher};
use wordladder::sim::PERSONAS;

const DATA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/data");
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
    #[arg(long, global = true, default_value_t = 0.0)]
    min_zipf: Zipf,
    /// Word lengths to load, e.g. `3-8` or `5`.
    #[arg(long, global = true, default_value = "1-25")]
    lens: LenRange,
    #[arg(long, global = true, default_value_t = 1)]
    seed: u64,
    /// Print JSON instead of tables.
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Clone, Copy, Debug)]
struct LenRange(usize, usize);

impl std::str::FromStr for LenRange {
    type Err = anyhow::Error;
    fn from_str(s: &str) -> Result<Self> {
        let (a, b) = s.split_once('-').unwrap_or((s, s));
        let r = LenRange(a.parse()?, b.parse()?);
        ensure!(r.0 >= 1 && r.0 <= r.1, "bad length range `{s}`");
        Ok(r)
    }
}

impl LenRange {
    fn clamp(self, lo: usize, hi: usize) -> Vec<usize> {
        (self.0.max(lo)..=self.1.min(hi)).collect()
    }
}

#[derive(Subcommand)]
enum Cmd {
    /// Shortest ladder between two words, with the edit-distance lower bound and puzzle features.
    Solve {
        from: String,
        to: String,
        #[arg(long, value_enum, default_value = "bidir")]
        algo: Algo,
        /// Words at or above this Zipf count as familiar.
        #[arg(long, default_value_t = 3.0)]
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
        #[arg(long, default_value_t = 3.5)]
        endpoint_zipf: Zipf,
        /// Words at or above this Zipf count as familiar.
        #[arg(long, default_value_t = 3.0)]
        familiar: Zipf,
        #[arg(long, default_value_t = 3)]
        min_steps: u32,
        #[arg(long, default_value_t = 10)]
        max_steps: u32,
        #[arg(long, default_value_t = 32)]
        trials: u32,
    },
    /// Simulate players on a specific puzzle.
    Rate {
        from: String,
        to: String,
        #[arg(long, default_value_t = 200)]
        trials: u32,
        #[arg(long, default_value_t = 3.0)]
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
        #[arg(long, default_value_t = 3.0)]
        familiar: Zipf,
        /// Difficulty study: which puzzle seeds to use. `holdout` refuses a seed range already logged for these rules.
        #[arg(long, value_enum, default_value = "dev")]
        split: Split,
        #[arg(long, default_value_t = 800)]
        puzzles: u64,
        #[arg(long, default_value_t = 1_000_000)]
        holdout_base: u64,
        #[arg(long, default_value_t = 48)]
        trials: u32,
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

fn main() -> Result<()> {
    let cli = Cli::parse();
    let start = Instant::now();
    let freq = PathBuf::from(&cli.freq);
    let lex = Lexicon::load(
        cli.dict.as_ref(),
        freq.exists().then_some(freq.as_path()),
        Filter {
            min_zipf: cli.min_zipf,
            min_len: cli.lens.0,
            max_len: cli.lens.1,
        },
    )
    .context("run scripts/fetch-data.sh first, or pass --dict")?;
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
        if cli.json {
            println!("{}", serde_json::to_string_pretty(&tables)?);
        } else {
            tables.iter().for_each(|t| println!("{}", t.markdown()));
        }
        Ok(())
    };
    match cli.cmd {
        Cmd::Solve {
            ref from,
            ref to,
            algo,
            familiar,
        } => solve(&lex, &g, from, to, algo, familiar, cli.json),
        Cmd::Neighbors { ref word } => {
            let v = lex.id_of(word)?;
            let mut ns: Vec<(String, Zipf)> = g
                .neighbors(v)
                .iter()
                .map(|&w| (lex.word(w), lex.zipf_of(w)))
                .collect();
            ns.sort_by(|a, b| b.1.total_cmp(&a.1));
            if cli.json {
                println!("{}", serde_json::to_string(&ns)?);
            } else {
                println!("{word}: {} neighbours (most common first)", ns.len());
                ns.iter()
                    .for_each(|(w, z)| println!("  {w:<12} zipf {z:.2}"));
            }
            Ok(())
        }
        Cmd::Stats { sources } => emit(vec![analysis::stats(
            &lex,
            &g,
            &cli.lens.clamp(2, 15),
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
            let spec = GenSpec {
                len,
                tier,
                endpoint_zipf,
                familiar,
                min_steps,
                max_steps,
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
                    "letters differ",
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
                    p.features.edit.to_string(),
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
            let (a, b) = (lex.id_of(from)?, lex.id_of(to)?);
            let spec = GenSpec {
                len: 0,
                tier: None,
                endpoint_zipf: 0.0,
                familiar,
                min_steps: 0,
                max_steps: u32::MAX,
                trials,
                max_attempts: 1,
            };
            let p = game::rate(&g, &lex, a, b, &spec, cli.seed)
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
                    f(f64::from(o.mean_moves_when_solved), 1),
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
                &cli.lens.clamp(3, 8),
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
        } => {
            let lens = cli.lens.clamp(3, 8);
            match study {
                Study::Frequency => emit(vec![analysis::study_frequency(
                    &lex,
                    cli.rules,
                    &cli.lens.clamp(3, 6),
                    pairs,
                    cli.seed,
                )]),
                Study::Rules => emit(vec![analysis::study_rules(
                    &lex,
                    &lens,
                    pairs / lens.len() + 1,
                    cli.seed,
                )]),
                Study::Anatomy => emit(vec![analysis::study_anatomy(
                    &lex, &g, &lens, pairs, familiar, cli.seed,
                )]),
                Study::Difficulty => {
                    let dev =
                        analysis::difficulty_items(&lex, &g, 1..puzzles + 1, familiar, trials);
                    let tables = match split {
                        Split::Dev => difficulty_dev(&dev),
                        Split::Holdout => {
                            let seeds = holdout_base..holdout_base + puzzles;
                            claim_holdout(&seeds, cli.rules)?;
                            let held =
                                analysis::difficulty_items(&lex, &g, seeds, familiar, trials);
                            write_items(out.as_ref(), &held)?;
                            difficulty_holdout(&dev, &held, cli.seed)
                        }
                    };
                    if split == Split::Dev {
                        write_items(out.as_ref(), &dev)?;
                    }
                    emit(tables)
                }
            }
        }
    }
}

fn solve(
    lex: &Lexicon,
    g: &Graph,
    from: &str,
    to: &str,
    algo: Algo,
    familiar: Zipf,
    json: bool,
) -> Result<()> {
    let (a, b) = (lex.id_of(from)?, lex.id_of(to)?);
    let mut s = Searcher::new(g, lex);
    let start = Instant::now();
    let out = s.solve(algo, a, b);
    let us = start.elapsed().as_secs_f64() * 1e6;
    let letters = g
        .rules
        .edit_lower_bound(lex.codes[a as usize], lex.codes[b as usize]);
    let cost: Vec<u32> = lex
        .zipf
        .iter()
        .map(|&z| 100 + (100.0 * (familiar - z).max(0.0)) as u32)
        .collect();
    let natural = s
        .cheapest(a, b, &cost)
        .map(|(p, _)| p.iter().map(|&v| lex.word(v)).collect::<Vec<_>>());
    let feats = game::features(g, lex, a, b, familiar);
    let path: Option<Vec<String>> = out
        .path
        .as_ref()
        .map(|p| p.iter().map(|&v| lex.word(v)).collect());
    if json {
        let v = serde_json::json!({
            "from": from, "to": to, "rules": g.rules.to_string(), "algo": algo,
            "letters_to_change": letters, "ladder": path, "expanded": out.expanded, "micros": us,
            "familiar_ladder": natural, "features": feats,
        });
        println!("{}", serde_json::to_string_pretty(&v)?);
        return Ok(());
    }
    println!(
        "letters to change (ignoring the dictionary): {}",
        if letters >= wordladder::rules::INF {
            "impossible under these rules".into()
        } else {
            letters.to_string()
        }
    );
    match (&path, &feats) {
        (Some(p), Some(x)) => {
            println!("shortest ladder: {} steps  {}", p.len() - 1, p.join(" → "));
            println!("  {algo:?}: expanded {} words in {us:.0} µs", out.expanded);
            println!("  detour forced by the dictionary: {} steps", x.detour);
            println!(
                "  distinct shortest ladders: {}  (words on them: {})",
                x.optimal_ladders, x.optimal_words
            );
            println!(
                "  rarest word on the most familiar shortest ladder: zipf {:.2}",
                x.bottleneck_zipf
            );
            if let Some(n) = &natural {
                println!("most familiar ladder (each word below zipf {familiar} costs extra): {} steps  {}", n.len() - 1, n.join(" → "));
            }
            match x.familiar_steps {
                Some(k) => {
                    println!("shortest ladder using only zipf ≥ {familiar} words: {k} steps")
                }
                None => println!("no ladder uses only zipf ≥ {familiar} words"),
            }
        }
        _ => println!("no ladder exists under {} rules", g.rules),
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
    let (a, b) = match words {
        [x, y] => (lex.id_of(x)?, lex.id_of(y)?),
        [] => {
            let spec = GenSpec {
                len,
                tier: Some(tier),
                endpoint_zipf: 3.5,
                familiar: 3.0,
                min_steps: 3,
                max_steps: 10,
                trials: 32,
                max_attempts: 400,
            };
            let p = game::generate(g, lex, &spec, seed)
                .context("could not generate a puzzle; try another --len or --tier")?;
            (
                lex.id_of(&p.features.start)?,
                lex.id_of(&p.features.target)?,
            )
        }
        _ => bail!("give two words or none"),
    };
    let mut s = Searcher::new(g, lex);
    let best = s
        .solve(Algo::Bidir, a, b)
        .steps()
        .context("no ladder exists")?;
    println!(
        "{} → {}   (shortest: {best} moves; rules: {}; `?` hint, `<` undo, `q` quit)",
        lex.word(a),
        lex.word(b),
        g.rules
    );
    let mut path = vec![a];
    let stdin = std::io::stdin();
    let mut lines = stdin.lock().lines();
    loop {
        let cur = *path.last().unwrap_or(&a);
        if cur == b {
            println!(
                "solved in {} moves (shortest {best}). {}",
                path.len() - 1,
                path.iter()
                    .map(|&v| lex.word(v))
                    .collect::<Vec<_>>()
                    .join(" → ")
            );
            return Ok(());
        }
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
            "?" => {
                let rest = s.solve(Algo::Bidir, cur, b).path.unwrap_or_default();
                println!(
                    "  {} more moves from here; try {}",
                    rest.len().saturating_sub(1),
                    rest.get(1).map_or(String::new(), |&v| lex.word(v))
                );
            }
            w => match lex.id_of(w) {
                Ok(v) if g.neighbors(cur).contains(&v) => path.push(v),
                Ok(_) => println!(
                    "  `{w}` is a word but not one move away under {} rules",
                    g.rules
                ),
                Err(_) => println!("  `{w}` is not in the dictionary"),
            },
        }
    }
}

fn model_table(title: &str, names: &[&str], cols: &[&str], rows: Vec<Vec<String>>) -> Table {
    let mut t = Table::new(title, &[&["model"], cols].concat());
    names.iter().zip(rows).for_each(|(n, mut r)| {
        r.insert(0, n.to_string());
        t.row(r);
    });
    t
}

fn difficulty_dev(dev: &[Item]) -> Vec<Table> {
    let targets: [(&str, Target); 2] = [
        ("mean persona solve rate", |i| i.solve_rate),
        ("lexicon player solve rate", |i| i.control_solve_rate),
    ];
    let mut tables = vec![analysis::correlation_table(dev)];
    for (label, target) in targets {
        let m = analysis::fit(dev, target);
        let cv = analysis::cross_validated(dev, target);
        let fit = analysis::model_scores(&m, dev, target);
        let rows = (0..3)
            .map(|k| vec![f(fit[k].0, 3), f(cv[k], 3), f(fit[k].1, 3)])
            .collect();
        let mut t = model_table(
            &format!("Dev models predicting {label} ({} puzzles)", dev.len()),
            &m.names,
            &["R² (fit)", "R² (5-fold CV)", "Spearman (fit)"],
            rows,
        );
        t.note(format!("Features: steps only = [steps]; structure adds detour, ln optimal ladders, branching, len; + frequency adds bottleneck zipf, familiar extra steps, min endpoint zipf. Personas: {}.", PERSONAS.iter().map(|p| p.name).collect::<Vec<_>>().join(", ")));
        tables.push(t);
    }
    tables
}

fn difficulty_holdout(dev: &[Item], held: &[Item], seed: u64) -> Vec<Table> {
    let target: Target = |i| i.solve_rate;
    let m = analysis::fit(dev, target);
    let scores = analysis::model_scores(&m, held, target);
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
        let (p, l, h) = analysis::bootstrap_gain(&m, held, target, lo, hi, seed);
        t.note(format!(
            "R² gain {} → {}: {} [95% CI {}, {}]",
            m.names[lo],
            m.names[hi],
            f(p, 3),
            f(l, 3),
            f(h, 3)
        ));
    }
    vec![analysis::correlation_table(held), t]
}

fn claim_holdout(seeds: &std::ops::Range<u64>, rules: Rules) -> Result<()> {
    let key = format!("seeds {}..{} rules {rules}", seeds.start, seeds.end);
    let ledger = std::fs::read_to_string(LEDGER).unwrap_or_default();
    ensure!(!ledger.contains(&key), "holdout `{key}` is already spent (see docs/holdout-ledger.md); pick a fresh --holdout-base");
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(LEDGER)?;
    writeln!(
        file,
        "- difficulty study, {key}, read at unix time {}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_secs()
    )?;
    Ok(())
}

fn write_items(out: Option<&PathBuf>, items: &[Item]) -> Result<()> {
    let Some(path) = out else { return Ok(()) };
    let mut w = std::io::BufWriter::new(std::fs::File::create(path)?);
    for i in items {
        writeln!(w, "{}", serde_json::to_string(i)?)?;
    }
    Ok(())
}
