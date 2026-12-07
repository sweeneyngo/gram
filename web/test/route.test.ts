import { describe, expect, it } from 'vitest'
import { dailySeed, href, intParam, parse } from '../src/route'

describe('routes', () => {
  it('round-trips pages and parameters', () => {
    const r = parse(href('explore', { from: 'cold', to: 'warm', rules: 'sub,indel', min: 2.5 }))
    expect(r.page).toBe('explore')
    expect(r.params.get('rules')).toBe('sub,indel')
    expect(r.params.get('min')).toBe('2.5')
  })

  it('falls back to play for unknown pages and bad numbers', () => {
    expect(parse('#/nope').page).toBe('play')
    expect(parse('').page).toBe('play')
    const p = new URLSearchParams('len=9&seed=abc')
    expect(intParam(p, 'len', 4, (n) => n >= 3 && n <= 5)).toBe(4)
    expect(intParam(p, 'seed', 1, () => true)).toBe(1)
  })

  it('gives everyone the same daily seed for a date', () => {
    expect(dailySeed(new Date(2026, 11, 7, 23, 59))).toBe(20261207)
    expect(dailySeed(new Date(2026, 0, 1))).toBe(20260101)
  })
})
