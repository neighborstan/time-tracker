// SPDX-License-Identifier: MPL-2.0

import test from 'node:test'
import assert from 'node:assert/strict'
import { localTime, offsetLabel, recoveryEnd } from '../../src/recovery/recoveryTime.ts'

const originalZone = process.env.TZ
test.after(() => {
  if (originalZone === undefined) delete process.env.TZ
  else process.env.TZ = originalZone
})

const at = value => Date.parse(value) / 1000

test('recovery accepts either boundary or a partial interval with second precision', () => {
  process.env.TZ = 'Europe/Moscow'
  const start = at('2026-12-13T09:00:00+03:00')
  const lower = start + 120
  const upper = start + 3600
  const value = localTime(lower)
  assert.deepEqual(value, { date: '2026-12-13', time: '09:02:00', offset: 180 })
  const choose = time => recoveryEnd({ ...value, time }, lower, upper)
  assert.equal(choose('09:02:00').end, lower)
  assert.equal(choose('09:03').end - start, 180)
  assert.equal(choose('09:03:01').end - start, 181)
  assert.equal(choose('10:00:00').end, upper)
  assert.equal(recoveryEnd(value, lower, lower).end, lower)
  for (const time of ['09:01:59', '10:00:01', '24:00', '09:60', '09:02:60', '09', '']) {
    assert.equal(choose(time).end, null)
    assert.ok(choose(time).error)
  }
  for (const date of ['2026-02-29', '2026-04-31', '2026-13-01', '']) {
    assert.equal(recoveryEnd({ ...value, date }, 0, upper).end, null)
  }
})

test('recovery across local midnight and several dates uses the selected calendar day', () => {
  process.env.TZ = 'Europe/Moscow'
  const start = at('2026-12-12T23:50:00+03:00')
  const lower = start + 300
  const upper = start + 2100
  const midnight = at('2026-12-13T00:00:00+03:00')
  const result = recoveryEnd(localTime(upper), lower, upper)
  assert.equal(midnight - start, 600)
  assert.equal(result.end - midnight, 1500)
  assert.equal(result.end - start, 2100)
  const secondDay = { ...localTime(lower), date: '2026-12-13' }
  assert.equal(recoveryEnd(secondDay, lower, upper).end, null)
  assert.equal(recoveryEnd(secondDay, lower, upper + 86400).end, lower + 86400)
})

test('identical local readings during a repeated hour retain their absolute boundaries', () => {
  process.env.TZ = 'Europe/Berlin'
  const start = at('2026-10-25T02:30:00+02:00')
  const lower = start + 300
  const upper = start + 3900
  const first = localTime(lower)
  const last = localTime(upper)
  assert.equal(first.time, last.time)
  assert.equal(recoveryEnd(first, lower, upper).end - start, 300)
  assert.equal(recoveryEnd(last, lower, upper).end - start, 3900)
  assert.deepEqual(recoveryEnd(first, lower, upper).options.map(option => offsetLabel(option.offset)),
    ['UTC+02', 'UTC+01'])
  assert.equal(recoveryEnd({ ...first, time: '02:34' }, lower, upper).end, upper - 60)
  assert.equal(recoveryEnd({ ...last, time: '02:36' }, lower, upper).end, lower + 60)
})

test('a time skipped by the spring clock change cannot be rounded forward', () => {
  process.env.TZ = 'Europe/Berlin'
  const lower = at('2026-03-29T01:55:00+01:00')
  const upper = at('2026-03-29T03:30:00+02:00')
  const choice = time => recoveryEnd({ ...localTime(lower), time }, lower, upper)
  assert.equal(choice('02:05').end, null)
  assert.equal(choice('03:05').end - lower, 600)
})

test('repeated local time can be separated by less than an hour', () => {
  process.env.TZ = 'Australia/Lord_Howe'
  const lower = at('2026-04-05T01:35:00+11:00')
  const upper = lower + 1800
  const selected = recoveryEnd(localTime(upper), lower, upper)
  assert.equal(selected.end, upper)
  assert.deepEqual(selected.options.map(option => offsetLabel(option.offset)), ['UTC+11', 'UTC+10:30'])
})

test('changing zones preserves the chosen instant and duration across different dates', () => {
  const lower = at('2026-12-13T23:45:00+03:00')
  const upper = lower + 3600
  const end = lower + 1200
  process.env.TZ = 'Europe/Moscow'
  const first = localTime(end)
  process.env.TZ = 'Europe/Berlin'
  const second = localTime(end)
  assert.notEqual(first.date, second.date)
  assert.equal(recoveryEnd(second, lower, upper).end, end)
})
