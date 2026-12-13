// SPDX-License-Identifier: MPL-2.0

import test from 'node:test'
import assert from 'node:assert/strict'
import {
  dateLabel, daysBetween, fullDate, keyboardDate, monthLabel, monthStart, periodStart, shiftDate, weekday,
} from '../../src/journal/journalDates.ts'
import { localDate } from '../../src/shared/dates.ts'

test('Monday keeps the previous Friday in the same seven-day period', () => {
  const today = '2026-12-14'
  for (let days = 0; days < 7; days++) {
    assert.equal(periodStart(shiftDate(today, -days), today), '2026-12-08')
  }
  const friday = shiftDate(today, -3)
  assert.equal(fullDate(friday), 'Пятница, 11 декабря 2026')
  assert.equal(shiftDate(friday, -1), '2026-12-10')
  assert.equal(shiftDate(friday, 1), '2026-12-12')
})

test('paging by seven preserves the weekday across calendar months', () => {
  const today = '2026-12-14'
  const previous = shiftDate('2026-12-11', -7)
  const earlier = shiftDate(previous, -7)
  assert.equal(periodStart(previous, today), '2026-12-01')
  assert.equal(periodStart(earlier, today), '2026-11-24')
  assert.equal(dateLabel(earlier), '27 ноября')
  assert.equal(shiftDate(earlier, 7), previous)
  assert.equal(weekday(earlier), weekday(previous))
  assert.equal(periodStart('2026-12-07', today), '2026-12-01')
  assert.equal(periodStart('2026-12-11', shiftDate(today, 1)), '2026-12-09')
})

test('keyboard navigation respects the visible range and stops at today', () => {
  const today = '2026-12-14'
  const chosen = '2026-12-11'
  assert.equal(keyboardDate(chosen, today, 'Home', 'strip'), '2026-12-08')
  assert.equal(keyboardDate(chosen, today, 'End', 'strip'), today)
  assert.equal(keyboardDate(today, today, 'ArrowRight', 'strip'), today)
  assert.equal(keyboardDate(chosen, today, 'ArrowDown', 'calendar'), chosen)
  assert.equal(keyboardDate('2026-12-01', today, 'ArrowLeft', 'calendar'), '2026-11-30')
  assert.equal(keyboardDate('2026-12-01', today, 'ArrowUp', 'calendar'), '2026-11-24')
  assert.equal(keyboardDate(chosen, today, 'Enter', 'calendar'), null)
})

test('calendar starts on Monday and handles leap days and year changes', () => {
  const february = monthStart('2024-01-31', 1)
  assert.equal(february, '2024-02-01')
  assert.equal(daysBetween(february, monthStart(february, 1)), 29)
  assert.equal(monthStart('2024-01-01', -1), '2023-12-01')
  assert.equal(monthLabel('2024-01-01'), 'Январь 2024')
  assert.equal(weekday('2024-01-01'), 0)
  assert.equal(weekday('2023-12-31'), 6)
  assert.equal(shiftDate('2024-03-01', -1), '2024-02-29')
})

test('local dates use the system day but navigation counts calendar dates', () => {
  const midnight = new Date(2026, 11, 14).getTime() / 1000
  assert.equal(localDate(midnight - 1), '2026-12-13')
  assert.equal(localDate(midnight), '2026-12-14')
  assert.equal(daysBetween('2026-03-28', '2026-03-30'), 2)
  assert.equal(shiftDate('2026-10-25', 1), '2026-10-26')
  assert.equal(periodStart('2026-12-31', '2027-01-01'), '2026-12-26')
})
