import { type Child, h } from '../dom'
import { icon, type IconName } from './icons'

export type Kind = 'primary' | 'secondary' | 'ghost'
export type Tone = 'neutral' | 'accent' | 'good' | 'bad'

type PanelParts = { readonly aside?: Child; readonly foot?: Child | undefined; readonly cls?: string }

/** The one surface level: a titled card. Nothing inside it is boxed again. */
export function panel(title: string, parts: PanelParts, ...body: readonly Child[]): HTMLElement {
  return h(
    'section',
    { class: `panel ${parts.cls ?? ''}` },
    h('header', { class: 'panel-head' }, h('h3', {}, title), parts.aside ?? ''),
    h('div', { class: 'panel-body' }, ...body),
    parts.foot === undefined ? '' : h('footer', { class: 'panel-foot' }, parts.foot),
  )
}

/** The page's title and a one-line summary of what it is for. */
export function pageHead(title: string, ...lede: readonly Child[]): HTMLElement {
  return h('div', { class: 'page-head' }, h('h1', {}, title), h('p', { class: 'lede' }, ...lede))
}

/** A titled group of cards: the page's sections. */
export function group(title: string, cls: string, ...cards: readonly Child[]): HTMLElement {
  return h('section', { class: `group ${cls}` }, h('h2', { class: 'group-title' }, title), ...cards)
}

function content(label: string, name: IconName | undefined): Child[] {
  return name === undefined ? [label] : [icon(name), h('span', {}, label)]
}

export function button(label: string, kind: Kind, run: () => void, name?: IconName): HTMLButtonElement {
  const b = h('button', { type: 'button', class: `btn ${kind}` }, ...content(label, name))
  b.addEventListener('click', run)
  return b
}

export function linkButton(label: string, to: string, kind: Kind, name?: IconName): HTMLAnchorElement {
  return h('a', { class: `btn ${kind}`, href: to }, ...content(label, name))
}

/** Every card footer: secondary actions on the left, the one primary action on the right. */
export function actions(secondary: readonly Child[], primary: Child): HTMLElement {
  return h('div', { class: 'toolbar' }, ...secondary, h('span', { class: 'spacer' }), primary)
}

export function statTile(value: string, label: string): HTMLElement {
  return h('div', { class: 'stat-tile' }, h('span', { class: 'value' }, value), h('span', { class: 'label' }, label))
}

export function stat(value: string, label: string): HTMLElement {
  return h('div', { class: 'stat' }, h('span', { class: 'value' }, value), h('span', { class: 'label' }, label))
}

export function chip(text: string, tone: Tone = 'neutral', name?: IconName): HTMLElement {
  return h('span', { class: `chip ${tone}` }, ...content(text, name))
}

export function field(label: string, ...control: readonly Child[]): HTMLElement {
  return h('div', { class: 'field' }, h('span', { class: 'field-label' }, label), ...control)
}

const TONE_ICON: Readonly<Record<Tone, IconName>> = { neutral: 'info', accent: 'hint', good: 'check', bad: 'cross' }

export function banner(text: string, tone: Tone): HTMLElement {
  return h('p', { class: `banner ${tone}`, role: 'status' }, icon(TONE_ICON[tone]), h('span', {}, text))
}

export function progress(done: number, goal: number, text: string): HTMLElement {
  const share = Math.min(1, done / Math.max(1, goal))
  return h(
    'div',
    { class: 'progress-row' },
    h('div', { class: done > goal ? 'progress over' : 'progress', role: 'progressbar', 'aria-valuenow': done, 'aria-valuemax': goal }, h('span', { style: `width: ${(100 * share).toFixed(1)}%` })),
    h('span', { class: 'progress-label' }, text),
  )
}
