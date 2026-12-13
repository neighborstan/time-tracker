// SPDX-License-Identifier: MPL-2.0

import test from 'node:test'
import assert from 'node:assert/strict'
import { deletion } from '../../src/tasks/taskRemoval.ts'
import { initials, recordCount } from '../../src/model.ts'

const archived = { id: 8, archived: true, entryCount: 1, totalSeconds: 180 }
const preview = {
  taskId: 8, count: 1, seconds: 180,
  days: [
    { date: '2026-12-11', before: 360, removed: 60 },
    { date: '2026-12-12', before: 210, removed: 120 },
  ],
}

test('removing a task requires the same archived task and reviewed history', () => {
  assert.equal(deletion(archived, preview, false), null)
  for (const changes of [{ id: 9 }, { archived: false }, { entryCount: 2 }, { totalSeconds: 179 }]) {
    assert.equal(deletion({ ...archived, ...changes }, preview, true), null)
  }
})

test('confirmation binds the affected dates and seconds without freezing another timer', () => {
  const request = deletion(archived, preview, true)
  assert.deepEqual(request, {
    type: 'deleteTask', taskId: 8, expectedCount: 1, expectedSeconds: 180, confirmEntries: true,
    expectedDays: [
      { date: '2026-12-11', removed: 60 },
      { date: '2026-12-12', removed: 120 },
    ],
  })
  const later = { ...preview, days: [preview.days[0], { ...preview.days[1], before: 225 }] }
  assert.deepEqual(deletion(archived, later, true), request)
})

test('only a task without any entries can be removed without the extra checkbox', () => {
  const empty = { ...archived, entryCount: 0, totalSeconds: 0 }
  const impact = { taskId: 8, count: 0, seconds: 0, days: [] }
  assert.equal(deletion(empty, impact, false).confirmEntries, false)
  const zero = { ...empty, entryCount: 1 }
  assert.equal(deletion(zero, { ...impact, count: 1 }, false), null)
  assert.equal(deletion(zero, { ...impact, count: 1 }, true).confirmEntries, true)
})

test('the panel and confirmation use the same markers and Russian record counts', () => {
  assert.equal(initials('   Поиск   заказов '), 'ПОЗ')
  assert.equal(initials('WEB-142 Поиск заказов'), 'WПЗ')
  assert.equal(initials('почта'), 'ПОЧ')
  assert.deepEqual([0, 1, 2, 11, 14, 21, 33].map(recordCount), [
    '0 записей', '1 запись', '2 записи', '11 записей', '14 записей', '21 запись', '33 записи',
  ])
})
