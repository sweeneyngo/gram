use anyhow::{Context, Result};
use std::ops::Range;

const PREFIX: &str = "- difficulty study, seeds ";

/// Holdout seed ranges already read, parsed from `docs/holdout-ledger.md`.
#[derive(Debug, Default)]
pub struct Ledger {
    reads: Vec<Range<u64>>,
}

fn parse_range(s: &str) -> Result<Range<u64>> {
    let (a, b) = s
        .split_once("..")
        .with_context(|| format!("bad seed range `{s}`"))?;
    Ok(a.parse()?..b.parse()?)
}

impl Ledger {
    pub fn parse(text: &str) -> Result<Ledger> {
        let reads = text
            .lines()
            .filter_map(|l| l.strip_prefix(PREFIX))
            .map(|rest| parse_range(rest.split_whitespace().next().unwrap_or_default()))
            .collect::<Result<_>>()?;
        Ok(Ledger { reads })
    }

    pub fn reads(&self) -> &[Range<u64>] {
        &self.reads
    }

    /// The first logged read sharing any seed with `seeds`.
    pub fn overlap(&self, seeds: &Range<u64>) -> Option<&Range<u64>> {
        self.reads
            .iter()
            .find(|r| r.start < seeds.end && seeds.start < r.end)
    }

    pub fn entry(seeds: &Range<u64>, rules: &str, setup: &str, unix_time: u64) -> String {
        format!(
            "{PREFIX}{}..{} rules {rules}, setup {setup}, read at unix time {unix_time}",
            seeds.start, seeds.end
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlap_detection() {
        let text = format!(
            "intro\n- difficulty study, seeds 100..200 rules sub, read at unix time 1\n{}\n",
            Ledger::entry(&(500..600), "edit", "{}", 2)
        );
        let l = Ledger::parse(&text).unwrap();
        assert_eq!(l.reads(), &[100..200, 500..600]);
        assert_eq!(l.overlap(&(199..300)), Some(&(100..200)));
        assert_eq!(l.overlap(&(101..102)), Some(&(100..200)));
        assert_eq!(l.overlap(&(200..500)), None);
        assert_eq!(l.overlap(&(0..100)), None);
        assert_eq!(l.overlap(&(0..101)), Some(&(100..200)));
        assert!(Ledger::parse("- difficulty study, seeds x..y").is_err());
    }
}
