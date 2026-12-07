type Attrs = Readonly<Record<string, string | number | boolean>>
export type Child = Node | string

const SVG = 'http://www.w3.org/2000/svg'

function apply(node: Element, attrs: Attrs, children: readonly Child[]): void {
  for (const [k, v] of Object.entries(attrs)) {
    if (v === false) continue
    node.setAttribute(k, v === true ? '' : String(v))
  }
  node.append(...children)
}

/** Text children become text nodes, never markup. */
export function h<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  attrs: Attrs = {},
  ...children: readonly Child[]
): HTMLElementTagNameMap[K] {
  const node = document.createElement(tag)
  apply(node, attrs, children)
  return node
}

export function s<K extends keyof SVGElementTagNameMap>(
  tag: K,
  attrs: Attrs = {},
  ...children: readonly Child[]
): SVGElementTagNameMap[K] {
  const node = document.createElementNS(SVG, tag)
  apply(node, attrs, children)
  return node
}

export function pct(x: number, digits = 1): string {
  return `${(100 * x).toFixed(digits)}%`
}
