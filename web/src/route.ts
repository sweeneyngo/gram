export type Page = 'play' | 'explore' | 'findings'

export type Route = { readonly page: Page; readonly params: URLSearchParams }

const PAGES: readonly Page[] = ['play', 'explore', 'findings']

export function parse(hash: string): Route {
  const [path = '', query = ''] = hash.replace(/^#\/?/, '').split('?')
  const page = PAGES.find((p) => p === path) ?? 'play'
  return { page, params: new URLSearchParams(query) }
}

export function href(page: Page, params: Readonly<Record<string, string | number>> = {}): string {
  const query = new URLSearchParams(Object.entries(params).map(([k, v]) => [k, String(v)])).toString()
  return `#/${page}${query === '' ? '' : `?${query}`}`
}

export function dailySeed(now: Date): number {
  return now.getFullYear() * 10_000 + (now.getMonth() + 1) * 100 + now.getDate()
}

export function intParam(params: URLSearchParams, key: string, fallback: number, ok: (n: number) => boolean): number {
  const n = Number(params.get(key) ?? Number.NaN)
  return Number.isInteger(n) && ok(n) ? n : fallback
}
