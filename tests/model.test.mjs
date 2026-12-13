// SPDX-License-Identifier: MPL-2.0

import test from 'node:test'
import assert from 'node:assert/strict'
import { duration, project } from '../src/model.ts'

const base = {
  day: { start: 0, end: 86400, now: 300 },
  entries: [{ id: 1, taskId: 2, start: 180, end: null }],
  tasks: [{ id: 1, seconds: 180 }, { id: 2, seconds: 120 }],
  undoId: null,
}

test('a late tick accounts for elapsed time once', () => {
  const later = project(base, 361)
  assert.deepEqual(later.tasks.map(t => t.seconds), [180, 181])
  assert.equal(base.tasks[1].seconds, 120)
  assert.deepEqual(project(later, 361), later)
  assert.equal(duration(361), '00:06:01')
})

test('paused tasks retain their totals', () => {
  const paused = { ...base, entries: [{ ...base.entries[0], end: 300 }] }
  assert.equal(project(paused, 650).tasks, base.tasks)
})

test('a new local day or a reversed clock requires a fresh snapshot', () => {
  assert.equal(project(base, 86400), null)
  assert.equal(project(base, 299), null)
  assert.equal(duration(25 * 3600), '25:00:00')
})
