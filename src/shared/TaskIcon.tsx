// SPDX-License-Identifier: MPL-2.0

const paths = {
  brand: 'M12 2a10 10 0 1 0 10 10M12 6v6l4 2M17 3l4 4M20.5 3.5l-3 3',
  pin: 'M7 3h10M8 3l1 7-3 3v2h12v-2l-3-3 1-7M12 15v7',
  pinned: 'M7 3h10l-1 7 3 3v2H5v-2l3-3-1-7ZM12 15v7',
  mini: 'M4 5h16v14H4z M9 5v14',
  restore: 'M4 5h16v14H4z M9 5v14 M12 12h5m-2-2 2 2-2 2',
  show: 'M3 4h18v16H3z M9 4v16M13 9h5m-5 4h5',
  hide: 'M3 4h18v16H3z M9 4v16 M17 9l-3 3 3 3',
  add: 'M12 5v14M5 12h14',
  close: 'M6 6l12 12M6 18L18 6',
  play: 'M6 4l13 8-13 8z',
  pause: 'M6 4h4v16H6z M14 4h4v16h-4z',
  check: 'M4 13l5 5L20 6',
  edit: 'M15 5l4 4M4 20l5-1L21 7a2 2 0 0 0 0-3l-1-1a2 2 0 0 0-3 0L5 15z',
  archive: 'M3 4h18v5H3z M5 9v11h14V9 M10 13h4',
  rotate: 'M3 4v6h6 M3.5 10a8.5 8.5 0 1 1 1 7',
  trash: 'M3 6h18 M9 6V3h6v3 M6 6l1 15h10l1-15 M10 10v7m4-7v7',
  manage: 'M3 6l2 2 4-5 M12 6h9 M3 16l2 2 4-5 M12 16h9',
  chevron: 'M6 9l6 6 6-6',
  shuffle: 'M3 6h2c5 0 9 12 14 12h2m-3-3 3 3-3 3 M3 18h2c2 0 3-1 5-4 M14 10c2-3 3-4 5-4h2m-3-3 3 3-3 3',
}

export function TaskIcon({ name }: { name: keyof typeof paths }) {
  return <svg viewBox="0 0 24 24" aria-hidden="true"><path d={paths[name]} /></svg>
}
