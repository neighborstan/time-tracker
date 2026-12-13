const dayMs = 86_400_000
const label = new Intl.DateTimeFormat('ru-RU', { timeZone: 'UTC', day: 'numeric', month: 'long' })
const month = new Intl.DateTimeFormat('ru-RU', { timeZone: 'UTC', month: 'long' })

export const weekdays = ['Понедельник', 'Вторник', 'Среда', 'Четверг', 'Пятница', 'Суббота', 'Воскресенье']
export const shortDays = ['Пн', 'Вт', 'Ср', 'Чт', 'Пт', 'Сб', 'Вс']

export function localDate(seconds: number) {
  const local = new Date(seconds * 1000)
  return [local.getFullYear().toString().padStart(4, '0'), String(local.getMonth() + 1).padStart(2, '0'),
    String(local.getDate()).padStart(2, '0')].join('-')
}

// ISO date-only strings give UTC calendar coordinates, independent of local clock changes.
export function daysBetween(from: string, to: string) {
  return (Date.parse(to) - Date.parse(from)) / dayMs
}

export function shiftDate(date: string, days: number) {
  return new Date(Date.parse(date) + days * dayMs).toISOString().slice(0, 10)
}

export function periodStart(date: string, today: string) {
  return shiftDate(today, -6 - 7 * Math.floor(daysBetween(date, today) / 7))
}

export function keyboardDate(date: string, today: string, key: string, view: 'strip' | 'calendar') {
  switch (key) {
    case 'ArrowLeft': return shiftDate(date, -1)
    case 'ArrowRight': return date < today ? shiftDate(date, 1) : date
    case 'ArrowUp': return view === 'calendar' ? shiftDate(date, -7) : null
    case 'ArrowDown':
      if (view !== 'calendar') return null
      return daysBetween(date, today) >= 7 ? shiftDate(date, 7) : date
    case 'Home': return view === 'strip' ? periodStart(date, today) : null
    case 'End': return view === 'strip' ? shiftDate(periodStart(date, today), 6) : null
    default: return null
  }
}

export function monthStart(date: string, offset = 0) {
  const first = new Date(date)
  first.setUTCMonth(first.getUTCMonth() + offset, 1)
  return first.toISOString().slice(0, 10)
}

export function weekday(date: string) {
  return (new Date(date).getUTCDay() + 6) % 7
}

export function dateLabel(date: string) {
  return label.format(Date.parse(date))
}

export function monthLabel(date: string) {
  const name = month.format(Date.parse(date))
  return name[0].toUpperCase() + name.slice(1) + ' ' + date.slice(0, 4)
}

export function fullDate(date: string) {
  return weekdays[weekday(date)] + ', ' + dateLabel(date) + ' ' + date.slice(0, 4)
}
