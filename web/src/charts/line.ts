import { h, s } from '../dom'
import { gridline, legend, Tip } from './frame'

export type Series = { readonly label: string; readonly color: string; readonly ys: readonly number[] }

export type LineChart = {
  readonly xs: readonly number[]
  readonly series: readonly Series[]
  readonly xLabel: (x: number) => string
  readonly yLabel: (y: number) => string
  readonly marker?: number
  readonly title: string
}

const PAD = { left: 44, right: 86, top: 12, bottom: 30 }
const HEIGHT = 260
const LABEL_GAP = 13
const CHAR_WIDTH = 6.5

/** Keeps every k-th integer tick so the widest label never touches its neighbour. */
function xTicks(c: LineChart, px: (x: number) => number): number[] {
  const all = c.xs.filter((x) => Number.isInteger(x))
  const spacing = all.length > 1 ? px(all[1] ?? 0) - px(all[0] ?? 0) : Infinity
  const widest = Math.max(...all.map((x) => c.xLabel(x).length)) * CHAR_WIDTH + 8
  const stride = Math.max(1, Math.ceil(widest / spacing))
  return all.filter((_, i) => i % stride === 0)
}

function path(xs: readonly number[], ys: readonly number[], px: (x: number) => number, py: (y: number) => number): string {
  return xs.map((x, i) => `${i === 0 ? 'M' : 'L'}${px(x).toFixed(1)},${py(ys[i] ?? 0).toFixed(1)}`).join('')
}

function axes(c: LineChart, width: number, px: (x: number) => number, py: (y: number) => number): SVGGElement {
  const ticks = [0, 0.25, 0.5, 0.75, 1]
  return s(
    'g',
    { class: 'axes' },
    ...ticks.map((t) => gridline(PAD.left, py(t), width - PAD.right, py(t))),
    ...ticks.map((t) => s('text', { x: PAD.left - 6, y: py(t) + 4, 'text-anchor': 'end' }, c.yLabel(t))),
    ...xTicks(c, px).map((x) => s('text', { x: px(x), y: HEIGHT - 10, 'text-anchor': 'middle' }, c.xLabel(x))),
  )
}

function endLabels(c: LineChart, px: (x: number) => number, py: (y: number) => number): SVGElement[] {
  const last = c.xs.length - 1
  const placed: number[] = []
  return c.series.flatMap((ser) => {
    const y = py(ser.ys[last] ?? 0)
    if (placed.some((p) => Math.abs(p - y) < LABEL_GAP)) return []
    placed.push(y)
    return [s('text', { x: px(c.xs[last] ?? 0) + 8, y: y + 4, class: 'end-label' }, ser.label)]
  })
}

function hover(c: LineChart, svg: SVGSVGElement, tip: Tip, px: (x: number) => number): void {
  const hair = s('line', { y1: PAD.top, y2: HEIGHT - PAD.bottom, class: 'crosshair', visibility: 'hidden' })
  svg.append(hair)
  svg.addEventListener('pointermove', (e) => {
    const box = svg.getBoundingClientRect()
    const mx = e.clientX - box.left
    const i = c.xs.reduce((best, x, j) => (Math.abs(px(x) - mx) < Math.abs(px(c.xs[best] ?? 0) - mx) ? j : best), 0)
    const x = px(c.xs[i] ?? 0)
    hair.setAttribute('x1', String(x))
    hair.setAttribute('x2', String(x))
    hair.setAttribute('visibility', 'visible')
    const rows = c.series.map((ser) => [c.yLabel(ser.ys[i] ?? 0), ser.label, ser.color] as const)
    tip.show(x + 12, PAD.top, [[c.xLabel(c.xs[i] ?? 0), c.title], ...rows])
  })
  svg.addEventListener('pointerleave', () => {
    hair.setAttribute('visibility', 'hidden')
    tip.hide()
  })
}

export function lineChart(c: LineChart, width: number): HTMLElement {
  const [x0, x1] = [c.xs[0] ?? 0, c.xs[c.xs.length - 1] ?? 1]
  const px = (x: number): number => PAD.left + ((x - x0) / (x1 - x0 || 1)) * (width - PAD.left - PAD.right)
  const py = (y: number): number => PAD.top + (1 - y) * (HEIGHT - PAD.top - PAD.bottom)
  const svg = s('svg', { width, height: HEIGHT, viewBox: `0 0 ${width} ${HEIGHT}`, role: 'img', 'aria-label': c.title })
  svg.append(axes(c, width, px, py))
  if (c.marker !== undefined) {
    svg.append(s('line', { x1: px(c.marker), x2: px(c.marker), y1: PAD.top, y2: HEIGHT - PAD.bottom, class: 'marker' }))
  }
  for (const ser of c.series) {
    svg.append(s('path', { d: path(c.xs, ser.ys, px, py), class: 'series', style: `--c: ${ser.color}` }))
  }
  svg.append(...endLabels(c, px, py))
  const tip = new Tip()
  hover(c, svg, tip, px)
  return h(
    'figure',
    { class: 'chart' },
    legend(c.series.map((ser) => ({ label: ser.label, color: ser.color, shape: 'line' }))),
    h('div', { class: 'plot' }, svg, tip.node),
  )
}
