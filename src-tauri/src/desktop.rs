use crate::{
    clock,
    model::{Action, Snapshot},
    store::Store,
};
use rfd::{MessageButtons, MessageDialog, MessageDialogResult, MessageLevel};
use std::{
    env,
    fs::{self, File},
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard},
};
use tauri::{
    Manager, PhysicalPosition, PhysicalSize, State, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, WindowEvent,
};

struct Session {
    store: Store,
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
        Ok(Self {
            store: Store::open(&root.join("history.sqlite"))?,
            closing: false,
            _lock: lock,
        })
    }

    fn finish(&mut self, now: i64) -> Result<(), String> {
        if !self.closing {
            self.store.shutdown(now)?;
            self.closing = true;
        }
        Ok(())
    }
}

type Shared = Mutex<Session>;

fn session(state: &Shared) -> Result<MutexGuard<'_, Session>, String> {
    let guard = state
        .lock()
        .map_err(|_| "Не удалось получить доступ к истории.")?;
    if guard.closing {
        return Err("Приложение завершает работу.".into());
    }
    Ok(guard)
}

#[tauri::command]
fn snapshot(state: State<'_, Shared>) -> Result<Snapshot, String> {
    session(&state)?.store.snapshot(clock::today()?)
}

#[tauri::command]
fn execute(
    state: State<'_, Shared>,
    command_id: String,
    action: Action,
) -> Result<Snapshot, String> {
    let mut profile = session(&state)?;
    profile.store.execute(&command_id, action, clock::today()?)
}

#[tauri::command]
fn resize_view(window: WebviewWindow, mode: &str) -> Result<(), String> {
    let width: f64 = match mode {
        "panel" => 364.,
        "rail" => 72.,
        "day" => 980.,
        _ => return Err("Неизвестный вид окна.".into()),
    };
    resize(&window, width).map_err(|_| "Не удалось изменить размер окна.".into())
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
    app.manage(Mutex::new(profile));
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
        .invoke_handler(tauri::generate_handler![snapshot, execute, resize_view])
        .on_window_event(|window, event| {
            let WindowEvent::CloseRequested { api, .. } = event else {
                return;
            };
            let state = window.state::<Shared>();
            let now = chrono::Utc::now().timestamp();
            loop {
                let saved = state
                    .lock()
                    .map_err(|_| "История недоступна.".to_string())
                    .and_then(|mut s| s.finish(now));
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Day;

    fn at(now: i64) -> Day {
        Day {
            start: 0,
            end: 86400,
            now,
        }
    }

    #[test]
    fn only_one_session_per_directory() {
        let dir = tempfile::tempdir().unwrap();
        let first = Session::open(dir.path()).unwrap();
        assert!(Session::open(dir.path()).is_err());
        drop(first);
        assert!(Session::open(dir.path()).is_ok());
    }

    #[test]
    fn close_confirms_stop_before_reopening() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::open(dir.path()).unwrap();
        session
            .store
            .execute(
                "test-add",
                Action::Add {
                    name: "Review".into(),
                    start: true,
                },
                at(100),
            )
            .unwrap();
        session.finish(103).unwrap();
        session.finish(115).unwrap();
        drop(session);
        let reopened = Session::open(dir.path()).unwrap();
        let state = reopened.store.snapshot(at(115)).unwrap();
        assert_eq!(state.tasks[0].seconds, 3);
        assert_eq!(state.entries[0].end, Some(103));
    }
}
