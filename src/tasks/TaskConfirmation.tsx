// SPDX-License-Identifier: MPL-2.0

import { invoke } from '@tauri-apps/api/core'
import { type ReactNode, useEffect, useLayoutEffect, useRef, useState } from 'react'
import { localDate } from '../shared/dates'
import { countLabel, duration, initials, recordCount } from '../model'
import type { Action, Snapshot, Task } from '../model'
import type { SendAction } from '../session'
import { TaskIcon } from '../shared/TaskIcon'
import { color } from '../shared/taskColors'
import { deletion, type RemovalPreview } from './taskRemoval'
import './taskConfirmation.css'

interface Props {
  task: Task
  snapshot: Snapshot
  entryId: number | null
  busy: boolean
  send: SendAction
  onClose: () => void
  onSaved: (removedSeconds: number) => void
}

const shortDate = new Intl.DateTimeFormat('ru-RU', {
  timeZone: 'UTC', day: 'numeric', month: 'short',
})

function RemovalDays({ days, snapshot }: Pick<RemovalPreview, 'days'> & { snapshot: Snapshot }) {
  const today = localDate(snapshot.day.now)
  const total = snapshot.tasks.reduce((sum, task) => sum + task.seconds, 0)
  return (
    <div className="affected-days" role="region" tabIndex={0} aria-label="Итоги по дням после удаления">
      <table className="num">
        <thead><tr><th>Дата</th><th>Было</th><th>Станет</th></tr></thead>
        <tbody>
          {days.map(({ date, before, removed }) => {
            const seconds = date === today ? total : before
            const year = date.slice(0, 4)
            return (
              <tr key={date}>
                <td>{shortDate.format(Date.parse(date))}{today.startsWith(year) ? '' : ' ' + year}</td>
                <td>{duration(seconds)}</td>
                <td>{duration(seconds - removed)}</td>
              </tr>
            )
          })}
        </tbody>
      </table>
    </div>
  )
}

interface DecisionProps extends Pick<Props, 'onClose' | 'busy'> {
  title: string
  accept: string
  onAccept: () => void
  danger?: boolean
  disabled?: boolean
  children: ReactNode
}

export function TaskDecision({ title, accept, onAccept, busy, onClose, danger, disabled, children }: DecisionProps) {
  const dialog = useRef<HTMLDialogElement>(null)
  const cancel = useRef<HTMLButtonElement>(null)

  useLayoutEffect(() => {
    const modal = dialog.current!
    modal.showModal()
    cancel.current?.focus({ preventScroll: true })
    return () => modal.close()
  }, [])

  return (
    <dialog id="taskConfirmation" ref={dialog} aria-labelledby="confirmationTitle"
      onCancel={event => {
        event.preventDefault()
        if (!busy) onClose()
      }}>
      <div className="between">
        <h2 id="confirmationTitle">{title}</h2>
        <button type="button" className="icon" aria-label="Закрыть" disabled={busy} onClick={onClose}>
          <TaskIcon name="close" />
        </button>
      </div>
      {children}
      <div className="actions">
        <button type="button" ref={cancel} disabled={busy} onClick={onClose}>Отмена</button>
        <button type="button" className={danger ? 'primary danger' : 'primary'} disabled={busy || disabled}
          onClick={onAccept}>{accept}</button>
      </div>
    </dialog>
  )
}

export function TaskConfirmation({ task, snapshot, entryId, busy, send, onClose, onSaved }: Props) {
  const remove = entryId === null
  const [preview, setPreview] = useState<RemovalPreview | null>(null)
  const [confirmed, setConfirmed] = useState(false)
  const [failed, setFailed] = useState(false)
  const [attempt, setAttempt] = useState(0)
  const [saveError, setSaveError] = useState('')
  const { id, entryCount, totalSeconds } = task

  useEffect(() => {
    if (!remove) return
    let current = true
    setConfirmed(false)
    setPreview(null)
    setFailed(false)
    void invoke<RemovalPreview>('task_removal_preview', { taskId: id }).then(result => {
      if (!current) return
      if (result.taskId === id && result.count === entryCount && result.seconds === totalSeconds) {
        setPreview(result)
      } else {
        setFailed(true)
      }
    }, () => { if (current) setFailed(true) })
    return () => { current = false }
  }, [remove, id, entryCount, totalSeconds, attempt, snapshot.day.start, snapshot.day.end])

  const allowed = !busy && !snapshot.recovery && (remove
    ? task.archived && preview && (!preview.count || confirmed)
    : snapshot.entries.some(entry => entry.id === entryId && entry.taskId === id && entry.end === null))

  async function submit() {
    if (!allowed) return
    const action: Action | null = entryId === null
      ? preview && deletion(task, preview, confirmed)
      : { type: 'archiveTask', taskId: id, entryId }
    if (!action) return
    setSaveError('')
    if (await send(action, setSaveError)) {
      onSaved(preview?.seconds ?? 0)
    } else if (remove) {
      setConfirmed(false)
      setAttempt(value => value + 1)
    }
  }

  return (
    <TaskDecision title={remove ? 'Удалить задачу?' : 'Убрать задачу в архив?'}
      accept={remove ? 'Удалить навсегда' : 'Остановить и убрать'} danger={remove}
      busy={busy} disabled={!allowed} onClose={onClose} onAccept={() => void submit()}>
      <div className="confirmation-task">
        <span className="confirmation-mark" aria-hidden="true" style={{ color: color(task.color, 'panel') }}>
          {initials(task.name)}
        </span>
        <div>
          {task.name}
          {preview && preview.count > 0 && <span className="fine">
            {recordCount(preview.count)} · {countLabel(preview.days.length, 'день', 'дня', 'дней')}
          </span>}
        </div>
        {!remove && <strong className="num">{duration(task.seconds)}</strong>}
        {preview && preview.count > 0 && <strong className="num">{duration(preview.seconds)}</strong>}
      </div>
      {!remove && <p>Таймер идёт. При переносе в архив отсчёт остановится. Записи останутся в журнале и сводке.</p>}
      {remove && !preview && (failed
        ? <p role="alert">Не удалось проверить записи. <button type="button"
            onClick={() => setAttempt(value => value + 1)}>Повторить</button></p>
        : <p role="status">Проверяем записи…</p>)}
      {preview && (preview.count === 0
        ? <p>Записей нет. Дневные итоги не изменятся.</p>
        : <>
          <p>Записи исчезнут из журнала и сводок. Отменить удаление нельзя.</p>
          {preview.days.length > 0 && <RemovalDays days={preview.days} snapshot={snapshot} />}
          <label>
            <input type="checkbox" name="confirmRemoval" checked={confirmed} disabled={busy}
              onChange={event => setConfirmed(event.target.checked)} />
            Удалить задачу вместе с записями
          </label>
        </>)}
      {saveError && !failed && <p role="alert">{saveError}</p>}
    </TaskDecision>
  )
}
