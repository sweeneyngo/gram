import { h, s } from '../dom'

export type Column = { readonly label: string; readonly values: readonly string[] }

export function tableView(caption: string, rowLabels: readonly string[], columns: readonly Column[]): HTMLElement {
  const head = h('tr', {}, h('th', { scope: 'col' }, ''), ...columns.map((c) => h('th', { scope: 'col' }, c.label)))
  const rows = rowLabels.map((label, i) =>
    h('tr', {}, h('th', { scope: 'row' }, label), ...columns.map((c) => h('td', {}, c.values[i] ?? '–'))),
  )
  return h(
    'details',
    { class: 'table-view' },
    h('summary', {}, 'table'),
    h('table', {}, h('caption', {}, caption), h('thead', {}, head), h('tbody', {}, ...rows)),
  )
}

export type Key = { readonly label: string; readonly color: string; readonly shape: 'line' | 'box' }

export function legend(keys: readonly Key[]): HTMLElement {
  return h(
    'div',
    { class: 'legend' },
    ...keys.map((k) => h('span', {}, h('i', { class: `key ${k.shape}`, style: `--c: ${k.color}` }), k.label)),
  )
}

export class Tip {
  readonly node = h('div', { class: 'tip', role: 'status', hidden: true })

  show(x: number, y: number, rows: readonly (readonly [string, string, string?])[]): void {
    this.node.replaceChildren(
      ...rows.map(([value, label, color]) =>
        h(
          'div',
          {},
          color === undefined ? '' : h('i', { class: 'key line', style: `--c: ${color}` }),
          h('b', {}, value),
          ` ${label}`,
        ),
      ),
    )
    this.node.style.left = `${x}px`
    this.node.style.top = `${y}px`
    this.node.hidden = false
  }

  hide(): void {
    this.node.hidden = true
  }
}

export function gridline(x1: number, y1: number, x2: number, y2: number): SVGLineElement {
  return s('line', { x1, y1, x2, y2, class: 'grid' })
}

export function widthOf(container: HTMLElement, min = 320): number {
  return Math.max(min, Math.floor(container.getBoundingClientRect().width))
}
