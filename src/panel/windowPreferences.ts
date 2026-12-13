// SPDX-License-Identifier: MPL-2.0

export interface WindowPreferences {
  supported: boolean
  pinned: boolean
  opacity: number
  pinError: boolean
  opacityRevision: number
}

export interface WindowState {
  pinned: boolean
  opacity: number
  pinning: boolean
  pinWarning: string
  opacityWarning: string
}

interface Bridge {
  read: () => Promise<WindowPreferences>
  pin: (pinned: boolean) => Promise<boolean>
  saveOpacity: (opacity: number, revision: number) => Promise<boolean>
  display: (state: WindowState) => void
}

const pinFailure = 'Не удалось изменить закрепление окна.'

export function createWindowControls(bridge: Bridge) {
  let state: WindowState | undefined
  let opacityRevision = 0

  function update(change: Partial<WindowState>) {
    if (!state) return
    state = { ...state, ...change }
    bridge.display(state)
  }

  async function load() {
    const current = await bridge.read()
    if (!current.supported) return
    opacityRevision = current.opacityRevision
    state = {
      pinned: current.pinned, opacity: current.opacity, pinning: false,
      pinWarning: current.pinError ? pinFailure : '', opacityWarning: '',
    }
    bridge.display(state)
  }

  async function togglePin() {
    if (!state || state.pinning) return
    const pinned = !state.pinned
    update({ pinning: true })
    try {
      const saved = await bridge.pin(pinned)
      update({ pinned, pinWarning: saved ? '' : 'Закрепление не сохранено и действует до выхода.' })
    } catch {
      // The window may have changed even if the command reply was lost.
      const current = await bridge.read().catch(() => null)
      update({ pinned: current?.pinned ?? state.pinned, pinWarning: pinFailure })
    } finally {
      update({ pinning: false })
    }
  }

  async function changeOpacity(opacity: number) {
    if (!state || opacity < 60 || opacity > 100 || opacity % 5 !== 0) return
    update({ opacity })
    // Send immediately so closing the window doesn't discard the last step behind an earlier reply.
    const revision = ++opacityRevision
    const saved = await bridge.saveOpacity(opacity, revision).catch(() => false)
    if (revision === opacityRevision) {
      update({ opacityWarning: saved ? '' : 'Не удалось сохранить непрозрачность. Она действует до выхода.' })
    }
  }

  return { load, togglePin, changeOpacity, dismiss: () => update({ pinWarning: '', opacityWarning: '' }) }
}
