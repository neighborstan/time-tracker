// SPDX-License-Identifier: MPL-2.0

import { invoke } from '@tauri-apps/api/core'
import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import { TaskIcon } from '../shared/TaskIcon'
import { createWindowControls, type WindowPreferences, type WindowState } from './windowPreferences'
import './windowControls.css'

interface Props {
  compact: boolean
  blocked: boolean
  expand: () => void
}

export function WindowControls({ compact, blocked, expand }: Props) {
  const [state, display] = useState<WindowState>()
  const [failed, setFailed] = useState(false)
  const [controls] = useState(() => createWindowControls({
    read: () => invoke<WindowPreferences>('window_preferences'),
    pin: pinned => invoke<boolean>('set_window_pinned', { pinned }),
    saveOpacity: (opacity, revision) => invoke<boolean>('set_window_opacity', { opacity, revision }),
    display,
  }))
  const [open, setOpen] = useState(false)
  const slider = useRef<HTMLInputElement>(null)
  const popover = useRef<HTMLDivElement>(null)
  const trigger = useRef<HTMLButtonElement>(null)
  const opacity = state?.opacity ?? 100

  function load() {
    setFailed(false)
    void controls.load().catch(() => setFailed(true))
  }

  useEffect(load, [controls])

  useLayoutEffect(() => {
    const style = document.documentElement.style
    style.setProperty('--window-opacity', String(opacity / 100))
    return () => { style.removeProperty('--window-opacity') }
  }, [opacity])

  useLayoutEffect(() => {
    if (compact || blocked) popover.current?.hidePopover()
  }, [compact, blocked])

  const warning = failed ? 'Не удалось прочитать настройки окна.'
    : [state?.pinWarning, state?.opacityWarning].filter(Boolean).join(' ')
  const notice = warning && createPortal(
    <div className="window-warning" role="alert">
      {compact
        ? <button type="button" onClick={expand} title={warning} aria-label={warning + ' Развернуть список'}>Сбой</button>
        : <>{warning} {failed
          ? <button type="button" onClick={load}>Повторить</button>
          : <button type="button" onClick={controls.dismiss}>Закрыть</button>}</>}
    </div>, document.body,
  )
  if (!state) return notice

  return (
    <div className="window-controls" onKeyDown={event => {
      if (event.key === 'Escape' && open) {
        event.stopPropagation()
        event.preventDefault()
        popover.current?.hidePopover()
        trigger.current?.focus({ preventScroll: true })
      }
    }} onBlur={event => {
      if (event.relatedTarget && !event.currentTarget.contains(event.relatedTarget)) popover.current?.hidePopover()
    }}>
      <button type="button" className="icon" id="pin" title="Поверх всех окон" aria-label="Поверх всех окон"
        aria-pressed={state.pinned} aria-disabled={blocked || state.pinning}
        onClick={() => { if (!blocked) void controls.togglePin() }}>
        <TaskIcon name={state.pinned ? 'pinned' : 'pin'} />
      </button>
      {!compact && (
        <button type="button" className="icon" id="opacityToggle" ref={trigger}
          aria-label="Непрозрачность" title="Непрозрачность" aria-expanded={open}
          popoverTarget="opacityControl" aria-controls="opacityControl" disabled={blocked}>
          <TaskIcon name="chevron" />
        </button>
      )}
      <div id="opacityControl" ref={popover} popover="auto" role="group" aria-label="Непрозрачность окна"
        onToggle={event => {
          const visible = event.newState === 'open'
          setOpen(visible)
          if (visible) slider.current?.focus({ preventScroll: true })
        }}>
        <div className="between">
          <label htmlFor="opacityRange">Непрозрачность</label>
          <div className="opacity-value">
            <output className="num" htmlFor="opacityRange">{opacity}%</output>
            <button type="button" className="icon" id="opacityReset" title="Вернуть 100%" aria-label="Вернуть 100%"
              onClick={() => void controls.changeOpacity(100)}>
              <TaskIcon name="rotate" />
            </button>
          </div>
        </div>
        <div className="opacity-track">
          <span>60%</span>
          <input type="range" id="opacityRange" ref={slider} min={60} max={100} step={5} value={opacity}
            aria-valuetext={`${opacity}%`}
            style={{ backgroundSize: `${(opacity - 60) * 2.5}% 4px, 100% 4px` }}
            onChange={event => void controls.changeOpacity(event.target.valueAsNumber)} />
          <span>100%</span>
        </div>
      </div>
      {notice}
    </div>
  )
}
