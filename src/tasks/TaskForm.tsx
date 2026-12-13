// SPDX-License-Identifier: MPL-2.0

import { useLayoutEffect, useRef, useState, type CSSProperties } from 'react'
import { jiraKey } from '../shared/jira'
import { initials, type Snapshot, type Task } from '../model'
import type { SendAction } from '../session'
import { TaskIcon } from '../shared/TaskIcon'
import { chooseColor, color, colorName, presets, toneCount } from '../shared/taskColors'
import './taskForm.css'

interface Props {
  task: Task | null
  snapshot: Snapshot
  busy: boolean
  send: SendAction
  onClose: () => void
  onSaved: (id: number) => void
}

const recentColors: number[] = []
const spectrum = `linear-gradient(to right, ${presets.map(p => color(p.index)).join(', ')}, ${color(0)})`

function remember(index: number) {
  recentColors.push(index)
  if (recentColors.length > 14) recentColors.shift()
}

function helpText(task: Task | null, snapshot: Snapshot, name: string) {
  if (task && jiraKey(name) !== jiraKey(task.name)) {
    return 'Ключ Jira изменится и в прошлых сводках. Для другой работы создайте отдельную задачу.'
  }
  const normalized = name.toLowerCase()
  if (snapshot.tasks.some(t => t.id !== task?.id && t.name.toLowerCase() === normalized)) {
    return 'Такое имя уже есть. Задачи и их время останутся раздельными.'
  }
  if (task) return 'Изменения затронут весь журнал. Время сохранится.'
  if (!name) return `Без названия сохранится как «Задача ${snapshot.nextTaskId}».`
  return snapshot.entries.some(entry => entry.end === null)
    ? '«Добавить» оставит текущий таймер включённым.'
    : '«Добавить» создаст задачу без запуска таймера.'
}

interface PaletteProps {
  name: string
  selected: number
  busy: boolean
  onSelect: (index: number) => void
  onShuffle: () => void
}

function TaskPalette({ name, selected, busy, onSelect, onShuffle }: PaletteProps) {
  const style = { '--spectrum': spectrum, '--tone': color(selected) } as CSSProperties

  return (
    <>
      <div className="task-swatches" role="group" aria-label="Готовые цвета">
        {presets.map(({ index, name }) => (
          <button key={index} type="button" disabled={busy} title={name} aria-label={name}
            aria-pressed={selected === index} onClick={() => onSelect(index)}>
            <span style={{ background: color(index) }}>{selected === index && <TaskIcon name="check" />}</span>
          </button>
        ))}
      </div>
      <div className="task-shade">
        <span className="task-sample" aria-hidden="true" style={{ color: color(selected, 'panel') }}>
          {initials(name)}
        </span>
        <input type="range" min={0} max={toneCount - 1} step={1} value={selected} style={style}
          aria-label="Оттенок" aria-valuetext={colorName(selected)} disabled={busy}
          onChange={event => onSelect(event.currentTarget.valueAsNumber)} />
        <button type="button" className="icon" title="Случайный цвет" aria-label="Случайный цвет"
          onClick={onShuffle} disabled={busy}>
          <TaskIcon name="shuffle" />
        </button>
      </div>
      <span className="task-color-label" role="status">{colorName(selected)}</span>
    </>
  )
}

export function TaskForm({ task, snapshot, busy, send, onClose, onSaved }: Props) {
  const dialog = useRef<HTMLDialogElement>(null)
  const input = useRef<HTMLInputElement>(null)
  const toggle = useRef<HTMLButtonElement>(null)
  const outside = useRef(false)
  const [draft, setDraft] = useState(task?.name ?? '')
  const [selected, setSelected] = useState(() => task?.color ?? chooseColor(snapshot.tasks, recentColors, Math.random()))
  const [expanded, setExpanded] = useState(false)
  const [saveError, setSaveError] = useState('')
  const id = task?.id ?? snapshot.nextTaskId
  const name = draft.trim()
  const invalid = !!task && !name

  useLayoutEffect(() => {
    const modal = dialog.current!
    modal.showModal()
    input.current?.focus()
    input.current?.select()
    if (!task) remember(selected)
    return () => modal.close()
  }, [])

  function select(index: number) {
    setSaveError('')
    setSelected(index)
  }

  function shuffle() {
    const next = chooseColor(snapshot.tasks, recentColors, Math.random(), task?.id, selected)
    remember(next)
    select(next)
  }

  function cancel() {
    if (busy) return
    if (!expanded) return onClose()
    setExpanded(false)
    toggle.current?.focus()
  }

  async function save(start: boolean) {
    if (busy || invalid) return
    const saved = await send(task
      ? { type: 'updateTask', taskId: task.id, name, color: selected }
      : { type: 'add', name, start, color: selected }, setSaveError)
    if (!dialog.current?.open) return
    if (saved) return onSaved(id)
    input.current?.focus()
  }

  return (
    <dialog id="newTask" ref={dialog} aria-labelledby="createTitle"
      onPointerDown={event => { outside.current = event.target === event.currentTarget }}
      onClick={event => { if (!busy && outside.current && event.target === event.currentTarget) onClose() }}
      onCancel={event => { event.preventDefault(); cancel() }}
      onKeyDown={event => {
        if (event.key !== 'Escape' || event.nativeEvent.isComposing) return
        event.preventDefault()
        event.stopPropagation()
        cancel()
      }}>
      <form id="createForm" onSubmit={event => { event.preventDefault(); void save(false) }}>
        <div className="between">
          <h2 id="createTitle">{task ? 'Изменить задачу' : 'Новая задача'}</h2>
          <button type="button" className="icon" aria-label="Закрыть" title="Закрыть" disabled={busy}
            onClick={onClose}>
            <TaskIcon name="close" />
          </button>
        </div>
        <div className="task-fields">
          <input ref={input} id="name" name="taskname" aria-label="Название задачи" placeholder="Название задачи"
            maxLength={90} autoComplete="off" value={draft} readOnly={busy} aria-invalid={invalid}
            aria-describedby="taskHint" onChange={event => { setDraft(event.currentTarget.value); setSaveError('') }} />
          <button ref={toggle} type="button" disabled={busy} title="Цвет маркера" aria-controls="taskPalette"
            aria-label={`Цвет маркера · ${colorName(selected)}`} aria-expanded={expanded}
            onClick={() => setExpanded(!expanded)}>
            <span style={{ background: color(selected) }} />
            <TaskIcon name="chevron" />
          </button>
        </div>
        <div id="taskPalette" hidden={!expanded}>
          {expanded && <TaskPalette selected={selected} busy={busy} name={name || `Задача ${id}`}
            onSelect={select} onShuffle={shuffle} />}
        </div>
        {invalid || saveError
          ? <p id="taskHint" role="alert">{invalid ? 'Введите название задачи.'
            : saveError}</p>
          : <p id="taskHint" role="status">{helpText(task, snapshot, name)}</p>}
        <div className="actions">
          {task
            ? <button type="button" disabled={busy} onClick={onClose}>Отмена</button>
            : <button type="button" value="start" disabled={busy}
                onClick={() => void save(true)}>Добавить и начать</button>}
          <button type="submit" className="primary" value={task ? 'save' : 'keep'} disabled={busy || invalid}>
            {task ? 'Сохранить' : 'Добавить'}
          </button>
        </div>
      </form>
    </dialog>
  )
}
