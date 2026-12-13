// SPDX-License-Identifier: MPL-2.0

export function localDate(seconds: number) {
  const local = new Date(seconds * 1000)
  return [local.getFullYear().toString().padStart(4, '0'), String(local.getMonth() + 1).padStart(2, '0'),
    String(local.getDate()).padStart(2, '0')].join('-')
}
