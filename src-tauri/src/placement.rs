use std::{fs, io, path::PathBuf};
use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize, WebviewWindow};

#[derive(serde::Serialize, serde::Deserialize)]
struct Placement {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
}

fn path(app: &AppHandle) -> io::Result<PathBuf> {
    let dir = app.path().app_local_data_dir().map_err(io::Error::other)?;
    Ok(dir.join("widget-placement.json"))
}

pub fn save(app: &AppHandle) {
    let Some(window) = app.get_webview_window("widget") else {
        return;
    };
    if !window.is_visible().unwrap_or(false) || window.is_minimized().unwrap_or(true) {
        return;
    }
    let (Ok(pos), Ok(size)) = (window.outer_position(), window.inner_size()) else {
        return;
    };
    let placement = Placement {
        x: pos.x,
        y: pos.y,
        width: size.width,
        height: size.height,
    };
    if let Err(error) = write(app, &placement) {
        eprintln!("Could not save widget placement: {error}");
    }
}

fn write(app: &AppHandle, placement: &Placement) -> io::Result<()> {
    let file = path(app)?;
    fs::create_dir_all(file.parent().unwrap())?;
    let temp = file.with_extension("tmp");
    fs::write(&temp, serde_json::to_vec(placement)?)?;
    fs::rename(temp, file)
}

pub fn restore(window: &WebviewWindow) {
    let Ok(bytes) = path(window.app_handle()).and_then(fs::read) else {
        return;
    };
    let Ok(saved) = serde_json::from_slice::<Placement>(&bytes) else {
        return;
    };
    if let Err(error) = apply(window, saved) {
        eprintln!("Could not restore widget placement: {error}");
    }
}

fn apply(window: &WebviewWindow, saved: Placement) -> tauri::Result<()> {
    let monitor = window
        .monitor_from_point(saved.x as f64 + 32., saved.y as f64 + 16.)?
        .or(window.primary_monitor()?);
    let Some(monitor) = monitor else {
        return Ok(());
    };
    let area = monitor.work_area();
    let inner = window.inner_size()?;
    let outer = window.outer_size()?;
    let width = saved.width.min(
        area.size
            .width
            .saturating_sub(outer.width.saturating_sub(inner.width)),
    );
    let height = saved.height.min(
        area.size
            .height
            .saturating_sub(outer.height.saturating_sub(inner.height)),
    );
    if width == 0 || height == 0 {
        return Ok(());
    }
    window.set_size(PhysicalSize::new(width, height))?;
    let size = window.outer_size()?;
    let origin = area.position;
    let x = saved.x.clamp(
        origin.x,
        origin.x + area.size.width.saturating_sub(size.width) as i32,
    );
    let y = saved.y.clamp(
        origin.y,
        origin.y + area.size.height.saturating_sub(size.height) as i32,
    );
    window.set_position(PhysicalPosition::new(x, y))
}
