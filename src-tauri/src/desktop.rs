use crate::{notify, refresh, Engine};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{atomic::Ordering, mpsc},
    thread,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use windows_sys::Win32::{
    Foundation::{HWND, POINT, RECT},
    UI::HiDpi::{SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2},
    UI::WindowsAndMessaging::{
        GetCursorPos, GetWindowRect, SetWindowPos, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOZORDER,
    },
};

pub fn label(id: u32) -> String {
    if id == 1 {
        "clock".into()
    } else {
        format!("clock-{id}")
    }
}

pub fn clock_id(name: &str) -> Option<u32> {
    if name == "clock" {
        return Some(1);
    }
    let id = name.strip_prefix("clock-")?.parse::<u32>().ok()?;
    (id > 1 && label(id) == name).then_some(id)
}

pub fn open(app: &AppHandle) {
    if crate::alert_active(app) {
        return;
    }
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        // Do not replace the editor draft when restoring an existing window.
        refresh(app);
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

// All rectangles are in physical desktop coordinates, including negative origins.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Rect {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

impl Rect {
    fn overlap(self, other: Self) -> i64 {
        let w = (self.x + self.w).min(other.x + other.w) - self.x.max(other.x);
        let h = (self.y + self.h).min(other.y + other.h) - self.y.max(other.y);
        i64::from(w.max(0)) * i64::from(h.max(0))
    }
    fn under(self, p: POINT) -> bool {
        let dx = self.w * 29 / 610;
        let dy = self.h * 18 / 316;
        p.x >= self.x + dx
            && p.x < self.x + self.w - dx
            && p.y >= self.y + dy
            && p.y < self.y + self.h - dy
    }
}

struct Screen {
    work: Rect,
    dpi: f64,
}
impl Screen {
    fn dimensions(&self, scale: f64) -> (i32, i32) {
        (
            ((610. * scale).round() * self.dpi).round() as i32,
            ((316. * scale).round() * self.dpi).round() as i32,
        )
    }
    fn restore(&self, scale: f64, (x, y): (i32, i32), actual: Option<Rect>) -> Option<Rect> {
        let (w, h) = self.dimensions(scale);
        let a = self.work;
        // Choose the monitor by the clock's current center. An enlarged
        // clock at a display seam should not suddenly jump to its neighbor.
        let before = actual.unwrap_or(Rect { x, y, w, h });
        let cx = i64::from(x) + i64::from(before.w / 2);
        let cy = i64::from(y) + i64::from(before.h / 2);
        if !(i64::from(a.x)..i64::from(a.x + a.w)).contains(&cx)
            || !(i64::from(a.y)..i64::from(a.y + a.h)).contains(&cy)
        {
            return None;
        }
        if actual.is_some() && (w, h) == (before.w, before.h) {
            return actual;
        }
        Some(Rect {
            x: x.clamp(a.x, a.x + (a.w - w).max(0)),
            y: y.clamp(a.y, a.y + (a.h - h).max(0)),
            w,
            h,
        })
    }
}

// Scan down from the top right, using every occupied edge as a possible
// break. This also packs clocks with different scales on mixed-DPI displays.
fn vacant(screens: &[Screen], scale: f64, used: &[Rect]) -> Option<Rect> {
    let mut best = None;
    let mut penalty = i64::MAX;
    for screen in screens {
        let a = screen.work;
        let (w, h) = screen.dimensions(scale);
        let right = a.x + (a.w - w).max(0);
        let bottom = a.y + (a.h - h).max(0);
        // Prefer a small gap, but use an exact fit before considering overlap.
        for gap in [8, 0] {
            let mut columns = vec![(right - gap).max(a.x), a.x];
            let mut rows = vec![(a.y + gap * 3 / 2).min(bottom), bottom];
            for r in used.iter().filter(|r| a.overlap(**r) > 0) {
                columns.push((r.x - w - gap).clamp(a.x, right));
                rows.push((r.y + r.h + gap).clamp(a.y, bottom));
            }
            columns.sort_unstable_by(|a, b| b.cmp(a));
            columns.dedup();
            rows.sort_unstable();
            rows.dedup();
            for x in columns {
                for &y in &rows {
                    let r = Rect { x, y, w, h };
                    let cost = used.iter().map(|&b| r.overlap(b)).sum::<i64>()
                        + i64::from(w) * i64::from(h)
                        - r.overlap(a);
                    if cost == 0 {
                        return Some(r);
                    }
                    if cost < penalty {
                        best = Some(r);
                        penalty = cost;
                    }
                }
            }
        }
    }
    best
}

struct Clock {
    window: WebviewWindow,
    hwnd: HWND,
    dwell: Dwell,
    active: bool,
}

impl Clock {
    fn create(app: &AppHandle, id: u32) -> Result<Self, String> {
        let name = label(id);
        let window = if let Some(w) = app.get_webview_window(&name) {
            w
        } else {
            WebviewWindowBuilder::new(
                app,
                name,
                WebviewUrl::App(format!("index.html?view=clock&event={id}").into()),
            )
            .title(format!("迫在眉睫 · 桌面时钟 {id}"))
            .decorations(false)
            .shadow(false)
            .transparent(true)
            .skip_taskbar(true)
            .always_on_top(true)
            .resizable(false)
            .focused(false)
            .visible(false)
            .inner_size(530., 275.)
            .build()
            .map_err(|e| e.to_string())?
        };
        let hwnd = window.hwnd().map_err(|e| e.to_string())?.0;
        window
            .set_ignore_cursor_events(true)
            .map_err(|e| e.to_string())?;
        Ok(Self {
            window,
            hwnd,
            dwell: Dwell::default(),
            active: false,
        })
    }

    fn bounds(&self) -> Option<Rect> {
        let mut r = RECT::default();
        (unsafe { GetWindowRect(self.hwnd, &mut r) } != 0).then(|| Rect {
            x: r.left,
            y: r.top,
            w: r.right - r.left,
            h: r.bottom - r.top,
        })
    }

    fn position(&self, r: Rect, show: bool) -> Result<(), String> {
        let flags = SWP_NOACTIVATE | if show { 0 } else { SWP_NOZORDER };
        // A first move to a different DPI can cause a size correction in Tao.
        for _ in 0..2 {
            if unsafe { SetWindowPos(self.hwnd, HWND_TOPMOST, r.x, r.y, r.w, r.h, flags) } == 0 {
                return Err(std::io::Error::last_os_error().to_string());
            }
            if self.bounds() == Some(r) {
                break;
            }
        }
        // Tao rebuilds the Win32 styles when click-through changes. Showing
        // only with SWP_SHOWWINDOW leaves Tao's VISIBLE flag unset, so the
        // first hover would hide the clock. Set geometry first, then let
        // the framework own visibility, just as it does in close().
        if show {
            self.window.show().map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    fn hover(&mut self, app: &AppHandle, cursor: Option<POINT>, now: Instant) {
        let inside = cursor.is_some_and(|p| self.bounds().is_some_and(|r| r.under(p)));
        let target = self.dwell.active(inside, now);
        if target == self.active {
            return;
        }
        match self.window.set_ignore_cursor_events(!target) {
            Ok(()) => {
                self.active = target;
                let _ = app.emit_to(self.window.label(), "interactive", target);
            }
            Err(e) => notify(app, &e.to_string()),
        }
    }

    fn close(&self, app: &AppHandle) {
        let _ = self.window.hide();
        if self.window.label() == "clock" {
            let _ = self.window.set_ignore_cursor_events(true);
            let _ = app.emit_to("clock", "interactive", false);
        } else {
            let _ = self.window.destroy();
        }
    }
}

struct Layout {
    id: u32,
    scale: f64,
    position: Option<(i32, i32)>,
}

fn reconcile(app: &AppHandle, clocks: &mut BTreeMap<u32, Clock>, home: &BTreeSet<u32>) {
    // Snapshot only geometry. Never call Tao or construct a WebView under
    // the engine mutex; window events also access this state.
    let engine = app.state::<Engine>();
    let mut items: Vec<_> = {
        let i = engine.inner.lock().unwrap();
        i.saved
            .events()
            .filter(|e| e.running)
            .map(|e| Layout {
                id: e.id,
                scale: e.settings.scale,
                position: e.position,
            })
            .collect()
    };
    clocks.retain(|id, clock| {
        if !items.iter().any(|e| e.id == *id) {
            clock.close(app);
            return false;
        }
        clock.bounds().is_some()
    });
    if items.is_empty() {
        return;
    }
    let Ok(mut monitors) = app.available_monitors() else {
        return;
    };
    monitors.sort_by_key(|m| {
        (
            m.position().x != 0 || m.position().y != 0,
            m.position().x,
            m.position().y,
        )
    });
    let screens: Vec<_> = monitors
        .iter()
        .map(|m| {
            let a = m.work_area();
            Screen {
                work: Rect {
                    x: a.position.x,
                    y: a.position.y,
                    w: a.size.width as i32,
                    h: a.size.height as i32,
                },
                dpi: m.scale_factor(),
            }
        })
        .collect();
    if screens.is_empty() {
        return;
    }
    // Existing clocks own their positions. Place a new/reset clock around them.
    items.sort_by_key(|e| {
        (
            home.contains(&e.id),
            !clocks.contains_key(&e.id),
            e.position.is_none(),
            e.id,
        )
    });
    let mut used = Vec::<Rect>::new();
    for item in items {
        if engine.closing.load(Ordering::Acquire) {
            return;
        }
        let id = item.id;
        let actual = clocks.get(&id).and_then(Clock::bounds);
        let saved = actual.map(|r| (r.x, r.y)).or(item.position);
        let target = if home.contains(&id) {
            vacant(&screens[..1], item.scale, &used)
        } else {
            saved
                .and_then(|pos| {
                    screens
                        .iter()
                        .find_map(|s| s.restore(item.scale, pos, actual))
                })
                .filter(|&r| actual.is_some() || used.iter().all(|&u| r.overlap(u) == 0))
                .or_else(|| vacant(&screens, item.scale, &used))
        };
        let Some(target) = target else { continue };
        if actual == Some(target) {
            used.push(target);
            continue;
        }
        let clock = if let Some(clock) = clocks.get(&id) {
            clock
        } else {
            match Clock::create(app, id) {
                Ok(clock) => {
                    // Starting WebView2 can outlive the original request.
                    let still_running = {
                        engine
                            .inner
                            .lock()
                            .unwrap()
                            .saved
                            .event(id)
                            .is_some_and(|e| e.running)
                    };
                    if !still_running || engine.closing.load(Ordering::Acquire) {
                        clock.close(app);
                        continue;
                    }
                    clocks.entry(id).or_insert(clock)
                }
                Err(err) => {
                    notify(app, &err);
                    continue;
                }
            }
        };
        if let Err(err) = clock.position(target, actual.is_none()) {
            notify(app, &err);
            clock.close(app);
            clocks.remove(&id);
            continue;
        }
        used.push(clock.bounds().unwrap_or(target));
    }
}

struct Requests(mpsc::Sender<Option<u32>>);

fn request(app: &AppHandle, home: Option<u32>) {
    if app.try_state::<Requests>().is_none() {
        track(app.clone());
    }
    let _ = app.state::<Requests>().0.send(home);
}

pub fn place(app: &AppHandle, reset: bool) {
    let home = reset.then(|| app.state::<Engine>().inner.lock().unwrap().saved.id);
    request(app, home);
}

pub fn track(app: AppHandle) {
    let (send, receive) = mpsc::channel();
    if !app.manage(Requests(send)) {
        return;
    }
    // One worker for all clocks. Creation in a synchronous Tauri command on
    // the WebView2 UI thread can deadlock. Slider updates are coalesced.
    thread::spawn(move || {
        unsafe {
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        }
        let mut clocks = BTreeMap::<u32, Clock>::new();
        let mut last_check = Instant::now();
        let mut initial = true;
        let engine = app.state::<Engine>();
        while !engine.closing.load(Ordering::Acquire) {
            let wait = if initial {
                0
            } else if clocks.is_empty() {
                250
            } else {
                16
            };
            let mut homes = BTreeSet::new();
            let requested = match receive.recv_timeout(Duration::from_millis(wait)) {
                Ok(home) => {
                    homes.extend(home);
                    homes.extend(receive.try_iter().flatten());
                    true
                }
                Err(mpsc::RecvTimeoutError::Timeout) => false,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            };
            if initial || requested || last_check.elapsed() >= Duration::from_secs(3) {
                last_check = Instant::now();
                initial = false;
                reconcile(&app, &mut clocks, &homes);
            }
            if clocks.is_empty() {
                continue;
            }
            let mut p = POINT::default();
            let cursor =
                (!crate::alert_active(&app) && unsafe { GetCursorPos(&mut p) } != 0).then_some(p);
            let now = Instant::now();
            for clock in clocks.values_mut() {
                clock.hover(&app, cursor, now)
            }
        }
    });
}

#[tauri::command]
pub fn window_action(
    app: AppHandle,
    action: String,
    amount: Option<f64>,
    event_id: Option<u32>,
) -> Result<(), String> {
    let e = app.state::<Engine>();
    if action != "quit" && crate::alert_active(&app) {
        return Err("当前提醒尚未结束。".into());
    }
    let id = event_id.unwrap_or_else(|| {
        let i = e.inner.lock().unwrap();
        if action == "mute" {
            i.owner.unwrap_or(i.saved.id)
        } else {
            i.saved.id
        }
    });
    match action.as_str() {
        "edit" => {
            if event_id.is_some() {
                crate::select_event(&app, id)?;
            }
            open(&app);
            return Ok(());
        }
        "home" => {
            request(&app, Some(id));
            return Ok(());
        }
        "complete" => return crate::end_task(&app, id),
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
        let Some(event) = i.saved.event_mut(id) else {
            return Ok(());
        };
        let s = &mut event.settings;
        match action.as_str() {
            "lock" => s.locked = !s.locked,
            "mute" => i.toggle_mute(id),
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
                    i.warmed.remove(&id);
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
    fn clock_labels_do_not_match_previews_or_alerts() {
        for id in [1, 2, 42, u32::MAX] {
            assert_eq!(clock_id(&label(id)), Some(id))
        }
        for name in [
            "clock-0",
            "clock-1",
            "clock-preview",
            "clock-002",
            "clock-+2",
            "main",
            "alarm-2-0",
        ] {
            assert_eq!(clock_id(name), None);
        }
    }
    #[test]
    fn automatic_layout_stacks_then_uses_the_second_display() {
        let screens = [
            Screen {
                work: Rect {
                    x: 0,
                    y: 0,
                    w: 640,
                    h: 700,
                },
                dpi: 1.,
            },
            Screen {
                work: Rect {
                    x: -1200,
                    y: -50,
                    w: 1200,
                    h: 1100,
                },
                dpi: 1.5,
            },
        ];
        let first = vacant(&screens, 1., &[]).unwrap();
        assert_eq!((first.x, first.y), (22, 12));
        let second = vacant(&screens, 1., &[first]).unwrap();
        assert_eq!(first.overlap(second), 0);
        let third = vacant(&screens, 1., &[first, second]).unwrap();
        assert!(third.x < 0);
        assert_eq!((third.w, third.h), (915, 474));
        let fourth = vacant(&screens, 0.55, &[first, second, third]).unwrap();
        assert!([first, second, third]
            .iter()
            .all(|&x| x.overlap(fourth) == 0));
    }
    #[test]
    fn exact_gap_and_resize_at_monitor_edge() {
        let screen = Screen {
            work: Rect {
                x: -1220,
                y: 20,
                w: 1220,
                h: 316,
            },
            dpi: 1.,
        };
        let first = Rect {
            x: -1220,
            y: 20,
            w: 610,
            h: 316,
        };
        let second = vacant(std::slice::from_ref(&screen), 1., &[first]).unwrap();
        assert_eq!(second.x, -610);
        assert_eq!(first.overlap(second), 0);
        let before = Rect {
            x: -310,
            y: 50,
            w: 305,
            h: 158,
        };
        let after = screen
            .restore(1., (before.x, before.y), Some(before))
            .unwrap();
        assert_eq!(after, second);
        assert!(screen.restore(1., (i32::MAX, 0), None).is_none());
    }
    #[test]
    fn independent_hover_timers() {
        let now = Instant::now();
        let (mut a, mut b) = (Dwell::default(), Dwell::default());
        assert!(!a.active(true, now));
        assert!(!b.active(true, now + Duration::from_secs(2)));
        assert!(a.active(true, now + Duration::from_secs(3)));
        assert!(!b.active(true, now + Duration::from_secs(3)));
    }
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
