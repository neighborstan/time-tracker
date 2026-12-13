// SPDX-License-Identifier: MPL-2.0

import { useLayoutEffect, useRef, useState } from 'react'
import { duration, type Mode, type Snapshot } from '../model'
import { ManageRow, TimerRow } from './PanelRows'
import type { SendAction } from '../session'
import { TaskConfirmation, TaskDecision } from '../tasks/TaskConfirmation'
import { TaskForm } from '../tasks/TaskForm'
import { TaskIcon } from '../shared/TaskIcon'
import './panel.css'
import { WindowControls } from './WindowControls'

type Props = {
  snapshot: Snapshot
  mode: Mode
  onMode: (mode: Mode) => Promise<boolean>
  send: SendAction
  busy: boolean
}

type Management = { mode: Mode; scroll: number; archive: boolean }
type Popup =
  | { kind: 'form'; id: number | null }
  | { kind: 'confirm'; id: number; entryId: number | null }
  | { kind: 'retry'; id: number; toArchive: boolean; undo: boolean; message: string }
type Notice = { message: string; undo?: { id: number; toArchive: boolean } }

export function Panel({ snapshot, mode, onMode, send, busy }: Props) {
  const previous = useRef<Mode>('panel')
  const compactAdd = useRef(false)
  const list = useRef<HTMLDivElement>(null)
  const focus = useRef<{ id: string; scroll?: number } | null>(null)
  const [management, setManagement] = useState<Management | null>(null)
  const [popup, setPopup] = useState<Popup | null>(null)
  const [notice, setNotice] = useState<Notice | null>(null)
  const [resizing, setResizing] = useState(false)
  const { tasks, entries, recovery } = snapshot
  const blocked = busy || resizing || !!recovery
  const running = entries.find(entry => entry.end === null)
  const active = running && tasks.find(task => task.id === running.taskId)
  const selected = popup && tasks.find(task => task.id === popup.id)
  const total = tasks.reduce((sum, task) => sum + task.seconds, 0)
  const archived = tasks.filter(task => task.archived)
  const archivedTime = archived.reduce((sum, task) => sum + task.seconds, 0)
  const archive = management?.archive ?? false
  const visible = archive
    ? archived.sort((a, b) => Number(a.entryCount > 0) - Number(b.entryCount > 0))
    : tasks.filter(task => !task.archived)
  const compact = mode === 'rail'
  const miniTitle = compact ? 'Развернуть список' : 'Свернуть до маркеров'
  const journalTitle = mode === 'day' ? 'Скрыть журнал' : 'Открыть журнал'

  async function resize(next: Mode) {
    if (mode === next) return true
    setResizing(true)
    try {
      return await onMode(next)
    } finally {
      setResizing(false)
    }
  }

  useLayoutEffect(() => {
    if (recovery || (popup && popup.id !== null && !selected)) {
      if (popup) setPopup(null)
      return
    }
    if (popup || resizing) return
    if (compactAdd.current) {
      compactAdd.current = false
      void resize('rail')
      return
    }
    if (!focus.current) return
    const { id, scroll } = focus.current
    focus.current = null
    if (scroll !== undefined && list.current) list.current.scrollTop = scroll
    const target = document.getElementById(id)
      ?? document.getElementById(management ? archive ? 'archiveTab' : 'panelTab' : 'add')
    target?.focus({ preventScroll: true })
    if (target && list.current?.contains(target)) target.scrollIntoView({ block: 'nearest' })
  })

  async function openPanel(action: 'add' | 'manage') {
    if (blocked) return
    const scroll = list.current?.scrollTop ?? 0
    if (compact && !await resize('panel')) return
    if (action === 'add') {
      compactAdd.current = compact
      focus.current = { id: 'add', scroll }
      setPopup({ kind: 'form', id: null })
    } else {
      focus.current = { id: 'panelTab', scroll: 0 }
      setManagement({ mode, scroll, archive: false })
    }
  }

  async function finish(collapse = false) {
    if (blocked || !management) return
    if (!await resize(collapse ? 'rail' : management.mode)) return
    if (collapse && management.mode !== 'rail') previous.current = mode
    focus.current = { id: collapse ? 'mini' : 'manage', scroll: management.scroll }
    setManagement(null)
    setNotice(null)
  }

  function toggleCompact() {
    if (blocked) return
    if (management) {
      void finish(true)
      return
    }
    if (!compact) previous.current = mode
    void resize(compact ? previous.current : 'rail')
  }

  function selectArchive(next: boolean) {
    if (blocked || !management || archive === next) return
    focus.current = { id: next ? 'archiveTab' : 'panelTab', scroll: 0 }
    setManagement({ ...management, archive: next })
    setNotice(null)
  }

  function openPopup(next: Popup) {
    if (blocked) return
    focus.current = { id: document.activeElement?.id || (archive ? 'archiveTab' : 'panelTab') }
    setPopup(next)
  }

  function saved(id: number) {
    if (management && archive) setManagement({ ...management, archive: false })
    focus.current = { id: `panelTask-${id}` }
    setPopup(null)
    setNotice(null)
  }

  function moved(id: number, toArchive: boolean) {
    focus.current = { id: 'undoMove' }
    setPopup(null)
    setNotice({
      message: toArchive ? 'Задача в архиве' : 'Задача на панели',
      undo: { id, toArchive: !toArchive },
    })
  }

  async function move(id: number, toArchive: boolean, undo = false) {
    if (blocked) return
    if (toArchive && running?.taskId === id) {
      openPopup({ kind: 'confirm', id, entryId: running.id })
      return
    }
    const ok = await send(toArchive
      ? { type: 'archiveTask', taskId: id, entryId: null }
      : { type: 'restoreTask', taskId: id }, message => {
      const retry: Popup = { kind: 'retry', id, toArchive, undo, message }
      if (popup?.kind === 'retry') setPopup(retry)
      else openPopup(retry)
    })
    if (!ok) return
    if (undo) {
      setPopup(null)
      focus.current = { id: `panelTask-${id}` }
      setNotice(null)
    } else moved(id, toArchive)
  }

  function confirmed(removedSeconds: number) {
    if (popup?.kind !== 'confirm' || !selected) return
    if (popup.entryId !== null) return moved(popup.id, true)
    focus.current = { id: 'archiveTab' }
    setPopup(null)
    setNotice({ message: selected.entryCount ? `Удалено время · ${duration(removedSeconds)}` : 'Задача удалена' })
  }

  async function pause() {
    if (blocked || !running || !await send({ type: 'pause', entryId: running.id })) return
    document.getElementById(management ? 'done' : 'add')?.focus({ preventScroll: true })
  }

  return (
    <>
      <aside id="panel" data-mode={mode} aria-label="Учёт времени" onKeyDown={event => {
        if (event.key === 'Escape' && management && !popup) void finish()
      }}>
        <header className="line">
          <div id="brand"><TaskIcon name="brand" />Time Tracker</div>
          <div className="actions">
            <WindowControls compact={compact} blocked={blocked} expand={toggleCompact} />
            <button type="button" className="icon" id="mini" aria-label={miniTitle} title={miniTitle}
              aria-disabled={blocked} onClick={toggleCompact}>
              <TaskIcon name={compact ? 'restore' : 'mini'} />
            </button>
            <button type="button" className="icon" id="expand" aria-label={journalTitle} title={journalTitle}
              aria-expanded={mode === 'day'} aria-disabled={blocked}
              onClick={() => { if (!blocked) void resize(mode === 'day' ? 'panel' : 'day') }}>
              <TaskIcon name={mode === 'day' ? 'hide' : 'show'} />
            </button>
          </div>
        </header>
        <div className="section">
          {!compact && (management ? 'Управление' : (
            <div className="section-title">
              Задачи
              <button type="button" className="icon" id="manage" title="Править задачи"
                aria-label="Править задачи" aria-disabled={blocked} onClick={() => void openPanel('manage')}>
                <TaskIcon name="edit" />
              </button>
            </div>
          ))}
          <button type="button" id="status" className={active ? 'on' : ''} title={active ? 'Пауза' : undefined}
            aria-label={active ? `Пауза · ${active.name}` : 'На паузе'} disabled={!active}
            aria-disabled={!active || blocked} onClick={pause}>
            {active && <span className="dot" />}
            {!compact && <span className="cut">{active?.name ?? 'На паузе'}</span>}
            {(active || compact) && <TaskIcon name="pause" />}
          </button>
        </div>
        {management && (
          <div className="task-tabs" role="group" aria-label="Разделы задач">
            <button type="button" id="panelTab" aria-label="На панели" aria-describedby="panelCount"
              aria-pressed={!archive} aria-disabled={blocked} onClick={() => selectArchive(false)}>
              На панели <span id="panelCount">{tasks.length - archived.length}</span>
            </button>
            <button type="button" id="archiveTab" aria-label="Архив" aria-describedby="archiveCount"
              aria-pressed={archive} aria-disabled={blocked} onClick={() => selectArchive(true)}>
              Архив <span id="archiveCount">{archived.length}</span>
            </button>
          </div>
        )}
        <div id="tasks" ref={list} role="group" aria-label={management
          ? archive ? 'Задачи в архиве' : 'Задачи на панели'
          : 'Выберите задачу для запуска или паузы'}>
          {!visible.length && (
            <div className="empty">
              <TaskIcon name={archive ? 'archive' : 'manage'} />
              <span className={compact ? 'announcement' : undefined}>
                {archive ? 'Архив пуст' : 'На панели пока нет задач'}
              </span>
            </div>
          )}
          {visible.map(task => management ? (
            <ManageRow key={task.id} task={task} active={active?.id === task.id} busy={blocked}
              onEdit={() => openPopup({ kind: 'form', id: task.id })}
              onMove={() => void move(task.id, !task.archived)}
              onDelete={() => openPopup({ kind: 'confirm', id: task.id, entryId: null })} />
          ) : (
            <TimerRow key={task.id} task={task} compact={compact} entryId={running?.taskId === task.id ? running.id : null}
              send={send} busy={blocked} />
          ))}
        </div>
        {notice && (
          <div className="task-note" role="status">
            <span className="cut">{notice.message}</span>
            {notice.undo && <button type="button" id="undoMove" aria-disabled={blocked}
              onClick={() => { if (notice.undo) void move(notice.undo.id, notice.undo.toArchive, true) }}>
              Отменить
            </button>}
            <button type="button" className="icon" title="Закрыть сообщение" aria-label="Закрыть сообщение"
              aria-disabled={blocked} onClick={() => {
                if (blocked) return
                focus.current = { id: 'done' }
                setNotice(null)
              }}>
              <TaskIcon name="close" />
            </button>
          </div>
        )}
        <footer id="foot">
          <div className="actions">
            {compact && <button type="button" className="icon" id="manage" title="Управление задачами"
              aria-label="Управление задачами" aria-disabled={blocked} onClick={() => void openPanel('manage')}>
              <TaskIcon name="manage" />
            </button>}
            {management && <button type="button" className="square primary" id="done" title="Готово"
              aria-label="Готово" aria-disabled={blocked} onClick={() => void finish()}>
              <TaskIcon name="check" />
            </button>}
            <button type="button" id="add" className={management ? 'square' : 'square primary'}
              aria-label="Добавить" title="Добавить" aria-haspopup="dialog" aria-disabled={blocked}
              onClick={() => void openPanel('add')}>
              <TaskIcon name="add" />
            </button>
          </div>
          {!compact && (
            <div className="overall">
              <div className="fine">Сегодня</div>
              <div className="num" id="total">{duration(total)}</div>
              {archivedTime > 0 && <div className="num archived-time">В архиве {duration(archivedTime)}</div>}
            </div>
          )}
        </footer>
        <span className="announcement" role="status">
          {active ? `Запущена задача ${active.name}` : 'Пауза'}
        </span>
      </aside>
      {!recovery && popup?.kind === 'form' && (popup.id === null || selected) && (
        <TaskForm task={selected ?? null} snapshot={snapshot} busy={busy} send={send}
          onClose={() => setPopup(null)} onSaved={saved} />
      )}
      {!recovery && popup?.kind === 'retry' && selected && (
        <TaskDecision title="Изменения не сохранены" accept="Повторить" busy={busy}
          onClose={() => setPopup(null)} onAccept={() => void move(popup.id, popup.toArchive, popup.undo)}>
          <p role="alert">{popup.message}</p>
        </TaskDecision>
      )}
      {!recovery && popup?.kind === 'confirm' && selected && (
        <TaskConfirmation task={selected} snapshot={snapshot} entryId={popup.entryId} busy={busy} send={send}
          onClose={() => setPopup(null)} onSaved={confirmed} />
      )}
    </>
  )
}
