import * as v from 'valibot'
import {
  Curves,
  Ladder,
  MaybePuzzle,
  MoveCheck,
  Reply,
  type Request,
  Solved,
  type TierName,
} from './schema'

type Pending = { resolve: (json: string) => void; reject: (e: Error) => void }

export class Engine {
  private readonly worker = new Worker(new URL('./worker.ts', import.meta.url), { type: 'module' })
  private readonly pending = new Map<number, Pending>()
  private next = 0

  constructor() {
    this.worker.addEventListener('message', (event: MessageEvent<unknown>) => {
      const reply = v.parse(Reply, event.data)
      const waiting = this.pending.get(reply.id)
      this.pending.delete(reply.id)
      if (reply.ok) waiting?.resolve(reply.json)
      else waiting?.reject(new Error(reply.error))
    })
  }

  private async call<S extends v.GenericSchema>(schema: S, request: Request): Promise<v.InferOutput<S>> {
    const id = this.next++
    const json = await new Promise<string>((resolve, reject) => {
      this.pending.set(id, { resolve, reject })
      this.worker.postMessage({ id, request })
    })
    return v.parse(schema, JSON.parse(json))
  }

  solve(from: string, to: string, rules: string, minZipf: number): Promise<Solved> {
    return this.call(Solved, { kind: 'solve', from, to, rules, minZipf })
  }

  puzzle(tier: TierName, len: number, seed: number): Promise<v.InferOutput<typeof MaybePuzzle>> {
    return this.call(MaybePuzzle, { kind: 'puzzle', tier, len, seed })
  }

  async check(current: string, next: string): Promise<MoveCheck> {
    return (await this.call(MoveCheck, { kind: "check", current, next })).kind
  }

  ladder(from: string, to: string): Promise<v.InferOutput<typeof Ladder>> {
    return this.call(Ladder, { kind: 'ladder', from, to })
  }

  percolation(rules: string): Promise<Curves> {
    return this.call(Curves, { kind: 'percolation', rules })
  }
}
