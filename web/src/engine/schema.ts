import * as v from 'valibot'

export const TierName = v.picklist(['easy', 'medium', 'hard', 'expert'])
export type TierName = v.InferOutput<typeof TierName>

const Tier = v.picklist(['Easy', 'Medium', 'Hard', 'Expert', 'Unfair'])

const Features = v.object({
  steps: v.number(),
  letters: v.number(),
  detour: v.number(),
  optimal_ladders: v.number(),
  optimal_words: v.number(),
  bottleneck_zipf: v.nullable(v.number()),
  familiar_steps: v.nullable(v.number()),
  branching: v.number(),
})

const Node = v.object({ word: v.string(), zipf: v.number(), on_example: v.boolean() })

export const Dag = v.object({
  layers: v.array(v.array(Node)),
  cut: v.array(v.number()),
  edges: v.array(v.tuple([v.number(), v.number(), v.number()])),
})
export type Dag = v.InferOutput<typeof Dag>

export const Solved = v.object({
  letters: v.nullable(v.number()),
  found: v.nullable(v.object({ features: Features, example: v.array(v.string()), dag: Dag })),
})
export type Solved = v.InferOutput<typeof Solved>

export const Puzzle = v.object({
  start: v.string(),
  target: v.string(),
  steps: v.number(),
  letters: v.number(),
  tier: Tier,
  solve_rate: v.number(),
  example: v.array(v.string()),
})
export type Puzzle = v.InferOutput<typeof Puzzle>

export const MaybePuzzle = v.nullable(Puzzle)

export const MoveCheck = v.object({ kind: v.picklist(['ok', 'unknown', 'same', 'not_a_move']) })
export type MoveCheck = v.InferOutput<typeof MoveCheck>['kind']

export const Ladder = v.nullable(v.array(v.string()))

export const Curves = v.array(
  v.object({
    len: v.number(),
    endpoints: v.number(),
    points: v.array(v.object({ t: v.number(), words: v.number(), connected: v.number() })),
  }),
)
export type Curves = v.InferOutput<typeof Curves>

export const Request = v.variant('kind', [
  v.object({ kind: v.literal('solve'), from: v.string(), to: v.string(), rules: v.string(), minZipf: v.number() }),
  v.object({ kind: v.literal('puzzle'), tier: TierName, len: v.number(), seed: v.number() }),
  v.object({ kind: v.literal('check'), current: v.string(), next: v.string() }),
  v.object({ kind: v.literal('ladder'), from: v.string(), to: v.string() }),
  v.object({ kind: v.literal('percolation'), rules: v.string() }),
])
export type Request = v.InferOutput<typeof Request>

export const Envelope = v.object({ id: v.number(), request: Request })

export const Reply = v.variant('ok', [
  v.object({ id: v.number(), ok: v.literal(true), json: v.string() }),
  v.object({ id: v.number(), ok: v.literal(false), error: v.string() }),
])
export type Reply = v.InferOutput<typeof Reply>
