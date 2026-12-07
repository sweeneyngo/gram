import { h } from '../dom'
import type { Engine } from '../engine/client'
import { type Puzzle, TierName } from '../engine/schema'
import { dailySeed, href, intParam } from '../route'
import { current, type Event, type Game, moves, noteText, start, step } from './state'
import * as v from 'valibot'

const TIERS = TierName.options
const LENS = [3, 4, 5] as const

function choice<T extends string | number>(label: string, options: readonly T[], selected: T, link: (o: T) => string): HTMLElement {
  return h(
    'div',
    { class: 'choice', role: 'group', 'aria-label': label },
    ...options.map((o) => h('a', { href: link(o), class: o === selected ? 'on' : '', 'aria-current': o === selected }, String(o))),
  )
}

function rung(word: string, target: string): HTMLElement {
  return h('li', {}, ...word.split('').map((c, i) => h('span', { class: c === target[i] ? 'hit' : '' }, c)))
}

function ladder(words: readonly string[], target: string): HTMLElement {
  return h('ol', { class: 'rungs' }, ...words.map((w) => rung(w, target)))
}

function header(p: Puzzle): HTMLElement {
  return h(
    'div',
    { class: 'puzzle-head' },
    h('div', { class: 'ends' }, h('span', {}, p.start), h('span', { class: 'arrow' }, '→'), h('span', {}, p.target)),
    h(
      'p',
      { class: 'dim' },
      `shortest ladder: ${p.steps} steps · `,
      h('abbr', { title: 'Share of simulated novice, casual and expert players who solve it' }, `simulated solve rate ${Math.round(100 * p.solve_rate)}%`),
    ),
  )
}

function verdict(g: Game): HTMLElement {
  const best = g.puzzle.steps
  const took = moves(g)
  const line = g.phase === 'won' ? `solved in ${took} moves${took === best ? ', the shortest possible' : `; the shortest takes ${best}`}` : 'the most familiar shortest ladder'
  const hints = g.hints > 0 ? ` · ${g.hints} hint${g.hints === 1 ? '' : 's'}` : ''
  const shown = g.phase === 'won' ? g.puzzle.example : g.reveal
  return h('div', { class: 'verdict' }, h('p', {}, line + hints), took === best && g.phase === 'won' ? '' : ladder(shown, g.puzzle.target))
}

function button(label: string, title: string, run: () => void): HTMLButtonElement {
  const b = h('button', { type: 'button', title }, label)
  b.addEventListener('click', run)
  return b
}

type Ctx = { readonly engine: Engine; readonly board: HTMLElement; game: Game }

function act(ctx: Ctx, e: Event): void {
  ctx.game = step(ctx.game, e)
  draw(ctx)
}

function controls(ctx: Ctx): HTMLElement {
  const input = h('input', { type: 'text', 'aria-label': 'next word', autocomplete: 'off', autocapitalize: 'off', spellcheck: false, maxlength: ctx.game.puzzle.start.length, placeholder: 'word' })
  const form = h('form', { class: 'move' }, input, h('button', { type: 'submit' }, 'step'))
  form.addEventListener('submit', (e) => {
    e.preventDefault()
    const word = input.value.trim().toLowerCase()
    if (word === '') return
    void ctx.engine.check(current(ctx.game), word).then((check) => {
      act(ctx, { kind: 'move', word, check })
    })
  })
  const g = ctx.game
  const tools = h(
    'div',
    { class: 'tools' },
    button('undo', 'Take back the last move', () => {
      act(ctx, { kind: 'undo' })
    }),
    button('hint', 'Show the next word of a shortest ladder from here', () => {
      void ctx.engine.ladder(current(g), g.puzzle.target).then((l) => {
        act(ctx, { kind: 'hint', word: l?.[1] ?? g.puzzle.target })
      })
    }),
    button('give up', 'Show a shortest ladder', () => {
      act(ctx, { kind: 'reveal', ladder: g.puzzle.example })
    }),
  )
  queueMicrotask(() => {
    input.focus()
  })
  return h('div', {}, form, tools)
}

function draw(ctx: Ctx): void {
  const g = ctx.game
  const note = g.note === null ? '' : h('p', { class: g.note.kind === 'hint' ? 'note' : 'note warn', role: 'status' }, noteText(g.note))
  const tail = g.phase === 'playing' ? controls(ctx) : verdict(g)
  ctx.board.replaceChildren(header(g.puzzle), ladder(g.path, g.puzzle.target), note, tail)
}

export function playView(engine: Engine, params: URLSearchParams): HTMLElement {
  const tier = v.parse(v.fallback(TierName, 'medium'), params.get('tier') ?? 'medium')
  const len = intParam(params, 'len', 4, (n) => n >= 3 && n <= 5)
  const today = dailySeed(new Date())
  const seed = intParam(params, 'seed', today, (n) => n >= 0 && n < 2 ** 32)
  const link = (over: Readonly<Record<string, string | number>>): string => href('play', { tier, len, seed, ...over })
  const fresh = Math.floor(Math.random() * 2 ** 31)
  const board = h('div', { class: 'board', 'aria-live': 'polite' }, h('p', { class: 'dim' }, 'finding a puzzle…'))
  const bar = h(
    'nav',
    { class: 'options' },
    choice('difficulty', TIERS, tier, (t) => link({ tier: t })),
    choice('letters', LENS, len, (n) => link({ len: n })),
    h('a', { href: link({ seed: fresh }), class: 'action' }, 'new puzzle'),
    h('a', { href: link({ seed: today }), class: seed === today ? 'action on' : 'action', title: 'Everyone gets the same puzzle today' }, 'daily'),
  )
  void engine.puzzle(tier, len, seed).then((p) => {
    if (p === null) {
      board.replaceChildren(h('p', { class: 'note warn' }, `No ${tier} ${len}-letter puzzle turned up for this seed. Try another length or a new puzzle.`))
      return
    }
    draw({ engine, board, game: start(p) })
  })
  return h('section', { class: 'play' }, bar, board)
}
