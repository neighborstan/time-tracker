// SPDX-License-Identifier: MPL-2.0

import { memo } from 'react'
import { duration, initials, recordCount, type Action, type Task } from '../model'
import { color } from '../shared/taskColors'
import { TaskIcon } from '../shared/TaskIcon'

function Marker({ task }: { task: Task }) {
  return (
    <span className="mark" aria-hidden="true" style={{ color: color(task.color, 'panel') }}>
      {initials(task.name)}
    </span>
  )
}

interface TimerProps {
  task: Task
  entryId: number | null
  compact: boolean
  busy: boolean
  send: (action: Action) => Promise<boolean>
}

export const TimerRow = memo(function TimerRow({ task, entryId, compact, busy, send }: TimerProps) {
  const active = entryId !== null

  function toggle() {
    if (busy) return
    void send(entryId === null ? { type: 'start', taskId: task.id } : { type: 'pause', entryId })
  }

  return (
    <button
      type="button" id={`panelTask-${task.id}`}
      className={active ? 'task active' : 'task'}
      title={compact ? task.name : undefined}
      aria-pressed={active}
      aria-disabled={busy}
      aria-label={`${active ? 'Пауза' : 'Начать'} · ${task.name}`}
      aria-describedby={`duration-${task.id}`}
      onClick={toggle}
    >
      <Marker task={task} />
      <span className="label">{task.name}</span>
      <span className="num" id={`duration-${task.id}`}>{duration(task.seconds)}</span>
      <span className="action"><TaskIcon name={active ? 'pause' : 'play'} /></span>
    </button>
  )
})

interface ManageProps {
  task: Task
  active: boolean
  busy: boolean
  onEdit: () => void
  onMove: () => void
  onDelete: () => void
}

export function ManageRow({ task, active, busy, onEdit, onMove, onDelete }: ManageProps) {
  const { id, name, archived, entryCount } = task
  const body = (
    <>
      <Marker task={task} />
      <span className="task-details">
        <span className="label">{name}</span>
        <span className="task-meta" id={`duration-${id}`}>
          {archived && (entryCount
            ? <>{recordCount(entryCount)} · <span className="num">{duration(task.totalSeconds)}</span></>
            : 'Без записей')}
          {!archived && <>
            {active ? <TaskIcon name="play" /> : 'Сегодня · '}
            <span className="num">{duration(task.seconds)}</span>
          </>}
        </span>
      </span>
    </>
  )
  const move = archived ? 'Вернуть' : 'В архив'

  return (
    <div className={`manage-row${active ? ' active' : ''}${archived ? ' archived' : ''}`}>
      {archived ? <div className="task-info">{body}</div> : (
        <button type="button" className="task-info" id={`panelTask-${id}`}
          aria-label={`Открыть · ${name}${active ? ' · Таймер запущен' : ''}`}
          aria-haspopup="dialog" aria-disabled={busy} aria-describedby={`duration-${id}`} onClick={onEdit}>
          {body}
        </button>
      )}
      <div className="task-tools">
        {!archived && (
          <button type="button" className="icon" id={`panelEdit-${id}`} title="Изменить" aria-label={`Изменить · ${name}`}
            aria-haspopup="dialog" aria-disabled={busy} onClick={onEdit}>
            <TaskIcon name="edit" />
          </button>
        )}
        <button type="button" className="icon" id={archived ? `panelTask-${id}` : `panelArchive-${id}`}
          title={move} aria-label={`${move} · ${name}`} aria-disabled={busy}
          aria-haspopup={active ? 'dialog' : undefined} onClick={onMove}>
          <TaskIcon name={archived ? 'rotate' : 'archive'} />
        </button>
        {archived && (
          <button type="button" className="icon remove" id={`panelRemove-${id}`} title="Удалить" aria-label={`Удалить · ${name}`}
            aria-haspopup="dialog" aria-disabled={busy} onClick={onDelete}>
            <TaskIcon name="trash" />
          </button>
        )}
      </div>
    </div>
  )
}
