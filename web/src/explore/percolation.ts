import { lineChart } from '../charts/line'
import { tableView, widthOf } from '../charts/frame'
import { h, pct } from '../dom'
import type { Curves } from '../engine/schema'

const SLOTS = ['var(--s1)', 'var(--s2)', 'var(--s3)', 'var(--s4)']

function frequencyTick(zipf: number): string {
  if (zipf === 0) return 'every word'
  const perMillion = 10 ** (zipf - 3)
  return perMillion >= 1 ? `${+perMillion.toFixed(1)} per million` : `1 per ${+(1 / perMillion).toFixed(1)} million`
}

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
      xLabel: frequencyTick,
      yLabel: (y) => pct(y, 0),
      marker: threshold,
      title: 'pairs connected',
    },
    widthOf(host),
  )
  const table = tableView(
    'Share of pairs of common words (Zipf ≥ 4) that a ladder can connect',
    xs.map((x) => `${frequencyTick(x)} (Zipf ≥ ${x})`),
    curves.map((c) => ({ label: `${c.len} letters`, values: c.points.map((p) => pct(p.connected)) })),
  )
  return h('div', {}, chart, table)
}
