import { lineChart } from '../charts/line'
import { tableView, widthOf } from '../charts/frame'
import { h, pct } from '../dom'
import type { Curves } from '../engine/schema'

const SLOTS = ['var(--s1)', 'var(--s2)', 'var(--s3)', 'var(--s4)']

export function percolationView(curves: Curves, threshold: number, host: HTMLElement): HTMLElement {
  const xs = curves[0]?.points.map((p) => p.t) ?? []
  const series = curves.map((c, i) => ({
    label: `${c.len} letters`,
    color: SLOTS[i] ?? 'var(--dim)',
    ys: c.points.map((p) => p.connected),
  }))
  const chart = lineChart(
    {
      xs,
      series,
      xLabel: (x) => `Zipf ≥ ${x}`,
      yLabel: (y) => pct(y, 0),
      marker: threshold,
      title: 'pairs of common words a ladder still connects',
    },
    widthOf(host),
  )
  const table = tableView(
    'Share of pairs of common words (Zipf ≥ 4) that a ladder can connect',
    xs.map((x) => `Zipf ≥ ${x}`),
    curves.map((c) => ({ label: `${c.len} letters`, values: c.points.map((p) => pct(p.connected)) })),
  )
  return h('div', {}, chart, table)
}
