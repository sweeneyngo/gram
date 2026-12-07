use crate::graph::Graph;
use crate::lexicon::Lexicon;
use crate::rules::INF;
use rayon::prelude::*;
use std::cmp::Reverse;
use std::collections::BinaryHeap;

pub const UNREACHED: u16 = u16::MAX;

#[derive(Clone, Debug, Default)]
pub struct Outcome {
    pub path: Option<Vec<u32>>,
    pub expanded: u64,
}

impl Outcome {
    pub fn steps(&self) -> Option<usize> {
        self.path.as_ref().map(|p| p.len() - 1)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum, serde::Serialize)]
pub enum Algo {
    /// Breadth-first search from the start.
    Bfs,
    /// Breadth-first from both ends, always growing the smaller frontier.
    Bidir,
    /// A* with the edit-distance lower bound (letters that differ, ignoring the dictionary).
    Astar,
    /// A* with landmark (ALT) triangle-inequality bounds, maxed with the edit bound.
    Alt,
    /// A* with the true distance as heuristic: the expansion floor any heuristic could reach.
    Oracle,
}

/// Reusable search buffers. Each query bumps an epoch instead of clearing arrays.
pub struct Searcher<'a> {
    g: &'a Graph,
    lex: &'a Lexicon,
    epoch: u32,
    seen: [Vec<u32>; 2],
    dist: [Vec<u32>; 2],
    parent: [Vec<u32>; 2],
    closed: Vec<u32>,
    pub landmarks: Option<Landmarks>,
    pub check_components: bool,
}

impl<'a> Searcher<'a> {
    pub fn new(g: &'a Graph, lex: &'a Lexicon) -> Self {
        let n = g.n();
        Searcher {
            g,
            lex,
            epoch: 0,
            seen: [vec![0; n], vec![0; n]],
            dist: [vec![0; n], vec![0; n]],
            parent: [vec![0; n], vec![0; n]],
            closed: vec![0; n],
            landmarks: None,
            check_components: true,
        }
    }

    pub fn with_landmarks(mut self, k: usize) -> Self {
        self.landmarks = Some(Landmarks::select(self.g, k));
        self
    }

    fn reset(&mut self) {
        if self.epoch == u32::MAX {
            self.seen.iter_mut().for_each(|s| s.fill(0));
            self.closed.fill(0);
            self.epoch = 0;
        }
        self.epoch += 1;
    }

    fn known(&self, side: usize, v: u32) -> Option<u32> {
        (self.seen[side][v as usize] == self.epoch).then(|| self.dist[side][v as usize])
    }

    fn set(&mut self, side: usize, v: u32, d: u32, p: u32) {
        let i = v as usize;
        self.seen[side][i] = self.epoch;
        self.dist[side][i] = d;
        self.parent[side][i] = p;
    }

    fn trace(&self, side: usize, mut v: u32) -> Vec<u32> {
        let mut out = vec![v];
        while self.parent[side][v as usize] != v {
            v = self.parent[side][v as usize];
            out.push(v);
        }
        out.reverse();
        out
    }

    pub fn solve(&mut self, algo: Algo, a: u32, b: u32) -> Outcome {
        if self.check_components && !self.g.connected(a, b) {
            return Outcome::default();
        }
        match algo {
            Algo::Bfs => self.bfs(a, b),
            Algo::Bidir => self.bidir(a, b),
            Algo::Astar => {
                let (rules, codes, t) = (self.g.rules, &self.lex.codes, self.lex.codes[b as usize]);
                self.astar(a, b, |v| rules.edit_lower_bound(codes[v as usize], t))
            }
            Algo::Alt => {
                let lm = self
                    .landmarks
                    .take()
                    .unwrap_or_else(|| Landmarks::select(self.g, 8));
                let (rules, codes, t) = (self.g.rules, &self.lex.codes, self.lex.codes[b as usize]);
                let out = self.astar(a, b, |v| {
                    lm.bound(v, b)
                        .max(rules.edit_lower_bound(codes[v as usize], t))
                });
                self.landmarks = Some(lm);
                out
            }
            Algo::Oracle => {
                let d = distances(self.g, b);
                self.astar(a, b, |v| match d[v as usize] {
                    UNREACHED => INF,
                    x => u32::from(x),
                })
            }
        }
    }

