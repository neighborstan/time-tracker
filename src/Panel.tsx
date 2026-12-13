import { memo, useLayoutEffect, useRef, useState } from 'react'
import type { CSSProperties, FormEvent } from 'react'
import type { Snapshot, Mode, Action } from './model'
import { duration, color } from './model'
import './panel.css'

type Props = {
  snapshot: Snapshot
  mode: Mode
  onMode: (mode: Mode) => Promise<void>
  send: (action: Action) => Promise<boolean>
  busy: boolean
}

const paths = {
  brand: 'M12 2a10 10 0 1 0 10 10M12 6v6l4 2M17 3l4 4M20.5 3.5l-3 3',
  mini: 'M4 5h16v14H4z M9 5v14',
  restore: 'M4 5h16v14H4z M9 5v14 M12 12h5m-2-2 2 2-2 2',
  show: 'M3 4h18v16H3z M9 4v16M13 9h5m-5 4h5',
  hide: 'M3 4h18v16H3z M9 4v16 M17 9l-3 3 3 3',
  add: 'M12 5v14M5 12h14',
  close: 'M6 6l12 12M6 18L18 6',
  play: 'M6 4l13 8-13 8z',
  pause: 'M6 4h4v16H6z M14 4h4v16h-4z',
}

function Icon({ name }: { name: keyof typeof paths }) {
  return <svg viewBox="0 0 24 24" aria-hidden="true"><path d={paths[name]} /></svg>
}

function initials(name: string) {
  const words = name.trim().toUpperCase().split(/\s+/)
  if (words.length >= 3) return words.slice(0, 3).map(word => Array.from(word)[0]).join('')
  const [first = '', second = ''] = words
  return Array.from(first).slice(0, second ? 2 : 3).join('') + (Array.from(second)[0] ?? '')
}

type RowProps = Snapshot['tasks'][number] & Pick<Props, 'send' | 'busy'> & {
  entryId: number | null
}

const TaskRow = memo(function TaskRow({ id, name, seconds, entryId, send, busy }: RowProps) {
  const active = entryId !== null

  function toggle() {
    if (busy) return
    void send(entryId === null ? { type: 'start', taskId: id } : { type: 'pause', entryId })
  }

  return (
    <button
      type="button"
      className={active ? 'task active' : 'task'}
      title={name}
      aria-pressed={active}
      aria-disabled={busy}
      aria-label={`${active ? 'Пауза' : 'Начать'} · ${name}`}
      aria-describedby={`duration-${id}`}
      onClick={toggle}
    >
      <span className="mark" style={{ '--tint': color(id, 'panel') } as CSSProperties}>{initials(name)}</span>
      <span className="label cut">{name}</span>
      <span className="num" id={`duration-${id}`}>{duration(seconds)}</span>
      <span className="action"><Icon name={active ? 'pause' : 'play'} /></span>
    </button>
  )
})

