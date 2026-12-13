import { invoke } from '@tauri-apps/api/core'
import { useCallback, useEffect, useReducer, useState } from 'react'
import { daysBetween } from './journalDates'
import type { Snapshot } from './model'

export interface JournalDay extends Pick<Snapshot, 'day' | 'entries'> {
  seconds: number
}

type Read<T> = () => Promise<T>

function useHistoryRead<T>(read: Read<T> | null, revision: string) {
  const [attempt, retry] = useReducer(value => value + 1, 0)
  const [reply, setReply] = useState<{
    read: Read<T>
    revision: string
    attempt: number
    value: T | null
  }>()

  useEffect(() => {
    if (!read) return
    let current = true
    function finish(value: T | null) {
      if (current && read) setReply({ read, revision, attempt, value })
    }
    void read().then(finish, () => finish(null))
    return () => { current = false }
  }, [read, revision, attempt])

  // The new date renders before the previous effect is cleaned up.
  const value = reply?.read === read && reply.revision === revision && reply.attempt === attempt
    ? reply.value : undefined
  return { value, error: value === null, retry }
}

export function useJournalDay(date: string | null, revision: string) {
  const load = useCallback(() => invoke<JournalDay>('journal_day', { date }), [date])
  return useHistoryRead(date === null ? null : load, revision)
}

export function useJournalTotals(from: string, days: number, today: string, todaySeconds: number, revision: string) {
  const offset = daysBetween(from, today)
  const past = Math.max(0, Math.min(days, offset))
  const load = useCallback(() => invoke<number[]>('journal_totals', { from, days: past }), [from, past])
  const { value, error, retry } = useHistoryRead(past ? load : null, revision)
  const totals = past && !value ? null : Array.from({ length: days }, (_, i) =>
    i === offset ? todaySeconds : value?.[i] ?? 0)
  return { totals, error, retry }
}