    pub fn bfs(&mut self, a: u32, b: u32) -> Outcome {
        self.reset();
        self.set(0, a, 0, a);
        let mut queue = std::collections::VecDeque::from([a]);
        let mut expanded = 0;
        while let Some(v) = queue.pop_front() {
            if v == b {
                return Outcome {
                    path: Some(self.trace(0, b)),
                    expanded,
                };
            }
            expanded += 1;
            let d = self.dist[0][v as usize];
            for &w in self.g.neighbors(v) {
                if self.known(0, w).is_none() {
                    self.set(0, w, d + 1, v);
                    queue.push_back(w);
                }
            }
        }
        Outcome {
            path: None,
            expanded,
        }
    }

    pub fn bidir(&mut self, a: u32, b: u32) -> Outcome {
        self.reset();
        self.set(0, a, 0, a);
        self.set(1, b, 0, b);
        if a == b {
            return Outcome {
                path: Some(vec![a]),
                expanded: 0,
            };
        }
        let mut frontier = [vec![a], vec![b]];
        let mut expanded = 0;
        while !frontier[0].is_empty() && !frontier[1].is_empty() {
            let side = usize::from(frontier[1].len() < frontier[0].len());
            let mut next = Vec::new();
            for &v in &frontier[side] {
                expanded += 1;
                let d = self.dist[side][v as usize];
                for &w in self.g.neighbors(v) {
                    if self.known(side, w).is_none() {
                        self.set(side, w, d + 1, v);
                        next.push(w);
                    }
                    // The first meeting is optimal: a shallower meeting on the other side would have met one expansion earlier.
                    if self.known(1 - side, w).is_some() {
                        return Outcome {
                            path: Some(self.join(w)),
                            expanded,
                        };
                    }
                }
            }
            frontier[side] = next;
        }
        Outcome {
            path: None,
            expanded,
        }
    }

    fn join(&self, meet: u32) -> Vec<u32> {
        let mut path = self.trace(0, meet);
        let mut back = self.trace(1, meet);
        back.pop();
        path.extend(back.into_iter().rev());
        path
    }

    /// A* on unit edge costs with a bucket queue keyed by f; within a bucket, the deepest node pops first.
    pub fn astar(&mut self, a: u32, b: u32, h: impl Fn(u32) -> u32) -> Outcome {
        self.reset();
        let h0 = h(a);
        if h0 >= INF {
            return Outcome::default();
        }
        self.set(0, a, 0, a);
        let mut buckets: Vec<Vec<u32>> = vec![Vec::new(); h0 as usize + 1];
        buckets[h0 as usize].push(a);
        let mut f = h0 as usize;
        let mut expanded = 0;
        while f < buckets.len() {
            let Some(v) = buckets[f].pop() else {
                f += 1;
                continue;
            };
            if self.closed[v as usize] == self.epoch {
                continue;
            }
            if v == b {
                return Outcome {
                    path: Some(self.trace(0, b)),
                    expanded,
                };
            }
            self.closed[v as usize] = self.epoch;
            expanded += 1;
            let g = self.dist[0][v as usize] + 1;
            for &w in self.g.neighbors(v) {
                if self.known(0, w).is_some_and(|old| old <= g) {
                    continue;
                }
                let hw = h(w);
                if hw >= INF {
                    continue;
                }
                self.set(0, w, g, v);
                self.closed[w as usize] = 0;
                let fw = (g + hw) as usize;
                if fw >= buckets.len() {
                    buckets.resize(fw + 1, Vec::new());
                }
                buckets[fw].push(w);
                f = f.min(fw);
            }
        }
        Outcome {
            path: None,
            expanded,
        }
    }

