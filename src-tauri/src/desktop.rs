// SPDX-License-Identifier: MPL-2.0

use crate::{
    clock,
    model::{Action, JournalDay, RemovalPreview, Snapshot},
};
use rfd::{MessageButtons, MessageDialog, MessageDialogResult, MessageLevel};
use std::{
    env,
    path::PathBuf,
    sync::{atomic::AtomicU32, Condvar, Mutex},
    time::Instant,
};
use tauri::{AppHandle, Manager, State, WebviewWindow, WindowEvent};

mod appearance;
mod power;
mod session;
mod window;

use appearance::Appearance;
use power::Signal;
use session::Session;

struct Shared {
    session: Mutex<Session>,
    changed: Condvar,
    deferred_width: AtomicU32,
}

#[tauri::command]
fn snapshot(app: AppHandle, state: State<'_, Shared>) -> Result<Snapshot, String> {
    let day = clock::today()?;
    state.access(&app, Signal::Check, day.now, |s| s.snapshot(day))
}

#[tauri::command]
fn execute(
    app: AppHandle,
    state: State<'_, Shared>,
    command_id: String,
    action: Action,
) -> Result<Snapshot, String> {
    let day = clock::today()?;
    state.access(&app, Signal::Check, day.now, |s| {
        s.execute(&command_id, action, day, Instant::now())
    })
}

#[tauri::command]
fn task_removal_preview(state: State<'_, Shared>, task_id: i64) -> Result<RemovalPreview, String> {
    state.read_history(|store| store.task_removal_preview(task_id, chrono::Local::now()))
}

#[tauri::command]
fn journal_day(state: State<'_, Shared>, date: &str) -> Result<JournalDay, String> {
    let day = clock::past_days(date, 1, chrono::Local::now())?[0];
    state.read_history(|store| store.journal_day(day))
}

#[tauri::command]
fn journal_totals(state: State<'_, Shared>, from: &str, days: u8) -> Result<Vec<i64>, String> {
    let period = clock::past_days(from, days, chrono::Local::now())?;
    state.read_history(|store| store.journal_totals(&period))
}

#[tauri::command]
fn resize_view(window: WebviewWindow, mode: &str) -> Result<(), String> {
    window::set_mode(&window, mode)
}

#[tauri::command]
fn window_preferences(
    window: WebviewWindow,
    state: State<'_, Appearance>,
) -> Result<appearance::Preferences, &'static str> {
    state.current(window::is_pinned(&window))
}

#[tauri::command]
fn set_window_pinned(
    window: WebviewWindow,
    state: State<'_, Appearance>,
    pinned: bool,
) -> Result<bool, &'static str> {
    state.set_pinned(pinned, |value| window::pin(&window, value))
}

#[tauri::command]
fn set_window_opacity(
    state: State<'_, Appearance>,
    opacity: u8,
    revision: u32,
) -> Result<bool, &'static str> {
    state.set_opacity(opacity, revision)
}

fn profile_dir(app: &tauri::App) -> Result<PathBuf, String> {
    if let Some(value) = env::var_os("TIME_TRACKER_DATA_DIR") {
        let path = PathBuf::from(value);
        return path
            .is_absolute()
            .then_some(path)
            .ok_or_else(|| "Для каталога данных нужен полный путь.".into());
    }
    app.path()
        .app_local_data_dir()
        .map_err(|_| "Не удалось определить каталог данных.".into())
}

fn setup(app: &mut tauri::App) -> Result<(), String> {
    let root = profile_dir(app)?;
    let profile = Session::open(&root)?;
    app.manage(Shared {
        session: Mutex::new(profile),
        changed: Condvar::new(),
        deferred_width: AtomicU32::new(0),
    });
    let window = window::create(app, &root)?;
    app.manage(Appearance::load(root, cfg!(windows), |pinned| {
        window::pin(&window, pinned)
    }));
    #[cfg(windows)]
    power::install(&window)?;
    let handle = app.handle().clone();
    std::thread::Builder::new()
        .name("timer-checkpoint".into())
        .spawn(move || handle.state::<Shared>().worker(&handle))
        .map_err(|_| "Не удалось запустить сохранение времени.")?;
    window.show().map_err(|_| "Не удалось открыть окно.".into())
}

fn startup_error(message: &str) {
    MessageDialog::new()
        .set_title("Time Tracker")
        .set_level(MessageLevel::Error)
        .set_description(message)
        .show();
}

pub fn run() {
    let result = tauri::Builder::default()
        .setup(|app| {
            if let Err(message) = setup(app) {
                startup_error(&message);
                app.handle().exit(1);
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            snapshot,
            execute,
            task_removal_preview,
            journal_day,
            journal_totals,
            resize_view,
            window_preferences,
            set_window_pinned,
            set_window_opacity
        ])
        .on_window_event(|window, event| {
            if let WindowEvent::Resized(size) = event {
                if size.width > 0 && size.height > 0 {
                    window::apply_deferred_resize(window);
                }
                return;
            }
            let WindowEvent::CloseRequested { api, .. } = event else {
                return;
            };
            let state = window.state::<Shared>();
            loop {
                // A failed exit keeps the timer running, including checkpoints.
                let now = chrono::Utc::now().timestamp();
                let saved =
                    state.access(window.app_handle(), Signal::Check, now, |s| s.finish(now));
                let Err(error) = saved else { break };
                let response = MessageDialog::new()
                    .set_parent(window)
                    .set_level(MessageLevel::Error)
                    .set_title("Time Tracker")
                    .set_description(format!(
                        "Не удалось сохранить время. {error}\nПовторить запись?"
                    ))
                    .set_buttons(MessageButtons::YesNo)
                    .show();
                if response != MessageDialogResult::Yes {
                    api.prevent_close();
                    break;
                }
            }
        })
        .run(tauri::generate_context!());
    if result.is_err() {
        startup_error("Не удалось запустить приложение.");
        std::process::exit(1);
    }
}
