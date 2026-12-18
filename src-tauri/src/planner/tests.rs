use super::*;
use serde_json::json;

fn at(time: &str) -> NaiveDateTime {
    format!("2026-12-18T{time}:00").parse().unwrap()
}

#[test]
fn steps_keep_labels_and_sync_completion() {
    let mut planner = Planner::default();
    for change in [
        json!({"type":"add_task","title":"Portfolio"}),
        json!({"type":"add_step","id":1}),
        json!({"type":"add_step","id":1}),
        json!({"type":"set_expanded","id":1,"expanded":true}),
        json!({"type":"rename_step","id":1,"step":2,"label":"Design"}),
        json!({"type":"set_expanded","id":1,"expanded":false}),
        json!({"type":"set_task_done","id":1,"done":true}),
    ] {
        planner
            .apply(serde_json::from_value(change).unwrap(), at("12:00"))
            .unwrap();
    }
    assert!(planner.tasks[0].steps.iter().all(|step| step.done));
    assert_eq!(planner.tasks[0].steps[0].label, "Design");
    for done in [false, true, false] {
        planner
            .apply(
                Change::SetStepDone {
                    id: 1,
                    step: 2,
                    done,
                },
                at("12:00"),
            )
            .unwrap();
        assert_eq!(planner.tasks[0].done, done);
    }
    assert_eq!(
        planner.snapshot(at("12:00").date()).unwrap()["tasks"][0]["percent"],
        50
    );
}

#[test]
fn deadline_order_and_completed_last() {
    let mut planner = Planner::default();
    let now = at("10:00");
    for id in 1..=6 {
        planner
            .apply(
                Change::AddTask {
                    title: id.to_string(),
                },
                now,
            )
            .unwrap();
    }
    for (id, day) in [(1, 17), (2, 19), (3, 16), (4, 21)] {
        planner
            .apply(
                Change::SetDeadline {
                    id,
                    deadline: NaiveDate::from_ymd_opt(2026, 12, day),
                },
                now,
            )
            .unwrap();
    }
    planner
        .apply(Change::SetTaskDone { id: 3, done: true }, now)
        .unwrap();
    planner.sort = Sort::Deadline;
    let data = planner.snapshot(now.date()).unwrap();
    let tasks = data["tasks"].as_array().unwrap();
    let ids: Vec<_> = tasks.iter().map(|t| t["id"].as_u64().unwrap()).collect();
    assert_eq!(ids, [1, 2, 4, 6, 5, 3]);
    assert_eq!(tasks[0]["overdue"], true);
    assert_eq!(tasks[1]["due_soon"], true);
    assert_eq!(tasks[5]["overdue"], false);
}

#[test]
fn sqlite_preserves_settings_and_resets_only_daily_items() {
    let path = std::env::temp_dir().join(format!(
        "planner-{}-{}.sqlite3",
        std::process::id(),
        Local::now().timestamp_micros()
    ));
    let db = Database::open(path.clone()).unwrap();
    for change in [
        Change::AddDaily {
            title: "Draw".into(),
        },
        Change::SetDailyDone { id: 1, done: true },
        Change::SetResetTime {
            time: "04:00:00".parse().unwrap(),
        },
        Change::SetLanguage {
            language: Language::En,
        },
        Change::AddNote {
            text: "First".into(),
        },
        Change::AddNote {
            text: "Second".into(),
        },
    ] {
        db.run(Some(change), at("02:00")).unwrap();
    }
    assert!(
        db.run(
            Some(Change::DeleteNote {
                id: 2,
                confirmed: false
            }),
            at("03:00")
        )
        .is_err()
    );
    let reopened = Database::open(path.clone()).unwrap();
    assert_eq!(
        reopened.run(None, at("03:59")).unwrap()["daily"][0]["done"],
        true
    );
    let data = reopened.run(None, at("04:00")).unwrap();
    assert_eq!(data["daily"][0]["done"], false);
    assert_eq!(data["notes"][1]["text"], "First");
    assert_eq!(data["language"], "en");
    std::fs::remove_file(path).unwrap();
}

#[test]
fn events_survive_legacy_data_and_follow_calendar_days() {
    let mut legacy = serde_json::to_value(Planner::default()).unwrap();
    legacy.as_object_mut().unwrap().remove("events");
    let mut planner: Planner = serde_json::from_value(legacy).unwrap();
    for date in ["2026-12-17", "2026-12-19", "2026-12-18"] {
        let change = serde_json::from_value(json!({
            "type":"add_event", "title":"Concert", "description":"Hall A", "date":date
        }))
        .unwrap();
        planner.apply(change, at("23:59")).unwrap();
    }
    let saved = serde_json::to_string(&planner).unwrap();
    let view = planner.snapshot(at("23:59").date()).unwrap();
    assert_eq!(view["events"][0]["id"], 3);
    assert_eq!(view["events"][1]["tomorrow"], true);
    assert_eq!(view["events"][2]["past"], true);
    let mut reopened: Planner = serde_json::from_str(&saved).unwrap();
    let tomorrow = at("23:59").date().succ_opt().unwrap();
    let view = serde_json::from_str::<Planner>(&saved)
        .unwrap()
        .snapshot(tomorrow)
        .unwrap();
    assert_eq!(view["events"][0]["tomorrow"], false);
    assert_eq!(view["events"][0]["description"], "Hall A");
    reopened
        .apply(
            Change::EditEvent {
                id: 2,
                title: "New".into(),
                description: String::new(),
                date: tomorrow,
                time: None,
                reminder: None,
            },
            at("23:59"),
        )
        .unwrap();
    assert_eq!(reopened.events[1].title, "New");
    reopened
        .apply(
            Change::DeleteEvent {
                id: 2,
                confirmed: true,
            },
            at("23:59"),
        )
        .unwrap();
    assert_eq!(reopened.events.len(), 2);
}

#[test]
fn editing_task_keeps_progress_on_retained_steps() {
    let mut planner = Planner::default();
    let now = at("12:00");
    for change in [
        json!({"type":"add_task","title":"Draft"}),
        json!({"type":"add_step","id":1}),
        json!({"type":"add_step","id":1}),
        json!({"type":"set_task_done","id":1,"done":true}),
        json!({"type":"edit_task","id":1,"title":"Final","deadline":"2026-12-19",
               "expanded":true,"steps":[{"id":3,"label":"Keep"},{"id":null,"label":"New"}]}),
    ] {
        planner
            .apply(serde_json::from_value(change).unwrap(), now)
            .unwrap();
    }
    let task = &planner.snapshot(now.date()).unwrap()["tasks"][0];
    assert_eq!(task["title"], "Final");
    assert_eq!(task["deadline"], "2026-12-19");
    assert_eq!(task["steps"][0], json!({"id":3,"label":"Keep","done":true}));
    assert_eq!(task["steps"][1]["done"], false);
    assert_eq!(task["percent"], 50);
    assert_eq!(task["done"], false);
}
