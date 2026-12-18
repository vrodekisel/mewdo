use super::*;
use chrono::Timelike;
use tauri::{PhysicalPosition, WebviewUrl, WebviewWindowBuilder};

#[derive(Serialize, Deserialize)]
pub(crate) struct Settings {
    enabled: bool,
    deadlines: bool,
    events: bool,
    daily: bool,
    pause_fullscreen: bool,
    summary_time: NaiveTime,
    daily_time: NaiveTime,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: false,
            deadlines: true,
            events: true,
            daily: true,
            pause_fullscreen: true,
            summary_time: NaiveTime::from_hms_opt(9, 0, 0).unwrap(),
            daily_time: NaiveTime::from_hms_opt(10, 0, 0).unwrap(),
        }
    }
}

pub(super) fn validate(time: Option<NaiveTime>, lead: Option<u16>) -> Result<Option<u16>> {
    match lead {
        None => Ok(None),
        Some(15 | 30 | 60) if time.is_some() => Ok(lead),
        _ => Err("invalid reminder".into()),
    }
}

fn same_minute(a: NaiveTime, b: NaiveTime) -> bool {
    a.hour() == b.hour() && a.minute() == b.minute()
}

fn due(p: &Planner, now: NaiveDateTime) -> Vec<(String, String)> {
    let settings = &p.notifications;
    let mut messages = Vec::new();
    if !settings.enabled {
        return messages;
    }
    let tr = |ru, en| {
        if matches!(p.language, Language::Ru) {
            ru
        } else {
            en
        }
    };
    let today = now.date();
    let summary = same_minute(now.time(), settings.summary_time);
    if settings.daily
        && same_minute(now.time(), settings.daily_time)
        && p.daily.iter().any(|item| !item.done)
    {
        messages.push((
            "daily".into(),
            tr("что на сегодня?", "what’s on for today?").into(),
        ));
    }
    if summary && settings.deadlines {
        for (days, label) in [
            (0, tr("сегодня", "today")),
            (1, tr("завтра", "tomorrow")),
            (-1, tr("вчера", "yesterday")),
        ] {
            let mut tasks: Vec<_> = p
                .tasks
                .iter()
                .filter(|t| !t.done && t.deadline.is_some_and(|d| (d - today).num_days() == days))
                .collect();
            tasks.sort_by_key(|t| (t.time.is_none(), t.time));
            let text = match tasks.as_slice() {
                [] => continue,
                [task] if days == -1 => format!(
                    "{} «{}»",
                    tr(
                        "лучше поздно, чем никогда! у вас осталось незавершённое дело",
                        "better late than never! still unfinished:"
                    ),
                    task.title
                ),
                [task] => format!(
                    "{} {}{} · {}",
                    tr("срок", "due"),
                    label,
                    clock(task.time),
                    task.title
                ),
                _ if days == -1 => format!(
                    "{} · {}",
                    tr(
                        "лучше поздно, чем никогда! осталось дел со вчера",
                        "better late than never! unfinished from yesterday"
                    ),
                    tasks.len()
                ),
                _ => format!(
                    "{} {} · {}{}{}",
                    tr(
                        "время поджимает! проверьте дела на",
                        "time is short! check your tasks for"
                    ),
                    label,
                    tasks.len(),
                    if tasks[0].time.is_some() {
                        tr(" · ближайший срок", " · first due")
                    } else {
                        ""
                    },
                    clock(tasks[0].time)
                ),
            };
            messages.push((format!("tasks-{days}"), text));
        }
    }
    if settings.events {
        for event in &p.events {
            let start = event.time.map(|time| event.date.and_time(time));
            let days = (event.date - today).num_days();
            let lead = event.reminder.filter(|minutes| {
                start.is_some_and(|date| {
                    date.and_utc().timestamp().div_euclid(60)
                        - now.and_utc().timestamp().div_euclid(60)
                        == i64::from(*minutes)
                })
            });
            if let Some(minutes) = lead {
                messages.push((
                    format!("event-{}-{:?}", event.id, start),
                    format!(
                        "{} {} {} · {}{}",
                        tr("через", "in"),
                        minutes,
                        tr("мин", "min"),
                        event.title,
                        clock(event.time)
                    ),
                ));
            } else if summary && (0..=1).contains(&days) && start.is_none_or(|s| s >= now) {
                let when = if days == 0 {
                    tr("сегодня", "today")
                } else {
                    tr("завтра", "tomorrow")
                };
                messages.push((
                    format!("summary-{}", event.id),
                    format!("{when}{} · {}", clock(event.time), event.title),
                ));
            }
        }
    }
    messages
}

