// SPDX-License-Identifier: MPL-2.0

import type { Action, Task } from '../model'

export interface RemovalPreview {
  taskId: number
  count: number
  seconds: number
  days: { date: string; before: number; removed: number }[]
}

export function deletion(task: Task, preview: RemovalPreview, confirmed: boolean): Action | null {
  if (!task.archived || preview.taskId !== task.id ||
      preview.count !== task.entryCount || preview.seconds !== task.totalSeconds ||
      (preview.count > 0 && !confirmed)) return null

  // Another task may keep running during confirmation. Only the removed time must match.
  return {
    type: 'deleteTask',
    taskId: task.id,
    expectedCount: preview.count,
    expectedSeconds: preview.seconds,
    expectedDays: preview.days.map(({ date, removed }) => ({ date, removed })),
    confirmEntries: confirmed,
  }
}
