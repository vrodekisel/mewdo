pub(crate) mod reminders;
use chrono::{Local, NaiveDate, NaiveDateTime, NaiveTime};
use rusqlite::{Connection, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::{path::PathBuf, time::Duration};
use tauri::{App, AppHandle, Emitter, Manager, State};

#[cfg(test)]
mod tests;

type Result<T> = std::result::Result<T, String>;
type Id = u64;

pub(crate) struct Database(PathBuf);

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Language {
    #[default]
    Ru,
    En,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Sort {
    #[default]
    Newest,
    Deadline,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Theme {
    #[default]
    Green,
    Pink,
    Blue,
    Gray,
    Beige,
    Purple,
    Dark,
}

#[derive(Default, Serialize, Deserialize)]
struct Planner {
    #[serde(default)]
    notifications: reminders::Settings,
    #[serde(default)]
    theme: Theme,
    next_id: Id,
    tasks: Vec<Task>,
    daily: Vec<Daily>,
    notes: Vec<Note>,
    #[serde(default)]
    events: Vec<Event>,
    language: Language,
    sort: Sort,
    reset_time: NaiveTime,
    day: Option<NaiveDate>,
}

#[derive(Default, Serialize, Deserialize)]
struct Task {
    time: Option<NaiveTime>,
    id: Id,
    title: String,
    done: bool,
    deadline: Option<NaiveDate>,
    steps: Vec<Step>,
    expanded: bool,
}

#[derive(Default, Serialize, Deserialize)]
struct Step {
    id: Id,
    label: String,
    done: bool,
}

#[derive(Serialize, Deserialize)]
struct Daily {
    id: Id,
    title: String,
    done: bool,
}

#[derive(Serialize, Deserialize)]
struct Event {
    time: Option<NaiveTime>,
    reminder: Option<u16>,
    id: Id,
    title: String,
    description: String,
    date: NaiveDate,
}

#[derive(Serialize, Deserialize)]
struct Note {
    id: Id,
    text: String,
}

#[derive(Deserialize)]
pub(crate) struct StepDraft {
    id: Option<Id>,
    label: String,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(crate) enum Change {
    SetTheme {
        theme: Theme,
    },
    SetNotifications {
        settings: reminders::Settings,
    },
    EditTask {
        time: Option<NaiveTime>,
        id: Id,
        title: String,
        deadline: Option<NaiveDate>,
        expanded: bool,
        steps: Vec<StepDraft>,
    },
    AddTask {
        title: String,
    },
    RenameTask {
        id: Id,
        title: String,
    },
    SetDeadline {
        id: Id,
        deadline: Option<NaiveDate>,
    },
    SetTaskDone {
        id: Id,
        done: bool,
    },
    SetExpanded {
        id: Id,
        expanded: bool,
    },
    AddStep {
        id: Id,
    },
    RenameStep {
        id: Id,
        step: Id,
        label: String,
    },
    SetStepDone {
        id: Id,
        step: Id,
        done: bool,
    },
    DeleteStep {
        id: Id,
        step: Id,
    },
    DeleteTask {
        id: Id,
        confirmed: bool,
    },
    AddDaily {
        title: String,
    },
    RenameDaily {
        id: Id,
        title: String,
    },
    SetDailyDone {
        id: Id,
        done: bool,
    },
    DeleteDaily {
        id: Id,
        confirmed: bool,
    },
    AddNote {
        text: String,
    },
    AddEvent {
        time: Option<NaiveTime>,
        reminder: Option<u16>,
        title: String,
        description: String,
        date: NaiveDate,
    },
    EditEvent {
        time: Option<NaiveTime>,
        reminder: Option<u16>,
        id: Id,
        title: String,
        description: String,
        date: NaiveDate,
    },
    DeleteEvent {
        id: Id,
        confirmed: bool,
    },
    EditNote {
        id: Id,
        text: String,
    },
    DeleteNote {
        id: Id,
        confirmed: bool,
    },
    SetLanguage {
        language: Language,
    },
    SetSort {
        sort: Sort,
    },
    SetResetTime {
        time: NaiveTime,
    },
}

fn title(value: String) -> Result<String> {
    let value = value.trim();
    if value.is_empty() {
        return Err("empty_title".into());
    }
    Ok(value.to_owned())
}

fn find<T>(items: &mut [T], matches: impl Fn(&T) -> bool) -> Result<&mut T> {
    items
        .iter_mut()
        .find(|item| matches(item))
        .ok_or_else(|| "not_found".into())
}

fn remove<T>(items: &mut Vec<T>, confirmed: bool, matches: impl Fn(&T) -> bool) -> Result<()> {
    if !confirmed {
        return Err("confirmation_required".into());
    }
    let index = items.iter().position(matches).ok_or("not_found")?;
    items.remove(index);
    Ok(())
}

impl Planner {
    fn task(&mut self, id: Id) -> Result<&mut Task> {
        find(&mut self.tasks, |task| task.id == id)
    }

    fn allocate(&mut self) -> Id {
        self.next_id += 1;
        self.next_id
    }

    fn day_at(&self, now: NaiveDateTime) -> NaiveDate {
        if now.time() < self.reset_time {
            now.date().pred_opt().unwrap()
        } else {
            now.date()
        }
    }

    fn refresh(&mut self, now: NaiveDateTime) -> bool {
        let day = self.day_at(now);
        if self.day == Some(day) {
            return false;
        }
        self.day = Some(day);
        for item in &mut self.daily {
            item.done = false;
        }
        true
    }

    fn apply(&mut self, change: Change, now: NaiveDateTime) -> Result<()> {
        use Change::*;
        match change {
            AddTask { title: value } => {
                let id = self.allocate();
                self.tasks.push(Task {
                    id,
                    title: title(value)?,
                    ..Task::default()
                });
            }
            RenameTask { id, title: value } => self.task(id)?.title = title(value)?,
            SetNotifications { settings } => self.notifications = settings,
            EditTask {
                time,
                id,
                title: value,
                deadline,
                expanded,
                steps,
            } => {
                let name = title(value)?;
                let mut existing: std::collections::HashMap<_, _> = self
                    .task(id)?
                    .steps
                    .iter()
                    .map(|step| (step.id, step.done))
                    .collect();
                let mut updated = Vec::with_capacity(steps.len());
                for draft in steps {
                    let (id, done) = match draft.id {
                        Some(id) => (id, existing.remove(&id).ok_or("not_found")?),
                        None => (self.allocate(), false),
                    };
                    updated.push(Step {
                        id,
                        label: draft.label,
                        done,
                    });
                }
                let task = self.task(id)?;
                task.title = name;
                task.deadline = deadline;
                task.time = deadline.and(time);
                task.expanded = expanded && !updated.is_empty();
                if !updated.is_empty() {
                    task.done = updated.iter().all(|step| step.done);
                }
                task.steps = updated;
            }
            SetDeadline { id, deadline } => {
                let task = self.task(id)?;
                task.deadline = deadline;
                if deadline.is_none() {
                    task.time = None;
                }
            }
            SetTaskDone { id, done } => {
                let task = self.task(id)?;
                task.done = done;
                for step in &mut task.steps {
                    step.done = done;
                }
            }
            SetExpanded { id, expanded } => self.task(id)?.expanded = expanded,
            AddStep { id } => {
                let step_id = self.allocate();
                let task = self.task(id)?;
                task.steps.push(Step {
                    id: step_id,
                    ..Step::default()
                });
                task.done = false;
            }
            RenameStep { id, step, label } => {
                find(&mut self.task(id)?.steps, |s| s.id == step)?.label = label;
            }
            SetStepDone { id, step, done } => {
                let task = self.task(id)?;
                find(&mut task.steps, |s| s.id == step)?.done = done;
                task.done = task.steps.iter().all(|s| s.done);
            }
            DeleteStep { id, step } => {
                let task = self.task(id)?;
                remove(&mut task.steps, true, |s| s.id == step)?;
                if task.steps.is_empty() {
                    task.expanded = false;
                } else {
                    task.done = task.steps.iter().all(|s| s.done);
                }
            }
            DeleteTask { id, confirmed } => remove(&mut self.tasks, confirmed, |t| t.id == id)?,
            AddDaily { title: value } => {
                let id = self.allocate();
                self.daily.push(Daily {
                    id,
                    title: title(value)?,
                    done: false,
                });
            }
            RenameDaily { id, title: value } => {
                find(&mut self.daily, |d| d.id == id)?.title = title(value)?
            }
            SetDailyDone { id, done } => find(&mut self.daily, |d| d.id == id)?.done = done,
            DeleteDaily { id, confirmed } => remove(&mut self.daily, confirmed, |d| d.id == id)?,
            AddEvent {
                title: value,
                description,
                date,
                time,
                reminder,
            } => {
                let reminder = reminders::validate(time, reminder)?;
                let id = self.allocate();
                self.events.push(Event {
                    id,
                    title: title(value)?,
                    description,
                    date,
                    time,
                    reminder,
                });
            }
            EditEvent {
                id,
                title: value,
                description,
                date,
                time,
                reminder,
            } => {
                let reminder = reminders::validate(time, reminder)?;
                let event = find(&mut self.events, |e| e.id == id)?;
                *event = Event {
                    id,
                    title: title(value)?,
                    description,
                    date,
                    time,
                    reminder,
                };
            }
            DeleteEvent { id, confirmed } => remove(&mut self.events, confirmed, |e| e.id == id)?,
            AddNote { text } => {
                let id = self.allocate();
                self.notes.push(Note { id, text });
            }
            EditNote { id, text } => find(&mut self.notes, |n| n.id == id)?.text = text,
            DeleteNote { id, confirmed } => remove(&mut self.notes, confirmed, |n| n.id == id)?,
            SetLanguage { language } => self.language = language,
            SetTheme { theme } => self.theme = theme,
            SetSort { sort } => self.sort = sort,
            SetResetTime { time } => {
                self.reset_time = time;
                self.day = Some(self.day_at(now));
            }
        }
        Ok(())
    }

    fn snapshot(mut self, today: NaiveDate) -> Result<serde_json::Value> {
        use std::cmp::Reverse;
        self.tasks.sort_by_key(|task| {
            let date = match self.sort {
                Sort::Deadline => task.deadline,
                Sort::Newest => None,
            };
            (
                task.done,
                date.is_none(),
                date,
                date.and(task.time).is_none(),
                date.and(task.time),
                Reverse(task.id),
            )
        });
        self.notes.sort_by_key(|note| Reverse(note.id));
        self.events.sort_by_key(|event| {
            let days = (event.date - today).num_days();
            (
                days < 0,
                days.abs(),
                event.time.is_none(),
                event.time,
                event.id,
            )
        });
        self.daily.sort_by_key(|item| (item.done, Reverse(item.id)));
        let mut data = serde_json::to_value(&self).map_err(error)?;
        for (index, event) in self.events.iter().enumerate() {
            let view = &mut data["events"][index];
            view["tomorrow"] = (today.succ_opt() == Some(event.date)).into();
            view["past"] = (event.date < today).into();
        }
        for (index, task) in self.tasks.iter().enumerate() {
            let total = task.steps.len();
            let finished = task.steps.iter().filter(|step| step.done).count();
            let percent = if total == 0 {
                usize::from(task.done) * 100
            } else {
                (finished * 100 + total / 2) / total
            };
            let view = &mut data["tasks"][index];
            view["percent"] = percent.into();
            view["due_soon"] = (!task.done
                && task
                    .deadline
                    .is_some_and(|date| (0..=1).contains(&(date - today).num_days())))
            .into();
            view["overdue"] = (!task.done && task.deadline.is_some_and(|date| date < today)).into();
        }
        Ok(data)
    }
}

fn error(err: impl std::fmt::Display) -> String {
    err.to_string()
}

impl Database {
    fn open(path: PathBuf) -> Result<Self> {
        let db = Connection::open(&path).map_err(error)?;
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS planner (
            id INTEGER PRIMARY KEY CHECK (id = 1), data TEXT NOT NULL
        ); CREATE TABLE IF NOT EXISTS sent (key TEXT PRIMARY KEY, day TEXT NOT NULL)",
        )
        .map_err(error)?;
        db.execute(
            "INSERT OR IGNORE INTO planner VALUES (1, ?1)",
            [serde_json::to_string(&Planner::default()).map_err(error)?],
        )
        .map_err(error)?;
        Ok(Self(path))
    }

    // Each change reads the latest document under the same lock as the write.
    fn run(&self, change: Option<Change>, now: NaiveDateTime) -> Result<serde_json::Value> {
        let mut db = Connection::open(&self.0).map_err(error)?;
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(error)?;
        let raw: String = tx
            .query_row("SELECT data FROM planner WHERE id=1", [], |row| row.get(0))
            .map_err(error)?;
        let mut planner: Planner = serde_json::from_str(&raw).map_err(error)?;
        let reset = planner.refresh(now);
        let dirty = reset || change.is_some();
        if let Some(change) = change {
            planner.apply(change, now)?;
        }
        if dirty {
            tx.execute(
                "UPDATE planner SET data=?1 WHERE id=1",
                [serde_json::to_string(&planner).map_err(error)?],
            )
            .map_err(error)?;
        }
        let snapshot = planner.snapshot(now.date())?;
        tx.commit().map_err(error)?;
        Ok(snapshot)
    }
}

pub fn initialize(app: &App) -> Result<()> {
    let dir = app.path().app_local_data_dir().map_err(error)?;
    std::fs::create_dir_all(&dir).map_err(error)?;
    app.manage(Database::open(dir.join("planner.sqlite3"))?);
    let handle = app.handle().clone();
    // Re-read on minute boundaries, including the first tick after sleep.
    std::thread::spawn(move || {
        let mut minute = -1;
        loop {
            std::thread::sleep(Duration::from_secs(1));
            let current = Local::now().timestamp() / 60;
            if minute != current {
                minute = current;
                if let Err(err) = reminders::tick(&handle) {
                    eprintln!("Reminder failed: {err}");
                }
                if !handle.webview_windows().is_empty() {
                    let _ = handle.emit("planner-clock", ());
                }
            }
        }
    });
    Ok(())
}

#[tauri::command]
pub(crate) fn read_planner(db: State<'_, Database>) -> Result<serde_json::Value> {
    db.run(None, Local::now().naive_local())
}

#[tauri::command]
pub(crate) fn update_planner(
    app: AppHandle,
    db: State<'_, Database>,
    change: Change,
) -> Result<serde_json::Value> {
    let snapshot = db.run(Some(change), Local::now().naive_local())?;
    let _ = app.emit("planner-changed", ());
    Ok(snapshot)
}
