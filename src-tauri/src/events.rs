//! The editor selection is independent of which events own a clock or an alert.
use crate::{config, desktop, preview_clock, refresh, Engine};
use tauri::{AppHandle, Manager};

pub fn select_event(app: &AppHandle, id: u32) -> Result<(), String> {
    manage_event(app.clone(), "select".into(), Some(id))
}

#[tauri::command]
pub fn manage_event(app: AppHandle, action: String, event_id: Option<u32>) -> Result<(), String> {
    let e = app.state::<Engine>();
    let mut i = e.inner.lock().unwrap();
    if i.alert.is_some() {
        return Err("当前提醒尚未结束。".into());
    }
    let mut next = i.saved.clone();
    let en = next.language == "en";
    let id = event_id.unwrap_or(next.id);
    let missing = if en {
        "This event no longer exists."
    } else {
        "该事件已不存在。"
    };
    match action.as_str() {
        "select" => {
            if !next.select(id) {
                return Err(missing.into());
            }
        }
        "add" => {
            let previous = &next.settings;
            let mut settings = crate::example(en);
            settings.voice = previous.voice.clone();
            settings.muted = previous.muted;
            settings.speed = previous.speed;
            settings.short_pause_ms = previous.short_pause_ms;
            settings.long_pause_ms = previous.long_pause_ms;
            settings.volume = previous.volume;
            settings.strong = previous.strong;
            settings.alarm_sound = previous.alarm_sound.clone();
            settings.pulse = previous.pulse;
            settings.scale = previous.scale;
            settings.soon_before = previous.soon_before;
            settings.urgent_before = previous.urgent_before;
            settings.phrase = previous.phrase.clone();
            settings.per_state_phrases = previous.per_state_phrases;
            settings.phrases_by_state = previous.phrases_by_state.clone();
            settings.steps.clear();
            settings.plan.next_step.clear();
            settings.plan.variables.clear();
            for r in &mut settings.plan.reminders {
                r.template = match (en, r.before == 0) {
                    (true, true) => "Time is up! Check the result for {task}.",
                    (true, false) => "{task}, {remaining} remaining. {nextStep}.",
                    (false, true) => "时间到了！请确认{任务}的完成情况。",
                    (false, false) => "{任务}还剩{剩余时间}，请{下一步}。",
                }
                .into();
            }
            let added = next.add(settings);
            if added == 0 {
                return Err(if en {
                    "Could not add an event."
                } else {
                    "无法新增事件。"
                }
                .into());
            }
            next.settings.plan.title = if en {
                format!("New event {added}")
            } else {
                format!("新事件 {added}")
            };
            config::validate(&next.settings)?;
        }
        "remove" => {
            if i.owner == Some(id) && !i.busy.is_empty() || !next.remove(id) {
                return Err(if en {
                    "Stop the event first and keep at least one event."
                } else {
                    "请先结束事件或停止试听，并至少保留一个事件。"
                }
                .into());
            }
        }
        _ => return Err(missing.into()),
    }
    config::save(&next)?;
    i.saved = next;
    if action == "remove" {
        i.warmed.remove(&id);
    }
    drop(i);
    preview_clock::dismiss(&app);
    refresh(&app);
    Ok(())
}

pub fn end_task(app: &AppHandle, id: u32) -> Result<(), String> {
    let e = app.state::<Engine>();
    {
        let mut i = e.inner.lock().unwrap();
        if i.saved.event(id).is_some_and(|e| e.awaiting.is_some())
            || ((i.busy == "formal" || i.alert.is_some()) && i.owner == Some(id))
        {
            return Err(if i.saved.language == "en" {
                "Dismiss the alert first."
            } else {
                "请先解除当前警报。"
            }
            .into());
        }
        let mut next = i.saved.clone();
        if !next.select(id) {
            return Ok(());
        }
        next.running = false;
        next.checked = None;
        next.pending = None;
        config::save(&next)?;
        i.saved = next;
        i.warmed.remove(&id);
        if i.owner == Some(id) {
            i.ticket += 1;
            i.busy.clear();
            i.owner = None;
        }
    }
    preview_clock::dismiss(app);
    desktop::place(app, false);
    desktop::open(app);
    Ok(())
}
