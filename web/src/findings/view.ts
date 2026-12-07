import { type Bar, barChart, stackedChart } from '../charts/bars'
import { tableView, widthOf } from '../charts/frame'
import { h, pct } from '../dom'
import { chip, group, pageHead, panel, statTile } from '../ui/kit'
import { CLAIMS, DETOUR, GIANT, MODELS, RULES, SEARCH } from './data'

const ORDINAL = ['var(--o1)', 'var(--o2)', 'var(--o3)', 'var(--o4)']
const INK = ['var(--on-light)', 'var(--on-dark)', 'var(--on-dark)', 'var(--on-dark)']
const WIDTH = 880

/** The last element is the table view, which goes in the card's footer. */
function card(title: string, lede: string, ...body: readonly HTMLElement[]): HTMLElement {
  return panel(title, { cls: 'finding', foot: body.at(-1) }, h('p', { class: 'lede' }, lede), ...body.slice(0, -1))
}

function detour(width: number): HTMLElement {
  const stacks = DETOUR.rows.map((r) => ({ label: `${r.len} letters`, shares: r.shares }))
  const parts = DETOUR.parts.map((label, i) => ({ label, color: ORDINAL[i] ?? 'var(--dim)', ink: INK[i] ?? 'var(--on-dark)' }))
  return card(
    'Letters to change is a floor; the dictionary decides the rest',
    'How many more steps the shortest ladder takes than there are letters to change, for pairs of common words. Three-letter ladders are usually direct; five-letter ones almost never are.',
    stackedChart(stacks, parts, width, 'Detour by word length'),
    tableView('Detour by word length', stacks.map((s) => s.label), DETOUR.parts.map((p, i) => ({ label: p, values: DETOUR.rows.map((r) => pct(r.shares[i] ?? 0)) }))),
  )
}

function giant(width: number): HTMLElement {
  const bars = GIANT.map((g) => ({ label: `${g.len} letters`, value: g.share, text: pct(g.share), color: 'var(--s1)' }))
  return card(
    'Short words form one big graph; long words fall apart',
    'Share of words in the largest connected group. Each extra letter roughly halves how many one-letter neighbours a word has, and around 6–7 letters the graph breaks up. That is why the classic game uses 3–5 letters.',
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
  return card(
    'What makes a puzzle hard, for simulated players',
    'R² of linear models predicting the simulated solve rate on 699 held-out puzzles, scored once against rules written down beforehand. These describe model players, not people: nothing here is calibrated on human play.',
    barChart(bars, 1, width, 'Held-out R² by model'),
    tableView('Model fit', bars.map((b) => b.label), [
      { label: 'dev R² (5-fold CV)', values: MODELS.map((m) => m.dev.toFixed(3)) },
      { label: 'holdout R²', values: bars.map((b) => b.text) },
    ]),
  )
}

function claims(): HTMLElement {
  const rows = CLAIMS.map((c) => h('tr', {}, h('td', {}, c.claim), h('td', { class: 'dim' }, c.result), h('td', {}, c.confirmed ? chip('Confirmed', 'good', 'check') : chip('Not confirmed', 'bad', 'cross'))))
  return panel(
    'Claims written down before scoring',
    { cls: 'finding' },
    h('p', { class: 'lede' }, 'Each claim and its pass bar were fixed before the 699 held-out puzzles were read, once.'),
    h('div', { class: 'scroll' }, h('table', { class: 'claims' }, h('tbody', {}, ...rows))),
  )
}

function glance(): HTMLElement {
  const held = CLAIMS.filter((c) => c.confirmed).length
  const four = GIANT.find((g) => g.len === 4)?.share ?? 0
  return h(
    'div',
    { class: 'stat-grid' },
    statTile('172,820', 'words studied'),
    statTile(pct(four), 'of 4-letter words in one graph'),
    statTile('7.7×', 'faster searching from both ends'),
    statTile(`${held} of ${CLAIMS.length}`, 'claims confirmed'),
  )
}

export function findingsView(host: HTMLElement): HTMLElement {
  const width = Math.min(WIDTH, widthOf(host) - 64)
  const head = pageHead('Findings', 'What experiments on the full dictionary say about the game. Methods and raw tables are in the ', h('a', { href: 'https://github.com/sweeneyngo/gram#what-the-game-teaches' }, 'repository'), '.')
  return h(
    'div',
    { class: 'page findings' },
    head,
    group('At a glance', 'wide', glance()),
    group('The word graph', 'wide', detour(width), giant(width), rules(width)),
    group('Searching it', 'wide', search(width)),
    group('Puzzle difficulty', 'wide', difficulty(width), claims()),
  )
}
