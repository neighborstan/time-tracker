use super::Shared;
use std::{path::Path, sync::atomic::Ordering};
use tauri::{
    Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
    Window,
};

const PANEL_WIDTH: u32 = 364;
const HEIGHT: f64 = 566.;

pub(super) fn create(app: &tauri::App, root: &Path) -> Result<WebviewWindow, String> {
    let window = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
        .title("Time Tracker")
        .data_directory(root.join("webview"))
        .inner_size(f64::from(PANEL_WIDTH), HEIGHT)
        .resizable(false)
        .maximizable(false)
        .center()
        .visible(false)
        .build()
        .map_err(|_| "Не удалось создать окно. Проверьте установку WebView2.")?;
    resize(&window, f64::from(PANEL_WIDTH)).map_err(|_| "Не удалось разместить окно.")?;
    Ok(window)
}

pub(super) fn set_mode(window: &WebviewWindow, mode: &str) -> Result<(), String> {
    let width: u32 = match mode {
        "panel" => PANEL_WIDTH,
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
    resize(window, f64::from(width)).map_err(|_| error.into())
}

pub(super) fn apply_deferred_resize(window: &Window) {
    let state = window.state::<Shared>();
    let width = state.deferred_width.swap(0, Ordering::Relaxed);
    if width != 0 {
        if let Some(view) = window.get_webview_window(window.label()) {
            let _ = resize(&view, f64::from(width));
        }
    }
}

fn resize(window: &WebviewWindow, width: f64) -> tauri::Result<()> {
    let scale = window.scale_factor()?;
    let inner = window.inner_size()?;
    let outer = window.outer_size()?;
    let mut size = PhysicalSize::new(
        (width * scale).round() as u32,
        (HEIGHT * scale).round() as u32,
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
