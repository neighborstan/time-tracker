import { Fragment, useLayoutEffect, useRef, useState } from 'react'
import type { Action, Entry, Snapshot } from './model'
import { color, duration } from './model'
import './journal.css'

interface Props {
  snapshot: Snapshot
  send: (action: Action) => Promise<boolean>
  busy: boolean
}

const hour = 3600
const quarter = 15 * 60
const dateFormat = new Intl.DateTimeFormat('ru-RU', {
  weekday: 'long', day: 'numeric', month: 'long',
})

function dateLabel(timestamp: number) {
  const date = dateFormat.format(timestamp * 1000)
  return date.charAt(0).toUpperCase() + date.slice(1)
}

function localSeconds(timestamp: number) {
  const date = new Date(timestamp * 1000)
  return date.getHours() * hour + date.getMinutes() * 60 + date.getSeconds()
}

function clock(timestamp: number) {
  return duration(localSeconds(timestamp))
}

function localEnd(seconds: number, original: number) {
  if (!Number.isInteger(seconds)) return null

  // При повторе часа сохраняем смещение исходной границы.
  const sameOffset = original + seconds - localSeconds(original)
  if (localSeconds(sameOffset) === seconds) return sameOffset

  // После перевода часов некоторые местные значения могут отсутствовать.
  const date = new Date(original * 1000)
  const resolved = date.setHours(0, 0, seconds, 0) / 1000
  return localSeconds(resolved) === seconds ? resolved : null
}

function gapLabel(seconds: number) {
  const h = Math.floor(seconds / hour)
  const m = Math.floor(seconds / 60) % 60
  const s = seconds % 60
  return [h && `${h} ч`, m && `${m} мин`, s && `${s} с`].filter(Boolean).join(' ')
}

const paths = {
  clock: 'M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0M12 6v6l4 2',
  pause: 'M6 4h4v16H6z M14 4h4v16h-4z',
  edit: 'M15 5l4 4M4 20l5-1L21 7a2 2 0 0 0 0-3l-1-1a2 2 0 0 0-3 0L5 15z',
  close: 'M6 6l12 12M6 18L18 6',
  undo: 'M4 10a8.5 8.5 0 1 1 1 7M4 4v6h6',
}

function Icon({ name }: { name: keyof typeof paths }) {
  return <svg aria-hidden="true" viewBox="0 0 24 24"><path d={paths[name]} /></svg>
}

function rowsForDay({ day, entries, tasks }: Snapshot) {
  const names = new Map(tasks.map(task => [task.id, task.name]))
  const now = Math.min(day.end, day.now)
  return entries
    .filter(entry => entry.start < day.end && entry.start <= now &&
      (entry.end === null || entry.end > day.start))
    .sort((a, b) => a.start - b.start)
    .map(entry => {
      const start = Math.max(day.start, entry.start)
      const end = Math.min(entry.end ?? now, now)
      const name = names.get(entry.taskId) ?? ''
      const from = clock(start)
      const to = entry.end === null ? 'сейчас' : end === day.end ? '24:00:00' : clock(end)
      return {
        entry, name, start, end,
        range: `${from.slice(0, 5)} – ${to === 'сейчас' ? to : to.slice(0, 5)}`,
        title: `${name} · ${from} – ${to}`,
      }
    })
}

type Row = ReturnType<typeof rowsForDay>[number]
type ClosedEntry = Entry & { end: number }

function Timeline({ rows, day }: { rows: Row[], day: Snapshot['day'] }) {
  const first = rows[0]?.start ?? Math.min(day.end - 1, day.now)
  const from = Math.max(day.start, first - localSeconds(first) % hour)
  const hours = Math.max(1, Math.ceil((day.now - from) / hour))
  const to = Math.min(day.end, from + hours * hour)
  const percent = (seconds: number) => `${seconds * 100 / (to - from)}%`
  const step = Math.ceil(hours / 8)

  return (
    <>
      <div id="band" aria-hidden="true">
        {rows.map(({ entry, start, end, title }) => (
          <span key={entry.id} title={title} style={{
            left: percent(start - from), width: percent(end - start),
            backgroundColor: color(entry.taskId),
          }} />
        ))}
      </div>
      <div id="axis" aria-hidden="true">
        {Array.from({ length: hours + 1 }, (_, index) => {
          const time = Math.min(from + index * hour, to)
          const label = time === day.end ? '24:00' : clock(time).slice(0, 5)
          return <span key={time}>{index % step === 0 || time === to ? label : ''}</span>
        })}
      </div>
    </>
  )
}

function endError(end: number | null, start: number, day: Snapshot['day'], nextStart?: number) {
  if (end === null || end < day.start || end >= day.end) return 'Укажите существующее время сегодняшнего дня.'
  if (end <= start) return 'Укажите время позже начала интервала.'
  if (nextStart !== undefined && end > nextStart) return 'Конец выходит за начало следующей записи.'
  if (end > day.now) return 'Конец не может быть в будущем.'
  return ''
}

interface EditorProps extends Pick<Props, 'busy' | 'send'> {
  entry: ClosedEntry
  name: string
  day: Snapshot['day']
  nextStart?: number
  total: number
  close: () => void
}

