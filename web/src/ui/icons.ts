import { s } from '../dom'

const PATHS = {
  undo: ['M9 14 4 9l5-5', 'M4 9h10.5a5.5 5.5 0 0 1 0 11H11'],
  hint: ['M9 18h6', 'M10 22h4', 'M12 2a7 7 0 0 0-4 12.7c.6.5 1 1.2 1 2V17h6v-.3c0-.8.4-1.5 1-2A7 7 0 0 0 12 2z'],
  flag: ['M5 22V4', 'M5 4h13l-2.5 4.5L18 13H5'],
  swap: ['M7 4 3 8l4 4', 'M3 8h14', 'm17 20 4-4-4-4', 'M21 16H7'],
  shuffle: ['M2 18h3.5c1.6 0 3-.8 3.9-2l5.2-8c.9-1.2 2.3-2 3.9-2H22', 'm18 2 4 4-4 4', 'M2 6h3.5c1.3 0 2.5.5 3.4 1.4', 'M22 18h-3.5c-1.3 0-2.5-.5-3.4-1.4', 'm18 14 4 4-4 4'],
  search: ['M11 19a8 8 0 1 0 0-16 8 8 0 0 0 0 16z', 'm21 21-4.3-4.3'],
  arrow: ['M5 12h14', 'm12 5 7 7-7 7'],
  copy: ['M9 9h11v11H9z', 'M5 15V4h11'],
  check: ['M20 6 9 17l-5-5'],
  cross: ['M18 6 6 18', 'M6 6l12 12'],
  info: ['M12 22a10 10 0 1 0 0-20 10 10 0 0 0 0 20z', 'M12 16v-4', 'M12 8h.01'],
} as const

export type IconName = keyof typeof PATHS

export function icon(name: IconName): SVGSVGElement {
  return s(
    'svg',
    { class: 'icon', viewBox: '0 0 24 24', 'aria-hidden': true, fill: 'none', stroke: 'currentColor', 'stroke-width': 2.4, 'stroke-linecap': 'round', 'stroke-linejoin': 'round' },
    ...PATHS[name].map((d) => s('path', { d })),
  )
}
