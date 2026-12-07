import { h } from '../dom'
import type { Engine } from '../engine/client'
import type { Solved } from '../engine/schema'
import { href } from '../route'
import { dagView } from './dag'
import { percolationView } from './percolation'

const RULES = [
  ['sub', 'change a letter', 'cold → cord'],
  ['indel', 'add or remove a letter', 'cord → chord'],
  ['swap', 'swap two neighbouring letters', 'opts → pots'],
] as const

type Form = { from: string; to: string; rules: string[]; min: number }

function read(params: URLSearchParams): Form {
  const rules = (params.get('rules') ?? 'sub').split(',').filter((r) => RULES.some(([k]) => k === r))
  const min = Number(params.get('min') ?? 0)
  return {
    from: params.get('from') ?? 'cold',
    to: params.get('to') ?? 'warm',
    rules: rules.length > 0 ? rules : ['sub'],
    min: Number.isFinite(min) ? Math.min(4, Math.max(0, min)) : 0,
  }
}

function tile(label: string, value: string, title: string): HTMLElement {
  return h('div', { class: 'tile', title }, h('span', { class: 'value' }, value), h('span', { class: 'label' }, label))
}

function tiles(r: Solved): HTMLElement {
  const f = r.found?.features
  const letters = r.letters === null ? 'n/a' : String(r.letters)
  if (f === undefined) return h('div', { class: 'tiles' }, tile('steps', 'none', 'No ladder connects these words'), tile('letters to change', letters, 'Ignoring the dictionary'))
  return h(
    'div',
    { class: 'tiles' },
    tile('steps', String(f.steps), 'Fewest moves'),
    tile('letters to change', letters, 'Hamming distance, or Levenshtein when adding/removing letters is allowed'),
    tile('detour', f.detour > 0 ? `+${f.detour}` : String(f.detour), 'Extra steps the dictionary forces beyond the letters to change'),
    tile('shortest ladders', Math.round(f.optimal_ladders).toLocaleString(), 'How many different shortest ladders exist'),
    tile('using common words only', f.familiar_steps === null ? 'impossible' : `${f.familiar_steps} steps`, 'Shortest ladder when every word has Zipf ≥ 3'),
  )
}

function controls(form: Form): HTMLElement {
  const from = h('input', { type: 'text', value: form.from, 'aria-label': 'from', spellcheck: false, autocapitalize: 'off' })
  const to = h('input', { type: 'text', value: form.to, 'aria-label': 'to', spellcheck: false, autocapitalize: 'off' })
  const boxes = RULES.map(([key, label, eg]) => {
    const box = h('input', { type: 'checkbox', checked: form.rules.includes(key), value: key })
    return { key, box, label: h('label', { title: eg }, box, label) }
  })
  const slider = h('input', { type: 'range', min: 0, max: 4, step: 0.25, value: form.min, 'aria-label': 'dictionary threshold' })
  const shown = h('output', {}, `${form.min}`)
  const collect = (): Form => {
    const rules = boxes.filter((b) => b.box.checked).map((b) => b.key)
    return { from: from.value.trim().toLowerCase(), to: to.value.trim().toLowerCase(), rules: rules.length > 0 ? rules : ['sub'], min: Number(slider.value) }
  }
  const el = h(
    'form',
    { class: 'explore-form' },
    h('div', { class: 'pair' }, from, h('span', { class: 'arrow' }, '→'), to, h('button', { type: 'submit' }, 'solve')),
    h('div', { class: 'rules' }, ...boxes.map((b) => b.label)),
    h('label', { class: 'threshold', title: 'Zipf is log10 of uses per billion words: 3 ≈ once per million, 0 = unseen' }, 'only words with Zipf ≥ ', shown, slider),
  )
  el.addEventListener('submit', (e) => {
    e.preventDefault()
    apply(collect())
  })
  el.addEventListener('change', () => {
    apply(collect())
  })
  slider.addEventListener('input', () => {
    shown.textContent = slider.value
  })
  return el
}

function apply(f: Form): void {
  location.replace(href('explore', { from: f.from, to: f.to, rules: f.rules.join(','), min: f.min }))
}

export function exploreView(engine: Engine, params: URLSearchParams): HTMLElement {
  const form = read(params)
  const result = h('div', { class: 'result', 'aria-live': 'polite' }, h('p', { class: 'dim' }, 'solving…'))
  const perc = h('div', { class: 'perc' }, h('p', { class: 'dim' }, 'measuring every pair…'))
  const rules = form.rules.join(',')
  void engine
    .solve(form.from, form.to, rules, form.min)
    .then((r) => {
      result.replaceChildren(tiles(r), r.found === null ? h('p', { class: 'note warn' }, 'No ladder connects these words under these rules.') : dagView(r.found.dag))
    })
    .catch((e: unknown) => {
      result.replaceChildren(h('p', { class: 'note warn' }, e instanceof Error ? e.message : String(e)))
    })
  void engine.percolation(rules).then((c) => {
    perc.replaceChildren(percolationView(c, form.min, perc))
  })
  return h(
    'section',
    { class: 'explore' },
    controls(form),
    result,
    h('h2', {}, 'How a common-words-only dictionary falls apart'),
    h('p', { class: 'dim' }, `Every pair of common words (Zipf ≥ 4) of each length, under the rules above, when the dictionary keeps only words at or above a threshold. The vertical line is the threshold set above (Zipf ≥ ${form.min}).`),
    perc,
  )
}
