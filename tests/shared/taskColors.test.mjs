// SPDX-License-Identifier: MPL-2.0

import test from 'node:test'
import assert from 'node:assert/strict'
import { chooseColor, color, colorName, presets, toneCount } from '../../src/shared/taskColors.ts'

test('the six original task colors keep their appearance on both surfaces', () => {
  for (const [index, panel, journal] of [
    [280, '#b8a4fc', '#8876d6'],
    [140, '#87dbb2', '#279779'],
    [220, '#8abdf6', '#4085d7'],
    [320, '#e4a5e7', '#b556b0'],
    [0, '#ef9fbb', '#db5686'],
    [180, '#7bd6e4', '#1692a7'],
  ]) {
    assert.equal(color(index, 'panel'), panel)
    assert.equal(color(index), journal)
  }
})

test('18 named presets interpolate into 360 distinct pairs including the wraparound', () => {
  assert.equal(presets.length, 18)
  presets.forEach(({ index, name }, i) => {
    assert.equal(index, i * 20)
    assert.equal(colorName(index), name)
  })
  assert.equal(toneCount, 360)
  const pairs = Array.from({ length: toneCount }, (_, i) => color(i, 'panel') + color(i, 'journal'))
  assert.equal(new Set(pairs).size, toneCount)
  assert.equal(pairs[110], '#91d992#48974c')
  assert.equal(pairs[359], '#f09fbc#da5687')
  assert.equal(colorName(359), 'Оттенок 360')
})

function luminance(hex) {
  const [r, g, b] = [1, 3, 5].map(i => {
    const c = parseInt(hex.slice(i, i + 2), 16) / 255
    return c <= .04045 ? c / 12.92 : ((c + .055) / 1.055) ** 2.4
  })
  return .2126 * r + .7152 * g + .0722 * b
}

function contrast(a, b) {
  const x = luminance(a)
  const y = luminance(b)
  return (Math.max(x, y) + .05) / (Math.min(x, y) + .05)
}

test('initials and journal markers stay legible on their normal and selected backgrounds', () => {
  for (let i = 0; i < toneCount; i++) {
    for (const bg of ['#202428', '#30363d', '#38414b']) {
      assert.ok(contrast(color(i, 'panel'), bg) >= 4.5, `initials ${i} on ${bg}`)
    }
    for (const bg of ['#ffffff', '#f1f4f7']) {
      assert.ok(contrast(color(i), bg) >= 3, `marker ${i} on ${bg}`)
    }
  }
})

const tasks = Array.from({ length: 360 }, (_, color) => ({ id: color + 1, color, archived: false }))

test('an empty panel can start with any shade and archived tasks do not reserve colors', () => {
  const closed = [{ ...tasks[0], archived: true }]
  for (const index of [0, 100, 220, 359]) {
    const draw = (index + .5) / toneCount
    assert.equal(chooseColor([], [], draw), index)
    assert.equal(chooseColor(closed, [], draw), index)
    assert.equal(chooseColor([tasks[0]], [], draw, tasks[0].id), index)
  }
})

test('shuffle avoids occupied and recent colors, and favors shades away from the previous choice', () => {
  const used = [tasks[0], tasks[20], tasks[220]]
  const recent = [150, 210, 334, 300, 319]
  const previous = 180
  const choices = new Set()
  for (let i = 0; i < 50; i++) {
    const index = chooseColor(used, recent, i / 50, undefined, previous)
    assert.equal(used.some(task => task.color === index), false)
    assert.equal(recent.includes(index), false)
    assert.ok(Math.abs(index - previous) > 10)
    choices.add(index)
  }
  assert.ok(choices.size > 1)
})

test('the last free shade is preferred, and a full panel can still shuffle', () => {
  const full = tasks.slice(1)
  assert.equal(chooseColor(full, [], .8), 0)
  assert.equal(chooseColor(full, [0], .8), 0)
  for (const previous of [0, 314, 359]) {
    const index = chooseColor(tasks, [], .25, undefined, previous)
    assert.ok(index >= 0 && index < toneCount)
    assert.notEqual(index, previous)
  }
})
