import { readFileSync } from 'node:fs'
import { describe, expect, it } from 'vitest'
import { CLAIMS, DETOUR, GIANT, MODELS, RULES, SEARCH } from '../src/findings/data'

const README = readFileSync(new URL('../../README.md', import.meta.url), 'utf8').replaceAll('**', '')
const pct = (x: number): string => `${(100 * x).toFixed(1)}%`

function expectInReadme(texts: readonly string[]): void {
  const missing = texts.filter((t) => !README.includes(t))
  expect(missing).toEqual([])
}

describe('findings stay in sync with the README', () => {
  it('detour shares', () => {
    expectInReadme(DETOUR.rows.flatMap((r) => r.shares.map(pct)))
  })
  it('graph structure', () => {
    expectInReadme(GIANT.flatMap((g) => [pct(g.share), ` ${g.degree.toFixed(1)} `]))
  })
  it('rule variants', () => {
    expectInReadme(RULES.flatMap((r) => [pct(r.connected), pct(r.cross)]))
  })
  it('search timings', () => {
    expectInReadme(SEARCH.flatMap((s) => [`| ${s.classic} |`, `| ${s.edit} |`]))
  })
  it('model fits and holdout claims', () => {
    expectInReadme(MODELS.flatMap((m) => [m.dev.toFixed(3), m.holdout.toFixed(3)]))
    expectInReadme(CLAIMS.filter((c) => c.result.includes('R²')).map((c) => (c.result.split(' ')[0] ?? '').replace('+', '')))
  })
})
