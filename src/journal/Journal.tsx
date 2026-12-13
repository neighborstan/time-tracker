// SPDX-License-Identifier: MPL-2.0

import { Fragment, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { DayNavigation } from './DayNavigation'
import { ArchiveTag, TaskReport } from './report/TaskReport'
import { clock, localSeconds, rowsForDay, type JournalRow } from './report/journalReport'
import { dateLabel } from './journalDates'
import { localDate } from '../shared/dates'
import { useJournalDay } from './useJournalHistory'
import { duration, type Action, type Entry, type JournalDay, type Snapshot } from '../model'
import { color } from '../shared/taskColors'
import './journal.css'

interface Props {
  snapshot: Snapshot
  selectedDate: string | null
  selectDate: (date: string | null) => void
  byTask: boolean
  setByTask: (value: boolean) => void
  expanded: boolean
  toggleStrip: () => void
  send: (action: Action) => Promise<boolean>
  busy: boolean
}

const hour = 3600
const quarter = 15 * 60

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
  list: 'M8 6h13M8 12h13M8 18h13M3 6h.1M3 12h.1M3 18h.1',
  layers: 'M2 7l10-5 10 5-10 5zM2 12l10 5 10-5M2 17l10 5 10-5',
  lock: 'M7 10V7a5 5 0 0 1 10 0v3M5 10h14v11H5zM12 14v3',
  calendar: 'M4 5h16v16H4zM4 10h16M8 3v4M16 3v4M9 15h6',
  retry: 'M3 11a9 9 0 1 1 2 7M3 4v7h7',
  pause: 'M6 4h4v16H6z M14 4h4v16h-4z',
  edit: 'M15 5l4 4M4 20l5-1L21 7a2 2 0 0 0 0-3l-1-1a2 2 0 0 0-3 0L5 15z',
  close: 'M6 6l12 12M6 18L18 6',
  undo: 'M4 10a8.5 8.5 0 1 1 1 7M4 4v6h6',
}

function Icon({ name }: { name: keyof typeof paths }) {
  return <svg aria-hidden="true" viewBox="0 0 24 24"><path d={paths[name]} /></svg>
}

type ClosedEntry = Entry & { end: number }

interface TimelineProps {
  rows: JournalRow[]
  day: Snapshot['day']
  until: number
  highlight: number | null
}

function Timeline({ rows, day, until, highlight }: TimelineProps) {
  const first = rows[0]?.start ?? Math.min(day.end - 1, day.now)
  const from = Math.max(day.start, first - localSeconds(first) % hour)
  const hours = Math.max(1, Math.ceil((until - from) / hour))
  const to = Math.min(day.end, from + hours * hour)
  const percent = (seconds: number) => `${seconds * 100 / (to - from)}%`
  const step = Math.ceil(hours / 8)
  const ticks = Array.from({ length: hours }, (_, i) => from + i * hour)
    .filter((time, i) => i % step === 0 && (i === 0 || (to - time) / (to - from) >= 0.1))
  ticks.push(to)

  return (
    <>
      <div id="band" aria-hidden="true">
        {rows.map(({ entry, start, end, title, color: tone }) => (
          <span key={entry.id} title={title} style={{
            left: percent(start - from), width: percent(end - start),
            backgroundColor: color(tone, 'journal'),
            opacity: highlight === null || entry.taskId === highlight ? 1 : .35,
          }} />
        ))}
      </div>
      <div id="axis" aria-hidden="true">
        {ticks.map(time => (
          <span key={time} style={{ left: percent(time - from) }}>
            {time === day.end ? '24:00' : clock(time).slice(0, 5)}
          </span>
        ))}
      </div>
    </>
  )
}

