use std::{env, io, path::PathBuf};
use tauri::{App, menu::CheckMenuItem};
use winreg::{RegKey, enums::HKEY_CURRENT_USER};

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const NAME: &str = "ToDoWidget";

fn executable() -> io::Result<PathBuf> {
    let exe = env::current_exe()?;
    // A dev build needs Vite, which is unavailable during Windows sign-in.
    if tauri::is_dev() {
        return Ok(exe.with_file_name("standalone").join("to-do-widget.exe"));
    }
    Ok(exe)
}

pub fn enabled() -> bool {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(RUN)
        .and_then(|key| key.get_value::<String, _>(NAME))
        .is_ok()
}

pub fn set_enabled(enable: bool) -> io::Result<()> {
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(RUN)?;
    if enable {
        let exe = executable()?;
        if !exe.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "Standalone build missing",
            ));
        }
        key.set_value(NAME, &format!(r#""{}" --widget"#, exe.display()))
    } else {
        key.delete_value(NAME)
    }
}

pub fn menu_item(app: &App) -> tauri::Result<CheckMenuItem<tauri::Wry>> {
    let checked = enabled();
    let available = checked || executable().is_ok_and(|path| path.is_file());
    let item = CheckMenuItem::with_id(
        app,
        "startup",
        "запускать вместе с windows",
        available,
        checked,
        None::<&str>,
    )?;
    let toggle = item.clone();
    app.handle().on_menu_event(move |_, event| {
        if event.id().as_ref() == "startup" {
            if let Err(error) = set_enabled(!enabled()) {
                eprintln!("Could not change startup setting: {error}");
            }
            let _ = toggle.set_checked(enabled());
        }
    });
    Ok(item)
}
