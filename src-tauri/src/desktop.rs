use crate::{
    clock,
    model::{Action, Day, JournalDay, RemovalPreview, Snapshot},
    store::Store,
};
use rfd::{MessageButtons, MessageDialog, MessageDialogResult, MessageLevel};
use std::{
    env,
    fs::{self, File},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU32, Ordering},
        Condvar, Mutex,
    },
    time::{Duration, Instant},
};
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, State, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, WindowEvent,
};

mod power;
#[cfg(test)]
mod session_tests;
use power::Signal;

const CHECKPOINT: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, PartialEq, Eq)]
struct Checkpoint {
    entry_id: i64,
    due: Instant,
    failed: bool,
}

#[derive(Debug, PartialEq, Eq)]
enum WorkerEvent {
    None,
    Interrupted,
    CheckpointError(Option<i64>),
}

struct Session {
    store: Store,
    power: power::Power,
    checkpoint: Option<Checkpoint>,
    closing: bool,
    _lock: File,
}

impl Session {
    fn open(root: &Path) -> Result<Self, String> {
        fs::create_dir_all(root).map_err(|_| "Не удалось создать каталог приложения.")?;
        let lock = File::options()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(root.join("session.lock"))
            .map_err(|_| "Нет доступа к каталогу приложения.")?;
        lock.try_lock()
            .map_err(|_| "Этот профиль уже открыт. Закройте другое окно и повторите запуск.")?;
        let mut store = Store::open(&root.join("history.sqlite"))?;
        store.recover_startup(chrono::Utc::now().timestamp())?;
        if store.active_id()?.is_some() {
            return Err("Не удалось восстановить прерванную запись.".into());
        }
        Ok(Self {
            store,
            power: power::Power::default(),
            checkpoint: None,
            closing: false,
            _lock: lock,
        })
    }

    fn execute(
        &mut self,
        command_id: &str,
        action: Action,
        day: Day,
        tick: Instant,
    ) -> Result<Snapshot, String> {
        if self.power.asleep() {
            return Err("Дождитесь выхода компьютера из спящего режима.".into());
        }
        let snapshot = self.store.execute(command_id, action, day)?;
        let active = snapshot
            .entries
            .iter()
            .find(|e| e.end.is_none())
            .map(|e| e.id);
        // Naming another task or editing history must not postpone a checkpoint.
        if self.checkpoint.map(|p| p.entry_id) != active {
            self.checkpoint = active.map(|entry_id| Checkpoint {
                entry_id,
                due: tick + CHECKPOINT,
                failed: false,
            });
        }
        Ok(snapshot)
    }

    fn observe(&mut self, signal: Signal, now: i64, ticks: Option<u64>) -> Result<bool, String> {
        if self.closing {
            return Err("Приложение завершает работу.".into());
        }
        let resumed = self.power.update(&mut self.store, signal, now, ticks)?;
        Ok(resumed && self.checkpoint.take().is_some())
    }

    fn save_due(&mut self, tick: Instant, now: i64, ticks: Option<u64>) -> WorkerEvent {
        let Some(mut pending) = self.checkpoint.filter(|p| p.due <= tick) else {
            return WorkerEvent::None;
        };
        pending.due = tick + CHECKPOINT;
        self.checkpoint = Some(pending);
        if !matches!(self.observe(Signal::Check, now, ticks), Ok(false)) {
            return WorkerEvent::Interrupted;
        }
        if self.power.asleep() {
            return WorkerEvent::None;
        }
        let failed = self.store.checkpoint(pending.entry_id, now).is_err();
        if failed == pending.failed {
            return WorkerEvent::None;
        }
        self.checkpoint = Some(Checkpoint { failed, ..pending });
        WorkerEvent::CheckpointError(failed.then_some(pending.entry_id))
    }

    fn finish(&mut self, now: i64) -> Result<(), String> {
        if !self.closing {
            self.store.shutdown(now)?;
            self.closing = true;
            self.checkpoint = None;
        }
        Ok(())
    }
}

struct Shared {
    session: Mutex<Session>,
    changed: Condvar,
    deferred_width: AtomicU32,
}

impl Shared {
    fn read_history<T>(&self, read: impl FnOnce(&Store) -> Result<T, String>) -> Result<T, String> {
        let session = self
            .session
            .lock()
            .map_err(|_| "Не удалось получить доступ к истории.")?;
        if session.closing {
            return Err("Приложение завершает работу.".into());
        }
        read(&session.store)
    }

