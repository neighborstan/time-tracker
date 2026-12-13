// SPDX-License-Identifier: MPL-2.0

const stripKey = 'journal.stripExpanded'

type Profile = Pick<Window, 'localStorage'>

export function readStripExpanded(profile: Profile = window): boolean {
  try {
    return profile.localStorage.getItem(stripKey) !== 'false'
  } catch {
    return true
  }
}

export function saveStripExpanded(expanded: boolean, profile: Profile = window) {
  try {
    profile.localStorage.setItem(stripKey, String(expanded))
  } catch {
    // The current window can still switch views if profile storage is unavailable.
  }
}
