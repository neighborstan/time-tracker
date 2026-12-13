// SPDX-License-Identifier: MPL-2.0

import type { Action, Snapshot } from './model'

interface Bridge {
  read: () => Promise<Snapshot>
  write: (commandId: string, action: Action) => Promise<Snapshot>
  display: (snapshot: Snapshot) => void
  error: (message: string) => void
  busy: (value: boolean) => void
}

function errorText(cause: unknown) {
  return typeof cause === 'string' ? cause : 'Не удалось обновить историю. Повторите попытку.'
}

// A command or a power event invalidates every response from the previous revision.
export function createSession(bridge: Bridge) {
  let confirmed: Snapshot | null = null
  let revision = 0
  let reading: number | null = null
  let writing = false
  let lastTick: number | null = null
  let offset = 0
  let retry: { entryId: number; end: number; commandId: string } | null = null

  function accept(snapshot: Snapshot) {
    confirmed = snapshot
    offset = new Date(snapshot.day.now * 1000).getTimezoneOffset()
    if (!snapshot.recovery) retry = null
    bridge.display(snapshot)
    bridge.error('')
  }

  async function refresh() {
    if (writing || reading === revision) return
    const request = revision
    reading = request
    try {
      const current = await bridge.read()
      if (request === revision) accept(current)
    } catch (reason) {
      if (request === revision) bridge.error(errorText(reason))
    } finally {
      if (reading === request) reading = null
    }
  }

  function interrupt() {
    revision++
    confirmed = null
    lastTick = null
    return refresh()
  }

  function tick(now: Date) {
    const ms = now.getTime()
    const previous = lastTick
    lastTick = ms
    // A missed tick warrants a new snapshot. Only the native session can infer sleep.
    if (previous !== null && (ms < previous || ms - previous > 2000)) {
      void interrupt()
      return null
    }
    if (!confirmed || writing) return null
    if (now.getTimezoneOffset() !== offset) {
      void interrupt()
      return null
    }
    return confirmed
  }

  async function send(action: Action, reportError = bridge.error) {
    if (writing) return false
    const request = ++revision
    let verifyRecovery = false
    writing = true
    bridge.busy(true)
    try {
      let commandId: string
      if (action.type === 'resolveRecovery') {
        const { entryId, end } = action
        if (!retry || retry.entryId !== entryId || retry.end !== end) {
          retry = { entryId, end, commandId: crypto.randomUUID() }
        }
        commandId = retry.commandId
      } else {
        commandId = crypto.randomUUID()
      }
      const current = await bridge.write(commandId, action)
      if (request === revision) accept(current)
      return true
    } catch (reason) {
      // The write may have succeeded even if its reply was lost.
      verifyRecovery = action.type === 'resolveRecovery'
      if (request === revision && !verifyRecovery) reportError(errorText(reason))
      return false
    } finally {
      writing = false
      bridge.busy(false)
      if (request !== revision || verifyRecovery) void refresh()
    }
  }

  return { refresh, interrupt, tick, send }
}

export type SendAction = ReturnType<typeof createSession>['send']
