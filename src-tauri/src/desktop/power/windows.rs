// SPDX-License-Identifier: MPL-2.0

use super::{broadcast, Signal};
use std::cell::RefCell;
use tauri::{AppHandle, Manager, WebviewWindow};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    System::{
        Power::{RegisterSuspendResumeNotification, UnregisterSuspendResumeNotification},
        WindowsProgramming::{QueryInterruptTime, QueryUnbiasedInterruptTime},
    },
    UI::{
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::{
            DEVICE_NOTIFY_WINDOW_HANDLE, PBT_APMRESUMEAUTOMATIC, PBT_APMRESUMESUSPEND,
            PBT_APMSUSPEND, WM_NCDESTROY, WM_POWERBROADCAST,
        },
    },
};

// One main window. The subclass and its owner live on its UI thread.
thread_local! {
    static OWNER: RefCell<Option<AppHandle>> = const { RefCell::new(None) };
}

pub(in crate::desktop) fn install(window: &WebviewWindow) -> Result<(), String> {
    let error = "Не удалось подключить уведомления о сне компьютера.";
    let hwnd = window.hwnd().map_err(|_| error)?.0;
    // SAFETY: setup runs on the window thread. The notification handle is released
    // here on failure, or exactly once on WM_NCDESTROY.
    unsafe {
        let handle = RegisterSuspendResumeNotification(hwnd, DEVICE_NOTIFY_WINDOW_HANDLE);
        if handle == 0 {
            return Err(error.into());
        }
        if SetWindowSubclass(hwnd, Some(on_message), handle as usize, 0) == 0 {
            UnregisterSuspendResumeNotification(handle);
            return Err(error.into());
        }
    }
    OWNER.set(Some(window.app_handle().clone()));
    Ok(())
}

unsafe extern "system" fn on_message(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    if msg == WM_POWERBROADCAST {
        let signal = match wparam as u32 {
            PBT_APMSUSPEND => Some(Signal::Suspend),
            PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND => Some(Signal::Resume),
            _ => None,
        };
        if let Some(signal) = signal {
            let _ = std::panic::catch_unwind(|| {
                if let Some(app) = OWNER.with_borrow(Clone::clone) {
                    broadcast(&app, signal);
                }
            });
        }
    }
    // SAFETY: Windows supplies the callback arguments. Only the handle registered
    // by install is used here, and all messages continue to the next procedure.
    unsafe {
        if msg == WM_NCDESTROY {
            RemoveWindowSubclass(hwnd, Some(on_message), id);
            UnregisterSuspendResumeNotification(id as isize);
            OWNER.take();
        }
        DefSubclassProc(hwnd, msg, wparam, lparam)
    }
}

pub(in crate::desktop) fn sleep_ticks() -> Option<u64> {
    let (mut before, mut awake, mut after) = (0, 0, 0);
    // SAFETY: each function writes one u64 to a live local variable.
    unsafe {
        QueryInterruptTime(&mut before);
        if QueryUnbiasedInterruptTime(&mut awake) == 0 {
            return None;
        }
        QueryInterruptTime(&mut after);
    }
    // Discard a sample interrupted between calls rather than infer a phantom sleep.
    (after.saturating_sub(before) < 1_000_000).then(|| after.saturating_sub(awake))
}
