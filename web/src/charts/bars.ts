import { h, s } from '../dom'
import { gridline, type Key, legend, Tip } from './frame'

export type Bar = { readonly label: string; readonly value: number; readonly text: string; readonly color: string }

const ROW = 34
const THICK = 18
const LABEL = 150
const RIGHT = 56

const RADIUS = 4

function barPath(x: number, y: number, w: number, roundEnd: boolean): string {
  const r = roundEnd ? Math.min(RADIUS, w / 2) : 0
  const end = x + w
  const bottom = y + THICK
  const topEdge = `M${x},${y}H${end - r}`
  const roundedEnd = `Q${end},${y} ${end},${y + r}V${bottom - r}Q${end},${bottom} ${end - r},${bottom}`
  const baseline = `H${x}Z`
  return topEdge + roundedEnd + baseline
}

function hoverable(mark: SVGElement, tip: Tip, rows: readonly (readonly [string, string])[]): SVGElement {
  mark.setAttribute('tabindex', '0')
  const show = (): void => {
    const box = mark.getBoundingClientRect()
    const host = mark.ownerSVGElement?.getBoundingClientRect()
    tip.show(box.right - (host?.left ?? 0) + 8, box.top - (host?.top ?? 0) - 4, rows)
  }
  mark.addEventListener('pointerenter', show)
  mark.addEventListener('focus', show)
  const hide = (): void => {
    tip.hide()
  }
  mark.addEventListener('pointerleave', hide)
  mark.addEventListener('blur', hide)
  return mark
}

function frame(height: number, width: number, title: string): SVGSVGElement {
  return s('svg', { width, height, viewBox: `0 0 ${width} ${height}`, role: 'img', 'aria-label': title })
}

export function barChart(bars: readonly Bar[], fullScale: number, width: number, title: string): HTMLElement {
  const height = bars.length * ROW + 8
  const scale = (v: number): number => (v / fullScale) * (width - LABEL - RIGHT)
  const svg = frame(height, width, title)
  const tip = new Tip()
  svg.append(gridline(LABEL, 0, LABEL, height))
  bars.forEach((b, i) => {
    const y = i * ROW + (ROW - THICK) / 2
    const w = Math.max(scale(b.value), 1)
    svg.append(s('text', { x: LABEL - 10, y: y + THICK / 2 + 4, 'text-anchor': 'end', class: 'row-label' }, b.label))
    svg.append(hoverable(s('path', { d: barPath(LABEL, y, w, true), class: 'bar', style: `--c: ${b.color}` }), tip, [[b.text, b.label]]))
    svg.append(s('text', { x: LABEL + w + 6, y: y + THICK / 2 + 4, class: 'value' }, b.text))
  })
  return h('figure', { class: 'chart' }, h('div', { class: 'plot' }, svg, tip.node))
}

export type Stack = { readonly label: string; readonly shares: readonly number[] }
export type Part = { readonly label: string; readonly color: string; readonly ink: string }

const GAP = 2
const FITS = 38

/** Each stack's `shares` sum to 1. */
export function stackedChart(stacks: readonly Stack[], parts: readonly Part[], width: number, title: string): HTMLElement {
  const height = stacks.length * ROW + 8
  const full = width - LABEL - 16
  const svg = frame(height, width, title)
  const tip = new Tip()
  stacks.forEach((st, i) => {
    const y = i * ROW + (ROW - THICK) / 2
    svg.append(s('text', { x: LABEL - 10, y: y + THICK / 2 + 4, 'text-anchor': 'end', class: 'row-label' }, st.label))
    let x = LABEL
    st.shares.forEach((share, k) => {
      const part = parts[k]
      const w = share * full - (k < st.shares.length - 1 ? GAP : 0)
      if (part === undefined || w <= 0) return
      const text = `${(100 * share).toFixed(0)}%`
      const last = st.shares.slice(k + 1).every((r) => r === 0)
      svg.append(hoverable(s('path', { d: barPath(x, y, w, last), class: 'bar', style: `--c: ${part.color}` }), tip, [[text, `${st.label} · ${part.label}`]]))
      if (w >= FITS) svg.append(s('text', { x: x + 6, y: y + THICK / 2 + 4, class: 'inside', style: `fill: ${part.ink}` }, text))
      x += w + GAP
    })
  })
  const keys: Key[] = parts.map((p) => ({ label: p.label, color: p.color, shape: 'box' }))
  return h('figure', { class: 'chart' }, legend(keys), h('div', { class: 'plot' }, svg, tip.node))
}
