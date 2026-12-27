use crate::{notify, refresh, Engine};
use std::{
    sync::atomic::Ordering,
    thread,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition};
use windows_sys::Win32::{
    Foundation::{POINT, RECT},
    UI::WindowsAndMessaging::{GetCursorPos, GetWindowRect},
};

pub fn open(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        // Do not replace the editor draft when restoring an existing window.
        refresh(app);
    }
}

pub fn place(app: &AppHandle, reset: bool) {
    let Some(w) = app.get_webview_window("clock") else {
        return;
    };
    let e = app.state::<Engine>();
    let (running, scale, pos) = {
        let i = e.inner.lock().unwrap();
        (i.saved.running, i.saved.settings.scale, i.saved.position)
    };
    if !running {
        let _ = w.hide();
        return;
    }
    let _ = w.set_size(LogicalSize::new(
        (610. * scale).round(),
        (316. * scale).round(),
    ));
    let screens = w.available_monitors().unwrap_or_default();
    let size = w.outer_size().unwrap_or_default();
    let saved = pos.filter(|&(x, y)| {
        !reset
            && screens.iter().any(|m| {
                let a = m.position();
                let b = m.size();
                x + (size.width as i32) / 2 >= a.x
                    && x + (size.width as i32) / 2 < a.x + b.width as i32
                    && y + (size.height as i32) / 2 >= a.y
                    && y + (size.height as i32) / 2 < a.y + b.height as i32
            })
    });
    let point = saved.or_else(|| {
        w.primary_monitor().ok().flatten().map(|m| {
            let a = m.work_area();
            (
                a.position.x + a.size.width as i32 - size.width as i32 - 8,
                a.position.y + 12,
            )
        })
    });
    if let Some((x, y)) = point {
        let _ = w.set_position(PhysicalPosition::new(x, y));
    }
    if !w.is_visible().unwrap_or(false) {
        let _ = w.set_ignore_cursor_events(true);
        let _ = w.show();
    }
}
#[derive(Default)]
struct Dwell {
    since: Option<Instant>,
}
impl Dwell {
    fn active(&mut self, inside: bool, now: Instant) -> bool {
        if !inside {
            self.since = None;
            return false;
        }
        now.saturating_duration_since(*self.since.get_or_insert(now)) >= Duration::from_secs(3)
    }
}
pub fn track(app: AppHandle) {
    thread::spawn(move || {
        let Some(w) = app.get_webview_window("clock") else {
            return;
        };
        let Ok(hwnd) = w.hwnd() else { return };
        let mut dwell = Dwell::default();
        let mut active = false;
        let mut check_screen = Instant::now();
        let mut last_monitors = String::new();
        loop {
            let e = app.state::<Engine>();
            if e.closing.load(Ordering::Acquire) {
                break;
            }
            let running = { e.inner.lock().unwrap().saved.running };
            let mut p = POINT::default();
            let mut r = RECT::default();
            let inside = running
                && unsafe { GetCursorPos(&mut p) != 0 && GetWindowRect(hwnd.0 as _, &mut r) != 0 }
                && {
                    let x = (r.right - r.left) * 29 / 610;
                    let y = (r.bottom - r.top) * 18 / 316;
                    p.x >= r.left + x && p.x < r.right - x && p.y >= r.top + y && p.y < r.bottom - y
                };
            let target = dwell.active(inside, Instant::now());
            if target != active {
                match w.set_ignore_cursor_events(!target) {
                    Ok(()) => {
                        active = target;
                        let _ = w.emit("interactive", active);
                    }
                    Err(err) => notify(&app, &err.to_string()),
                }
            }
            if running && check_screen.elapsed() > Duration::from_secs(3) {
                check_screen = Instant::now();
                let geometry = format!("{:?}", w.available_monitors().ok());
                if !last_monitors.is_empty() && last_monitors != geometry {
                    place(&app, false);
                }
                last_monitors = geometry;
            }
            thread::sleep(Duration::from_millis(if running { 16 } else { 160 }));
        }
    });
}

#[tauri::command]
pub fn window_action(app: AppHandle, action: String, amount: Option<f64>) -> Result<(), String> {
    let e = app.state::<Engine>();
    match action.as_str() {
        "edit" => {
            open(&app);
            return Ok(());
        }
        "home" => {
            place(&app, true);
            return Ok(());
        }
        "complete" => {
            crate::end_task(&app);
            return Ok(());
        }
        "close" => {
            crate::close_editor(&app);
            return Ok(());
        }
        "quit" => {
            crate::quit(&app);
            return Ok(());
        }
        _ => {}
    }
    {
        let mut i = e.inner.lock().unwrap();
        let s = &mut i.saved.settings;
        match action.as_str() {
            "lock" => s.locked = !s.locked,
            "mute" => i.toggle_mute(),
            "resize" if !s.locked => {
                s.scale = ((s.scale + amount.unwrap_or(0.05)) * 100.)
                    .round()
                    .clamp(45., 165.)
                    / 100.
            }
            "step" => {
                if let Some(idx) = s
                    .steps
                    .iter()
                    .position(|x| !x.done && !x.text.trim().is_empty())
                {
                    s.steps[idx].done = true;
                    s.plan.next_step = crate::config::active_step(s);
                    if let Err(err) = crate::config::validate(s) {
                        s.steps[idx].done = false;
                        s.plan.next_step = crate::config::active_step(s);
                        return Err(err);
                    }
                    i.warmed = None;
                }
            }
            _ => return Ok(()),
        }
        crate::config::save(&i.saved)?;
    }
    if action == "resize" {
        place(&app, false)
    }
    refresh(&app);
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pass_through_requires_continuous_hover() {
        let mut d = Dwell::default();
        let a = Instant::now();
        let t = |ms| a + Duration::from_millis(ms);
        assert!(!d.active(true, a));
        assert!(!d.active(true, t(2999)));
        assert!(d.active(true, t(3000)));
        assert!(!d.active(false, t(3001)));
        assert!(!d.active(true, t(3002)));
        assert!(!d.active(true, t(6001)));
        assert!(!d.active(false, t(6002)));
        assert!(!d.active(true, t(8800)));
        assert!(d.active(true, t(11800)));
    }
}
