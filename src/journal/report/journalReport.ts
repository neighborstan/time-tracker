// SPDX-License-Identifier: MPL-2.0

import { dateLabel } from '../journalDates.ts'
import { duration, type Entry, type JournalDay, type Snapshot, type Task } from '../../model.ts'
import { jiraKey } from '../../shared/jira.ts'

export interface JournalRow extends Pick<Task, 'name' | 'color' | 'archived'> {
  entry: Entry
  start: number
  end: number
  from: string
  to: string
  range: string
  title: string
}

export interface TaskGroup extends Pick<Task, 'id' | 'name' | 'color' | 'archived'> {
  key: string | null
  label: string
  seconds: number
  active: boolean
  rows: JournalRow[]
}

export function localSeconds(timestamp: number) {
  const date = new Date(timestamp * 1000)
  return date.getHours() * 3600 + date.getMinutes() * 60 + date.getSeconds()
}

export function clock(timestamp: number) {
  return duration(localSeconds(timestamp))
}

export function rowsForDay({ day, entries }: JournalDay, tasks: Snapshot['tasks']): JournalRow[] {
  const byId = new Map(tasks.map(task => [task.id, task]))
  // A clock rollback can put a saved interval ahead of now. Only an open timer follows the clock.
  return entries
    .filter(entry => entry.start < day.end && (entry.end === null
      ? entry.start <= day.now
      : entry.end > day.start && entry.end > entry.start))
    .sort((a, b) => a.start - b.start)
    .flatMap(entry => {
      const task = byId.get(entry.taskId)
      if (!task) return []
      const { name, color, archived } = task
      const start = Math.max(day.start, entry.start)
      const end = Math.min(entry.end ?? day.now, day.end)
      const from = clock(start)
      const to = entry.end === null ? 'сейчас' : end === day.end ? '24:00:00' : clock(end)
      return {
        entry, name, color, archived, start, end, from, to,
        range: `${from.slice(0, 5)} – ${to === 'сейчас' ? to : to.slice(0, 5)}`,
        title: `${name} · ${from} – ${to}`,
      }
    })
}

export function groupTasks(rows: JournalRow[]): TaskGroup[] {
  const groups = new Map<number, TaskGroup>()
  for (const row of rows) {
    const id = row.entry.taskId
    let group = groups.get(id)
    if (!group) {
      const { name, color, archived } = row
      const key = jiraKey(name)
      const label = key ? name.slice(key.length).trimStart() : name
      group = { id, name, color, archived, key, label, seconds: 0, active: false, rows: [] }
      groups.set(id, group)
    }
    group.rows.push(row)
    group.seconds += row.end - row.start
    group.active ||= row.entry.end === null
  }
  return [...groups.values()].sort((a, b) => b.seconds - a.seconds || a.rows[0].start - b.rows[0].start)
}

export function dailyText(date: string, groups: TaskGroup[], withTime: boolean) {
  const total = groups.reduce((sum, group) => sum + group.seconds, 0)
  const header = dateLabel(date) + (withTime ? ` · ${duration(total)}` : '')
  const lines = groups.map(({ key, label, name, seconds, active }) => {
    const title = key && label ? `${key}  ${label}` : name
    const time = withTime ? ` — ${duration(seconds)}` : ''
    return `• ${title}${time}${active ? ' (в работе)' : ''}`
  })
  return [header, ...lines].join('\n')
}
