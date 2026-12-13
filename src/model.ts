// SPDX-License-Identifier: MPL-2.0

export type Mode = 'rail' | 'panel' | 'day'

export interface Entry {
  id: number
  taskId: number
  start: number
  end: number | null
}

export interface Recovery {
  entryId: number
  taskId: number
  start: number
  confirmed: number
  returned: number
  reason: 'sleep' | 'crash'
}

export interface Task {
  id: number
  name: string
  seconds: number
  color: number
  archived: boolean
  entryCount: number
  totalSeconds: number
}

export interface Snapshot {
  day: { start: number; now: number; end: number }
  tasks: Task[]
  nextTaskId: number
  entries: Entry[]
  undoId: number | null
  recovery: Recovery | null
}

export interface JournalDay extends Pick<Snapshot, 'day' | 'entries'> {
  seconds: number
}

export type Action =
  | { type: 'add'; name: string; start: boolean; color: number }
  | { type: 'updateTask'; taskId: number; name: string; color: number }
  | { type: 'archiveTask'; taskId: number; entryId: number | null }
  | { type: 'restoreTask'; taskId: number }
  | {
    type: 'deleteTask'
    taskId: number
    expectedCount: number
    expectedSeconds: number
    expectedDays: { date: string; removed: number }[]
    confirmEntries: boolean
  }
  | { type: 'start'; taskId: number }
  | { type: 'pause'; entryId: number }
  | { type: 'edit'; entryId: number; expectedEnd: number; end: number }
  | { type: 'undo'; editId: number }
  | { type: 'resolveRecovery'; entryId: number; end: number }

export function initials(name: string) {
  const words = name.trim().toUpperCase().split(/\s+/)
  if (words.length >= 3) return words.slice(0, 3).map(word => Array.from(word)[0]).join('')
  const [first = '', second = ''] = words
  return Array.from(first).slice(0, second ? 2 : 3).join('') + (Array.from(second)[0] ?? '')
}

export function countLabel(n: number, one: string, few: string, many: string) {
  const last = n % 10
  const teen = n % 100 >= 11 && n % 100 <= 14
  const word = teen ? many : last === 1 ? one : last >= 2 && last <= 4 ? few : many
  return n + ' ' + word
}

export function recordCount(count: number) {
  return countLabel(count, 'запись', 'записи', 'записей')
}

export function duration(seconds: number) {
  return [Math.floor(seconds / 3600), Math.floor(seconds / 60) % 60, seconds % 60]
    .map(value => value.toString().padStart(2, '0')).join(':')
}

// Always project from the confirmed snapshot. A delayed tick must not lose time.
export function project(snapshot: Snapshot, now: number): Snapshot | null {
  const { day, tasks, entries } = snapshot
  if (now < day.now || now >= day.end) return null
  if (now === day.now) return snapshot

  const active = entries.find(entry => entry.end === null)
  return {
    ...snapshot,
    day: { ...day, now },
    tasks: active ? tasks.map(task => task.id === active.taskId
      ? { ...task, seconds: task.seconds + (now - day.now) }
      : task) : tasks,
  }
}
