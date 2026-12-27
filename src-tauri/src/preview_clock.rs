//! A separate, non-interactive clock. Its geometry and draft never enter Saved.
use crate::{config::Settings, Engine};
use serde::{Deserialize, Serialize};
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
use windows_sys::Win32::{
    Foundation::RECT,
    UI::WindowsAndMessaging::{
        GetWindowRect, SetWindowPos, HWND_TOPMOST, SWP_NOACTIVATE, SWP_SHOWWINDOW,
    },
};

const LABEL: &str = "clock-preview";

#[derive(Clone, Deserialize, Serialize)]
pub struct Draft {
    settings: Settings,
    mode: i8,
    simulate: bool,
    language: String,
}

fn hide(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(LABEL) {
        let _ = w.hide();
        let _ = app.emit_to(LABEL, "draft", None::<Draft>);
    }
}

pub fn dismiss(app: &AppHandle) {
    hide(app);
    let _ = app.emit_to("main", "clock-preview-ended", ());
}

fn allowed(app: &AppHandle, main: &WebviewWindow) -> bool {
    let e = app.state::<Engine>();
    if e.closing.load(Ordering::Acquire)
        || !main.is_visible().unwrap_or(false)
        || main.is_minimized().unwrap_or(true)
    {
        return false;
    }
    let i = e.inner.lock().unwrap();
    i.alert.is_none() && !matches!(i.busy.as_str(), "formal" | "test")
}

fn bounds(w: &WebviewWindow) -> Option<RECT> {
    let handle = w.hwnd().ok()?;
    let mut r = RECT::default();
    (unsafe { GetWindowRect(handle.0, &mut r) } != 0).then_some(r)
}

fn size(scale: f64, dpi: f64) -> (i32, i32) {
    (
        ((610. * scale).round() * dpi).round() as i32,
        (((316. * scale).round() + 30.) * dpi).round() as i32,
    )
}

fn placement(app: &AppHandle, main: &WebviewWindow, scale: f64) -> Result<RECT, String> {
    let mut controls = bounds(main).unwrap_or_default();
    controls.left += (controls.right - controls.left) * 55 / 100;
    let clocks: Vec<_> = app
        .webview_windows()
        .into_values()
        .filter(|w| {
            crate::desktop::clock_id(w.label()).is_some() && w.is_visible().unwrap_or(false)
        })
        .filter_map(|w| bounds(&w))
        .collect();
    let current = main.current_monitor().ok().flatten().map(|m| *m.position());
    let mut screens = app.available_monitors().map_err(|e| e.to_string())?;
    screens.sort_by_key(|m| Some(*m.position()) != current);

    // Rank the corners at maximum zoom so a slider change alone can never
    // switch the anchor. Equal scores prefer the editor's top-left display corner.
    let mut best = None;
    let mut score = i64::MAX;
    for screen in screens {
        let area = screen.work_area();
        let (left, top) = (area.position.x, area.position.y);
        let (width, height) = (area.size.width as i32, area.size.height as i32);
        let dpi = screen.scale_factor();
        let margin = (12. * dpi).round() as i32;
        let corner = |s, right, bottom| {
            let (w, h) = size(s, dpi);
            let x = left
                + (if right { width - w - margin } else { margin }).clamp(0, (width - w).max(0));
            let y = top
                + (if bottom { height - h - margin } else { margin }).clamp(0, (height - h).max(0));
            RECT {
                left: x,
                top: y,
                right: x + w,
                bottom: y + h,
            }
        };
        for (right, bottom) in [(false, false), (false, true), (true, false), (true, true)] {
            let r = corner(1.65, right, bottom);
            let overlap = |b: RECT| {
                let w = (r.right.min(b.right) - r.left.max(b.left)).max(0);
                let h = (r.bottom.min(b.bottom) - r.top.max(b.top)).max(0);
                i64::from(w) * i64::from(h)
            };
            let clipped = r.right > left + width || r.bottom > top + height;
            let cost = overlap(controls)
                + clocks.iter().copied().map(overlap).sum::<i64>()
                + if clipped { 1_i64 << 40 } else { 0 };
            if cost == 0 {
                return Ok(corner(scale, right, bottom));
            }
            if cost < score {
                score = cost;
                best = Some(corner(scale, right, bottom));
            }
        }
    }
    best.ok_or_else(|| "没有可用显示器。".to_owned())
}

#[tauri::command]
pub fn show_clock_preview(app: AppHandle, draft: Option<Draft>) -> Result<(), String> {
    let Some(draft) = draft else {
        hide(&app);
        return Ok(());
    };
    let main = app.get_webview_window("main").ok_or("Missing editor")?;
    if !allowed(&app, &main) {
        dismiss(&app);
        return Ok(());
    }
    let scale = draft.settings.scale;
    if !(0.45..=1.65).contains(&scale) {
        return Err("请检查音量、语速和时钟大小。".into());
    }
    let w = app
        .get_webview_window(LABEL)
        .ok_or("Missing clock preview")?;
    let r = placement(&app, &main, scale)?;
    let handle = w.hwnd().map_err(|e| e.to_string())?;
    if !w.is_visible().unwrap_or(false) {
        w.set_ignore_cursor_events(true)
            .map_err(|e| e.to_string())?;
    }
    app.emit_to(LABEL, "draft", draft)
        .map_err(|e| e.to_string())?;
    // Move and resize as one operation, never stealing the slider's focus.
    // A first move across different DPIs can trigger a WM_DPICHANGED resize.
    for _ in 0..2 {
        let ok = unsafe {
            SetWindowPos(
                handle.0,
                HWND_TOPMOST,
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )
        };
        if ok == 0 {
            let err = std::io::Error::last_os_error();
            dismiss(&app);
            return Err(err.to_string());
        }
        if bounds(&w).is_some_and(|b| {
            b.left == r.left && b.top == r.top && b.right == r.right && b.bottom == r.bottom
        }) {
            break;
        }
    }
    if !allowed(&app, &main) {
        dismiss(&app);
    }
    Ok(())
}
