import { useLayoutEffect, useRef, useState } from 'react'
import { groupTasks, type JournalRow, type TaskGroup } from './journalReport'
import { color, duration } from './model'
import { DailyButton, JiraTime } from './ReportText'
import './taskReport.css'

const previewSize = 3

function countLabel(n: number, one: string, few: string, many: string) {
  const last = n % 10
  const teen = n % 100 >= 11 && n % 100 <= 14
  const word = teen ? many : last === 1 ? one : last >= 2 && last <= 4 ? few : many
  return n + ' ' + word
}

function intervals(n: number) {
  return countLabel(n, 'интервал', 'интервала', 'интервалов')
}

function Arrow({ back = false }: { back?: boolean }) {
  return (
    <svg aria-hidden="true" viewBox="0 0 24 24">
      <path d={back ? 'M20 12H4m7-7-7 7 7 7' : 'M4 12h16m-7-7 7 7-7 7'} />
    </svg>
  )
}

function TaskName({ group }: { group: TaskGroup }) {
  return (
    <>
      <span className="dot" style={{ backgroundColor: color(group.id) }} />
      <span className="report-name">
        {group.label && <span className="cut">{group.label}</span>}
        {group.key && <span className="report-key cut">{group.key}</span>}
      </span>
    </>
  )
}

function Total({ group }: { group: TaskGroup }) {
  return (
    <span className="report-total num">
      {group.active && <span className="dot" role="img" aria-label="В работе" title="В работе" />}
      {duration(group.seconds)}
    </span>
  )
}

function Periods({ group, preview = false }: { group: TaskGroup; preview?: boolean }) {
  const rows = preview ? group.rows.slice(0, previewSize) : group.rows
  return (
    <table className="report-periods num" aria-label={'Интервалы · ' + group.name}
      style={{ borderLeftColor: color(group.id) }}>
      <thead>
        <tr><th>Начало</th><th>Конец</th><th>Длительность</th></tr>
      </thead>
      <tbody>
        {rows.map(({ entry, from, to, start, end }) => (
          <tr className="report-period" key={entry.id}>
            <td>{from}</td><td>{to}</td><td>{duration(end - start)}</td>
          </tr>
        ))}
      </tbody>
    </table>
  )
}

interface Props {
  rows: JournalRow[]
  date: string
  today: boolean
  now: number
  expandedId: number | null
  expand: (id: number | null) => void
}

export function TaskReport({ rows, date, today, now, expandedId, expand }: Props) {
  const groups = groupTasks(rows)
  const [detail, setDetail] = useState(false)
  const current = detail ? groups.find(group => group.id === expandedId) : undefined
  const list = useRef<HTMLDivElement>(null)
  const opened = useRef<HTMLDivElement>(null)
  const more = useRef<HTMLButtonElement>(null)
  const back = useRef<HTMLButtonElement>(null)
  const position = useRef<number | null>(null)

  useLayoutEffect(() => {
    if (back.current) {
      back.current.focus({ preventScroll: true })
    } else if (position.current !== null && list.current) {
      list.current.scrollTop = position.current
      position.current = null
      more.current?.focus({ preventScroll: true })
    } else {
      opened.current?.scrollIntoView({ block: 'nearest' })
    }
  }, [expandedId, detail])

  function showAll() {
    position.current = list.current?.scrollTop ?? 0
    setDetail(true)
  }

  if (current) {
    const close = () => setDetail(false)
    return (
      <section className="task-report" aria-label={current.name} onKeyDown={event => {
        if (event.key === 'Escape' && !document.querySelector(':popover-open')) close()
      }}>
        <div className="report-row report-detail">
          <button type="button" className="report-heading" onClick={close} title={current.name}
            aria-label={'К задачам · ' + current.name}>
            <Arrow back /><TaskName group={current} /><Total group={current} />
          </button>
          <JiraTime group={current} date={date} />
        </div>
        <div className="report-scroll report-all" tabIndex={0} role="region" aria-label="Все интервалы">
          <Periods group={current} />
        </div>
        <div className="between report-footer">
          <button type="button" className="report-back" ref={back} onClick={close}>
            <Arrow back />К задачам
          </button>
          <span>{intervals(current.rows.length)} · {duration(current.seconds)}</span>
        </div>
      </section>
    )
  }

  return (
    <section className="task-report" aria-label="Сводка по задачам">
      <div className="report-row report-labels" aria-hidden="true">
        <span>Задача</span><span>Учтено</span><span>Для Jira</span>
      </div>
      <div className="report-scroll" ref={list}>
        {groups.map(group => {
          const selected = group.id === expandedId
          const count = group.rows.length
          return (
            <div className="report-group" key={group.id} ref={selected ? opened : null}>
              <div className="report-row">
                <button type="button" className="report-task" aria-expanded={selected} title={group.name}
                  onClick={() => expand(selected ? null : group.id)}>
                  <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M9 6l6 6-6 6" /></svg>
                  <TaskName group={group} />
                  <span className="report-size">{intervals(count)}</span>
                  <Total group={group} />
                </button>
                <JiraTime group={group} date={date} />
              </div>
              {selected && (
                <div className="report-preview">
                  <Periods group={group} preview />
                  {count > previewSize && (
                    <button className="report-more" type="button" ref={more} onClick={showAll}>
                      Все {intervals(count)} <Arrow />
                    </button>
                  )}
                </div>
              )}
            </div>
          )
        })}
      </div>
      <div className="between report-footer">
        <span>{countLabel(groups.length, 'задача', 'задачи', 'задач')} · {intervals(rows.length)}</span>
        <DailyButton date={date} groups={groups} today={today} now={now} />
      </div>
    </section>
  )
}
