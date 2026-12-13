// SPDX-License-Identifier: MPL-2.0

import test from 'node:test'
import assert from 'node:assert/strict'
import { dailyText, groupTasks, rowsForDay } from '../../src/journal/report/journalReport.ts'
import { project } from '../../src/model.ts'
import { jiraDuration, jiraKey } from '../../src/shared/jira.ts'

const date = '2026-12-10'
const at = (hours, minutes = 0, seconds = 0) => new Date(2026, 11, 10, hours, minutes, seconds).getTime() / 1000
const day = { start: at(0), end: at(24), now: at(24) }
const task = { id: 1, name: 'WEB-142 Поиск заказов', seconds: 0, color: 280, archived: false }

test('a task total includes only its own intervals in chronological order', () => {
  const tasks = [task, { id: 2, name: 'Встреча', seconds: 0 }]
  const entries = [
    { id: 3, taskId: 1, start: at(13, 30), end: at(15, 30) },
    { id: 1, taskId: 1, start: at(9), end: at(10, 30) },
    { id: 2, taskId: 2, start: at(10, 30), end: at(10, 45) },
  ]
  const data = { day, entries, seconds: 13500 }
  const rows = rowsForDay(data, tasks)
  const groups = groupTasks(rows)
  assert.deepEqual(groups.map(group => group.seconds), [12600, 900])
  assert.deepEqual(groups[0].rows.map(row => row.entry.id), [1, 3])
  assert.deepEqual(rows.map(row => row.entry.id), [1, 2, 3])
  assert.deepEqual(entries.map(entry => entry.id), [3, 1, 2])
  assert.equal(groups.reduce((sum, group) => sum + group.seconds, 0), data.seconds)
  assert.equal(rows.reduce((sum, row) => sum + (row.end - row.start), 0), data.seconds)
  assert.equal(dailyText(date, groups, true),
    '10 декабря · 03:45:00\n• WEB-142  Поиск заказов — 03:30:00\n• Встреча — 00:15:00')
  assert.equal(dailyText(date, groups, false), '10 декабря\n• WEB-142  Поиск заказов\n• Встреча')
})

test('a past day uses the latest name, key, color and archive state for each task ID', () => {
  const entries = [
    { id: 7, taskId: 1, start: at(9), end: at(9, 1) },
    { id: 8, taskId: 2, start: at(9, 1), end: at(9, 3) },
  ]
  const data = { day, entries, seconds: 180 }
  const other = { ...task, id: 2 }
  const initial = rowsForDay(data, [task, other])
  assert.deepEqual(initial.map(row => row.name), [task.name, task.name])

  const changed = { ...task, name: 'API-75 Проверка ответа', color: 141, archived: true }
  const rows = rowsForDay(data, [other, changed])
  assert.deepEqual(rows.map(row => [row.name, row.color, row.archived]), [
    [changed.name, 141, true], [other.name, 280, false],
  ])
  const groups = groupTasks(rows)
  assert.deepEqual(groups.map(group => [group.id, group.key, group.color, group.archived, group.seconds]), [
    [2, 'WEB-142', 280, false, 120], [1, 'API-75', 141, true, 60],
  ])
  assert.equal(jiraKey(changed.name), groups[1].key)
  assert.equal(jiraKey('Проверить API-75'), null)
  assert.deepEqual(groups.map(group => jiraDuration(group.seconds)), ['2m', '1m'])
  assert.equal(dailyText(date, groups, true),
    '10 декабря · 00:03:00\n• WEB-142  Поиск заказов — 00:02:00\n• API-75  Проверка ответа — 00:01:00')
  const restored = rowsForDay(data, [{ ...changed, archived: false }, other])
  assert.equal(restored[0].archived, false)
  assert.equal(dailyText(date, groupTasks(restored), false), dailyText(date, groups, false))
})

test('old entries cannot reappear under a new task with the same name after deletion', () => {
  const entries = [{ id: 7, taskId: 1, start: at(9), end: at(9, 1) }]
  const data = { day, entries, seconds: 60 }
  const replacement = { ...task, id: 3 }
  assert.equal(rowsForDay(data, [{ ...task, archived: true }]).length, 1)
  assert.deepEqual(rowsForDay(data, [replacement]), [])
  assert.deepEqual(groupTasks(rowsForDay({ day, entries: [], seconds: 0 }, [replacement])), [])
})

