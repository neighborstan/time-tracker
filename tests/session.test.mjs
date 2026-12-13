// SPDX-License-Identifier: MPL-2.0

import test from 'node:test'
import assert from 'node:assert/strict'
import { createSession } from '../src/session.ts'

const active = {
  day: { start: 0, end: 86400, now: 300 }, recovery: null,
  tasks: [{ id: 1, seconds: 300 }], entries: [{ id: 7, taskId: 1, start: 0, end: null }],
}
const paused = {
  ...active, day: { ...active.day, now: 2100 },
  entries: [{ ...active.entries[0], end: 300 }],
  recovery: { entryId: 7, taskId: 1, start: 0, confirmed: 300, returned: 2100, reason: 'sleep' },
}

function fixture(overrides = {}) {
  const values = [], errors = [], writes = []
  const bridge = {
    read: async () => active,
    write: async () => active,
    display: value => values.push(value),
    busy: state => writes.push(state),
    error: message => { if (message) errors.push(message) },
    ...overrides,
  }
  return { session: createSession(bridge), values, errors, writes }
}

test('a delayed tick waits for a new snapshot without projecting the gap', async () => {
  let reads = 0
  const { session, values } = fixture({ read: async () => ++reads === 1 ? active : paused })
  await session.refresh()
  for (let second = 300; second <= 303; second++) {
    assert.equal(session.tick(new Date(second * 1000)), active)
  }
  assert.equal(reads, 1)
  assert.equal(session.tick(new Date(2100000)), null)
  await Promise.resolve()
  assert.equal(session.tick(new Date(2101000)), paused)
  assert.deepEqual(values, [active, paused])
  assert.equal(reads, 2)
})

test('a snapshot requested before sleep cannot replace recovery', async () => {
  const stale = Promise.withResolvers()
  let reads = 0
  const { session, values } = fixture({ read: () => ++reads === 1 ? stale.promise : Promise.resolve(paused) })
  const before = session.refresh()
  await session.interrupt()
  stale.resolve(active)
  await before
  assert.deepEqual(values, [paused])
})

test('an interruption during a command discards its delayed reply and reloads once', async () => {
  const stale = Promise.withResolvers()
  const { session, values, writes } = fixture({ read: async () => paused, write: () => stale.promise })
  const command = session.send({ type: 'start', taskId: 1 })
  await session.interrupt()
  await session.interrupt()
  assert.deepEqual(values, [])
  stale.resolve(active)
  await command
  assert.deepEqual(values, [paused])
  assert.deepEqual(writes, [true, false])
})

test('retrying a lost confirmation reuses its command ID only for the same choice', async () => {
  const tokens = []
  const { session, values, errors } = fixture({
    read: async () => paused,
    write: async token => {
      tokens.push(token)
      if (tokens.length < 3) throw new Error('write failed')
      return { ...paused, recovery: null }
    },
  })
  const action = { type: 'resolveRecovery', entryId: 7, end: 360 }
  await session.refresh()
  assert.equal(await session.send(action), false)
  assert.equal(await session.send(action), false)
  assert.deepEqual(values, [paused, paused, paused])
  assert.equal(await session.send({ ...action, end: 420 }), true)
  assert.equal(tokens[0], tokens[1])
  assert.notEqual(tokens[1], tokens[2])
  assert.deepEqual(errors, [])
  assert.equal(values.at(-1).recovery, null)
})

test('a lost reply cannot trap a saved decision in the dialog', async () => {
  let state = paused
  const { session, values } = fixture({
    read: async () => state,
    write: async () => {
      state = { ...paused, recovery: null }
      throw new Error('lost reply')
    },
  })
  await session.refresh()
  await session.send({ type: 'resolveRecovery', entryId: 7, end: 300 })
  assert.equal(values.at(-1).recovery, null)
})

test('a task dialog handles its own error without a second global alert', async () => {
  const local = []
  const { session, errors, writes } = fixture({
    write: async () => { throw 'История занята. Повторите попытку.' },
  })
  const archive = { type: 'archiveTask', taskId: 1, entryId: 7 }
  await session.refresh()
  assert.equal(await session.send(archive, message => local.push(message)), false)
  assert.deepEqual(local, ['История занята. Повторите попытку.'])
  assert.deepEqual(errors, [])
  assert.equal(session.tick(new Date(300000)), active)
  assert.equal(await session.send({ type: 'pause', entryId: 7 }), false)
  assert.deepEqual(errors, local)
  assert.deepEqual(writes, [true, false, true, false])
})