function editRestriction(entry: Entry, day: Snapshot['day']) {
  if (entry.end === null) return
  if (entry.start < day.start) return 'Начало в предыдущие сутки'
  if (entry.end > day.now) return 'Конец записи позже текущего времени. Проверьте часы.'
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
  const error = editRestriction(entry, day) ?? endError(end, entry.start, day, nextStart)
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
          <h2 id="editTitle" className="cut">{name}</h2>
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

export function Journal({ snapshot, selectedDate, selectDate, expanded, toggleStrip, byTask, setByTask, send, busy }: Props) {
  const today = localDate(snapshot.day.now)
  const date = selectedDate && selectedDate < today ? selectedDate : today
  const past = date !== today
  const todaySeconds = snapshot.tasks.reduce((sum, task) => sum + task.seconds, 0)
  const zone = useMemo(() => Intl.DateTimeFormat().resolvedOptions().timeZone, [snapshot.entries])
  // Adding a task advances both counters. Only deletion invalidates past intervals.
  const removed = snapshot.nextTaskId - 1 - snapshot.tasks.length
  const revision = [zone, snapshot.day.start, snapshot.day.end, snapshot.recovery?.entryId, removed].join('/')
  const history = useJournalDay(past ? date : null, revision)
  const data = past ? history.value : { day: snapshot.day, entries: snapshot.entries, seconds: todaySeconds }

  useEffect(() => {
    if (selectedDate && selectedDate >= today) selectDate(null)
  }, [selectedDate, today, selectDate])

  return (
    <article id="journal" aria-label="Журнал дня">
      <DayNavigation date={date} today={today} expanded={expanded} revision={revision}
        clock={clock(snapshot.day.now)} todaySeconds={todaySeconds} onToggle={toggleStrip}
        onSelect={next => selectDate(next === today ? null : next)} />
      {data
        ? <DayEntries key={date} data={data} snapshot={snapshot} past={past} date={date}
            byTask={byTask} setByTask={setByTask} send={send} busy={busy} />
        : history.error
          ? <div className="journal-message" role="alert">
              Не удалось открыть журнал за {dateLabel(date)}
              <button type="button" onClick={history.retry}><Icon name="retry" />Повторить</button>
            </div>
          : <div className="journal-message" role="status">Загрузка…</div>}
    </article>
  )
}

interface DayProps extends Pick<Props, 'snapshot' | 'send' | 'busy' | 'byTask' | 'setByTask'> {
  data: JournalDay
  date: string
  past: boolean
}

function DayEntries({ data, snapshot, past, date, byTask, setByTask, send, busy }: DayProps) {
  const { day, seconds: total } = data
  const rows = rowsForDay(data, snapshot.tasks)
  const [selectedId, expand] = useState<number | null>(null)
  const expandedId = selectedId !== null && rows.some(row => row.entry.taskId === selectedId) ? selectedId : null

  if (!rows.length) {
    return (
      <>
        <div className="journal-message" role="status">
          <Icon name="calendar" />
          <strong>За этот день записей нет</strong>
          <span className="fine num">За {dateLabel(date)} · 00:00:00</span>
        </div>
        {past && <HistoryHint />}
      </>
    )
  }

  const lastEnd = rows[rows.length - 1].end
  return (
    <>
      <Timeline rows={rows} day={day} until={past ? lastEnd : Math.max(day.now, lastEnd)}
        highlight={byTask ? expandedId : null} />
      <div className="between" id="sub">
        <div className="journal-views" role="group" aria-label="Вид журнала">
          <button type="button" id="byTime" aria-pressed={!byTask} onClick={() => setByTask(false)}>
            <Icon name="list" />Интервалы
          </button>
          <button type="button" id="byTask" aria-pressed={byTask} onClick={() => setByTask(true)}>
            <Icon name="layers" />По задачам
          </button>
        </div>
        <span className="fine" id="count">
          {past ? 'За ' + dateLabel(date) : 'Сегодня'} <strong className="num">{duration(total)}</strong>
        </span>
      </div>
      {byTask
        ? <TaskReport key={snapshot.recovery?.entryId} rows={rows} date={date} today={!past} now={day.now}
            expandedId={expandedId} expand={expand} />
        : <Intervals rows={rows} day={day} total={total} past={past} undoId={snapshot.undoId}
            send={send} busy={busy} />}
    </>
  )
}

function HistoryHint() {
  return <div id="bottom" className="history-hint"><Icon name="lock" />Прошлые дни доступны только для просмотра</div>
}

interface IntervalsProps extends Pick<Props, 'send' | 'busy'> {
  rows: JournalRow[]
  day: Snapshot['day']
  total: number
  past: boolean
  undoId: number | null
}

function Intervals({ rows, day, total, past, undoId, send, busy }: IntervalsProps) {
  const list = useRef<HTMLDivElement>(null)
  const lastId = rows.at(-1)?.entry.id
  const [editing, setEditing] = useState<ClosedEntry | null>(null)
  const index = rows.findIndex(row => row.entry.id === editing?.id)
  const selected = rows[index]

  useLayoutEffect(() => {
    if (list.current && !past) list.current.scrollTop = list.current.scrollHeight
  }, [lastId, past])

  function select(entry: Entry) {
    if (busy || past) return
    if (entry.end === null) void send({ type: 'pause', entryId: entry.id })
    else setEditing({ ...entry, end: entry.end })
  }

  return (
    <>
      <div id="entries" ref={list}>
        {rows.map(({ entry, range, title, from, to, name, color: tone, archived, start, end }, i) => {
          const active = entry.end === null
          const restriction = editRestriction(entry, day)
          const gap = (rows[i + 1]?.start ?? (past ? end : day.now)) - end
          const fields = <>
            <span className="num range" title={`${from} – ${to}`}>{range}</span>
            <span className="dot" style={{ backgroundColor: color(tone, 'journal') }} />
            <span className="entry-name">
              <span className="cut">{name}</span>
              {archived && <ArchiveTag />}
            </span>
            <span className="num">{duration(end - start)}</span>
          </>
          return (
            <Fragment key={entry.id}>
              {past || restriction
                ? <div className="entry readonly" title={past ? undefined : restriction}>
                    {fields}
                  </div>
                : <button type="button" className={active ? 'entry current' : 'entry'}
                    title={active ? 'Пауза' : 'Изменить конец'}
                    aria-label={`${active ? 'Пауза' : 'Изменить'} · ${title}${archived ? ' · В архиве' : ''}`}
                    aria-disabled={busy} onClick={() => select(entry)}>
                    {fields}
                    <Icon name={active ? 'pause' : 'edit'} />
                  </button>}
              {gap > 0 && <div className="break">Перерыв · {gapLabel(gap)}</div>}
            </Fragment>
          )
        })}
      </div>
      {past ? <HistoryHint /> : (
        <div className="between" id="bottom">
          <span id="hint">{undoId !== null ? 'Изменён конец интервала' : 'Выберите завершённый интервал, чтобы поправить его конец'}</span>
          {undoId !== null && (
            <button id="undo" type="button" disabled={busy} onClick={() => void send({ type: 'undo', editId: undoId })}>
              <Icon name="undo" />Отменить правку
            </button>
          )}
        </div>
      )}
      {editing && selected && !past && (
        <Editor entry={editing} name={selected.name} day={day} total={total}
          nextStart={rows[index + 1]?.start} send={send} busy={busy} close={() => setEditing(null)} />
      )}
    </>
  )
}
