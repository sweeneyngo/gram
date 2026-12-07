import { describe, expect, it } from 'vitest'
import type { MoveCheck, Puzzle } from '../src/engine/schema'
import { current, type Event, type Game, moves, noteText, start, step } from '../src/play/state'

const PUZZLE: Puzzle = {
  start: 'cold',
  target: 'warm',
  steps: 4,
  letters: 4,
  tier: 'Easy',
  solve_rate: 0.9,
  example: ['cold', 'cord', 'word', 'ward', 'warm'],
}

const EDGES = new Set(['cold-cord', 'cord-word', 'word-ward', 'ward-warm', 'cord-card', 'card-ward', 'cold-colt'])
const WORDS = ['cold', 'cord', 'word', 'ward', 'warm', 'card', 'colt', 'zzzz']

function check(from: string, to: string): MoveCheck {
  if (!WORDS.slice(0, 7).includes(to)) return 'unknown'
  if (from === to) return 'same'
  return EDGES.has(`${from}-${to}`) || EDGES.has(`${to}-${from}`) ? 'ok' : 'not_a_move'
}

function play(g: Game, words: readonly string[]): Game {
  return words.reduce((acc, word) => step(acc, { kind: 'move', word, check: check(current(acc), word) }), g)
}

describe('play state', () => {
  it('wins on reaching the target and then ignores events', () => {
    const won = play(start(PUZZLE), ['cord', 'word', 'ward', 'warm'])
    expect(won.phase).toBe('won')
    expect(moves(won)).toBe(4)
    expect(step(won, { kind: 'undo' })).toBe(won)
    expect(step(won, { kind: 'hint', word: 'x' })).toBe(won)
  })

  it('rejects bad moves with a note and leaves the path alone', () => {
    const g = play(start(PUZZLE), ['zzzz', 'cold', 'word'])
    expect(g.path).toEqual(['cold'])
    expect(g.note).toEqual({ kind: 'not_a_move', word: 'word' })
    expect(noteText({ kind: 'unknown', word: 'zzzz' })).toContain('zzzz')
  })

  it('refuses to revisit a word and undo never removes the start', () => {
    let g = play(start(PUZZLE), ['cord', 'card', 'ward'])
    g = step(g, { kind: 'move', word: 'card', check: 'ok' })
    expect(g.note).toEqual({ kind: 'repeat', word: 'card' })
    g = [1, 2, 3, 4, 5].reduce((acc) => step(acc, { kind: 'undo' }), g)
    expect(g.path).toEqual(['cold'])
  })

  it('keeps its invariants under random event sequences', () => {
    let seed = 7
    const rand = (n: number): number => {
      seed = (seed * 1103515245 + 12345) % 2 ** 31
      return seed % n
    }
    for (let run = 0; run < 2000; run++) {
      let g = start(PUZZLE)
      for (let i = 0; i < 12; i++) {
        const before = g
        const word = WORDS[rand(WORDS.length)] ?? 'cold'
        const options: readonly Event[] = [
          { kind: 'move', word, check: check(current(g), word) },
          { kind: 'move', word, check: check(current(g), word) },
          { kind: 'move', word, check: check(current(g), word) },
          { kind: 'undo' },
          { kind: 'hint', word },
          { kind: 'reveal', ladder: PUZZLE.example },
        ]
        g = step(g, options[rand(options.length)] ?? { kind: 'undo' })
        expect(g.path[0]).toBe('cold')
        expect(new Set(g.path).size).toBe(g.path.length)
        expect(g.path.slice(1).every((w, k) => check(g.path[k] ?? '', w) === 'ok')).toBe(true)
        expect(g.phase === 'won').toBe(current(g) === 'warm')
        if (before.phase !== 'playing') expect(g).toBe(before)
      }
    }
  })
})