export function Panel({ snapshot, mode, onMode, send, busy }: Props) {
  const previous = useRef<Mode>('panel')
  const dialog = useRef<HTMLDialogElement>(null)
  const input = useRef<HTMLInputElement>(null)
  const list = useRef<HTMLDivElement>(null)
  const [focusAfter, setFocusAfter] = useState<number | null>(null)
  const [createError, setCreateError] = useState(false)
  const { tasks, entries } = snapshot
  const running = entries.find(entry => entry.end === null)
  const active = running && tasks.find(task => task.id === running.taskId)
  const total = tasks.reduce((sum, task) => sum + task.seconds, 0)
  const compact = mode === 'rail'
  const miniTitle = compact ? 'Развернуть список' : 'Свернуть до маркеров'
  const journalTitle = mode === 'day' ? 'Скрыть журнал' : 'Открыть журнал'
  const statusTitle = active ? `Пауза · ${active.name}` : 'Выберите задачу для запуска'

  useLayoutEffect(() => {
    if (focusAfter === null || tasks.length <= focusAfter || !list.current) return
    dialog.current?.close()
    list.current.scrollTop = list.current.scrollHeight
    list.current.querySelector<HTMLButtonElement>('.task:last-child')?.focus({ preventScroll: true })
    setFocusAfter(null)
  }, [tasks.length, focusAfter])

  function toggleCompact() {
    if (!compact) previous.current = mode
    void onMode(compact ? previous.current : 'rail')
  }

  async function openCreate() {
    if (busy) return
    if (compact) {
      await onMode('panel')
      await new Promise<void>(resolve => requestAnimationFrame(() => requestAnimationFrame(() => resolve())))
    }
    if (!dialog.current || dialog.current.open || !input.current) return
    setCreateError(false)
    input.current.value = ''
    dialog.current.showModal()
    input.current.focus()
  }

  async function create(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    if (busy || !input.current) return
    const start = (event.nativeEvent as SubmitEvent).submitter?.getAttribute('value') === 'start'
    const name = input.current.value.trim()
    if (await send({ type: 'add', name, start })) {
      setFocusAfter(tasks.length)
    } else {
      setCreateError(true)
    }
  }

  return (
    <>
      <aside id="panel" data-mode={mode} aria-label="Учёт времени">
        <header className="line">
          <div id="brand"><Icon name="brand" />Time Tracker</div>
          <div className="actions">
            <button type="button" className="icon" id="mini" aria-label={miniTitle} title={miniTitle}
              onClick={toggleCompact}>
              <Icon name={compact ? 'restore' : 'mini'} />
            </button>
            <button type="button" className="icon" id="expand" aria-label={journalTitle} title={journalTitle}
              aria-expanded={mode === 'day'} onClick={() => void onMode(mode === 'day' ? 'panel' : 'day')}>
              <Icon name={mode === 'day' ? 'hide' : 'show'} />
            </button>
          </div>
        </header>
        <div className="section">
          <span>Задачи</span>
          <button type="button" id="status" className={active ? 'on' : ''} title={statusTitle}
            aria-label={active ? statusTitle : 'На паузе'} disabled={!active} aria-disabled={!active || busy}
            onClick={() => {
              if (!busy && running) void send({ type: 'pause', entryId: running.id })
            }}>
            {active ? (
              <>
                <span className="dot" />
                <span className="cut">{active.name}</span>
                <Icon name="pause" />
              </>
            ) : 'На паузе'}
          </button>
        </div>
        <div id="tasks" ref={list} role="group" aria-label="Выберите задачу для запуска или паузы">
          {tasks.map(task => (
            <TaskRow key={task.id} {...task} entryId={running?.taskId === task.id ? running.id : null}
              send={send} busy={busy} />
          ))}
        </div>
        <footer id="foot">
          <button type="button" id="add" aria-label="Добавить задачу" title="Добавить задачу"
            aria-haspopup="dialog" aria-disabled={busy} onClick={openCreate}>
            <Icon name="add" /><span className="addword">Добавить</span>
          </button>
          <div>
            <div className="fine">Сегодня</div>
            <div className="num" id="total">{duration(total)}</div>
          </div>
        </footer>
        <span className="announcement" role="status">
          {active ? `Запущена задача ${active.name}` : 'Пауза'}
        </span>
      </aside>
      <dialog id="newTask" ref={dialog} aria-labelledby="createTitle" aria-describedby="keep"
        onCancel={event => { if (busy) event.preventDefault() }}>
        <form id="createForm" onSubmit={create}>
          <div className="between">
            <h2 id="createTitle">Новая задача</h2>
            <button className="icon close" type="button" aria-label="Отмена" disabled={busy}
              onClick={() => dialog.current?.close()}>
              <Icon name="close" />
            </button>
          </div>
          <p id="keep">{active
            ? `При добавлении «${active.name}» продолжится. Вторая кнопка сразу переключит таймер.`
            : 'Можно оставить поле пустым и получить временное название.'}</p>
          <label>
            Название
            <input id="name" ref={input} placeholder="Например, уточнить сроки" maxLength={90}
              autoComplete="off" readOnly={busy} />
          </label>
          {createError && <p role="alert">Не удалось сохранить задачу. Повторите попытку.</p>}
          <div className="actions">
            <button className="primary" type="submit" value="keep" disabled={busy}>Добавить</button>
            <button type="submit" value="start" disabled={busy}>Добавить и начать</button>
          </div>
        </form>
      </dialog>
    </>
  )
}
