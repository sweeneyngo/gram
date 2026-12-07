use crate::graph::Graph;
use crate::lexicon::{Lexicon, WordId};
use rayon::prelude::*;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, VecDeque};
use std::num::NonZeroU16;
use std::sync::Arc;

pub const DEFAULT_LANDMARKS: usize = 16;

/// Hop distance from one source to every word; `None` where no ladder exists.
#[derive(Clone)]
pub struct Distances(Vec<Option<NonZeroU16>>);

impl Distances {
    pub fn get(&self, v: WordId) -> Option<u16> {
        self.0[v.index()].map(|d| d.get() - 1)
    }

    pub fn iter(&self) -> impl Iterator<Item = (WordId, u16)> + '_ {
        self.0
            .iter()
            .enumerate()
            .filter_map(|(i, d)| Some((WordId::from_index(i), d.as_ref()?.get() - 1)))
    }
}

/// Hop distance from `src` to every word.
pub fn distances(g: &Graph, src: WordId) -> Distances {
    let mut dist = vec![None; g.n()];
    dist[src.index()] = NonZeroU16::new(1);
    let mut frontier = vec![src];
    let mut next = Vec::new();
    let mut d: u16 = 1;
    while !frontier.is_empty() {
        d += 1;
        for &v in &frontier {
            for &w in g.neighbors(v) {
                if dist[w.index()].is_none() {
                    dist[w.index()] = NonZeroU16::new(d);
                    next.push(w);
                }
            }
        }
        std::mem::swap(&mut frontier, &mut next);
        next.clear();
    }
    Distances(dist)
}

/// A non-empty sequence of words, each one legal move from the last.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ladder(Vec<WordId>);

impl Ladder {
    pub fn words(&self) -> &[WordId] {
        &self.0
    }

    pub fn steps(&self) -> u32 {
        self.0.len() as u32 - 1
    }

    pub fn spelled(&self, lex: &Lexicon) -> Vec<String> {
        self.0.iter().map(|&v| lex.word(v)).collect()
    }
}

#[derive(Clone, Debug, Default)]
pub struct Outcome {
    pub ladder: Option<Ladder>,
    pub expanded: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "cli", derive(clap::ValueEnum))]
pub enum Algo {
    /// Breadth-first search from the start.
    Bfs,
    /// Breadth-first from both ends, always growing the smaller frontier.
    Bidir,
    /// A* with the edit-distance lower bound (moves needed if every string were a word).
    Astar,
    /// A* with landmark (ALT) triangle-inequality bounds, maxed with the edit bound. Selects 16 landmarks on first use.
    Alt,
    /// A* with the true distance as heuristic: the expansion floor any heuristic could reach.
    Oracle,
}

/// Reusable search buffers for queries on one graph.
pub struct Searcher<'a> {
    g: &'a Graph,
    lex: &'a Lexicon,
    epoch: u32,
    seen: [Vec<u32>; 2],
    dist: [Vec<u32>; 2],
    parent: [Vec<WordId>; 2],
    closed: Vec<u32>,
    pub landmarks: Option<Arc<Landmarks>>,
    pub check_components: bool,
}

impl<'a> Searcher<'a> {
    pub fn new(g: &'a Graph, lex: &'a Lexicon) -> Self {
        let n = g.n();
        let origin = WordId::from_index(0);
        Searcher {
            g,
            lex,
            epoch: 0,
            seen: [vec![0; n], vec![0; n]],
            dist: [vec![0; n], vec![0; n]],
            parent: [vec![origin; n], vec![origin; n]],
            closed: vec![0; n],
            landmarks: None,
            check_components: true,
        }
    }

