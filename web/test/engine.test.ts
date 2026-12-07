import { readFileSync } from 'node:fs'
import * as v from 'valibot'
import { beforeAll, describe, expect, it } from 'vitest'
import { Gram, initSync } from '../src/wasm/gram_web.js'
import { Curves, Ladder, MaybePuzzle, MoveCheck, Solved, TierName } from '../src/engine/schema'

let g: Gram

beforeAll(() => {
  initSync({ module: readFileSync(new URL('../src/wasm/gram_web_bg.wasm', import.meta.url)) })
  g = new Gram(readFileSync(new URL('../src/data/words.tsv', import.meta.url), 'utf8'))
})

const parse = <S extends v.GenericSchema>(schema: S, json: string): v.InferOutput<S> => v.parse(schema, JSON.parse(json))

describe('the Rust engine through its JSON contract', () => {
  it('loads the 3–6 letter word list', () => {
    expect(g.words()).toBeGreaterThan(28_000)
  })

  it('solves and matches the README example', () => {
    const s = parse(Solved, g.solve('cold', 'warm', 'sub', 0))
    expect(s.letters).toBe(4)
    expect(s.found?.features.steps).toBe(4)
    expect(s.found?.example).toEqual(['cold', 'cord', 'word', 'ward', 'warm'])
    expect(() => g.solve('cold', 'qqqq', 'sub', 0)).toThrow(/dictionary/)
    expect(() => g.solve('cold', 'warm', 'nonsense', 0)).toThrow()
  })

  it('generates puzzles whose example ladders are legal and of the promised length', () => {
    for (const tier of TierName.options) {
      for (const seed of [1, 2, 3]) {
        const p = parse(MaybePuzzle, g.puzzle(tier, 4, seed))
        if (p === null) continue
        expect(p.tier.toLowerCase()).toBe(tier)
        expect(p.example.length - 1).toBe(p.steps)
        p.example.slice(1).forEach((w, i) => {
          expect(parse(MoveCheck, g.check_move(p.example[i] ?? '', w)).kind).toBe('ok')
        })
      }
    }
    expect(g.puzzle('medium', 4, 9)).toBe(g.puzzle('medium', 4, 9))
  })

  it('hints follow a shortest ladder', () => {
    const l = parse(Ladder, g.ladder('cold', 'warm'))
    expect(l?.length).toBe(5)
    expect(parse(MoveCheck, g.check_move('cold', 'card')).kind).toBe('not_a_move')
  })

  it('percolation falls with the threshold and is exact at the ends', () => {
    const curves = parse(Curves, g.percolation('sub'))
    expect(curves.map((c) => c.len)).toEqual([3, 4, 5, 6])
    const five = curves.find((c) => c.len === 5)?.points ?? []
    expect(five[0]?.connected).toBeGreaterThan(0.8)
    expect(five[five.length - 1]?.connected).toBeLessThan(0.05)
    five.slice(1).forEach((p, i) => {
      expect(p.words).toBeLessThanOrEqual(five[i]?.words ?? 0)
    })
  })
})
