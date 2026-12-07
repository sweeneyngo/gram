import { h } from '../dom'
import type { Engine } from '../engine/client'
import type { Solved } from '../engine/schema'
import { banner, chip, group, pageHead, panel, statTile } from '../ui/kit'
import { tileRow } from '../ui/tiles'
import { dagLegend, dagView } from './dag'
import { dictionaryCard, type Form, movesCard, pairCard, read } from './form'
import { percolationView } from './percolation'

function stats(r: Solved): HTMLElement {
  const f = r.found?.features
  const letters = r.letters === null ? '–' : String(r.letters)
  if (f === undefined) return h('div', { class: 'stat-grid' }, statTile('–', 'steps'), statTile(letters, 'letters to change'))
  return h(
    'div',
    { class: 'stat-grid' },
    statTile(String(f.steps), 'steps'),
    statTile(letters, 'letters to change'),
    statTile(f.detour > 0 ? `+${f.detour}` : String(f.detour), 'detour'),
    statTile(Math.round(f.optimal_ladders).toLocaleString(), f.optimal_ladders === 1 ? 'shortest ladder' : 'shortest ladders'),
  )
}

function familiar(r: Solved): HTMLElement {
  const steps = r.found?.features.familiar_steps
  if (steps === null || steps === undefined) return banner('No ladder exists using only common words.', 'bad')
  return banner(`Using only common words takes ${steps} steps.`, steps === r.found?.features.steps ? 'good' : 'neutral')
}

function found(r: Solved, target: string): HTMLElement[] {
  if (r.found === null) return [stats(r), panel('No ladder', {}, banner('No ladder connects these words with these moves and this dictionary. Try allowing more moves or more words.', 'bad'))]
  const example = r.found.example
  return [
    stats(r),
    panel(
      'Most familiar ladder',
      { aside: chip(`${example.length - 1} steps`), cls: 'familiar' },
      h('div', { class: 'small-ladder' }, ...example.map((w) => tileRow(w, target, 'small'))),
      familiar(r),
    ),
    panel('Every shortest ladder', { aside: dagLegend(), cls: 'dag-card' }, dagView(r.found.dag)),
  ]
}

function solve(engine: Engine, form: Form, result: HTMLElement): void {
  void engine
    .solve(form.from, form.to, form.rules.join(','), form.min)
    .then((r) => {
      result.replaceChildren(...found(r, form.to))
    })
    .catch((e: unknown) => {
      result.replaceChildren(panel('Check the words', {}, banner(e instanceof Error ? e.message : String(e), 'bad')))
    })
}

export function exploreView(engine: Engine, params: URLSearchParams): HTMLElement {
  const form = read(params)
  const result = h('div', { class: 'results', 'aria-live': 'polite' }, panel('Finding ladders…', {}))
  const perc = h('div', { class: 'perc' }, h('p', { class: 'dim' }, 'Measuring every pair…'))
  solve(engine, form, result)
  void engine.percolation(form.rules.join(',')).then((c) => {
    perc.replaceChildren(percolationView(c, form.min, perc))
  })
  const curve = panel(
    'Pairs still connected as rare words are removed',
    { cls: 'curve' },
    h('p', { class: 'lede' }, 'Each line is a word length. The vertical line is your dictionary setting.'),
    perc,
  )
  return h(
    'div',
    { class: 'page' },
    pageHead('Explore', 'Find every shortest ladder between two words, under the rules and dictionary you choose.'),
    h(
      'div',
      { class: 'layout explore' },
      group('Search', 'pair-group', pairCard(form, engine)),
      group('Results', 'main', result),
      group('Settings', 'side', movesCard(form), dictionaryCard(form)),
    ),
    group('Rare words hold long ladders together', 'wide', curve),
  )
}
