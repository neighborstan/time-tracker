// SPDX-License-Identifier: MPL-2.0

export function jiraKey(name: string): string | null {
  return name.match(/^[A-Z][A-Z0-9_]*-\d+(?=\s|$)/)?.[0] ?? null
}

export function jiraDuration(seconds: number): string | null {
  if (seconds < 60) return null
  const hours = Math.floor(seconds / 3600)
  const minutes = Math.floor(seconds / 60) % 60
  return [hours && `${hours}h`, minutes && `${minutes}m`].filter(Boolean).join(' ')
}
