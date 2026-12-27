use crate::{compose, config, desktop, notify, now, play, refresh, rules, Engine, Inner, Playback};
use std::{sync::atomic::Ordering, thread, time::Duration};
use tauri::{AppHandle, Emitter, Manager};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Due {
    pub id: u32,
    pub index: usize,
    pub at: i64,
}

// Each event retains its newest missed stage while another event owns the
// speakers or screens. Switching the editor never changes dispatch order.
impl Inner {
    fn collect_due(&mut self, t: i64) -> bool {
        let active = if self.busy == "formal" {
            self.owner
        } else {
            None
        };
        let mut changed = false;
        for event in self.saved.events_mut().filter(|event| event.running) {
            let plan = &event.settings.plan;
            let due = rules::due(plan, event.checked, t);
            event.checked = Some(t.max(event.checked.unwrap_or(t)));
            if let Some((idx, at)) = due {
                changed = true;
                if active == Some(event.id) {
                    // Do not interrupt a dismissal that someone is typing. A
                    // deadline may supersede this event's earlier spoken line.
                    if self.alert.is_some() || at != plan.deadline {
                        continue;
                    }
                    self.ticket += 1;
                    self.owner = None;
                    self.busy.clear();
                    self.warmed.remove(&event.id);
                }
                event.pending = Some((idx, at));
            }
        }
        changed
    }

    fn queued(&self) -> Option<Due> {
        if self.busy == "formal" {
            return None;
        }
        self.saved
            .events()
            .filter(|event| event.running)
            .filter_map(|event| {
                let (index, at) = event.pending?;
                Some(Due {
                    id: event.id,
                    index,
                    at,
                })
            })
            .min_by_key(|item| (item.at, item.id))
    }
    fn upcoming(&self, t: i64) -> Option<Due> {
        if !self.busy.is_empty() {
            return None;
        }
        self.saved
            .events()
            .filter(|event| {
                event.running && !event.settings.muted && event.settings.plan.deadline > t
            })
            .filter_map(|event| {
                let (index, at) = rules::next_due(&event.settings.plan, t)?;
                (at - t <= 180000 && self.warmed.get(&event.id) != Some(&(index, at))).then_some(
                    Due {
                        id: event.id,
                        index,
                        at,
                    },
                )
            })
            .min_by_key(|item| (item.at, item.id))
    }
}

pub fn schedule(app: AppHandle) {
    thread::spawn(move || loop {
        thread::sleep(Duration::from_millis(90));
        let e = app.state::<Engine>();
        if e.closing.load(Ordering::Acquire) {
            break;
        }
        let t = now();
        let mut i = e.inner.lock().unwrap();
        if !i.saved.any_running() {
            continue;
        }
        let changed = i.collect_due(t);
        if changed || t - i.last_write >= 30000 {
            let _ = config::save(&i.saved);
            i.last_write = t;
        }
        if let Some(job) = i.queued() {
            let s = i.saved.event(job.id).unwrap().settings.clone();
            drop(i);
            let _ = app.emit_to(desktop::label(job.id), "pulse", ());
            let msg = compose(&s).and_then(|p| {
                let r = p.reminders.get(job.index).ok_or("未找到对应的提醒。")?;
                rules::render(&p, r, if t - job.at < 1000 { job.at } else { t })
            });
            match msg {
                Ok(text) => {
                    let _ = play(&app, s, text, Playback::Formal(job));
                }
                Err(err) => {
                    let mut i = e.inner.lock().unwrap();
                    if let Some(a) = i.saved.event_mut(job.id) {
                        if a.pending == Some((job.index, job.at)) {
                            a.pending = None;
                        }
                    }
                    let _ = config::save(&i.saved);
                    drop(i);
                    notify(&app, &err);
                    refresh(&app);
                }
            }
            continue;
        }
        if let Some(job) = i.upcoming(t) {
            i.warmed.insert(job.id, (job.index, job.at));
            let s = i.saved.event(job.id).unwrap().settings.clone();
            let app = app.clone();
            thread::spawn(move || {
                if let Ok(text) =
                    compose(&s).and_then(|p| rules::render(&p, &p.reminders[job.index], job.at))
                {
                    let e = app.state::<Engine>();
                    let _ = e.voice.prepare_if(&text, &s.voice, s.rhythm(), || {
                        let i = e.inner.lock().unwrap();
                        i.warmed.get(&job.id) == Some(&(job.index, job.at))
                    });
                }
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Settings;
    fn two_timers() -> Inner {
        let mut i = Inner::default();
        i.saved.add(Settings::default());
        for e in i.saved.events_mut() {
            e.settings.plan.started_at = 1000;
            e.settings.plan.deadline = 100000;
            e.running = true;
            e.checked = Some(99000);
        }
        i
    }
    #[test]
    fn simultaneous_deadlines_survive_selection_a_busy_alarm_and_restart() {
        let mut i = two_timers();
        assert!(i.collect_due(100010));
        assert_eq!(i.queued().unwrap().id, 1);
        i.saved.event_mut(1).unwrap().pending = None;
        i.owner = Some(1);
        i.busy = "formal".into();
        assert!(i.saved.select(1));
        assert!(i.queued().is_none());
        assert!(!i.collect_due(110000));
        i.saved = serde_json::from_slice(&serde_json::to_vec(&i.saved).unwrap()).unwrap();
        i.busy.clear();
        assert_eq!(i.queued().unwrap().id, 2);
        i.saved.event_mut(2).unwrap().pending = None;
        assert!(!i.collect_due(110090));
        assert!(i.queued().is_none());
    }
    #[test]
    fn prefetch_and_mute_respect_owners() {
        let mut i = two_timers();
        let job = i.upcoming(90000).unwrap();
        assert_eq!(job.id, 1);
        i.warmed.insert(job.id, (job.index, job.at));
        assert_eq!(i.upcoming(90000).unwrap().id, 2);
        i.owner = Some(1);
        i.busy = "formal".into();
        i.toggle_mute(2);
        assert!(!i.muted.load(Ordering::Acquire));
        i.toggle_mute(1);
        assert!(i.muted.load(Ordering::Acquire));
    }
    #[test]
    fn a_newer_stage_replaces_only_its_own_waiting_message() {
        let mut i = two_timers();
        i.saved.event_mut(2).unwrap().pending = Some((0, 2010));
        i.saved.event_mut(1).unwrap().pending = Some((0, 3010));
        i.saved.event_mut(1).unwrap().settings.plan.deadline = 200000;
        i.collect_due(100010);
        assert_eq!(i.queued().unwrap().id, 1);
        assert_eq!(i.saved.event(2).unwrap().pending.unwrap().1, 100000);
        i.saved.event_mut(1).unwrap().running = false;
        assert_eq!(i.queued().unwrap().id, 2);
    }
}
