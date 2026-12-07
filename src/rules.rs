use crate::word::{Code, MAX_LEN};
use anyhow::{bail, Result};
use std::fmt;
use std::str::FromStr;

/// Which single-step moves a ladder allows. Insert and delete always come together so the graph stays undirected.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Rules {
    pub sub: bool,
    pub indel: bool,
    pub swap: bool,
}

impl Rules {
    pub const CLASSIC: Rules = Rules {
        sub: true,
        indel: false,
        swap: false,
    };

    pub const ALL: [Rules; 7] = {
        let mut out = [Rules::CLASSIC; 7];
        let mut i = 0;
        while i < 7 {
            let m = i + 1;
            out[i] = Rules {
                sub: m & 1 != 0,
                indel: m & 2 != 0,
                swap: m & 4 != 0,
            };
            i += 1;
        }
        out
    };

    pub fn for_each_move(self, w: Code, mut f: impl FnMut(Code)) {
        let n = w.len();
        if self.sub {
            for i in 0..n {
                let own = w.letter(i);
                (1..=26)
                    .filter(|&c| c != own)
                    .for_each(|c| f(w.with_letter(i, c)));
            }
        }
        if self.indel {
            (0..n).for_each(|i| f(w.delete(i)));
            if n < MAX_LEN {
                for i in 0..=n {
                    (1..=26).for_each(|c| f(w.insert(i, c)));
                }
            }
        }
        if self.swap {
            (0..n.saturating_sub(1))
                .filter(|&i| w.letter(i) != w.letter(i + 1))
                .for_each(|i| f(w.swap(i)));
        }
    }

    pub fn is_move(self, a: Code, b: Code) -> bool {
        let mut found = false;
        self.for_each_move(a, |c| found |= c == b);
        found
    }

    /// Fewest moves between two strings if every string were a word: an admissible A* heuristic.
    /// Exact without swaps; with swaps it is the larger of two valid lower bounds.
    pub fn edit_lower_bound(self, a: Code, b: Code) -> u32 {
        if !self.swap {
            return edit_distance(a, b, self.sub, self.indel);
        }
        if !self.indel && a.len() != b.len() {
            return INF;
        }
        let (ea, eb) = multiset_excess(a, b);
        let multiset = match (self.sub, self.indel) {
            (true, true) => ea.max(eb),
            (true, false) => ea,
            (false, true) => ea + eb,
            (false, false) if ea + eb == 0 => 0,
            (false, false) => INF,
        };
        let halved = match self.sub || self.indel {
            true => edit_distance(a, b, self.sub, self.indel).div_ceil(2),
            false => 0,
        };
        halved.max(multiset)
    }
}

pub const INF: u32 = u32::MAX / 4;

fn edit_distance(a: Code, b: Code, sub: bool, indel: bool) -> u32 {
    let (n, m) = (a.len(), b.len());
    if !indel {
        if n != m || !sub {
            return if a == b { 0 } else { INF };
        }
        return (0..n).filter(|&i| a.letter(i) != b.letter(i)).count() as u32;
    }
    let mut prev: Vec<u32> = (0..=m as u32).collect();
    let mut cur = vec![0u32; m + 1];
    for i in 1..=n {
        cur[0] = i as u32;
        for j in 1..=m {
            let same = a.letter(i - 1) == b.letter(j - 1);
            let diag = if same {
                prev[j - 1]
            } else if sub {
                prev[j - 1] + 1
            } else {
                INF
            };
            cur[j] = diag.min(prev[j] + 1).min(cur[j - 1] + 1);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[m]
}

fn multiset_excess(a: Code, b: Code) -> (u32, u32) {
    let mut count = [0i32; 27];
    a.letters().for_each(|c| count[c as usize] += 1);
    b.letters().for_each(|c| count[c as usize] -= 1);
    count.iter().fold((0, 0), |(ea, eb), &d| {
        (ea + d.max(0) as u32, eb + (-d).max(0) as u32)
    })
}

impl FromStr for Rules {
    type Err = anyhow::Error;

    fn from_str(s: &str) -> Result<Self> {
        let mut r = Rules {
            sub: false,
            indel: false,
            swap: false,
        };
        for part in s.split(',').map(str::trim) {
            match part {
                "sub" | "classic" => r.sub = true,
                "indel" => r.indel = true,
                "swap" => r.swap = true,
                "edit" => {
                    r.sub = true;
                    r.indel = true;
                }
                "all" => {
                    r = Rules {
                        sub: true,
                        indel: true,
                        swap: true,
                    }
                }
                other => bail!("unknown rule `{other}` (use sub, indel, swap, edit, all)"),
            }
        }
        if r == (Rules {
            sub: false,
            indel: false,
            swap: false,
        }) {
            bail!("no rules given");
        }
        Ok(r)
    }
}

impl fmt::Display for Rules {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let parts: Vec<&str> = [
            (self.sub, "sub"),
            (self.indel, "indel"),
            (self.swap, "swap"),
        ]
        .into_iter()
        .filter_map(|(on, name)| on.then_some(name))
        .collect();
        f.write_str(&parts.join(","))
    }
}
