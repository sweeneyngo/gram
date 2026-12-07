import { type Bar, barChart, stackedChart } from '../charts/bars'
import { tableView, widthOf } from '../charts/frame'
import { h, pct } from '../dom'
import { CLAIMS, DETOUR, GIANT, MODELS, RULES, SEARCH } from './data'

const ORDINAL = ['var(--o1)', 'var(--o2)', 'var(--o3)', 'var(--o4)']
const INK = ['var(--on-light)', 'var(--on-dark)', 'var(--on-dark)', 'var(--on-dark)']
const WIDTH = 640

function card(title: string, lede: string, source: string, ...body: readonly HTMLElement[]): HTMLElement {
  return h('article', { class: 'card' }, h('h2', {}, title), h('p', {}, lede), ...body, h('p', { class: 'source' }, h('code', {}, source)))
}

function detour(width: number): HTMLElement {
  const stacks = DETOUR.rows.map((r) => ({ label: `${r.len} letters`, shares: r.shares }))
  const parts = DETOUR.parts.map((label, i) => ({ label, color: ORDINAL[i] ?? 'var(--dim)', ink: INK[i] ?? 'var(--on-dark)' }))
  return card(
    'Letters to change is a floor; the dictionary decides the rest',
    'How many more steps the shortest ladder takes than there are letters to change, for pairs of common words. Three-letter ladders are usually direct; five-letter ones almost never are.',
    'gram study anatomy --lens 3-6',
    stackedChart(stacks, parts, width, 'Detour by word length'),
    tableView('Detour by word length', stacks.map((s) => s.label), DETOUR.parts.map((p, i) => ({ label: p, values: DETOUR.rows.map((r) => pct(r.shares[i] ?? 0)) }))),
  )
}

function giant(width: number): HTMLElement {
  const bars = GIANT.map((g) => ({ label: `${g.len} letters`, value: g.share, text: pct(g.share), color: 'var(--s1)' }))
  return card(
    'Short words form one big graph; long words fall apart',
    'Share of words in the largest connected group. Each extra letter roughly halves how many one-letter neighbours a word has, and around 6–7 letters the graph breaks up. That is why the classic game uses 3–5 letters.',
    'gram stats --lens 3-8',
    barChart(bars, 1, width, 'Largest connected group by word length'),
    tableView('Graph structure by word length', bars.map((b) => b.label), [
      { label: 'largest group', values: bars.map((b) => b.text) },
      { label: 'mean neighbours', values: GIANT.map((g) => g.degree.toFixed(1)) },
    ]),
  )
}

function rules(width: number): HTMLElement {
  const bars = RULES.map((r) => ({ label: r.rules, value: r.connected, text: pct(r.connected), color: 'var(--s1)' }))
  return card(
    'Adding and removing letters changes the game; swaps barely do',
    'Pairs of common same-length words (3–8 letters) that a ladder can connect under each rule set. Add/remove also makes 63% of pairs of different lengths playable and saves 1.5 steps per ladder.',
    'gram study rules',
    barChart(bars, 1, width, 'Pairs connected by rule set'),
    tableView('Rule variants', bars.map((b) => b.label), [
      { label: 'same-length connected', values: bars.map((b) => b.text) },
      { label: 'steps saved', values: RULES.map((r) => r.saved.toFixed(2)) },
      { label: 'different lengths connected', values: RULES.map((r) => pct(r.cross)) },
    ]),
  )
}

function speedBars(key: 'classic' | 'edit'): Bar[] {
  return SEARCH.map((r) => ({ label: r.algo, value: r[key], text: `${r[key]} µs`, color: r.algo.startsWith('bidirectional') ? 'var(--s1)' : 'var(--de)' }))
}

function search(width: number): HTMLElement {
  const max = Math.max(...SEARCH.map((r) => r.edit))
  return card(
    'Searching from both ends beats “smarter” search',
    'Microseconds per shortest-ladder query. The letters-to-change bound reaches only 72–80% of the real distance, too weak for A* to prune much, so plain search from both ends wins: 7.7× faster than BFS on classic rules, 40× with add/remove.',
    'gram bench --pairs 600',
    h('h3', {}, 'classic rules'),
    barChart(speedBars('classic'), max, width, 'Query time, classic rules'),
    h('h3', {}, 'with add/remove'),
    barChart(speedBars('edit'), max, width, 'Query time with add/remove'),
    tableView('Query time (µs)', SEARCH.map((r) => r.algo), [
      { label: 'classic', values: SEARCH.map((r) => String(r.classic)) },
      { label: 'add/remove', values: SEARCH.map((r) => String(r.edit)) },
    ]),
  )
}

function difficulty(width: number): HTMLElement {
  const bars = MODELS.map((m) => ({ label: m.model, value: m.holdout, text: m.holdout.toFixed(3), color: 'var(--s1)' }))
  const claims = h(
    'ul',
    { class: 'claims' },
    ...CLAIMS.map((c) => h('li', {}, h('span', { class: c.confirmed ? 'badge ok' : 'badge no' }, c.confirmed ? '✓ confirmed' : '✗ not confirmed'), ` ${c.claim} `, h('span', { class: 'dim' }, c.result))),
  )
  return card(
    'What makes a puzzle hard, for simulated players',
    'R² of linear models predicting the simulated solve rate on 699 held-out puzzles, scored once against rules written down beforehand. These describe model players, not people: nothing here is calibrated on human play.',
    'gram study difficulty --split holdout',
    barChart(bars, 1, width, 'Held-out R² by model'),
    tableView('Model fit', bars.map((b) => b.label), [
      { label: 'dev R² (5-fold CV)', values: MODELS.map((m) => m.dev.toFixed(3)) },
      { label: 'holdout R²', values: bars.map((b) => b.text) },
    ]),
    claims,
  )
}

export function findingsView(host: HTMLElement): HTMLElement {
  const width = Math.min(WIDTH, widthOf(host) - 32)
  return h('section', { class: 'findings' }, detour(width), giant(width), rules(width), search(width), difficulty(width))
}
