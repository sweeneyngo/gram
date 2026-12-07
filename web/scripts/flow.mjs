// End-to-end walk through the built site: node scripts/flow.mjs [base-url]
// Plays a puzzle to the end on hints, undoes, gives up, and runs explore.
import { chromium } from 'playwright'
import assert from 'node:assert/strict'

const base = process.argv[2] ?? 'http://localhost:4173/'
const thirdParty = (url) => url !== '' && new URL(url).origin !== new URL(base).origin
const browser = await chromium.launch()
const page = await browser.newPage({ viewport: { width: 1000, height: 800 } })
const errors = []
page.on('pageerror', (e) => errors.push(String(e)))
page.on('console', (m) => {
  // Only this site's errors count; the host may inject third-party scripts (e.g. a CDN beacon).
  if (m.type() === 'error' && !thirdParty(m.location().url)) errors.push(m.text())
})

const rungs = () => page.$$eval('.ladder .row.rung', (rs) => rs.map((r) => r.getAttribute('aria-label')))
const note = () => page.textContent('.board .banner')
async function say(word) {
  await page.fill('.entry-input', word)
  await page.press('.entry-input', 'Enter')
  await page.waitForTimeout(150)
}
async function hint() {
  await page.getByRole('button', { name: 'Hint', exact: true }).click()
  await page.waitForFunction(() => document.querySelector('.board .banner')?.textContent?.startsWith('try'))
  return (await note()).match(/“(.+)”/)[1]
}

await page.goto(`${base}#/play?mode=practice&tier=easy&len=4&seed=5`)
await page.waitForSelector('.entry-form')
const [start] = await rungs()
await say('zzzz')
assert.match(await note(), /isn't in the word list/)
await say(start)
assert.match(await note(), /the word you are on/)
for (let i = 0; i < 12 && !(await page.$('.result-panel')); i++) await say(await hint())
const solved = await page.textContent('.result-panel')
assert.match(solved, /Solved/)
assert.match(solved, /your moves/)
await page.screenshot({ path: 'shots/flow-won.png' })
console.log('won:', (await rungs()).join(' > '), '|', solved.slice(0, 40))

await page.goto(`${base}#/play?mode=practice&tier=hard&len=5&seed=11`)
await page.waitForSelector('.entry-form')
await say(await hint())
assert.equal((await rungs()).length, 2)
await page.getByRole('button', { name: 'Undo', exact: true }).click()
assert.equal((await rungs()).length, 1)
await page.getByRole('button', { name: 'Give up', exact: true }).click()
await page.waitForSelector('.result-panel')
console.log('gave up:', (await page.textContent('.result-panel')).slice(0, 60))

await page.getByRole('link', { name: 'Next puzzle', exact: true }).click()
await page.waitForSelector('.entry-form')

await page.goto(`${base}#/explore?from=ape&to=man&rules=sub,indel&min=0`)
await page.waitForSelector('.stat-tile .value')
console.log('ape→man indel:', await page.$$eval('.stat-tile .value', (v) => v.map((x) => x.textContent).join(' | ')))
await page.goto(`${base}#/explore?from=cold&to=qqqq&rules=sub&min=0`)
await page.waitForSelector('.banner.bad')
console.log('bad word:', await page.textContent('.banner.bad'))
await page.goto(`${base}#/explore`)
await page.waitForSelector('.stat-tile .value')
await page.getByRole('button', { name: 'Add or remove a letter' }).click()
await page.waitForFunction(() => location.hash.includes('rules=sub%2Cindel') || location.hash.includes('rules=sub,indel'))
await page.getByRole('button', { name: 'Common words' }).click()
await page.waitForFunction(() => location.hash.includes('min=3'))
await page.getByRole('button', { name: 'Surprise me' }).click()
await page.waitForFunction(() => !location.hash.includes('from=cold'))
console.log('surprise:', await page.evaluate(() => location.hash))
await page.fill('.word-input[aria-label=From]', 'head')
await page.fill('.word-input[aria-label=To]', 'tail')
await page.getByRole('button', { name: 'Find ladders', exact: true }).click()
await page.waitForFunction(() => location.hash.includes('from=head'))
await page.waitForSelector('.stat-tile .value')
console.log('head→tail:', await page.$$eval('.stat-tile .value', (v) => v.map((x) => x.textContent).join(' | ')))

await browser.close()
assert.deepEqual(errors, [])
console.log('flow ok')
