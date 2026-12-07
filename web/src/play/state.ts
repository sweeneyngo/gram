import type { MoveCheck, Puzzle } from '../engine/schema'

export type Note =
  | { readonly kind: 'unknown' | 'same' | 'not_a_move' | 'repeat'; readonly word: string }
  | { readonly kind: 'hint'; readonly word: string }

export type Phase = 'playing' | 'won' | 'revealed'

export type Game = {
  readonly puzzle: Puzzle
  readonly path: readonly string[]
  readonly hints: number
  readonly note: Note | null
  readonly phase: Phase
  readonly reveal: readonly string[]
}

export type Event =
  | { readonly kind: 'move'; readonly word: string; readonly check: MoveCheck }
  | { readonly kind: 'undo' }
  | { readonly kind: 'hint'; readonly word: string }
  | { readonly kind: 'reveal'; readonly ladder: readonly string[] }

export function start(puzzle: Puzzle): Game {
  return { puzzle, path: [puzzle.start], hints: 0, note: null, phase: 'playing', reveal: [] }
}

export function current(g: Game): string {
  return g.path[g.path.length - 1] ?? g.puzzle.start
}

export function moves(g: Game): number {
  return g.path.length - 1
}

function move(g: Game, word: string, check: MoveCheck): Game {
  if (check !== 'ok') return { ...g, note: { kind: check, word } }
  if (g.path.includes(word)) return { ...g, note: { kind: 'repeat', word } }
  const path = [...g.path, word]
  return { ...g, path, note: null, phase: word === g.puzzle.target ? 'won' : 'playing' }
}

export function step(g: Game, e: Event): Game {
  if (g.phase !== 'playing') return g
  switch (e.kind) {
    case 'move':
      return move(g, e.word, e.check)
    case 'undo':
      return g.path.length > 1 ? { ...g, path: g.path.slice(0, -1), note: null } : g
    case 'hint':
      return { ...g, hints: g.hints + 1, note: { kind: 'hint', word: e.word } }
    case 'reveal':
      return { ...g, phase: 'revealed', reveal: e.ladder, note: null }
    default:
      return e satisfies never
  }
}

const NOTES: Readonly<Record<Note['kind'], (word: string) => string>> = {
  unknown: (w) => `“${w}” isn't in the word list`,
  same: () => 'that is the word you are on',
  not_a_move: (w) => `“${w}” isn't one letter away`,
  repeat: (w) => `you've already been through “${w}”`,
  hint: (w) => `try “${w}”`,
}

export function noteText(n: Note): string {
  return NOTES[n.kind](n.word)
}
