// SPDX-License-Identifier: MPL-2.0

import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import type { KeyboardEvent } from 'react'
import {
  dateLabel, daysBetween, fullDate, keyboardDate, monthLabel, monthStart,
  periodStart, shiftDate, shortDays, weekday, weekdays,
} from './journalDates'
import { duration } from '../model'
import { useJournalTotals } from './useJournalHistory'
import './dayNavigation.css'

interface Dates {
  date: string
  today: string
  todaySeconds: number
  revision: string
  onSelect: (date: string) => void
}

interface Props extends Dates {
  expanded: boolean
  onToggle: () => void
  clock: string
}

const paths = {
  calendar: 'M6 4h12a3 3 0 0 1 3 3v11a3 3 0 0 1-3 3H6a3 3 0 0 1-3-3V7a3 3 0 0 1 3-3M8 2v4m8-4v4M3 10h18M8 14h.1M12 14h.1M16 14h.1M8 17h.1M12 17h.1',
  today: 'M10 21H6a3 3 0 0 1-3-3V7a3 3 0 0 1 3-3h12a3 3 0 0 1 3 3v4M8 2v4m8-4v4M3 10h18M14 17l4-4 4 4m-4-4v9',
  clock: 'M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0M12 6v6l4 2',
  left: 'M15 6l-6 6 6 6',
  right: 'M9 6l6 6-6 6',
  up: 'M6 15l6-6 6 6',
}

function Icon({ name }: { name: keyof typeof paths }) {
  return <svg aria-hidden="true" viewBox="0 0 24 24"><path d={paths[name]} /></svg>
}

function Arrow({ label, next = false, disabled, onClick }: {
  label: string
  next?: boolean
  disabled?: boolean
  onClick: () => void
}) {
  return (
    <button type="button" aria-label={label} title={label} disabled={disabled} onClick={onClick}>
      <Icon name={next ? 'right' : 'left'} />
    </button>
  )
}

function Strip({ date, today, todaySeconds, revision, onSelect }: Dates) {
  const start = periodStart(date, today)
  const { totals, error, retry } = useJournalTotals(start, 7, today, todaySeconds, revision)
  const selected = useRef<HTMLButtonElement>(null)
  const focusAfterMove = useRef(false)

  useLayoutEffect(() => {
    if (focusAfterMove.current) selected.current?.focus({ preventScroll: true })
    focusAfterMove.current = false
  }, [date])

  function navigate(event: KeyboardEvent, day: string) {
    const target = keyboardDate(day, today, event.key, 'strip')
    if (!target) return
    event.preventDefault()
    if (target === date) {
      selected.current?.focus({ preventScroll: true })
      return
    }
    focusAfterMove.current = true
    onSelect(target)
  }

  return (
    <>
      <div className="day-strip" role="group" aria-label="Семь дней">
        <Arrow label="Предыдущие семь дней" onClick={() => onSelect(shiftDate(date, -7))} />
        <div className="day-grid" aria-busy={!totals && !error}>
          {Array.from({ length: 7 }, (_, i) => {
            const day = shiftDate(start, i)
            const total = day === today ? todaySeconds : totals?.[i]
            const text = total === undefined ? (error ? '?' : '…') : total ? duration(total).slice(0, 5) : '—'
            const detail = total === undefined ? '' : total ? duration(total) : 'Нет записей'
            return (
              <button type="button" key={day} ref={day === date ? selected : undefined}
                data-date={day} aria-pressed={day === date} aria-current={day === today ? 'date' : undefined}
                aria-label={[fullDate(day), detail].filter(Boolean).join(' · ')}
                onClick={() => onSelect(day)} onKeyDown={event => navigate(event, day)}>
                <span>{shortDays[weekday(day)]} {Number(day.slice(-2))}</span>
                <span className={total ? 'num' : undefined}>{text}</span>
              </button>
            )
          })}
        </div>
        <Arrow label="Следующие семь дней" next disabled={shiftDate(date, 7) > today}
          onClick={() => onSelect(shiftDate(date, 7))} />
      </div>
      {error && <div className="day-retry" role="alert">
        Итоги не загружены <button type="button" onClick={retry}>Повторить</button>
      </div>}
    </>
  )
}

