import * as v from 'valibot'
import init, { Gram } from '../wasm/gram_web.js'
import wasmUrl from '../wasm/gram_web_bg.wasm?url'
import wordsUrl from '../data/words.tsv?url'
import { Envelope, type Reply, type Request } from './schema'

const engine = (async () => {
  await init({ module_or_path: wasmUrl })
  const words = await fetch(wordsUrl)
  return new Gram(await words.text())
})()

function run(g: Gram, r: Request): string {
  switch (r.kind) {
    case 'solve':
      return g.solve(r.from, r.to, r.rules, r.minZipf)
    case 'puzzle':
      return g.puzzle(r.tier, r.len, r.seed)
    case 'check':
      return g.check_move(r.current, r.next)
    case 'ladder':
      return g.ladder(r.from, r.to)
    case 'percolation':
      return g.percolation(r.rules)
    default:
      return r satisfies never
  }
}

function answer(g: Gram, id: number, request: Request): Reply {
  try {
    return { id, ok: true, json: run(g, request) }
  } catch (e) {
    return { id, ok: false, error: e instanceof Error ? e.message : String(e) }
  }
}

self.addEventListener('message', (event: MessageEvent<unknown>) => {
  const parsed = v.safeParse(Envelope, event.data)
  if (!parsed.success) return
  const { id, request } = parsed.output
  void engine.then((g) => {
    self.postMessage(answer(g, id, request))
  })
})
