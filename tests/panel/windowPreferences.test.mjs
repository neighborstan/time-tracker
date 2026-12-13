// SPDX-License-Identifier: MPL-2.0

import test from 'node:test'
import assert from 'node:assert/strict'
import { createWindowControls } from '../../src/panel/windowPreferences.ts'

function windowControls(overrides = {}) {
  const renders = []
  const controls = createWindowControls({
    read: async () => ({ supported: true, pinned: false, opacity: 85, pinError: false, opacityRevision: 0 }),
    pin: async () => true,
    saveOpacity: async () => true,
    display: value => renders.push(value),
    ...overrides,
  })
  return { ...controls, state: () => renders.at(-1) }
}

test('the two preferences load independently and unsupported windows have no controls', async () => {
  const ui = windowControls()
  await ui.load()
  assert.equal(ui.state().opacity, 85)
  await ui.togglePin()
  assert.equal(ui.state().pinned, true)
  assert.equal(ui.state().opacity, 85)
  await ui.changeOpacity(100)
  assert.equal(ui.state().pinned, true)
  assert.equal(ui.state().opacity, 100)
  const unsupported = windowControls({ read: async () => ({ supported: false }) })
  await unsupported.load()
  assert.equal(unsupported.state(), undefined)
})

test('dragging sends the last step before an earlier reply and ignores a stale error', async () => {
  const first = Promise.withResolvers()
  const writes = []
  const ui = windowControls({
    read: async () => ({ supported: true, pinned: true, opacity: 85, pinError: false, opacityRevision: 7 }),
    saveOpacity: async (value, revision) => {
      writes.push([value, revision])
      return writes.length === 1 ? first.promise : true
    },
  })
  await ui.load()
  const moving = ui.changeOpacity(60)
  assert.equal(ui.state().opacity, 60)
  await ui.changeOpacity(65)
  assert.equal(ui.state().opacity, 65)
  await ui.changeOpacity(100)
  assert.equal(ui.state().opacity, 100)
  assert.deepEqual(writes, [[60, 8], [65, 9], [100, 10]])
  first.reject(new Error())
  await moving
  assert.equal(ui.state().opacityWarning, '')
  for (const invalid of [NaN, 55, 60.5, 76, 105]) await ui.changeOpacity(invalid)
  assert.deepEqual(writes, [[60, 8], [65, 9], [100, 10]])
  assert.equal(ui.state().opacity, 100)
})

test('an unconfirmed pin cannot be toggled twice and a lost reply refreshes the actual state', async () => {
  let reads = 0
  let pins = 0
  const result = Promise.withResolvers()
  const ui = windowControls({
    read: async () => ({ supported: true, pinned: ++reads === 2, opacity: 85, pinError: false, opacityRevision: 0 }),
    pin: async () => { pins++; return result.promise },
  })
  await ui.load()
  const toggle = ui.togglePin()
  await ui.togglePin()
  await ui.changeOpacity(75)
  assert.equal(pins, 1)
  assert.equal(ui.state().pinned, false)
  assert.equal(ui.state().pinning, true)
  result.reject(new Error())
  await toggle
  assert.equal(ui.state().pinned, true)
  assert.equal(ui.state().pinning, false)
  assert.equal(ui.state().opacity, 75)
  assert.ok(ui.state().pinWarning)
})

test('failed persistence keeps both settings for this session and reports each failure', async () => {
  let writable = false
  const ui = windowControls({ pin: async () => writable, saveOpacity: async () => writable })
  await ui.load()
  await ui.togglePin()
  await ui.changeOpacity(60)
  assert.equal(ui.state().pinned, true)
  assert.equal(ui.state().opacity, 60)
  assert.ok(ui.state().pinWarning)
  assert.ok(ui.state().opacityWarning)
  writable = true
  await ui.changeOpacity(75)
  assert.equal(ui.state().opacityWarning, '')
  assert.ok(ui.state().pinWarning)
  await ui.togglePin()
  assert.equal(ui.state().pinWarning, '')
  assert.equal(ui.state().pinned, false)
})