    pub fn with_landmarks(mut self, k: usize) -> Self {
        self.landmarks = Some(Arc::new(Landmarks::select(self.g, k)));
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

    fn known(&self, side: usize, v: WordId) -> Option<u32> {
        (self.seen[side][v.index()] == self.epoch).then(|| self.dist[side][v.index()])
    }

    fn set(&mut self, side: usize, v: WordId, d: u32, p: WordId) {
        self.seen[side][v.index()] = self.epoch;
        self.dist[side][v.index()] = d;
        self.parent[side][v.index()] = p;
    }

    fn trace(&self, side: usize, mut v: WordId) -> Vec<WordId> {
        let mut out = vec![v];
        while self.parent[side][v.index()] != v {
            v = self.parent[side][v.index()];
            out.push(v);
        }
        out.reverse();
        out
    }

    pub fn solve(&mut self, algo: Algo, a: WordId, b: WordId) -> Outcome {
        if self.check_components && !self.g.connected(a, b) {
            return Outcome::default();
        }
        let (rules, lex, t) = (self.g.rules(), self.lex, self.lex.code(b));
        let edit = move |v: WordId| rules.lower_bound(lex.code(v), t);
        match algo {
            Algo::Bfs => self.bfs(a, b),
            Algo::Bidir => self.bidir(a, b),
            Algo::Astar => self.astar(a, b, edit),
            Algo::Alt => {
                let g = self.g;
                let lm = self
                    .landmarks
                    .get_or_insert_with(|| Arc::new(Landmarks::select(g, DEFAULT_LANDMARKS)))
                    .clone();
                self.astar(a, b, |v| edit(v).map(|h| h.max(lm.bound(v, b))))
            }
            Algo::Oracle => {
                let d = distances(self.g, b);
                self.astar(a, b, |v| d.get(v).map(u32::from))
            }
        }
    }

    pub fn bfs(&mut self, a: WordId, b: WordId) -> Outcome {
        self.reset();
        self.set(0, a, 0, a);
        let mut queue = VecDeque::from([a]);
        let mut expanded = 0;
        while let Some(v) = queue.pop_front() {
            if v == b {
                return Outcome {
                    ladder: Some(Ladder(self.trace(0, b))),
                    expanded,
                };
            }
            expanded += 1;
            let d = self.dist[0][v.index()];
            for &w in self.g.neighbors(v) {
                if self.known(0, w).is_none() {
                    self.set(0, w, d + 1, v);
                    queue.push_back(w);
                }
            }
        }
        Outcome {
            ladder: None,
            expanded,
        }
    }

    pub fn bidir(&mut self, a: WordId, b: WordId) -> Outcome {
        self.reset();
        self.set(0, a, 0, a);
        self.set(1, b, 0, b);
        if a == b {
            return Outcome {
                ladder: Some(Ladder(vec![a])),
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
                let d = self.dist[side][v.index()];
                for &w in self.g.neighbors(v) {
                    if self.known(side, w).is_none() {
                        self.set(side, w, d + 1, v);
                        next.push(w);
                    }
                    if self.known(1 - side, w).is_some() {
                        return Outcome {
                            ladder: Some(self.join(w)),
                            expanded,
                        };
                    }
                }
            }
            frontier[side] = next;
        }
        Outcome {
            ladder: None,
            expanded,
        }
    }

    fn join(&self, meet: WordId) -> Ladder {
        let mut path = self.trace(0, meet);
        let mut back = self.trace(1, meet);
        back.pop();
        path.extend(back.into_iter().rev());
        Ladder(path)
    }

    /// A* on unit edge costs with a bucket queue keyed by f; each bucket is LIFO.
    /// `h` returns `None` where the target is unreachable, which prunes that word.
    pub fn astar(&mut self, a: WordId, b: WordId, h: impl Fn(WordId) -> Option<u32>) -> Outcome {
        self.reset();
        let Some(h0) = h(a) else {
            return Outcome::default();
        };
        self.set(0, a, 0, a);
        let mut buckets: Vec<Vec<WordId>> = vec![Vec::new(); h0 as usize + 1];
        buckets[h0 as usize].push(a);
        let mut f = h0 as usize;
        let mut expanded = 0;
        while f < buckets.len() {
            let Some(v) = buckets[f].pop() else {
                f += 1;
                continue;
            };
            if self.closed[v.index()] == self.epoch {
                continue;
            }
            if v == b {
                return Outcome {
                    ladder: Some(Ladder(self.trace(0, b))),
                    expanded,
                };
            }
            self.closed[v.index()] = self.epoch;
            expanded += 1;
            let g = self.dist[0][v.index()] + 1;
            for &w in self.g.neighbors(v) {
                if self.known(0, w).is_some_and(|old| old <= g) {
                    continue;
                }
                let Some(hw) = h(w) else { continue };
                self.set(0, w, g, v);
                self.closed[w.index()] = 0;
                let fw = (g + hw) as usize;
                if fw >= buckets.len() {
                    buckets.resize(fw + 1, Vec::new());
                }
                buckets[fw].push(w);
                f = f.min(fw);
            }
        }
        Outcome {
            ladder: None,
            expanded,
        }
    }

    /// Among the shortest ladders, the one that leans most on common words.
    pub fn familiar_shortest(&mut self, a: WordId, b: WordId) -> Option<Ladder> {
        const STEP: u32 = 100_000;
        let lex = self.lex;
        self.cheapest(a, b, |v| {
            STEP + (100.0 * (8.0 - lex.zipf(v).get()).clamp(0.0, 8.0)) as u32
        })
        .map(|(l, _)| l)
    }

    /// Cheapest ladder when entering word `v` costs `cost(v)` (Dijkstra).
    pub fn cheapest(
        &mut self,
        a: WordId,
        b: WordId,
        cost: impl Fn(WordId) -> u32,
    ) -> Option<(Ladder, u32)> {
        self.reset();
        self.set(0, a, 0, a);
        let mut heap = BinaryHeap::from([Reverse((0u32, a))]);
        while let Some(Reverse((d, v))) = heap.pop() {
            if self.closed[v.index()] == self.epoch {
                continue;
            }
            self.closed[v.index()] = self.epoch;
            if v == b {
                return Some((Ladder(self.trace(0, b)), d));
            }
            for &w in self.g.neighbors(v) {
                let nd = d + cost(w);
                if self.known(0, w).is_none_or(|old| nd < old) {
                    self.set(0, w, nd, v);
                    heap.push(Reverse((nd, w)));
                }
            }
        }
        None
    }
}

/// Precomputed BFS distances from a few far-apart words. For any v, t: d(v,t) ≥ |d(L,v) − d(L,t)|.
pub struct Landmarks {
    pub ids: Vec<WordId>,
    dist: Vec<Distances>,
}

impl Landmarks {
    pub fn select(g: &Graph, k: usize) -> Landmarks {
        let members: Vec<WordId> = match g.giant() {
            Some(giant) => g.ids().filter(|&v| g.component(v) == giant).collect(),
            None => Vec::new(),
        };
        let mut nearest = vec![u16::MAX; g.n()];
        let mut ids = Vec::new();
        let mut dist = Vec::new();
        let mut pick = members.first().copied();
        while let (Some(p), true) = (pick, ids.len() < k) {
            let d = distances(g, p);
            d.iter()
                .for_each(|(v, x)| nearest[v.index()] = nearest[v.index()].min(x));
            ids.push(p);
            dist.push(d);
            pick = members
                .iter()
                .copied()
                .max_by_key(|&v| (nearest[v.index()], Reverse(v)));
        }
        Landmarks { ids, dist }
    }

    pub fn bound(&self, v: WordId, t: WordId) -> u32 {
        self.dist
            .iter()
            .filter_map(|d| Some(u32::from(d.get(v)?.abs_diff(d.get(t)?))))
            .max()
            .unwrap_or(0)
    }
}

/// BFS from every source in parallel; `f` folds each source's distances into a per-thread accumulator.
pub fn fold_sources<T: Send>(
    g: &Graph,
    sources: &[WordId],
    init: impl Fn() -> T + Sync + Send,
    f: impl Fn(T, WordId, &Distances) -> T + Sync + Send,
    merge: impl Fn(T, T) -> T + Sync + Send,
) -> T {
    sources
        .par_iter()
        .fold(&init, |acc, &s| f(acc, s, &distances(g, s)))
        .reduce(&init, merge)
}
