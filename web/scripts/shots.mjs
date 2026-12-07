import { chromium } from 'playwright'
import { mkdirSync } from 'node:fs'

const base = process.argv[2] ?? 'http://localhost:4173/'
const thirdParty = (url) => url !== '' && new URL(url).origin !== new URL(base).origin
const pages = {
  play: '#/play?mode=practice&tier=medium&len=4&seed=20261207',
  explore: '#/explore?from=cold&to=warm',
  findings: '#/findings',
}
const views = {
  wide: { viewport: { width: 1600, height: 1000 }, colorScheme: 'light' },
  light: { viewport: { width: 1200, height: 900 }, colorScheme: 'light' },
  dark: { viewport: { width: 1200, height: 900 }, colorScheme: 'dark' },
  laptop: { viewport: { width: 1024, height: 768 }, colorScheme: 'light' },
  tablet: { viewport: { width: 768, height: 1024 }, colorScheme: 'light' },
  phone: { viewport: { width: 390, height: 844 }, colorScheme: 'light' },
  small: { viewport: { width: 360, height: 740 }, colorScheme: 'dark' },
}

// Elements that stick out past the viewport, ignoring those inside a horizontal scroller.
function overflow() {
  const scrolls = (el) => el !== null && (getComputedStyle(el).overflowX === 'auto' || scrolls(el.parentElement))
  return [...document.querySelectorAll('body *')]
    .filter((el) => el.getBoundingClientRect().right > innerWidth + 1 && !scrolls(el.parentElement))
    .slice(0, 3)
    .map((el) => `${el.tagName.toLowerCase()}.${el.className?.baseVal ?? el.className} right=${Math.round(el.getBoundingClientRect().right)}`)
}

mkdirSync('shots', { recursive: true })
const browser = await chromium.launch()
const errors = []
for (const [view, options] of Object.entries(views)) {
  const page = await browser.newPage({ ...options, deviceScaleFactor: 1 })
  page.on('pageerror', (e) => errors.push(`${view}: ${e}`))
  // Only this site's errors count; the host may inject third-party scripts (e.g. a CDN beacon).
  page.on('console', (m) => m.type() === 'error' && !thirdParty(m.location().url) && errors.push(`${view}: ${m.text()}`))
  for (const [name, hash] of Object.entries(pages)) {
    await page.goto(base + hash)
    await page.waitForLoadState('networkidle')
    await page.waitForTimeout(1500)
    await page.screenshot({ path: `shots/${name}-${view}.png`, fullPage: true })
    const out = await page.evaluate(overflow)
    if (out.length > 0) errors.push(`${view} ${name} overflows: ${out.join(', ')}`)
  }
  await page.close()
}
await browser.close()
console.log(errors.length === 0 ? 'no console errors' : errors.join('\n'))
process.exitCode = errors.length === 0 ? 0 : 1
