import { h } from '../dom'
import type { Engine } from '../engine/client'
import { actions, banner, button, chip, linkButton, panel, progress, stat } from '../ui/kit'
import { icon } from '../ui/icons'
import { entryRow, tileRow } from '../ui/tiles'
import { current, type Event, type Game, moves, noteText, step } from './state'

export type Ctx = { readonly engine: Engine; readonly stage: HTMLElement; readonly title: string; readonly tag: string; readonly next: string; game: Game }

const ENTRY = 'entry'

function act(ctx: Ctx, e: Event): void {
  ctx.game = step(ctx.game, e)
  draw(ctx)
}

function entry(ctx: Ctx): HTMLElement {
  const { puzzle } = ctx.game
  const e = entryRow(puzzle.start.length, puzzle.target)
  const form = h('form', { class: 'entry-form', id: ENTRY }, e.row)
  form.addEventListener('submit', (ev) => {
    ev.preventDefault()
    const word = e.input.value
    if (word.length !== puzzle.start.length) {
      e.reject()
      return
    }
    void ctx.engine.check(current(ctx.game), word).then((check) => {
      act(ctx, { kind: 'move', word, check })
    })
  })
  queueMicrotask(() => {
    e.input.focus()
  })
  if (ctx.game.note !== null && ctx.game.note.kind !== 'hint') e.reject()
  return form
}

function feedback(g: Game): HTMLElement {
  if (g.note === null) return banner(`Change one letter of “${current(g)}” to make another word.`, 'neutral')
  return banner(noteText(g.note), g.note.kind === 'hint' ? 'accent' : 'bad')
}

function tools(ctx: Ctx): HTMLElement {
  const g = ctx.game
  const undo = button('Undo', 'secondary', () => {
    act(ctx, { kind: 'undo' })
  }, 'undo')
  undo.disabled = g.path.length === 1
  const hint = button('Hint', 'secondary', () => {
    void ctx.engine.ladder(current(g), g.puzzle.target).then((l) => {
      act(ctx, { kind: 'hint', word: l?.[1] ?? g.puzzle.target })
    })
  }, 'hint')
  const quit = button('Give up', 'ghost', () => {
    act(ctx, { kind: 'reveal', ladder: g.puzzle.example })
  }, 'flag')
  const enter = h('button', { type: 'submit', form: ENTRY, class: 'btn primary enter' }, icon('check'), h('span', {}, 'Enter'))
  return actions([undo, hint, quit], enter)
}

function playing(ctx: Ctx): HTMLElement {
  const g = ctx.game
  const rungs = g.path.map((w) => tileRow(w, g.puzzle.target, 'rung'))
  const ladder = h('div', { class: 'ladder' }, ...rungs, entry(ctx), tileRow(g.puzzle.target, g.puzzle.target, 'target'))
  const n = moves(g)
  return panel(
    `${g.puzzle.start} → ${g.puzzle.target}`,
    { aside: chip(ctx.tag), foot: tools(ctx), cls: 'board' },
    progress(n, g.puzzle.steps, `${n} of ${g.puzzle.steps} moves`),
    ladder,
    feedback(g),
  )
}

function shareText(ctx: Ctx): string {
  const g = ctx.game
  const outcome = g.phase === 'won' ? `${moves(g)} moves (shortest ${g.puzzle.steps})` : 'gave up'
  return `gram · ${ctx.title} · ${ctx.tag}\n${g.puzzle.start} → ${g.puzzle.target}: ${outcome}${g.hints > 0 ? `, ${g.hints} hints` : ''}`
}

function column(title: string, words: readonly string[], target: string): HTMLElement {
  return h('div', { class: 'column' }, h('h3', {}, title), h('div', { class: 'small-ladder' }, ...words.map((w) => tileRow(w, target, 'small'))))
}

function verdict(g: Game): HTMLElement {
  if (g.phase !== 'won') return banner(`The shortest ladder takes ${g.puzzle.steps} moves.`, 'neutral')
  return moves(g) === g.puzzle.steps ? banner('Solved in the fewest moves possible.', 'good') : banner(`Solved. The shortest ladder takes ${g.puzzle.steps}.`, 'good')
}

function finished(ctx: Ctx): HTMLElement {
  const g = ctx.game
  const copy = button('Copy result', 'secondary', () => {
    void navigator.clipboard.writeText(shareText(ctx)).then(() => {
      copy.lastChild?.replaceWith(h('span', {}, 'Copied'))
    })
  }, 'copy')
  const foot = actions([copy], linkButton('Next puzzle', ctx.next, 'primary', 'arrow'))
  const won = g.phase === 'won'
  const stats = h('div', { class: 'stats' }, stat(won ? String(moves(g)) : '–', 'your moves'), stat(String(g.puzzle.steps), 'shortest'), stat(String(g.hints), g.hints === 1 ? 'hint' : 'hints'))
  const perfect = won && moves(g) === g.puzzle.steps
  const ladders = h('div', { class: 'ladders' }, won ? column('Your ladder', g.path, g.puzzle.target) : '', perfect ? '' : column('A shortest ladder', won ? g.puzzle.example : g.reveal, g.puzzle.target))
  return panel(won ? 'Solved' : 'Answer', { aside: chip(ctx.tag), foot, cls: 'board result-panel' }, verdict(g), stats, ladders)
}

export function draw(ctx: Ctx): void {
  ctx.stage.replaceChildren(ctx.game.phase === 'playing' ? playing(ctx) : finished(ctx))
}
