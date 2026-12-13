// SPDX-License-Identifier: MPL-2.0

import test from 'node:test'
import assert from 'node:assert/strict'
import { readStripExpanded, saveStripExpanded } from '../../src/journal/journalView.ts'

function profile() {
  const values = new Map()
  return {
    localStorage: {
      getItem: key => values.get(key) ?? null,
      setItem: (key, value) => values.set(key, value),
    },
  }
}

test('the strip starts expanded and remembers both states in the current profile', () => {
  const first = profile()
  assert.equal(readStripExpanded(first), true)
  saveStripExpanded(false, first)
  assert.equal(readStripExpanded(first), false)
  assert.equal(readStripExpanded(profile()), true)
  saveStripExpanded(true, first)
  assert.equal(readStripExpanded(first), true)
})

test('a missing or invalid preference does not prevent opening the journal', () => {
  const broken = { get localStorage() { throw new Error('Storage disabled') } }
  assert.equal(readStripExpanded(broken), true)
  assert.doesNotThrow(() => saveStripExpanded(false, broken))
  assert.equal(readStripExpanded({ localStorage: { getItem: () => 'invalid' } }), true)
  const full = { localStorage: { setItem: () => { throw new Error('Quota exceeded') } } }
  assert.doesNotThrow(() => saveStripExpanded(true, full))
})
