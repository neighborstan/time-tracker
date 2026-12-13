// SPDX-License-Identifier: MPL-2.0

import { useId, useLayoutEffect, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import { dateLabel, fullDate } from '../journalDates'
import { clock, dailyText, type TaskGroup } from './journalReport'
import { jiraDuration } from '../../shared/jira'
import './reportText.css'

const paths = {
  daily: 'M8 5H6a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7a2 2 0 0 0-2-2h-2M8 3h8v4H8zM8 12h.2M12 12h4M8 16h.2M12 16h4',
  copy: 'M11 9h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2h-8a2 2 0 0 1-2-2v-8a2 2 0 0 1 2-2ZM15 5a2 2 0 0 0-2-2H5a2 2 0 0 0-2 2v8a2 2 0 0 0 2 2',
  select: 'M3 7V5a2 2 0 0 1 2-2h2m10 0h2a2 2 0 0 1 2 2v2m0 10v2a2 2 0 0 1-2 2h-2M7 21H5a2 2 0 0 1-2-2v-2M7 9h10M7 12h10M7 15h6',
  close: 'M6 6l12 12M6 18L18 6',
}

function Icon({ name }: { name: keyof typeof paths }) {
  return <svg viewBox="0 0 24 24" aria-hidden="true"><path d={paths[name]} /></svg>
}

function selectText(field: HTMLTextAreaElement | HTMLInputElement | null) {
  field?.focus({ preventScroll: true })
  field?.select()
}

interface DailyProps {
  date: string
  groups: TaskGroup[]
  now: number
  today: boolean
}

export function DailyButton({ date, groups, now, today }: DailyProps) {
  const dialog = useRef<HTMLDialogElement>(null)
  const text = useRef<HTMLTextAreaElement>(null)
  const [withTime, setWithTime] = useState(false)
  const [draft, setDraft] = useState<{ heading: string; names: string; timed: string } | null>(null)

  function prepare() {
    setWithTime(false)
    setDraft({
      heading: fullDate(date) + (today ? ' · на ' + clock(now) : ''),
      names: dailyText(date, groups, false),
      timed: dailyText(date, groups, true),
    })
  }

  useLayoutEffect(() => {
    if (draft && !dialog.current?.open) dialog.current?.showModal()
  }, [draft])

  return (
    <>
      <button id="reportDaily" type="button" disabled={!groups.length} aria-haspopup="dialog" onClick={prepare}>
        <Icon name="daily" />Для daily
      </button>
      {draft && (
        <dialog id="reportDailyDialog" ref={dialog} onClose={() => setDraft(null)}
          aria-labelledby="dailyTitle" aria-describedby="dailyDate">
          <div className="between">
            <h2 id="dailyTitle">Для daily</h2>
            <button type="button" className="icon" aria-label="Закрыть" onClick={() => dialog.current?.close()}>
              <Icon name="close" />
            </button>
          </div>
          <p id="dailyDate">{draft.heading}</p>
          <textarea id="dailyText" ref={text} readOnly spellCheck={false} aria-label="Текст для daily"
            value={withTime ? draft.timed : draft.names} />
          <div className="between">
            <label>
              <input id="dailyWithTime" type="checkbox" checked={withTime}
                onChange={event => setWithTime(event.currentTarget.checked)} />
              С временем
            </label>
            <button id="selectDaily" type="button" title="Выделить текст для Ctrl+C"
              onClick={() => selectText(text.current)}>
              <Icon name="select" />Выделить текст
            </button>
          </div>
        </dialog>
      )}
    </>
  )
}

interface JiraValue {
  task: string
  date: string
  value: string
  remainder: number
}

function JiraPopover({ draft, close }: { draft: JiraValue; close: () => void }) {
  const popup = useRef<HTMLDivElement>(null)
  const field = useRef<HTMLInputElement>(null)
  const title = useId()

  useLayoutEffect(() => {
    popup.current?.showPopover()
    selectText(field.current)
  }, [])

  // Reordering a task while the timer runs must not dismiss its native popover.
  return createPortal(
    <div ref={popup} className="jira-popover" popover="auto" role="dialog" aria-label="Время для Jira"
      onToggle={event => { if (event.newState === 'closed') close() }}>
      <div id={title} className="jira-note">
        <span className="cut">{draft.task}</span>
        <span>· {dateLabel(draft.date)}</span>
        {draft.remainder > 0 && <span>· Остаток {draft.remainder} с</span>}
      </div>
      <input ref={field} readOnly aria-label="Длительность для Jira" aria-describedby={title}
        value={draft.value} onClick={event => event.currentTarget.select()} />
      <kbd>Ctrl+C</kbd>
      <button type="button" className="icon" aria-label="Закрыть" onClick={() => popup.current?.hidePopover()}>
        <Icon name="close" />
      </button>
    </div>,
    document.body,
  )
}

export function JiraTime({ group, date }: { group: TaskGroup; date: string }) {
  const [draft, setDraft] = useState<JiraValue | null>(null)
  const value = jiraDuration(group.seconds)

  function prepare() {
    if (value) setDraft({ task: group.key || group.name, date, value, remainder: group.seconds % 60 })
  }

  return (
    <>
      <button type="button" className="report-jira" disabled={!value} onClick={prepare}
        aria-haspopup="dialog" aria-expanded={!!draft}
        aria-label={group.name + ' · Для Jira · ' + (value || 'меньше минуты')}>
        {value ? <>{value}<Icon name="copy" /></> : '< 1 мин'}
      </button>
      {draft && <JiraPopover draft={draft} close={() => setDraft(null)} />}
    </>
  )
}
