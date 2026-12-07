import { h, s } from '../dom'
import type { Dag } from '../engine/schema'

const ROW = 30
const PILL = 22
const GAP = 44
const MARGIN = 4
const RARE = 3

type Spot = { readonly x: number; readonly y: number; readonly w: number }

function pillWidth(word: string): number {
  return word.length * 8.5 + 16
}

/** Pill centres, with the same margin on every side of the drawing. */
function layout(dag: Dag): { spots: Spot[][]; width: number; height: number } {
  const widest = Math.max(...dag.layers.flat().map((n) => pillWidth(n.word)))
  const colWidth = widest + GAP
  const tallest = Math.max(...dag.layers.map((l) => l.length))
  const spots = dag.layers.map((layer, k) =>
    layer.map((n, i) => ({ x: MARGIN + widest / 2 + k * colWidth, y: MARGIN + PILL / 2 + (i + (tallest - layer.length) / 2) * ROW, w: pillWidth(n.word) })),
  )
  const footer = dag.cut.some((n) => n > 0) ? 22 : 0
  return { spots, width: 2 * MARGIN + widest + (dag.layers.length - 1) * colWidth, height: 2 * MARGIN + PILL + (tallest - 1) * ROW + footer }
}

function edge(a: Spot, b: Spot, bold: boolean): SVGPathElement {
  const [x1, x2] = [a.x + a.w / 2, b.x - b.w / 2]
  const mid = (x1 + x2) / 2
  return s('path', { d: `M${x1},${a.y}C${mid},${a.y} ${mid},${b.y} ${x2},${b.y}`, class: bold ? "edge strong" : "edge" })
}

function strong(e: SVGPathElement): boolean {
  return e.classList.contains('strong')
}

export function dagView(dag: Dag): HTMLElement {
  const { spots, width, height } = layout(dag)
  const svg = s('svg', { width, height, viewBox: `0 0 ${width} ${height}`, role: 'img', 'aria-label': 'All shortest ladders' })
  const on = (k: number, i: number): boolean => dag.layers[k]?.[i]?.on_example ?? false
  const edges = dag.edges.flatMap(([k, i, j]) => {
    const [a, b] = [spots[k]?.[i], spots[k + 1]?.[j]]
    return a === undefined || b === undefined ? [] : [edge(a, b, on(k, i) && on(k + 1, j))]
  })
  svg.append(...edges.filter((e) => !strong(e)), ...edges.filter(strong))
  dag.layers.forEach((layer, k) => {
    layer.forEach((n, i) => {
      const p = spots[k]?.[i]
      if (p === undefined) return
      const cls = ['word', n.on_example ? 'example' : '', n.zipf < RARE ? 'rare' : ''].join(' ')
      svg.append(
        s(
          'g',
          { class: cls, transform: `translate(${p.x},${p.y})` },
          s('title', {}, `${n.word} · Zipf ${n.zipf.toFixed(2)}`),
          s('rect', { x: -p.w / 2, y: -PILL / 2, width: p.w, height: PILL, rx: PILL / 2 }),
          s('text', { 'text-anchor': 'middle', y: 4 }, n.word),
        ),
      )
    })
  })
  dag.cut.forEach((count, k) => {
    const last = spots[k]?.[spots[k].length - 1]
    if (count > 0 && last !== undefined) svg.append(s('text', { x: last.x, y: height - 6, 'text-anchor': 'middle', class: 'more' }, `+${count} more`))
  })
  return h('div', { class: 'scroll' }, svg)
}

export function dagLegend(): HTMLElement {
  return h(
    'div',
    { class: 'legend' },
    h('span', {}, h('i', { class: 'key pill example' }), 'most familiar'),
    h('span', {}, h('i', { class: 'key pill rare' }), 'rare word'),
  )
}
