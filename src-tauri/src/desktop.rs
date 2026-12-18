use std::{thread, time::Duration};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetForegroundWindow, HWND_BOTTOM, HWND_TOP, IsIconic, IsWindow, IsWindowVisible,
    SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowPos, ShowWindowAsync,
};

pub fn watch(widget: tauri::WebviewWindow) -> std::io::Result<()> {
    let handle = widget.hwnd().map_err(std::io::Error::other)?.0 as usize;
    thread::Builder::new()
        .name("desktop-watch".into())
        .spawn(move || {
            let window = handle as *mut std::ffi::c_void;
            let mut desktop_visible = None;
            loop {
                thread::sleep(Duration::from_millis(200));
                // The handle belongs to the one widget created at startup.
                // Keep Explorer independent of the app's window hierarchy.
                unsafe {
                    if IsWindow(window) == 0 {
                        break;
                    }
                    if IsWindowVisible(window) == 0 {
                        desktop_visible = None;
                        continue;
                    }
                    let foreground = GetForegroundWindow();
                    if foreground.is_null() || foreground == window {
                        desktop_visible = None;
                        continue;
                    }
                    let mut class = [0u16; 64];
                    let length = GetClassNameW(foreground, class.as_mut_ptr(), class.len() as i32);
                    if length == 0 {
                        continue;
                    }
                    let name = String::from_utf16_lossy(&class[..length as usize]);
                    let desktop = matches!(name.as_str(), "Progman" | "WorkerW");
                    if desktop && IsIconic(window) != 0 {
                        ShowWindowAsync(window, SW_SHOWNOACTIVATE);
                        desktop_visible = None;
                        continue;
                    }
                    if desktop_visible == Some(desktop) {
                        continue;
                    }
                    let position = if desktop { HWND_TOP } else { HWND_BOTTOM };
                    if SetWindowPos(
                        window,
                        position,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
                    ) != 0
                    {
                        desktop_visible = Some(desktop);
                    }
                }
            }
        })?;
    Ok(())
}
