import { chromium } from 'playwright'
import { mkdirSync } from 'node:fs'

const base = process.argv[2] ?? 'http://localhost:4173/'
const pages = {
  play: '#/play?mode=practice&tier=medium&len=4&seed=20261207',
  explore: '#/explore?from=cold&to=warm',
  findings: '#/findings',
}
const views = {
  light: { viewport: { width: 1200, height: 900 }, colorScheme: 'light' },
  dark: { viewport: { width: 1200, height: 900 }, colorScheme: 'dark' },
  phone: { viewport: { width: 390, height: 844 }, colorScheme: 'light' },
}

mkdirSync('shots', { recursive: true })
const browser = await chromium.launch()
const errors = []
for (const [view, options] of Object.entries(views)) {
  const page = await browser.newPage({ ...options, deviceScaleFactor: 1 })
  page.on('pageerror', (e) => errors.push(`${view}: ${e}`))
  page.on('console', (m) => m.type() === 'error' && errors.push(`${view}: ${m.text()}`))
  for (const [name, hash] of Object.entries(pages)) {
    await page.goto(base + hash)
    await page.waitForLoadState('networkidle')
    await page.waitForTimeout(1500)
    await page.screenshot({ path: `shots/${name}-${view}.png`, fullPage: true })
  }
  await page.close()
}
await browser.close()
console.log(errors.length === 0 ? 'no console errors' : errors.join('\n'))
process.exitCode = errors.length === 0 ? 0 : 1
