import { dateLabel } from './journalDates.ts'
import { duration, type Entry, type Snapshot, type Task } from './model.ts'
import type { JournalDay } from './useJournalHistory'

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
  const now = Math.min(day.end, day.now)
  return entries
    .filter(entry => entry.start < day.end && entry.start <= now &&
      (entry.end === null || entry.end > day.start))
    .sort((a, b) => a.start - b.start)
    .flatMap(entry => {
      const task = byId.get(entry.taskId)
      if (!task) return []
      const { name, color, archived } = task
      const start = Math.max(day.start, entry.start)
      const end = Math.min(entry.end ?? now, now)
      const from = clock(start)
      const to = entry.end === null ? 'сейчас' : end === day.end ? '24:00:00' : clock(end)
      return {
        entry, name, color, archived, start, end, from, to,
        range: `${from.slice(0, 5)} – ${to === 'сейчас' ? to : to.slice(0, 5)}`,
        title: `${name} · ${from} – ${to}`,
      }
    })
}

export function jiraKey(name: string): string | null {
  return name.match(/^[A-Z][A-Z0-9_]*-\d+(?=\s|$)/)?.[0] ?? null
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

export function jiraDuration(seconds: number): string | null {
  if (seconds < 60) return null
  const hours = Math.floor(seconds / 3600)
  const minutes = Math.floor(seconds / 60) % 60
  return [hours && `${hours}h`, minutes && `${minutes}m`].filter(Boolean).join(' ')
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
