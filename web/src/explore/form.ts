import { h } from '../dom'
import type { Engine } from '../engine/client'
import { href } from '../route'
import { icon } from '../ui/icons'
import { actions, button, field, panel } from '../ui/kit'

export const RULES = [
  ['sub', 'Change a letter', 'cold → cord'],
  ['indel', 'Add or remove a letter', 'cord → cords'],
  ['swap', 'Swap neighbouring letters', 'form → from'],
] as const

const PRESETS = [
  [0, 'Every word'],
  [2, 'Known words'],
  [3, 'Common words'],
  [4, 'Everyday words'],
] as const

const EXAMPLES = [
  ['cold', 'warm'],
  ['ape', 'man'],
  ['stone', 'flame'],
  ['head', 'tail'],
] as const

const PAIR = 'pair'

export type Form = { readonly from: string; readonly to: string; readonly rules: readonly string[]; readonly min: number }

export function read(params: URLSearchParams): Form {
  const rules = (params.get('rules') ?? 'sub').split(',').filter((r) => RULES.some(([k]) => k === r))
  const min = Number(params.get('min') ?? 0)
  return {
    from: params.get('from') ?? 'cold',
    to: params.get('to') ?? 'warm',
    rules: rules.length > 0 ? rules : ['sub'],
    min: Number.isFinite(min) ? Math.min(4, Math.max(0, min)) : 0,
  }
}

export function link(f: Form): string {
  return href('explore', { from: f.from, to: f.to, rules: f.rules.join(','), min: f.min })
}

function go(f: Form, over: Partial<Form>): void {
  location.replace(link({ ...f, ...over }))
}

/** Plain-language reading of a Zipf threshold: 3 is about once per million words. */
export function dictionaryLabel(min: number): string {
  if (min === 0) return 'However rare'
  const perMillion = 10 ** (min - 3)
  return perMillion >= 1 ? `Used ${+perMillion.toFixed(1)}+ times per million words` : `Used at least once per ${Math.round(1 / perMillion)} million words`
}

function wordField(label: string, value: string): { wrap: HTMLElement; input: HTMLInputElement } {
  const input = h('input', { type: 'text', value, spellcheck: false, autocapitalize: 'off', autocomplete: 'off', class: 'word-input', 'aria-label': label })
  return { wrap: h('label', { class: 'word-field' }, h('span', { class: 'field-label' }, label), input), input }
}

export function pairCard(f: Form, engine: Engine): HTMLElement {
  const from = wordField('From', f.from)
  const to = wordField('To', f.to)
  const swap = button('Swap words', 'ghost', () => {
    go(f, { from: to.input.value, to: from.input.value })
  }, 'swap')
  swap.classList.add('icon-only')
  const form = h('form', { class: 'pair', id: PAIR }, from.wrap, swap, to.wrap)
  const find = h('button', { type: 'submit', form: PAIR, class: 'btn primary' }, icon('search'), h('span', {}, 'Find ladders'))
  form.addEventListener('submit', (e) => {
    e.preventDefault()
    go(f, { from: from.input.value.trim().toLowerCase(), to: to.input.value.trim().toLowerCase() })
  })
  const surprise = button('Surprise me', 'secondary', () => {
    void engine.puzzle('medium', 3 + Math.floor(Math.random() * 3), Math.floor(Math.random() * 2 ** 31)).then((p) => {
      if (p !== null) go(f, { from: p.start, to: p.target })
    })
  }, 'shuffle')
  const chips = EXAMPLES.map(([a, b]) => h('a', { class: a === f.from && b === f.to ? 'chip pick on' : 'chip pick', href: link({ ...f, from: a, to: b }) }, `${a} → ${b}`))
  return panel('Word pair', { cls: 'pair-card', foot: actions([surprise], find) }, form, field('Examples', h('div', { class: 'picks' }, ...chips)))
}

export function movesCard(f: Form): HTMLElement {
  const cards = RULES.map(([key, label, example]) => {
    const on = f.rules.includes(key)
    const b = h('button', { type: 'button', class: on ? 'choice on' : 'choice', 'aria-pressed': on, disabled: on && f.rules.length === 1 }, h('span', { class: 'box' }, icon('check')), h('span', { class: 'choice-text' }, h('b', {}, label), h('span', {}, example)))
    b.addEventListener('click', () => {
      go(f, { rules: on ? f.rules.filter((r) => r !== key) : [...f.rules, key] })
    })
    return b
  })
  return panel('Allowed moves', { cls: 'choices' }, ...cards)
}

export function dictionaryCard(f: Form): HTMLElement {
  const cards = PRESETS.map(([min, label]) => {
    const on = f.min === min
    const b = h('button', { type: 'button', class: on ? 'choice radio on' : 'choice radio', 'aria-pressed': on }, h('span', { class: 'box' }), h('span', { class: 'choice-text' }, h('b', {}, label), h('span', {}, dictionaryLabel(min))))
    b.addEventListener('click', () => {
      go(f, { min })
    })
    return b
  })
  return panel('Dictionary', { cls: 'choices' }, ...cards)
}