test('identical names and keys stay separate, longest first and earliest first on a tie', () => {
  const names = [task.name, task.name, 'WEB-142', 'Обсудить WEB-142', 'WEB-142a']
  const tasks = names.map((name, id) => ({ id, name, seconds: 0 }))
  const entries = tasks.map(({ id }) =>
    ({ id, taskId: id, start: at(9 + id), end: at(9 + id, id === 2 ? 2 : 1) }))
  const groups = groupTasks(rowsForDay({ day, entries, seconds: 360 }, tasks))
  assert.deepEqual(groups.map(group => group.id), [2, 0, 1, 3, 4])
  assert.deepEqual(groups.map(group => group.key), ['WEB-142', 'WEB-142', 'WEB-142', null, null])
  assert.deepEqual(groups.map(group => group.label), ['', 'Поиск заказов', 'Поиск заказов', names[3], names[4]])
  assert.equal(groups[1].name, task.name)
  assert.equal(dailyText(date, groups, false).split('\n')[1], '• WEB-142')
})

for (const count of [1, 3, 12]) {
  test(`the full list preserves 12600 seconds across ${count} interval${count === 1 ? '' : 's'}`, () => {
    const entries = Array.from({ length: count }, (_, id) => {
      const start = at(9) + id * (12600 / count + 60)
      return { id, taskId: 1, start, end: start + 12600 / count }
    })
    const [group] = groupTasks(rowsForDay({ day, entries, seconds: 12600 }, [task]))
    assert.deepEqual(group.rows.map(row => row.entry), entries)
    assert.equal(group.seconds, 12600)
    assert.equal(jiraDuration(group.seconds), '3h 30m')
  })
}

test('the daily text keeps all 40 tasks with or without durations', () => {
  const tasks = Array.from({ length: 40 }, (_, id) => ({ id, name: `Задача ${id + 1}`, seconds: 60 }))
  const entries = tasks.map(({ id }) => ({ id, taskId: id, start: at(9, id), end: at(9, id + 1) }))
  const groups = groupTasks(rowsForDay({ day, entries, seconds: 2400 }, tasks))
  assert.deepEqual(dailyText(date, groups, true).split('\n'),
    ['10 декабря · 00:40:00', ...tasks.map(task => `• ${task.name} — 00:01:00`)])
  assert.deepEqual(dailyText(date, groups, false).split('\n'),
    ['10 декабря', ...tasks.map(task => `• ${task.name}`)])
})

test('midnight separates the closed historical slice from the active timer', () => {
  const start = at(23, 58)
  const past = { id: 1, taskId: 1, start, end: day.end }
  const [before] = groupTasks(rowsForDay({ day, entries: [past], seconds: 120 }, [task]))
  assert.equal(before.seconds, 120)
  assert.equal(before.active, false)
  assert.equal(before.rows[0].to, '24:00:00')
  assert.equal(before.rows[0].range, '23:58 – 24:00')

  const today = { start: day.end, end: at(48), now: at(24, 3) }
  const entries = [{ ...past, end: null }]
  const [after] = groupTasks(rowsForDay({ day: today, entries, seconds: 180 }, [task]))
  assert.equal(after.seconds, 180)
  assert.equal(after.active, true)
  assert.equal(after.rows[0].from, '00:00:00')
  assert.equal(after.rows[0].to, 'сейчас')
  assert.equal(after.rows[0].title, `${task.name} · 00:00:00 – сейчас`)
  assert.equal(entries[0].start, start)
})

test('a repeated local hour contributes its elapsed seconds even for identical clock labels', t => {
  const zone = process.env.TZ
  const localZone = zone ?? Intl.DateTimeFormat().resolvedOptions().timeZone
  t.after(() => {
    // Deleting TZ alone can leave Node on Windows using the previous override.
    process.env.TZ = localZone
    if (zone === undefined) delete process.env.TZ
  })
  process.env.TZ = 'Europe/Berlin'
  const start = Date.parse('2026-10-25T02:15:00+02:00') / 1000
  const end = Date.parse('2026-10-25T02:15:00+01:00') / 1000
  const day = {
    start: new Date(2026, 9, 25).getTime() / 1000,
    end: new Date(2026, 9, 26).getTime() / 1000,
    now: end,
  }
  const entries = [{ id: 1, taskId: 1, start, end }]
  const [group] = groupTasks(rowsForDay({ day, entries, seconds: 3600 }, [task]))
  assert.equal(group.rows[0].range, '02:15 – 02:15')
  assert.equal(group.seconds, 3600)
})

