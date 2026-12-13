// SPDX-License-Identifier: MPL-2.0

export interface LocalTime {
  date: string
  time: string
  offset: number
}

const day = 86400

function offsetAt(seconds: number) {
  return -new Date(seconds * 1000).getTimezoneOffset()
}

function localIso(seconds: number) {
  return new Date(seconds * 1000).toISOString().slice(0, 19)
}

export function localTime(seconds: number): LocalTime {
  const offset = offsetAt(seconds)
  const [date, time] = localIso(seconds + offset * 60).split('T')
  return { date, time, offset }
}

export function offsetLabel(offset: number) {
  const minutes = Math.abs(offset)
  const hours = String(Math.floor(minutes / 60)).padStart(2, '0')
  const rest = minutes % 60
  return 'UTC' + (offset < 0 ? '−' : '+') + hours + (rest ? ':' + String(rest).padStart(2, '0') : '')
}

export function recoveryEnd(value: LocalTime, confirmed: number, returned: number) {
  const invalid = (error: string) => ({ end: null, options: [], error })
  if (!/^\d{4}-\d\d-\d\d$/.test(value.date)) return invalid('Укажите дату окончания.')
  if (!/^([01]\d|2[0-3]):[0-5]\d(:[0-5]\d)?$/.test(value.time)) {
    return invalid('Введите время в формате ЧЧ:ММ:СС.')
  }

  const iso = value.date + 'T' + (value.time.length === 5 ? value.time + ':00' : value.time)
  const wall = Date.parse(iso + 'Z') / 1000
  if (!Number.isFinite(wall) || localIso(wall) !== iso) return invalid('Такой даты нет.')

  // При переводе часов местное время может отсутствовать или соответствовать двум моментам.
  const offsets = new Set([offsetAt(wall - day), offsetAt(wall), offsetAt(wall + day)])
  const options = Array.from(offsets, offset => ({ offset, end: wall - offset * 60 }))
    .filter(option => offsetAt(option.end) === option.offset)
  if (!options.length) return invalid('Такого местного времени нет из-за перевода часов.')

  const allowed = options.filter(({ end }) => end >= confirmed && end <= returned)
  if (!allowed.length) return invalid('Выберите окончание в пределах пропуска.')
  const selected = allowed.find(option => option.offset === value.offset) ?? allowed[0]
  return { end: selected.end, options: options.length > 1 ? allowed : [], error: '' }
}
