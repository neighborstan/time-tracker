// SPDX-License-Identifier: MPL-2.0

import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { useCallback, useEffect, useRef, useState } from 'react'
import { createRoot } from 'react-dom/client'
import './base.css'
import { Journal } from './journal/Journal'
import { readStripExpanded, saveStripExpanded } from './journal/journalView'
import { Panel } from './panel/Panel'
import { RecoveryDialog } from './recovery/Recovery'
import type { Mode, Snapshot } from './model'
import { project } from './model'
import { createSession } from './session'

function App() {
  const [snapshot, display] = useState<Snapshot | null>(null)
  const [mode, setMode] = useState<Mode>('panel')
  const [journalDate, selectDate] = useState<string | null>(null)
  const [byTask, setByTask] = useState(false)
  const [expanded, setExpanded] = useState(readStripExpanded)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const [checkpointError, setCheckpointError] = useState<number | null>(null)
  const [session] = useState(() => createSession({
    read: () => invoke<Snapshot>('snapshot'),
    write: (commandId, action) => invoke<Snapshot>('execute', { commandId, action }),
    display, error: setError, busy: setBusy,
  }))
  const resizing = useRef(false)
  const recovery = snapshot?.recovery
  const expand = Boolean(recovery && mode === 'rail')
  const visibleMode = expand ? 'panel' : mode
  const unsaved = checkpointError !== null && snapshot?.entries.some(
    entry => entry.end === null && entry.id === checkpointError,
  )

  useEffect(() => {
    let timer: number
    function tick() {
      const now = new Date()
      const base = session.tick(now)
      if (base) {
        const view = project(base, Math.floor(now.getTime() / 1000))
        if (view) display(view)
        else void session.interrupt()
      }
      timer = window.setTimeout(tick, 1000 - now.getMilliseconds())
    }
    const subscriptionError = () => setError('Не удалось подписаться на события таймера.')
    const interrupted = listen('timer-interrupted', () => void session.interrupt()).catch(subscriptionError)
    const checkpoints = listen<number | null>('timer-checkpoint-error', event => {
      setCheckpointError(event.payload)
    }).catch(subscriptionError)
    void session.refresh()
    tick()
    function resume() {
      if (document.visibilityState === 'visible') void session.interrupt()
    }
    document.addEventListener('visibilitychange', resume)
    return () => {
      clearTimeout(timer)
      void interrupted.then(stop => stop?.())
      void checkpoints.then(stop => stop?.())
      document.removeEventListener('visibilitychange', resume)
    }
  }, [session])

  function toggleStrip() {
    setExpanded(!expanded)
    saveStripExpanded(!expanded)
  }

  const onMode = useCallback(async (next: Mode) => {
    if (resizing.current) return false
    resizing.current = true
    try {
      await invoke('resize_view', { mode: next })
      setMode(next)
      return true
    } catch {
      setError('Не удалось изменить размер окна.')
      return false
    } finally {
      resizing.current = false
    }
  }, [])

  useEffect(() => {
    if (!expand) return
    const resize = (mode: Mode) => invoke('resize_view', { mode })
      .catch(() => setError('Не удалось изменить размер окна.'))
    void resize('panel')
    return () => { void resize('rail') }
  }, [expand])

  return (
    <main className="workspace" data-mode={visibleMode}>
      {snapshot && <>
        <Panel snapshot={snapshot} mode={visibleMode} onMode={onMode} send={session.send} busy={busy || !!recovery} />
        {visibleMode === 'day' &&
          <Journal key={snapshot.day.start} snapshot={snapshot} send={session.send} busy={busy || !!recovery}
            byTask={byTask} setByTask={setByTask}
            selectedDate={journalDate} selectDate={selectDate} expanded={expanded} toggleStrip={toggleStrip} />}
        {recovery && <RecoveryDialog key={recovery.entryId} recovery={recovery}
          taskName={snapshot.tasks.find(task => task.id === recovery.taskId)?.name ?? 'Задача'}
          save={async end => {
            if (!await session.send({ type: 'resolveRecovery', entryId: recovery.entryId, end })) {
              throw new Error('Не удалось сохранить время.')
            }
          }} />}
      </>}
      {unsaved && !error && <div id="checkpointError" role="alert" className="error-message"
        title="Не удалось сохранить отметку времени. Приложение повторит попытку.">
        {visibleMode === 'rail' ? 'Сбой' : 'Не удалось сохранить отметку времени. Повторим через 30 секунд.'}
      </div>}
      {error && <div role="alert" className="error-message">
        {error} <button type="button" onClick={() => void session.refresh()}>Обновить</button>
      </div>}
    </main>
  )
}

createRoot(document.getElementById('root')!).render(<App />)