fn clock(time: Option<NaiveTime>) -> String {
    time.map(|t| t.format(" %H:%M").to_string())
        .unwrap_or_default()
}

#[cfg(windows)]
fn fullscreen() -> bool {
    use windows_sys::Win32::{
        Graphics::Gdi::*,
        UI::{Shell::*, WindowsAndMessaging::*},
    };
    unsafe {
        let mut state = 0;
        if SHQueryUserNotificationState(&mut state) >= 0
            && matches!(
                state,
                QUNS_BUSY | QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_PRESENTATION_MODE
            )
        {
            return true;
        }
        let window = GetForegroundWindow();
        if window.is_null() || window == GetShellWindow() {
            return false;
        }
        let mut class = [0u16; 64];
        let len = GetClassNameW(window, class.as_mut_ptr(), 64);
        if matches!(
            String::from_utf16_lossy(&class[..len as usize]).as_str(),
            "WorkerW" | "Progman"
        ) {
            return false;
        }
        let monitor = MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO::default();
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        let mut rect = Default::default();
        if GetMonitorInfoW(monitor, &mut info) == 0 || GetWindowRect(window, &mut rect) == 0 {
            return false;
        }
        let screen = info.rcMonitor;
        rect.left <= screen.left
            && rect.top <= screen.top
            && rect.right >= screen.right
            && rect.bottom >= screen.bottom
    }
}

pub(super) fn tick(app: &AppHandle) -> Result<()> {
    let db = app.state::<Database>();
    let mut conn = Connection::open(&db.0).map_err(error)?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(error)?;
    let raw: String = tx
        .query_row("SELECT data FROM planner WHERE id=1", [], |row| row.get(0))
        .map_err(error)?;
    let mut planner: Planner = serde_json::from_str(&raw).map_err(error)?;
    let now = Local::now().naive_local();
    planner.refresh(now);
    let messages = due(&planner, now);
    if messages.is_empty() {
        return Ok(());
    }
    #[cfg(windows)]
    if planner.notifications.pause_fullscreen && fullscreen() {
        return Ok(());
    }
    let day = now.date().to_string();
    tx.execute("DELETE FROM sent WHERE day < ?1", [&day])
        .map_err(error)?;
    let mut lines = Vec::new();
    for (key, line) in messages {
        if tx
            .execute(
                "INSERT OR IGNORE INTO sent(key,day) VALUES(?1,?2)",
                [format!("{day}/{key}"), day.clone()],
            )
            .map_err(error)?
            == 1
        {
            lines.push(line);
        }
    }
    if !lines.is_empty() {
        show(
            app,
            &planner.theme,
            matches!(planner.language, Language::En),
            false,
            lines,
        )?;
    }
    tx.commit().map_err(error)
}

