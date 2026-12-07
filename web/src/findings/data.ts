export const DETOUR = {
  parts: ['no detour', '+1 step', '+2 steps', '+3 or more'],
  rows: [
    { len: 3, shares: [0.564, 0.3, 0.103, 0.033] },
    { len: 4, shares: [0.286, 0.367, 0.186, 0.161] },
    { len: 5, shares: [0.055, 0.116, 0.143, 0.687] },
    { len: 6, shares: [0.021, 0.057, 0.106, 0.816] },
  ],
} as const

export const GIANT = [
  { len: 3, share: 0.995, degree: 16.1 },
  { len: 4, share: 0.975, degree: 10.8 },
  { len: 5, share: 0.856, degree: 5.8 },
  { len: 6, share: 0.552, degree: 3.3 },
  { len: 7, share: 0.331, degree: 2.1 },
  { len: 8, share: 0.03, degree: 1.0 },
] as const

export const RULES = [
  { rules: 'change a letter (classic)', connected: 0.536, saved: 0, cross: 0 },
  { rules: '+ swap', connected: 0.547, saved: 0.39, cross: 0 },
  { rules: '+ add/remove', connected: 0.668, saved: 1.5, cross: 0.628 },
  { rules: '+ both', connected: 0.671, saved: 1.53, cross: 0.63 },
] as const

export const SEARCH = [
  { algo: 'BFS', classic: 161, edit: 969 },
  { algo: 'A* (letters bound)', classic: 47, edit: 297 },
  { algo: 'A* (16 landmarks)', classic: 56, edit: 144 },
  { algo: 'bidirectional BFS', classic: 21, edit: 24 },
] as const

export const MODELS = [
  { model: 'ladder length only', dev: 0.743, holdout: 0.72 },
  { model: '+ ladder structure', dev: 0.845, holdout: 0.841 },
  { model: '+ word frequency', dev: 0.877, holdout: 0.878 },
] as const

export const CLAIMS = [
  { claim: 'Ladder structure adds to length', result: '+0.122 R² [0.095, 0.153]', confirmed: true },
  { claim: 'Rare bridging words add difficulty', result: '+0.037 R² [0.025, 0.049]', confirmed: true },
  { claim: 'More solutions make a puzzle easier, once length is fixed', result: 'ρ = +0.42 within length, +0.03 pooled', confirmed: true },
  { claim: 'Frequency matters only through vocabulary', result: 'control player still |ρ| up to 0.16 (bar was 0.1)', confirmed: false },
] as const