function Calendar({ date, today, todaySeconds, revision, onSelect }: Dates) {
  const [cursor, setCursor] = useState(date)
  const focus = useRef<HTMLButtonElement>(null)
  const start = monthStart(cursor)
  const next = monthStart(start, 1)
  const days = daysBetween(start, next)
  const { totals, error, retry } = useJournalTotals(start, days, today, todaySeconds, revision)

  useLayoutEffect(() => {
    focus.current?.focus({ preventScroll: true })
  }, [cursor])

  function navigate(event: KeyboardEvent, day: string) {
    const target = keyboardDate(day, today, event.key, 'calendar')
    if (!target) return
    event.preventDefault()
    setCursor(target)
  }

  return (
    <section className="day-calendar" role="dialog" aria-label="Календарь журнала">
      <div className="between">
        <Arrow label="Предыдущий месяц" onClick={() => setCursor(monthStart(start, -1))} />
        <strong aria-live="polite">{monthLabel(start)}</strong>
        <Arrow label="Следующий месяц" next disabled={next > today} onClick={() => setCursor(next)} />
      </div>
      <div className="day-grid weekdays" aria-hidden="true">
        {shortDays.map(day => <span key={day}>{day}</span>)}
      </div>
      <div className="day-grid" aria-busy={!totals && !error}>
        {Array.from({ length: days }, (_, i) => {
          const day = shiftDate(start, i)
          const total = day === today ? todaySeconds : totals?.[i]
          const hasEntries = Boolean(total && day <= today)
          return (
            <button type="button" key={day} style={i === 0 ? { gridColumnStart: weekday(start) + 1 } : undefined}
              data-date={day} disabled={day > today} ref={cursor === day ? focus : undefined}
              tabIndex={cursor === day ? 0 : -1} aria-pressed={day === date}
              aria-current={day === today ? 'date' : undefined}
              aria-label={fullDate(day) + (hasEntries ? ', есть записи' : '')}
              className={hasEntries ? 'has-entries' : undefined}
              onClick={() => onSelect(day)} onKeyDown={event => navigate(event, day)}>
              {i + 1}
            </button>
          )
        })}
      </div>
      <div className="between calendar-legend">
        {error ? <button type="button" onClick={retry}>Повторить загрузку</button>
          : <span className="has-entries">Есть записи</span>}
        <button type="button" onClick={() => onSelect(today)}>Сегодня</button>
      </div>
    </section>
  )
}

function DatePicker(props: Dates) {
  const { date, today, onSelect } = props
  const [open, setOpen] = useState(false)
  const picker = useRef<HTMLDivElement>(null)
  const trigger = useRef<HTMLButtonElement>(null)
  const relative = date === today ? 'Сегодня' : date === shiftDate(today, -1) ? 'Вчера' : ''
  const subtitle = relative ? fullDate(date) : weekdays[weekday(date)] + ' · ' + date.slice(0, 4)

  useEffect(() => {
    if (!open) return
    function outside(event: Event) {
      if (event.target instanceof Node && !picker.current?.contains(event.target)) setOpen(false)
    }
    document.addEventListener('pointerdown', outside)
    document.addEventListener('focusin', outside)
    return () => {
      document.removeEventListener('pointerdown', outside)
      document.removeEventListener('focusin', outside)
    }
  }, [open])

  function close() {
    setOpen(false)
    trigger.current?.focus({ preventScroll: true })
  }

  return (
    <div ref={picker} className="day-picker" onKeyDown={event => {
      if (open && event.key === 'Escape') close()
    }}>
      <button type="button" ref={trigger} className="day-title" onClick={() => setOpen(!open)}
        aria-haspopup="dialog" aria-expanded={open} aria-label={'Выбрать дату. ' + fullDate(date)}>
        <span>{relative || dateLabel(date)} <Icon name="calendar" /></span>
        <span className="long-date">{subtitle}</span>
        <span className="short-date">{shortDays[weekday(date)]}{relative ? ', ' + dateLabel(date) : ' · ' + date.slice(0, 4)}</span>
      </button>
      {open && <Calendar {...props} onSelect={day => {
        close()
        onSelect(day)
      }} />}
    </div>
  )
}

export function DayNavigation({ expanded, onToggle, clock, ...dates }: Props) {
  const { date, today, onSelect } = dates
  return (
    <nav className="day-navigation" aria-label="Даты журнала">
      <div className="day-header">
        <DatePicker {...dates} />
        {!expanded && <div className="day-arrows">
          <Arrow label="Предыдущий день" onClick={() => onSelect(shiftDate(date, -1))} />
          <Arrow label="Следующий день" next disabled={date === today} onClick={() => onSelect(shiftDate(date, 1))} />
        </div>}
        {date === today
          ? <div id="clock" className="num"><Icon name="clock" />{clock}</div>
          : <button type="button" className="day-return" aria-label="Вернуться к сегодняшнему дню"
              onClick={() => onSelect(today)}><Icon name="today" /><span>Сегодня</span></button>}
        <button type="button" className="day-toggle" aria-expanded={expanded} onClick={onToggle}
          aria-label={(expanded ? 'Свернуть' : 'Развернуть') + ' полосу «7 дней»'}>
          7 дней <Icon name="up" />
        </button>
      </div>
      {expanded && <Strip {...dates} />}
    </nav>
  )
}