    /// Among the shortest ladders, the one that leans most on common words.
    pub fn familiar_shortest(&mut self, a: u32, b: u32) -> Option<Vec<u32>> {
        const STEP: u32 = 100_000;
        let cost: Vec<u32> = self
            .lex
            .zipf
            .iter()
            .map(|&z| STEP + (100.0 * (8.0 - z).clamp(0.0, 8.0)) as u32)
            .collect();
        self.cheapest(a, b, &cost).map(|(p, _)| p)
    }

    /// Cheapest ladder when entering word `v` costs `cost[v]` (Dijkstra).
    pub fn cheapest(&mut self, a: u32, b: u32, cost: &[u32]) -> Option<(Vec<u32>, u32)> {
        self.reset();
        self.set(0, a, 0, a);
        let mut heap = BinaryHeap::from([Reverse((0u32, a))]);
        while let Some(Reverse((d, v))) = heap.pop() {
            if self.closed[v as usize] == self.epoch {
                continue;
            }
            self.closed[v as usize] = self.epoch;
            if v == b {
                return Some((self.trace(0, b), d));
            }
            for &w in self.g.neighbors(v) {
                let nd = d + cost[w as usize];
                if self.known(0, w).is_none_or(|old| nd < old) {
                    self.set(0, w, nd, v);
                    heap.push(Reverse((nd, w)));
                }
            }
        }
        None
    }
}

/// Hop distance from `src` to every word; `UNREACHED` where no ladder exists.
pub fn distances(g: &Graph, src: u32) -> Vec<u16> {
    let mut dist = vec![UNREACHED; g.n()];
    dist[src as usize] = 0;
    let mut frontier = vec![src];
    let mut next = Vec::new();
    let mut d = 0u16;
    while !frontier.is_empty() {
        d += 1;
        for &v in &frontier {
            for &w in g.neighbors(v) {
                if dist[w as usize] == UNREACHED {
                    dist[w as usize] = d;
                    next.push(w);
                }
            }
        }
        std::mem::swap(&mut frontier, &mut next);
        next.clear();
    }
    dist
}

/// Precomputed BFS distances from a few far-apart words. For any v, t: d(v,t) ≥ |d(L,v) − d(L,t)|.
pub struct Landmarks {
    pub ids: Vec<u32>,
    dist: Vec<Vec<u16>>,
}

impl Landmarks {
    pub fn select(g: &Graph, k: usize) -> Landmarks {
        let mut ids = Vec::new();
        let mut dist: Vec<Vec<u16>> = Vec::new();
        let Some(giant) = g.giant() else {
            return Landmarks { ids, dist };
        };
        let mut nearest = vec![u16::MAX; g.n()];
        let mut pick = (0..g.n() as u32)
            .find(|&v| g.component[v as usize] == giant)
            .unwrap_or(0);
        for _ in 0..k {
            let d = distances(g, pick);
            nearest
                .iter_mut()
                .zip(&d)
                .for_each(|(m, &x)| *m = (*m).min(x));
            ids.push(pick);
            dist.push(d);
            pick = (0..g.n() as u32)
                .filter(|&v| g.component[v as usize] == giant)
                .max_by_key(|&v| (nearest[v as usize], std::cmp::Reverse(v)))
                .unwrap_or(pick);
        }
        Landmarks { ids, dist }
    }

    pub fn bound(&self, v: u32, t: u32) -> u32 {
        self.dist
            .iter()
            .filter_map(|d| match (d[v as usize], d[t as usize]) {
                (UNREACHED, _) | (_, UNREACHED) => None,
                (x, y) => Some(u32::from(x.abs_diff(y))),
            })
            .max()
            .unwrap_or(0)
    }
}

/// BFS from every source in parallel; `f` folds each source's distance row into a per-thread accumulator.
pub fn fold_sources<T: Send>(
    g: &Graph,
    sources: &[u32],
    init: impl Fn() -> T + Sync + Send,
    f: impl Fn(T, u32, &[u16]) -> T + Sync + Send,
    merge: impl Fn(T, T) -> T + Sync + Send,
) -> T {
    sources
        .par_iter()
        .fold(&init, |acc, &s| f(acc, s, &distances(g, s)))
        .reduce(&init, merge)
}
