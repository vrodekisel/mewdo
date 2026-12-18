#[cfg(windows)]
mod desktop;
mod placement;
mod planner;
#[cfg(windows)]
mod startup;

use tauri::{
    AppHandle, Manager,
    menu::{Menu, MenuBuilder},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            planner::initialize(app)?;
            let menu = MenuBuilder::new(app)
                .text("show_widget", "показать листочек")
                .text("show_main", "открыть полное окно")
                .separator();
            #[cfg(windows)]
            let menu = menu.item(&startup::menu_item(app)?).separator();
            let menu = menu.text("quit", "выйти").build()?;
            app.manage(menu.clone());
            TrayIconBuilder::with_id("mewdo")
                .icon(app.default_window_icon().expect("configured icon").clone())
                .tooltip("mewdo")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_tray_icon_event(|tray, event| {
                    if matches!(
                        event,
                        TrayIconEvent::Click {
                            button: MouseButton::Left,
                            button_state: MouseButtonState::Up,
                            ..
                        }
                    ) {
                        if let Err(error) = switch_window(tray.app_handle(), "widget", "main") {
                            eprintln!("Could not open main window: {error}");
                        }
                    }
                })
                .build(app)?;
            switch_window(app.handle(), "main", "widget")?;
            Ok(())
        })
        .on_menu_event(|app, event| {
            let result = match event.id().as_ref() {
                "quit" => {
                    placement::save(app);
                    return app.exit(0);
                }
                "show_widget" => switch_window(app, "main", "widget"),
                "show_main" => switch_window(app, "widget", "main"),
                _ => return,
            };
            if let Err(error) = result {
                eprintln!("Could not switch windows: {error}");
            }
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { .. } = event {
                if matches!(window.label(), "reminder" | "preview") {
                    return;
                }
                placement::save(window.app_handle());
                // Let the current window close normally and release the hidden WebView too.
                for other in window.app_handle().webview_windows().values() {
                    if other.label() != window.label()
                        && !matches!(other.label(), "reminder" | "preview")
                    {
                        if let Err(error) = other.destroy() {
                            eprintln!("Could not release hidden window: {error}");
                        }
                    }
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            show_widget,
            show_main,
            sync_tray,
            startup_status,
            change_startup,
            planner::reminders::preview_reminder,
            planner::read_planner,
            planner::update_planner
        ])
        .build(tauri::generate_context!())
        .expect("error while building application")
        .run(|_, event| {
            if let tauri::RunEvent::ExitRequested {
                code: None, api, ..
            } = event
            {
                api.prevent_exit();
            }
        });
}

fn switch_window(app: &AppHandle, from: &str, to: &str) -> Result<(), String> {
    let target = match app.get_webview_window(to) {
        Some(window) => window,
        None => {
            let config = app
                .config()
                .app
                .windows
                .iter()
                .find(|w| w.label == to)
                .ok_or_else(|| format!("Missing configuration: {to}"))?;
            let window = tauri::WebviewWindowBuilder::from_config(app, config)
                .and_then(|builder| builder.visible(false).build())
                .map_err(|error| error.to_string())?;
            if to == "widget" {
                placement::restore(&window);
                #[cfg(windows)]
                desktop::watch(window.clone()).map_err(|error| error.to_string())?;
            }
            window
        }
    };
    target.show().map_err(|error| error.to_string())?;
    target.unminimize().map_err(|error| error.to_string())?;
    target.set_focus().map_err(|error| error.to_string())?;
    if let Some(source) = app.get_webview_window(from) {
        placement::save(app);
        source.hide().map_err(|error| error.to_string())?;
    }
    Ok(())
}

#[tauri::command]
async fn show_widget(app: AppHandle) -> Result<(), String> {
    switch_window(&app, "main", "widget")
}

#[tauri::command]
async fn show_main(app: AppHandle) -> Result<(), String> {
    switch_window(&app, "widget", "main")
}

#[tauri::command]
fn sync_tray(
    app: AppHandle,
    menu: tauri::State<'_, Menu<tauri::Wry>>,
    english: bool,
    theme: planner::Theme,
) -> tauri::Result<()> {
    use planner::Theme;
    let ink: [u8; 3] = match theme {
        Theme::Green => [53, 68, 55],
        Theme::Pink => [101, 60, 75],
        Theme::Blue => [51, 78, 99],
        Theme::Gray => [64, 68, 72],
        Theme::Beige => [91, 72, 54],
        Theme::Purple => [79, 65, 101],
        Theme::Dark => [25, 25, 25],
    };
    if let (Some(tray), Some(icon)) = (app.tray_by_id("mewdo"), app.default_window_icon()) {
        let mut pixels = icon.rgba().to_vec();
        for pixel in pixels.chunks_exact_mut(4) {
            let shade = u16::from(pixel[0]);
            for (channel, base) in pixel[..3].iter_mut().zip(ink) {
                *channel = (shade + (255 - shade) * u16::from(base) / 255) as u8;
            }
        }
        tray.set_icon(Some(tauri::image::Image::new_owned(
            pixels,
            icon.width(),
            icon.height(),
        )))?;
    }
    for (id, ru, en) in [
        ("show_widget", "показать листочек", "show widget"),
        ("show_main", "открыть полное окно", "open full window"),
        ("quit", "выйти", "quit"),
    ] {
        if let Some(item) = menu.get(id) {
            item.as_menuitem()
                .unwrap()
                .set_text(if english { en } else { ru })?;
        }
    }
    if let Some(item) = menu.get("startup") {
        item.as_check_menuitem().unwrap().set_text(if english {
            "start with windows"
        } else {
            "запускать вместе с windows"
        })?;
    }
    Ok(())
}

#[tauri::command]
fn startup_status() -> bool {
    #[cfg(windows)]
    return startup::enabled();
    #[cfg(not(windows))]
    false
}

#[tauri::command]
fn change_startup(menu: tauri::State<'_, Menu<tauri::Wry>>, enable: bool) -> Result<(), String> {
    #[cfg(windows)]
    startup::set_enabled(enable).map_err(|e| e.to_string())?;
    if let Some(item) = menu.get("startup") {
        item.as_check_menuitem()
            .unwrap()
            .set_checked(startup_status())
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}
