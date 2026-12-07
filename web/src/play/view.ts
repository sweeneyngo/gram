import * as v from 'valibot'
import { h } from '../dom'
import type { Engine } from '../engine/client'
import { TierName } from '../engine/schema'
import { dailySeed, href, intParam } from '../route'
import { actions, banner, field, group, linkButton, pageHead, panel } from '../ui/kit'
import { tileRow } from '../ui/tiles'
import { draw } from './board'
import { start } from './state'

const LENS = [3, 4, 5] as const
const MAX_SEED = 2 ** 31

type Setup = { readonly mode: 'daily' | 'practice'; readonly tier: TierName; readonly len: number; readonly seed: number }

function read(params: URLSearchParams, today: number): Setup {
  if (params.get('mode') !== 'practice') return { mode: 'daily', tier: 'medium', len: 4, seed: today }
  return {
    mode: 'practice',
    tier: v.parse(v.fallback(TierName, 'medium'), params.get('tier') ?? 'medium'),
    len: intParam(params, 'len', 4, (n) => n >= 3 && n <= 5),
    seed: intParam(params, 'seed', 0, (n) => n >= 0 && n < MAX_SEED),
  }
}

function practiceLink(s: Setup, over: Partial<Setup>): string {
  const { tier, len } = { ...s, ...over }
  return href('play', { mode: 'practice', tier, len, seed: Math.floor(Math.random() * MAX_SEED) })
}

type Option = readonly [text: string, to: string, on: boolean]

function segmented(label: string, options: readonly Option[]): HTMLElement {
  return h('div', { class: 'segmented', role: 'group', 'aria-label': label }, ...options.map(([text, to, on]) => h('a', { href: to, class: on ? 'on' : '', 'aria-current': on }, text)))
}

function capital(t: string): string {
  return t.charAt(0).toUpperCase() + t.slice(1)
}

function dateOf(seed: number): string {
  const date = new Date(Math.floor(seed / 10000), (Math.floor(seed / 100) % 100) - 1, seed % 100)
  return date.toLocaleDateString(undefined, { month: 'long', day: 'numeric' })
}

function settings(s: Setup): HTMLElement {
  const modes = segmented('mode', [
    ['Daily', href('play'), s.mode === 'daily'],
    ['Practice', practiceLink(s, {}), s.mode === 'practice'],
  ])
  if (s.mode === 'daily') return panel('Options', { cls: 'settings' }, field('Mode', modes), h('p', { class: 'dim' }, 'Daily puzzles are medium difficulty, four letters.'))
  return panel(
    'Options',
    { cls: 'settings', foot: actions([], linkButton('New puzzle', practiceLink(s, {}), 'secondary', 'shuffle')) },
    field('Mode', modes),
    field('Difficulty', segmented('difficulty', TierName.options.map((t) => [capital(t), practiceLink(s, { tier: t }), t === s.tier] as const))),
    field('Letters', segmented('letters', LENS.map((n) => [String(n), practiceLink(s, { len: n }), n === s.len] as const))),
  )
}

function item(text: string, ...example: readonly HTMLElement[]): HTMLElement {
  return h('li', {}, h('p', {}, text), ...example)
}

function howTo(): HTMLElement {
  return panel(
    'How to play',
    { cls: 'how' },
    h(
      'ol',
      { class: 'steps' },
      item('Change one letter at a time, top word to bottom word.', h('div', { class: 'example' }, tileRow('cold', 'warm', 'small'), tileRow('cord', 'warm', 'small'))),
      item('Every step has to be a real word.'),
      item('Letters already in the right place turn blue.'),
      item('Try to match the shortest ladder.'),
    ),
  )
}

export function playView(engine: Engine, params: URLSearchParams): HTMLElement {
  const today = dailySeed(new Date())
  const s = read(params, today)
  const stage = h('div', { class: 'stage', 'aria-live': 'polite' }, panel('Finding a puzzle…', { cls: 'board' }))
  const [title, tag] = s.mode === 'daily' ? ['Daily puzzle', dateOf(today)] : ['Practice', `${s.tier} · ${s.len} letters`]
  const next = practiceLink(s, {})
  void engine.puzzle(s.tier, s.len, s.seed).then((p) => {
    if (p === null) {
      stage.replaceChildren(panel(title, { cls: 'board', foot: actions([], linkButton('Try another', next, 'primary', 'shuffle')) }, banner(`No ${s.tier} ${s.len}-letter puzzle came up for this seed.`, 'bad')))
      return
    }
    draw({ engine, stage, title, tag, next, game: start(p) })
  })
  const head = s.mode === 'daily' ? pageHead('Daily puzzle', `${dateOf(today)}. The same puzzle for everyone today.`) : pageHead('Practice', 'As many puzzles as you like, at the difficulty you pick.')
  return h('div', { class: 'page' }, head, h('div', { class: 'layout play' }, group('Puzzle', 'main', stage), h('aside', { class: 'side' }, group('Settings', 'side-group', settings(s)), group('Help', 'side-group', howTo()))))
}