    fn access<T>(
        &self,
        app: &AppHandle,
        signal: Signal,
        now: i64,
        op: impl FnOnce(&mut Session) -> Result<T, String>,
    ) -> Result<T, String> {
        let mut session = self
            .session
            .lock()
            .map_err(|_| "Не удалось получить доступ к истории.")?;
        let previous = session.checkpoint;
        let transition = session.observe(signal, now, power::sleep_ticks());
        let notify =
            matches!(transition, Ok(true)) || (transition.is_err() && signal != Signal::Check);
        let result = transition.and_then(|_| op(&mut session));
        if session.closing || previous != session.checkpoint {
            self.changed.notify_one();
        }
        drop(session);
        if notify {
            let _ = app.emit("timer-interrupted", ());
        }
        result
    }

    // Sleep indefinitely when paused. Re-check the current id and deadline under
    // the same lock as execute and shutdown, including after a spurious wake.
    fn worker(&self, app: &AppHandle) {
        while let Ok(mut session) = self.session.lock() {
            if session.closing {
                break;
            }
            let Some(Checkpoint { due, .. }) = session.checkpoint else {
                if self.changed.wait(session).is_err() {
                    break;
                }
                continue;
            };
            let tick = Instant::now();
            if tick < due {
                if self.changed.wait_timeout(session, due - tick).is_err() {
                    break;
                }
                continue;
            }
            let event =
                session.save_due(tick, chrono::Utc::now().timestamp(), power::sleep_ticks());
            drop(session);
            match event {
                WorkerEvent::None => {}
                WorkerEvent::Interrupted => {
                    let _ = app.emit("timer-interrupted", ());
                }
                WorkerEvent::CheckpointError(entry_id) => {
                    let _ = app.emit("timer-checkpoint-error", entry_id);
                }
            }
        }
    }
}

#[tauri::command]
fn snapshot(app: AppHandle, state: State<'_, Shared>) -> Result<Snapshot, String> {
    let day = clock::today()?;
    state.access(&app, Signal::Check, day.now, |s| s.store.snapshot(day))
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
    let width: u32 = match mode {
        "panel" => 364,
        "rail" => 72,
        "day" => 980,
        _ => return Err("Неизвестный вид окна.".into()),
    };
    let error = "Не удалось изменить размер окна.";
    // Windows restores the old bounds if set_size runs while minimized.
    let state = window.state::<Shared>();
    if window.is_minimized().map_err(|_| error)? {
        state.deferred_width.store(width, Ordering::Relaxed);
        return Ok(());
    }
    state.deferred_width.store(0, Ordering::Relaxed);
    resize(&window, f64::from(width)).map_err(|_| error.into())
}

fn resize(window: &WebviewWindow, width: f64) -> tauri::Result<()> {
    let scale = window.scale_factor()?;
    let inner = window.inner_size()?;
    let outer = window.outer_size()?;
    let mut size = PhysicalSize::new(
        (width * scale).round() as u32,
        (566. * scale).round() as u32,
    );
    if let Some(monitor) = window.current_monitor()? {
        let work = monitor.work_area();
        let border_x = outer.width.saturating_sub(inner.width);
        let border_y = outer.height.saturating_sub(inner.height);
        let available_x = work.size.width.saturating_sub(border_x);
        let available_y = work.size.height.saturating_sub(border_y);
        size.width = size.width.min(available_x);
        size.height = size.height.min(available_y);
        let pos = window.outer_position()?;
        let origin = work.position;
        let x = pos
            .x
            .clamp(origin.x, origin.x + (available_x - size.width) as i32);
        let y = pos
            .y
            .clamp(origin.y, origin.y + (available_y - size.height) as i32);
        if x != pos.x || y != pos.y {
            window.set_position(PhysicalPosition::new(x, y))?;
        }
    }
    window.set_size(size)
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
    let window = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
        .title("Time Tracker")
        .data_directory(root.join("webview"))
        .inner_size(364., 566.)
        .resizable(false)
        .maximizable(false)
        .center()
        .visible(false)
        .build()
        .map_err(|_| "Не удалось создать окно. Проверьте установку WebView2.")?;
    resize(&window, 364.).map_err(|_| "Не удалось разместить окно.")?;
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
            resize_view
        ])
        .on_window_event(|window, event| {
            if let WindowEvent::Resized(size) = event {
                if size.width > 0 && size.height > 0 {
                    let state = window.state::<Shared>();
                    let width = state.deferred_width.swap(0, Ordering::Relaxed);
                    if width != 0 {
                        if let Some(view) = window.get_webview_window(window.label()) {
                            let _ = resize(&view, f64::from(width));
                        }
                    }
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