fn show(
    app: &AppHandle,
    theme: &Theme,
    english: bool,
    preview: bool,
    lines: Vec<String>,
) -> Result<()> {
    let payload = serde_json::json!({"theme":theme,"lines":lines,"english":english});
    let width = 310.0;
    let height = (76 + lines.len() * 32).min(260) as f64;
    let monitor = app.primary_monitor().map_err(error)?.ok_or("no monitor")?;
    let area = monitor.work_area();
    let scale = monitor.scale_factor();
    let position = PhysicalPosition::new(
        area.position.x + area.size.width as i32 - ((width + 24.) * scale) as i32,
        area.position.y + area.size.height as i32 - ((height + 40.) * scale) as i32,
    );
    let popup = WebviewWindowBuilder::new(
        app,
        if preview { "preview" } else { "reminder" },
        WebviewUrl::default(),
    )
    .title("mewdo")
    .inner_size(width, height)
    .decorations(false)
    .resizable(false)
    .skip_taskbar(true)
    .always_on_top(true)
    .focused(false)
    .visible(false)
    .initialization_script(format!("window.mewdoReminder = {payload};"))
    .build()
    .map_err(error)?;
    popup.set_position(position).map_err(error)?;
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::UI::WindowsAndMessaging::{SW_SHOWNOACTIVATE, ShowWindow};
        ShowWindow(popup.hwnd().map_err(error)?.0, SW_SHOWNOACTIVATE);
    }
    #[cfg(not(windows))]
    popup.show().map_err(error)?;
    Ok(())
}

#[tauri::command]
pub(crate) async fn preview_reminder(app: AppHandle, db: State<'_, Database>) -> Result<()> {
    if app.get_webview_window("preview").is_some() {
        return Ok(());
    }
    let data = db.run(None, Local::now().naive_local())?;
    let theme = serde_json::from_value(data["theme"].clone()).map_err(error)?;
    let line = if data["language"] == "en" {
        "what’s on for today?"
    } else {
        "что на сегодня?"
    };
    show(
        &app,
        &theme,
        data["language"] == "en",
        true,
        vec![line.into()],
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn fixture() -> Planner {
        let mut p = Planner::default();
        p.notifications.enabled = true;
        for edit in [
            json!({"type":"add_task","title":"A"}),
            json!({"type":"set_deadline","id":1,"deadline":"2026-12-19"}),
            json!({"type":"add_task","title":"B"}),
            json!({"type":"set_deadline","id":2,"deadline":"2026-12-19"}),
            json!({"type":"add_daily","title":"read"}),
            json!({"type":"add_event","title":"concert","date":"2026-12-19","description":"","time":"00:15:00","reminder":30}),
        ] {
            p.apply(
                serde_json::from_value(edit).unwrap(),
                "2026-12-18T08:00:00".parse().unwrap(),
            )
            .unwrap();
        }
        p
    }

    #[test]
    fn localizes_summary_and_excludes_completed_tasks() {
        let mut p = fixture();
        let now = "2026-12-18T09:00:13".parse().unwrap();
        let lines = due(&p, now);
        assert_eq!(lines.len(), 2);
        assert!(lines[0].1.contains("завтра · 2"));
        p.language = Language::En;
        assert!(due(&p, now)[0].1.contains("tomorrow · 2"));
        p.tasks[0].done = true;
        assert!(due(&p, now)[0].1.contains("due tomorrow · B"));
        let late = due(&p, "2026-12-20T09:00:00".parse().unwrap());
        assert!(late[0].1.contains("better late"));
        assert!(due(&p, "2026-12-21T09:00:00".parse().unwrap()).is_empty());
    }

    #[test]
    fn event_lead_crosses_midnight_and_daily_is_optional() {
        let mut p = fixture();
        let now = "2026-12-18T23:45:01".parse().unwrap();
        assert!(due(&p, now)[0].1.contains("через 30 мин"));
        p.language = Language::En;
        assert!(due(&p, now)[0].1.contains("in 30 min"));
        p.notifications.daily_time = "18:45:00".parse().unwrap();
        let daily = "2026-12-18T18:45:00".parse().unwrap();
        assert_eq!(due(&p, daily)[0].1, "what’s on for today?");
        p.daily[0].done = true;
        assert!(due(&p, daily).is_empty());
        p.notifications.enabled = false;
        assert!(due(&p, now).is_empty());
    }
}
