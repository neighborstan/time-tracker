import { invoke } from '@tauri-apps/api/core'
import { useCallback, useEffect, useRef, useState } from 'react'
import { createRoot } from 'react-dom/client'
import './base.css'
import { Journal } from './Journal'
import { Panel } from './Panel'
import type { Action, Mode, Snapshot } from './model'
import { project } from './model'

function errorText(cause: unknown) {
  return typeof cause === 'string' ? cause : 'Не удалось обновить историю. Повторите попытку.'
}

function App() {
  const [snapshot, display] = useState<Snapshot | null>(null)
  const [mode, setMode] = useState<Mode>('panel')
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const saved = useRef<Snapshot | null>(null)
  const offset = useRef(new Date().getTimezoneOffset())
  const writing = useRef(false)
  const resizing = useRef(false)
  const reading = useRef(false)
  const revision = useRef(0)

  const accept = useCallback((value: Snapshot) => {
    saved.current = value
    offset.current = new Date(value.day.now * 1000).getTimezoneOffset()
    display(value)
    setError('')
  }, [])

  const refresh = useCallback(async () => {
    if (writing.current || reading.current) return
    reading.current = true
    const request = revision.current
    try {
      const current = await invoke<Snapshot>('snapshot')
      if (request === revision.current) accept(current)
    } catch (reason) {
      if (request === revision.current) setError(errorText(reason))
    } finally {
      reading.current = false
    }
  }, [accept])

  useEffect(() => {
    let timer: number
    function tick() {
      const base = saved.current
      const now = new Date()
      if (base && !writing.current) {
        const view = project(base, Math.floor(now.getTime() / 1000))
        if (view && now.getTimezoneOffset() === offset.current) display(view)
        else void refresh()
      }
      timer = window.setTimeout(tick, 1000 - now.getMilliseconds())
    }
    void refresh()
    tick()
    function resume() {
      if (document.visibilityState === 'visible') void refresh()
    }
    document.addEventListener('visibilitychange', resume)
    return () => {
      clearTimeout(timer)
      document.removeEventListener('visibilitychange', resume)
    }
  }, [refresh])

  const send = useCallback(async (action: Action) => {
    if (writing.current) return false
    writing.current = true
    revision.current++
    setBusy(true)
    try {
      const current = await invoke<Snapshot>('execute', { commandId: crypto.randomUUID(), action })
      accept(current)
      return true
    } catch (reason) {
      setError(errorText(reason))
      return false
    } finally {
      writing.current = false
      setBusy(false)
    }
  }, [accept])

  const onMode = useCallback(async (next: Mode) => {
    if (resizing.current) return
    resizing.current = true
    try {
      await invoke('resize_view', { mode: next })
      setMode(next)
    } catch (reason) {
      setError(errorText(reason))
    } finally {
      resizing.current = false
    }
  }, [])

  return (
    <main className="workspace" data-mode={mode}>
      {snapshot && <>
        <Panel snapshot={snapshot} mode={mode} onMode={onMode} send={send} busy={busy} />
        {mode === 'day' && <Journal key={snapshot.day.start} snapshot={snapshot} send={send} busy={busy} />}
      </>}
      {error && <div role="alert" className="error-message">
        {error} <button type="button" onClick={() => void refresh()}>Обновить</button>
      </div>}
    </main>
  )
}

createRoot(document.getElementById('root')!).render(<App />)
