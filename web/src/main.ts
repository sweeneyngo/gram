import './style.css'
import { h } from './dom'
import { Engine } from './engine/client'
import { exploreView } from './explore/view'
import { findingsView } from './findings/view'
import { playView } from './play/view'
import { href, type Page, parse } from './route'

const PAGES: readonly Page[] = ['play', 'explore', 'findings']

function byId(id: string): HTMLElement {
  const el = document.getElementById(id)
  if (el === null) throw new Error(`missing #${id}`)
  return el
}

const engine = new Engine()
const page = byId('page')
const tabs = byId('tabs')

const VIEWS: Readonly<Record<Page, (params: URLSearchParams) => HTMLElement>> = {
  play: (params) => playView(engine, params),
  explore: (params) => exploreView(engine, params),
  findings: () => findingsView(page),
}

function render(): void {
  const route = parse(location.hash)
  tabs.replaceChildren(...PAGES.map((p) => h('a', { href: href(p), class: p === route.page ? 'on' : '', 'aria-current': p === route.page ? 'page' : false }, p)))
  page.replaceChildren(VIEWS[route.page](route.params))
}

window.addEventListener('hashchange', render)
render()