test('editing and undoing a recorded end recalculate both views and the daily text', () => {
  const original = [at(10), 3600, '01:00:00']
  const edited = [at(9, 45), 2700, '00:45:00']
  for (const [end, expected, label] of [original, edited, original]) {
    const entries = [{ id: 1, taskId: 1, start: at(9), end }]
    const [group] = groupTasks(rowsForDay({ day, entries, seconds: expected }, [task]))
    assert.equal(group.seconds, expected)
    assert.equal(dailyText(date, [group], true), `10 декабря · ${label}\n• WEB-142  Поиск заказов — ${label}`)
  }
})

test('the report skips intervals outside the day and timers that have not started', () => {
  const entries = [
    { id: 1, taskId: 1, start: at(-1), end: at(0) },
    { id: 2, taskId: 1, start: at(10), end: null },
    { id: 3, taskId: 1, start: at(24), end: at(25) },
  ]
  const rows = rowsForDay({ day: { ...day, now: at(9) }, entries, seconds: 0 }, [task])
  assert.deepEqual(rows, [])
  const [started] = rowsForDay({ day: { ...day, now: at(10) }, entries, seconds: 0 }, [task])
  assert.equal(started.to, 'сейчас')
  assert.equal(started.end, started.start)
})

test('moving the clock back after a pause never shortens a saved interval', () => {
  const entries = [{ id: 1, taskId: 1, start: at(9), end: at(9, 10) }]
  for (const now of [at(8, 55), at(9), at(9, 5), at(9, 10), at(10)]) {
    const data = { day: { ...day, now }, entries, seconds: 600 }
    const rows = rowsForDay(data, [task])
    assert.equal(rows.length, 1)
    assert.equal(rows[0].range, '09:00 – 09:10')
    const groups = groupTasks(rows)
    assert.equal(groups[0].active, false)
    assert.equal(groups[0].seconds, data.seconds)
    assert.equal(jiraDuration(groups[0].seconds), '10m')
    assert.equal(dailyText(date, groups, true), '10 декабря · 00:10:00\n• WEB-142  Поиск заказов — 00:10:00')
  }
})

test('a clock rollback still splits a closed interval at local midnight', () => {
  const entries = [{ id: 1, taskId: 1, start: at(23, 58), end: at(24, 3) }]
  const before = { ...day, now: at(23, 59) }
  const after = { start: at(24), end: at(48), now: at(24, 1) }
  const rows = rowsForDay({ day: before, entries, seconds: 120 }, [task])
  const next = rowsForDay({ day: after, entries, seconds: 180 }, [task])
  assert.equal(rows[0].to, '24:00:00')
  assert.equal(next[0].from, '00:00:00')
  assert.equal(groupTasks(rows)[0].seconds, 120)
  assert.equal(groupTasks(next)[0].seconds, 180)
})

test('a later tick changes the panel and new report but leaves the open daily snapshot intact', () => {
  const snapshot = {
    day: { ...day, now: at(9, 1, 15) },
    entries: [{ id: 1, taskId: 1, start: at(9), end: null }],
    tasks: [{ ...task, seconds: 75 }],
  }
  const report = view => groupTasks(rowsForDay({ ...view, seconds: view.tasks[0].seconds }, view.tasks))
  const opened = report(snapshot)
  const later = project(snapshot, snapshot.day.now + 60)
  const updated = report(later)
  assert.equal(updated[0].seconds, 135)
  assert.equal(updated[0].seconds, later.tasks[0].seconds)
  assert.equal(opened[0].seconds, 75)
  assert.equal(dailyText(date, opened, true), '10 декабря · 00:01:15\n• WEB-142  Поиск заказов — 00:01:15 (в работе)')
  assert.equal(dailyText(date, opened, false), '10 декабря\n• WEB-142  Поиск заказов (в работе)')
})

test('Jira uses whole minutes only after adding up the exact seconds', () => {
  const entries = [
    { id: 1, taskId: 1, start: at(9, 0, 3), end: at(9, 0, 38) },
    { id: 2, taskId: 1, start: at(10), end: at(10, 0, 40) },
  ]
  const [group] = groupTasks(rowsForDay({ day, entries, seconds: 75 }, [task]))
  assert.equal(group.rows[0].from, '09:00:03')
  assert.equal(group.rows[0].to, '09:00:38')
  assert.equal(jiraDuration(group.seconds), '1m')
  assert.equal(group.seconds, 75)
  assert.equal(jiraDuration(0), null)
  assert.equal(jiraDuration(59), null)
  assert.equal(jiraDuration(60), '1m')
  assert.equal(jiraDuration(3599), '59m')
  assert.equal(jiraDuration(3600), '1h')
  assert.equal(jiraDuration(90000), '25h')
})
