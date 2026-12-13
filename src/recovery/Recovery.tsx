// SPDX-License-Identifier: MPL-2.0

import { useLayoutEffect, useRef, useState } from 'react'
import type { Recovery } from '../model'
import { duration } from '../model'
import type { LocalTime } from './recoveryTime'
import { localTime, offsetLabel, recoveryEnd } from './recoveryTime'
import './recovery.css'

interface Props {
  recovery: Recovery
  taskName: string
  save: (end: number) => Promise<void>
}

function gapLabel(seconds: number) {
  if (seconds % 60 !== 0 || seconds >= 3600) return duration(seconds)
  return `${seconds / 60} мин`
}

export function RecoveryDialog({ recovery, taskName, save }: Props) {
  const { start, confirmed, returned, reason } = recovery
  const dialog = useRef<HTMLDialogElement>(null)
  const [draft, setDraft] = useState<{ value: LocalTime; instant: number | null }>(
    () => ({ value: localTime(confirmed), instant: confirmed }),
  )
  const [failed, setFailed] = useState(false)
  const [busy, setBusy] = useState(false)
  const first = localTime(start)
  const lower = localTime(confirmed)
  const upper = localTime(returned)
  // При смене системной зоны сохраняем выбранный момент, а не показание часов.
  const converted = draft.instant === null ? null : localTime(draft.instant)
  const value = converted && converted.offset !== draft.value.offset ? converted : draft.value
  const { end, options, error } = recoveryEnd(value, confirmed, returned)
  const changed = end !== confirmed

  useLayoutEffect(() => {
    if (!dialog.current?.open) dialog.current?.showModal()
  }, [])

  function stamp({ date, time, offset }: LocalTime) {
    const clock = time.endsWith(':00') ? time.slice(0, 5) : time
    const zone = first.offset !== upper.offset || lower.offset !== upper.offset
      ? ' ' + offsetLabel(offset) : ''
    if (first.date === upper.date) return clock + zone
    const calendar = new Date(date + 'T00:00:00Z').toLocaleDateString('ru-RU', {
      timeZone: 'UTC', day: 'numeric', month: 'short',
      year: first.date.slice(0, 4) === upper.date.slice(0, 4) ? undefined : 'numeric',
    })
    return calendar + ' ' + clock + zone
  }

  function change(next: LocalTime) {
    setFailed(false)
    const { end } = recoveryEnd(next, confirmed, returned)
    const value = end === null ? next : { ...next, offset: localTime(end).offset }
    setDraft({ value, instant: end })
  }

  async function submit() {
    if (busy || end === null) return
    setBusy(true)
    try {
      await save(end)
    } catch {
      setFailed(true)
    } finally {
      setBusy(false)
    }
  }

  return (
    <dialog id="recovery" ref={dialog} aria-labelledby="recoveryTitle" aria-describedby="recoveryInfo"
      onCancel={event => event.preventDefault()}>
      <form noValidate onSubmit={event => {
        event.preventDefault()
        void submit()
      }}>
        <div className="source">
          <svg viewBox="0 0 24 24" aria-hidden="true">
            <path d={reason === 'sleep'
              ? 'M20 14A9 9 0 0 1 10 3a9 9 0 1 0 10 11Z'
              : 'M3 12a9 9 0 1 0 3-6L3 9m0-5v5h5m4-2v5l3 2'} />
          </svg>
          {reason === 'sleep' ? 'После сна' : 'После сбоя'} · Таймер на паузе
        </div>
        <h2 id="recoveryTitle">Когда вы закончили работу?</h2>
        <p id="recoveryInfo">
          «{taskName}» · Начало в {stamp(first)}<br />
          С {stamp(lower)} до {stamp(upper)} не учтено {gapLabel(returned - confirmed)}.
        </p>
        <div className="between">
          <label htmlFor="recoveryEnd">Окончание</label>
          {changed && <button id="recoveryReset" type="button" disabled={busy}
            onClick={() => change(lower)}>Сбросить время</button>}
        </div>
        <div className="adjust">
          {lower.date !== upper.date && (
            <input id="recoveryDate" type="date" aria-label="Дата окончания" disabled={busy}
              min={lower.date} max={upper.date} value={value.date} aria-invalid={Boolean(error)}
              onChange={event => change({ ...value, date: event.target.value })} />
          )}
          <input id="recoveryEnd" type="text" maxLength={8} spellCheck={false} autoComplete="off"
            placeholder="ЧЧ:ММ:СС" value={value.time} disabled={busy} aria-invalid={Boolean(error)}
            aria-describedby="recoveryInfo recoveryError"
            onFocus={event => event.target.select()}
            onChange={event => change({ ...value, time: event.target.value })} />
          <button type="button" id="recoveryAll" disabled={busy}
            onClick={() => change(upper)}>Учесть всё</button>
          {options.length > 0 && (
            <select aria-label="Смещение времени окончания" disabled={busy || options.length === 1}
              value={end ?? ''} onChange={event => change(localTime(Number(event.target.value)))}>
              {options.map(option => (
                <option key={option.end} value={option.end}>{offsetLabel(option.offset)}</option>
              ))}
            </select>
          )}
        </div>
        {end !== null && (
          <output id="recoveryPreview" aria-live="polite">
            {changed ? 'Длительность после правки' : 'Длительность записи'}
            <strong>{duration(confirmed - start)}{changed && ` → ${duration(end - start)}`}</strong>
          </output>
        )}
        <p id="recoveryError" role="alert" hidden={!error && !failed}>
          {error || (failed && 'Не удалось подтвердить сохранение.')}
        </p>
        <button id="recoverySave" type="submit" disabled={busy || end === null}>
          {failed ? 'Повторить' : 'Сохранить'}
        </button>
      </form>
    </dialog>
  )
}
