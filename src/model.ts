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

export interface Snapshot {
  day: { start: number; now: number; end: number }
  tasks: { id: number; name: string; seconds: number }[]
  entries: Entry[]
  undoId: number | null
  recovery: Recovery | null
}

export type Action =
  | { type: 'add'; name: string; start: boolean }
  | { type: 'start'; taskId: number }
  | { type: 'pause'; entryId: number }
  | { type: 'edit'; entryId: number; expectedEnd: number; end: number }
  | { type: 'undo'; editId: number }
  | { type: 'resolveRecovery'; entryId: number; end: number }

const colors = [
  { panel: '#b8a4fc', journal: '#8876d6' },
  { panel: '#87dbb2', journal: '#279779' },
  { panel: '#8abdf6', journal: '#4085d7' },
  { panel: '#e4a5e7', journal: '#b556b0' },
  { panel: '#ef9fbb', journal: '#db5686' },
  { panel: '#7bd6e4', journal: '#1692a7' },
]

export function color(id: number, surface: 'journal' | 'panel' = 'journal') {
  return colors[(id - 1) % colors.length][surface]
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