function Editor({ entry, name, day, nextStart, total, close, send, busy }: EditorProps) {
  const dialog = useRef<HTMLDialogElement>(null)
  const input = useRef<HTMLInputElement>(null)
  const [end, setEnd] = useState<number | null>(entry.end)
  const [failed, setFailed] = useState(false)
  const shorter = entry.end - quarter
  const diff = (end ?? entry.end) - entry.end
  const error = endError(end, entry.start, day, nextStart)
  const canSave = !busy && !error && diff !== 0

  useLayoutEffect(() => {
    if (!dialog.current?.open) dialog.current?.showModal()
  }, [])

  function shorten() {
    if (input.current) input.current.value = clock(shorter)
    setEnd(shorter)
    setFailed(false)
  }

  async function save() {
    if (end === null || !canSave) return
    const saved = await send({ type: 'edit', entryId: entry.id, expectedEnd: entry.end, end })
    if (saved) dialog.current?.close()
    else setFailed(true)
  }

  return (
    <dialog id="edit" ref={dialog} onClose={close} aria-labelledby="editTitle">
      <form onSubmit={event => {
        event.preventDefault()
        void save()
      }}>
        <div className="between">
          <h2 id="editTitle" className="cut" title={name}>{name}</h2>
          <button type="button" className="icon" aria-label="Отмена" onClick={() => dialog.current?.close()}>
            <Icon name="close" />
          </button>
        </div>
        <p id="limit">
          {entry.start < day.start ? 'Начало до полуночи.' : `Начало в ${clock(entry.start)}.`}{' '}
          {nextStart === undefined ? 'Конец не может быть в будущем.' : `Следующая запись с ${clock(nextStart)}.`}
        </p>
        <label>
          Конец интервала
          <input id="end" ref={input} type="time" step="1" required defaultValue={clock(entry.end)}
            aria-describedby="limit delta" aria-invalid={Boolean(error)} disabled={busy}
            onInput={event => {
              setEnd(localEnd(event.currentTarget.valueAsNumber / 1000, entry.end))
              setFailed(false)
            }} />
        </label>
        <p id="delta" aria-live="polite" className={error || failed ? 'error' : ''}>
          {error || (failed ? 'Не удалось сохранить правку.' : (
            <>За день {duration(total)} → {duration(total + diff)}
              {diff !== 0 && `  (${diff > 0 ? '+' : '−'}${duration(Math.abs(diff))})`}
            </>
          ))}
        </p>
        <div className="actions">
          <button id="shorten" type="button" disabled={busy || shorter <= entry.start || shorter < day.start}
            onClick={shorten}>Убрать 15 минут</button>
          <button id="save" className="primary" type="submit" disabled={!canSave}>Сохранить</button>
        </div>
      </form>
    </dialog>
  )
}

export function Journal({ snapshot, send, busy }: Props) {
  const { day, tasks, undoId } = snapshot
  const rows = rowsForDay(snapshot)
  const total = tasks.reduce((sum, task) => sum + task.seconds, 0)
  const list = useRef<HTMLDivElement>(null)
  const lastId = rows.at(-1)?.entry.id
  const [editing, setEditing] = useState<ClosedEntry | null>(null)
  const index = rows.findIndex(row => row.entry.id === editing?.id)
  const selected = rows[index]

  useLayoutEffect(() => {
    if (list.current) list.current.scrollTop = list.current.scrollHeight
  }, [lastId])

  function select(entry: Entry) {
    if (busy) return
    if (entry.end === null) void send({ type: 'pause', entryId: entry.id })
    else setEditing({ ...entry, end: entry.end })
  }

  return (
    <article id="journal" aria-label="Журнал дня">
      <div className="between">
        <div>
          <h2 className="date">Сегодня</h2>
          <p className="fine">{dateLabel(day.start)}</p>
        </div>
        <div id="clock" className="num"><Icon name="clock" />{clock(day.now)}</div>
      </div>
      <Timeline rows={rows} day={day} />
      <div className="between" id="sub">
        <h2>Интервалы</h2>
        <span className="fine" id="count">Записей за день · {rows.length} · <span className="num">{duration(total)}</span></span>
      </div>
      <div id="entries" ref={list}>
        {rows.map(({ entry, range, title, name, start, end }, i) => {
          const active = entry.end === null
          const gap = (rows[i + 1]?.start ?? day.now) - end
          const readOnly = !active && entry.start < day.start
          const description = readOnly ? title + ' · Начало в предыдущие сутки' : title
          return (
            <Fragment key={entry.id}>
              <button type="button" className={active ? 'entry current' : 'entry'}
                disabled={readOnly}
                title={readOnly ? description : title + (active ? ' · Пауза' : ' · Изменить конец')}
                aria-label={readOnly ? description : `${active ? 'Пауза' : 'Изменить'} · ${title}`}
                aria-disabled={busy} onClick={() => select(entry)}>
                <span className="num range">{range}</span>
                <span className="dot" style={{ backgroundColor: color(entry.taskId) }} />
                <span className="cut">{name}</span>
                <span className="num">{duration(end - start)}</span>
                {!readOnly && <Icon name={active ? 'pause' : 'edit'} />}
              </button>
              {gap > 0 && <div className="break">Перерыв · {gapLabel(gap)}</div>}
            </Fragment>
          )
        })}
      </div>
      <div className="between" id="bottom">
        <span id="hint">{undoId !== null ? 'Изменён конец интервала' : 'Выберите завершённый интервал, чтобы поправить его конец'}</span>
        {undoId !== null && (
          <button id="undo" type="button" disabled={busy} onClick={() => void send({ type: 'undo', editId: undoId })}>
            <Icon name="undo" />Отменить правку
          </button>
        )}
      </div>
      {editing && selected && (
        <Editor entry={editing} name={selected.name} day={day} total={total}
          nextStart={rows[index + 1]?.start} send={send} busy={busy} close={() => setEditing(null)} />
      )}
    </article>
  )
}
