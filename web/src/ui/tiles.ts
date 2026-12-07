import { h } from '../dom'

export type RowKind = 'rung' | 'target' | 'small'

export function tileRow(word: string, target: string, kind: RowKind): HTMLElement {
  const tiles = word.split('').map((c, i) => h('span', { class: kind !== 'target' && c === target[i] ? 'tile match' : 'tile' }, c))
  return h('div', { class: `row ${kind}`, 'aria-label': word }, ...tiles)
}

function typedClass(c: string, goal: string | undefined): string {
  if (c === '') return 'tile empty'
  return c === goal ? 'tile typed match' : 'tile typed'
}

const SHAKE: Keyframe[] = [{ transform: 'translateX(0)' }, { transform: 'translateX(-6px)' }, { transform: 'translateX(6px)' }, { transform: 'translateX(0)' }]

export type Entry = { readonly row: HTMLElement; readonly input: HTMLInputElement; reject: () => void }

/** A row of empty tiles that fills as the player types into the input layered over it. */
export function entryRow(len: number, target: string): Entry {
  const input = h('input', { type: 'text', class: 'entry-input', 'aria-label': 'next word', autocomplete: 'off', autocapitalize: 'off', spellcheck: false, maxlength: len, enterkeyhint: 'go' })
  const tiles = Array.from({ length: len }, () => h('span', { class: 'tile empty' }))
  const paint = (): void => {
    const word = input.value.toLowerCase().replace(/[^a-z]/g, '')
    input.value = word
    tiles.forEach((t, i) => {
      const c = word[i] ?? ''
      t.textContent = c
      t.className = typedClass(c, target[i])
      t.classList.toggle('caret', i === word.length)
    })
  }
  input.addEventListener('input', paint)
  const row = h('label', { class: 'row entry' }, ...tiles, input)
  paint()
  const reject = (): void => {
    if (!matchMedia('(prefers-reduced-motion: reduce)').matches) row.animate(SHAKE, { duration: 300 })
  }
  return { row, input, reject }
}
