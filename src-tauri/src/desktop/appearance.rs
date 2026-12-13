// SPDX-License-Identifier: MPL-2.0

use serde::Serialize;
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::Mutex,
};

const PIN: &str = "window-topmost";
const OPACITY: &str = "window-opacity";
const UNAVAILABLE: &str = "Настройки окна недоступны.";

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Preferences {
    pinned: bool,
    opacity: u8,
    opacity_revision: u32,
    supported: bool,
    pin_error: bool,
}

pub(super) struct Appearance {
    root: PathBuf,
    preferences: Mutex<Preferences>,
}

fn read<T: std::str::FromStr>(path: &Path) -> Option<T> {
    // A damaged preference should never require reading a large file on startup.
    let mut text = String::new();
    fs::File::open(path)
        .ok()?
        .take(16)
        .read_to_string(&mut text)
        .ok()?;
    if text.len() == 16 {
        return None;
    }
    text.trim().parse().ok()
}

fn save(path: &Path, value: impl ToString) -> bool {
    // A single session owns the profile. A failed replacement leaves the old value intact.
    let temporary = path.with_extension("tmp");
    if fs::write(&temporary, value.to_string()).is_err() {
        return false;
    }
    if fs::rename(&temporary, path).is_err() {
        let _ = fs::remove_file(temporary);
        return false;
    }
    true
}

fn valid_opacity(value: u8) -> bool {
    (60..=100).contains(&value) && value.is_multiple_of(5)
}

impl Appearance {
    pub(super) fn load(
        root: PathBuf,
        supported: bool,
        apply_pin: impl FnOnce(bool) -> Option<bool>,
    ) -> Self {
        let mut settings = Preferences {
            pinned: false,
            opacity: 100,
            opacity_revision: 0,
            supported,
            pin_error: false,
        };
        if supported {
            let desired = read(&root.join(PIN)).unwrap_or(false);
            let actual = apply_pin(desired);
            settings.pinned = actual.unwrap_or(false);
            settings.pin_error = actual != Some(desired);
            settings.opacity = read(&root.join(OPACITY))
                .filter(|&value| valid_opacity(value))
                .unwrap_or(100);
        }
        Self {
            root,
            preferences: Mutex::new(settings),
        }
    }

    pub(super) fn current(&self, actual: Option<bool>) -> Result<Preferences, &'static str> {
        let mut settings = *self.preferences.lock().map_err(|_| UNAVAILABLE)?;
        if settings.supported {
            settings.pinned = actual.unwrap_or(settings.pinned);
            settings.pin_error |= actual.is_none();
        }
        Ok(settings)
    }

    pub(super) fn set_pinned(
        &self,
        pinned: bool,
        apply_pin: impl FnOnce(bool) -> Option<bool>,
    ) -> Result<bool, &'static str> {
        let mut settings = self.preferences.lock().map_err(|_| UNAVAILABLE)?;
        if !settings.supported {
            return Err(UNAVAILABLE);
        }
        let actual = apply_pin(pinned);
        settings.pinned = actual.unwrap_or(settings.pinned);
        settings.pin_error = actual != Some(pinned);
        if settings.pin_error {
            return Err("Не удалось изменить закрепление окна.");
        }
        Ok(save(&self.root.join(PIN), pinned))
    }

    pub(super) fn set_opacity(&self, opacity: u8, revision: u32) -> Result<bool, &'static str> {
        if !valid_opacity(opacity) {
            return Err("Укажите непрозрачность от 60 до 100% с шагом 5%.");
        }
        let mut settings = self.preferences.lock().map_err(|_| UNAVAILABLE)?;
        if !settings.supported {
            return Err(UNAVAILABLE);
        }
        // IPC requests from one drag can arrive out of order.
        if revision <= settings.opacity_revision {
            return Ok(false);
        }
        settings.opacity_revision = revision;
        settings.opacity = opacity;
        Ok(save(&self.root.join(OPACITY), opacity))
    }
}

#[cfg(test)]
mod tests;
