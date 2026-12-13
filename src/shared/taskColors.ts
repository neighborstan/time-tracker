// SPDX-License-Identifier: MPL-2.0

const anchors = [
  ['#ef9fbb', '#db5686', 'Розовый'],
  ['#ffa4a3', '#d35060', 'Коралловый'],
  ['#ffc29f', '#ce633f', 'Персиковый'],
  ['#f5d477', '#ae7c12', 'Золотистый'],
  ['#c5dc7a', '#829528', 'Лаймовый'],
  ['#a0dc8b', '#5b973d', 'Салатовый'],
  ['#82d598', '#34965a', 'Травяной'],
  ['#87dbb2', '#279779', 'Мятный'],
  ['#72d7c7', '#139684', 'Морская волна'],
  ['#7bd6e4', '#1692a7', 'Бирюзовый'],
  ['#72cefb', '#268cbc', 'Небесный'],
  ['#8abdf6', '#4085d7', 'Голубой'],
  ['#8fa9ff', '#5b78d7', 'Васильковый'],
  ['#a3aaff', '#7569db', 'Индиго'],
  ['#b8a4fc', '#8876d6', 'Лиловый'],
  ['#cfaefc', '#a560cf', 'Аметистовый'],
  ['#e4a5e7', '#b556b0', 'Сиреневый'],
  ['#f99cd0', '#c34d96', 'Орхидея'],
] as const

// The stored index advances by 20 for each preset and wraps from orchid back to pink.
const steps = 20
export const presets = anchors.map(([, , name], i) => ({ index: i * steps, name }))
export const toneCount = anchors.length * steps

function rgb(hex: string) {
  return [1, 3, 5].map(i => parseInt(hex.slice(i, i + 2), 16))
}

function blend(from: string, to: string, fraction: number) {
  const end = rgb(to)
  return '#' + rgb(from).map((value, i) =>
    Math.round(value + (end[i] - value) * fraction).toString(16).padStart(2, '0')
  ).join('')
}

const tones = Array.from({ length: toneCount }, (_, index) => {
  const i = Math.floor(index / steps)
  const from = anchors[i]
  const to = anchors[(i + 1) % anchors.length]
  const fraction = (index % steps) / steps
  return {
    panel: blend(from[0], to[0], fraction),
    journal: blend(from[1], to[1], fraction),
    label: fraction === 0 ? from[2] : `Оттенок ${index + 1}`,
  }
})

export function color(index: number, surface: 'panel' | 'journal' = 'journal'): string {
  return tones[index][surface]
}

export function colorName(index: number) {
  return tones[index].label
}

const channels = tones.map(({ panel, journal }) => ({ panel: rgb(panel), journal: rgb(journal) }))

function distance(a: number[], b: number[]) {
  return Math.sqrt(.28 * (a[0] - b[0]) ** 2 + .45 * (a[1] - b[1]) ** 2 + .27 * (a[2] - b[2]) ** 2)
}

// Similarity on either background limits how easily the two tasks can be distinguished.
function separation(index: number, others: readonly number[], limit: number) {
  const candidate = channels[index]
  let gap = limit
  for (const other of others) {
    const pair = channels[other]
    gap = Math.min(gap, distance(candidate.panel, pair.panel), distance(candidate.journal, pair.journal))
  }
  return gap
}

type ColorTask = { id: number; color: number; archived: boolean }

export function chooseColor(
  tasks: readonly ColorTask[], recent: readonly number[], draw: number, taskId?: number, previous?: number,
) {
  const used = new Set(tasks.filter(t => !t.archived && t.id !== taskId).map(t => t.color))
  const occupied = [...used]
  const available = tones.map((_, i) => i).filter(i => i !== previous)
  const free = available.filter(i => !used.has(i))
  const fresh = free.filter(i => !recent.includes(i))
  const candidates = fresh.length ? fresh : free.length ? free : available

  const latest = recent.slice(-4)
  const ranked = candidates.map(index => ({
    index,
    score: separation(index, occupied, 30) + .75 * separation(index, latest, 24)
      + (previous === undefined ? 0 : separation(index, [previous], 42)),
  })).sort((a, b) => b.score - a.score)
  // Include ties at the cutoff so an empty panel can start with any of the 360 colors.
  const cutoff = ranked[Math.ceil(ranked.length * .22) - 1].score
  const best = ranked.filter(candidate => candidate.score >= cutoff)
  return best[Math.floor(draw * best.length)].index
}
