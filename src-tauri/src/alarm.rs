//! One warning session. The red surface is a native layered HWND. WebView2
//! handles only the small, independent React prompt in front of each surface.
mod native;

use native::{Area, Shade, Siren};
use std::{
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};
use tauri::{AppHandle, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

static SEQUENCE: AtomicU64 = AtomicU64::new(0);
static ACTIVE: Mutex<Option<(u64, Sender<()>)>> = Mutex::new(None);

fn error(e: impl std::fmt::Display) -> String {
    format!("无法显示全屏提醒，{e}")
}

pub fn english_error(message: &str) -> String {
    for (zh, en) in [
        (
            "警报输出设备不可用，请检查系统音频。",
            "No alarm output device is available. Check your audio settings.",
        ),
        ("无法准备警报音频。", "Could not prepare the siren audio."),
        ("无法播放警报音频。", "Could not play the siren."),
        ("无法读取警报音频状态。", "Could not check siren playback."),
        ("警报音频数据无效。", "Invalid alarm audio data."),
        ("警报试听超时。", "Siren playback timed out."),
        ("没有可用显示器。", "No connected displays found."),
        ("已结束提醒。", "The alert has ended."),
        (
            "无法显示全屏提醒，",
            "Could not display the full-screen alert. ",
        ),
        (
            "注册警报窗口失败，",
            "Could not register the alert window. ",
        ),
        ("创建红光窗口失败，", "Could not create the alert overlay. "),
        (
            "定位红光窗口失败，",
            "Could not position the alert overlay. ",
        ),
        ("设置红光透明度失败，", "Could not set the alert opacity. "),
        (
            "定位输入窗口失败，",
            "Could not position the confirmation window. ",
        ),
    ] {
        if let Some(details) = message.strip_prefix(zh) {
            return format!("{en}{details}");
        }
    }
    message.to_string()
}

// Both playback paths use the same gain and QA gate. The QA build still opens
// the real device, but always submits a zero-filled buffer.
fn output(
    volume: u8,
    samples: Vec<i16>,
    repeat: bool,
    live: impl Fn() -> bool,
) -> Result<Option<Siren>, String> {
    if !live() || (volume == 0 && !cfg!(feature = "qa-alarm")) {
        return Ok(None);
    }
    let gain = if cfg!(feature = "qa-alarm") {
        0
    } else {
        volume
    };
    Siren::stream(gain, samples, repeat, live)
}

/// Preview one complete recording, independent of the visual beacon cycle.
/// Dropping the private waveOut handle cancels any still-queued audio.
pub fn audition(volume: u8, samples: Vec<i16>, live: impl Fn() -> bool) -> Result<(), String> {
    let timeout = native::duration(samples.len()) + Duration::from_millis(2500);
    let Some(mut sound) = output(volume, samples, false, &live)? else {
        return Ok(());
    };
    let start = Instant::now();
    while live() && !sound.complete()? {
        if start.elapsed() > timeout {
            return Err("警报试听超时。".into());
        }
        thread::sleep(Duration::from_millis(20));
    }
    Ok(())
}

struct Prompt {
    window: WebviewWindow,
    native: windows_sys::Win32::Foundation::HWND,
    shade: Option<Shade>,
    center: Area,
}

impl Drop for Prompt {
    fn drop(&mut self) {
        self.shade.take();
        // Force-close only our ephemeral prompts. This avoids sending another
        // CloseRequested when the user has already dismissed a session.
        let _ = self.window.destroy();
    }
}

impl Prompt {
    fn open(app: &AppHandle, session: u64, index: usize, center: Area) -> Result<Self, String> {
        let window = WebviewWindowBuilder::new(
            app,
            format!("alarm-{session}-{index}"),
            WebviewUrl::App("index.html?view=alarm".into()),
        )
        .title("迫在眉睫 · 解除提醒")
        .decorations(false)
        .shadow(false)
        .transparent(true)
        .resizable(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .visible(false)
        .focused(false)
        .inner_size(560., 480.)
        .build()
        .map_err(error)?;
        let native = match window.hwnd() {
            Ok(h) => h.0,
            Err(e) => {
                let _ = window.destroy();
                return Err(error(e));
            }
        };
        let item = Self {
            window,
            native,
            shade: None,
            center,
        };
        native::position_prompt(item.native, center, false)?;
        Ok(item)
    }
}

fn cancelled(stop: &Receiver<()>) -> bool {
    !matches!(stop.try_recv(), Err(mpsc::TryRecvError::Empty))
}

fn arrange(
    app: &AppHandle,
    session: u64,
    panels: &mut Vec<Prompt>,
    stop: &Receiver<()>,
    alpha: u8,
) -> Result<(), String> {
    let mut monitors = app.available_monitors().map_err(error)?;
    if monitors.is_empty() {
        return Err("没有可用显示器。".into());
    }
    monitors.sort_by_key(|m| {
        (
            m.position().x != 0 || m.position().y != 0,
            m.position().x,
            m.position().y,
        )
    });
    panels.truncate(monitors.len());
    for (index, monitor) in monitors.iter().enumerate() {
        if cancelled(stop) {
            return Err("已结束提醒。".into());
        }
        // Position and size, not work_area: include negative coordinates and the taskbar.
        let rect = Area {
            x: monitor.position().x,
            y: monitor.position().y,
            width: monitor.size().width as i32,
            height: monitor.size().height as i32,
        };
        // Only the separately built QA executable limits the layered HWNDs
        // to a 10-DIP border around each real prompt. No runtime switch.
        #[cfg(feature = "qa-alarm")]
        let rect = {
            let scale = monitor.scale_factor();
            let width = ((580. * scale).round() as i32).min(rect.width);
            let height = ((500. * scale).round() as i32).min(rect.height);
            Area {
                x: rect.x + (rect.width - width) / 2,
                y: rect.y + (rect.height * 35 / 100 - height / 2).max(0),
                width,
                height,
            }
        };
        let center = rect.centered(monitor.scale_factor());
        if index == panels.len() {
            panels.push(Prompt::open(app, session, index, center)?);
        }
        let p = &mut panels[index];
        p.center = center;
        p.shade = Some(Shade::new(rect, p.native)?);
    }
    if cancelled(stop) {
        return Err("已结束提醒。".into());
    }
    for p in panels.iter().rev() {
        native::position_prompt(p.native, p.center, true)?;
    }
    for p in panels.iter() {
        if let Some(shade) = &p.shade {
            shade.alpha(alpha)?;
        }
    }
    let _ = panels[0].window.set_focus();
    Ok(())
}

fn run(
    app: AppHandle,
    id: u64,
    volume: u8,
    samples: Vec<i16>,
    pulse: bool,
    muted: Arc<AtomicBool>,
    stop: Receiver<()>,
    ready: Sender<Result<(), String>>,
) {
    native::init_thread();
    let mut panels = Vec::new();
    if let Err(e) = arrange(
        &app,
        id,
        &mut panels,
        &stop,
        native::opacity(Duration::ZERO, pulse),
    ) {
        let _ = ready.send(Err(e));
        return;
    }
    if cancelled(&stop) {
        return;
    }
    // QA reports device failures to the harness. In a normal build a missing
    // audio device must not prevent acknowledgement on screen.
    let mut sound = match output(volume, samples, true, || {
        !muted.load(Ordering::Acquire) && !cancelled(&stop)
    }) {
        Ok(sound) => sound,
        Err(e) if cfg!(feature = "qa-alarm") => {
            let _ = ready.send(Err(e));
            return;
        }
        Err(e) => {
            eprintln!("{e}");
            None
        }
    };
    let epoch = Instant::now();
    if ready.send(Ok(())).is_err() {
        return;
    }
    let mut previous = 0;
    let mut adjusted = false;
    loop {
        if muted.load(Ordering::Acquire) {
            sound.take();
        }
        let refresh = native::pump();
        let t = epoch.elapsed();
        let current = native::opacity(t, pulse);
        if refresh {
            if let Err(e) = arrange(&app, id, &mut panels, &stop, current) {
                eprintln!("{e}");
                if cancelled(&stop) || panels.is_empty() {
                    return;
                }
            }
        }
        // After the initial monitor transition WebView2 may have sent a
        // DPI size correction. Re-assert the exact physical rectangle once.
        if !adjusted && t >= Duration::from_millis(350) {
            for p in &panels {
                let _ = native::position_prompt(p.native, p.center, false);
            }
            adjusted = true;
        }
        if current != previous {
            for p in &panels {
                if let Some(shade) = &p.shade {
                    let _ = shade.alpha(current);
                }
            }
            previous = current;
        }
        if !matches!(
            stop.recv_timeout(Duration::from_millis(if pulse { 25 } else { 80 })),
            Err(RecvTimeoutError::Timeout)
        ) {
            break;
        }
    }
}

/// Called on a Rust worker, outside the UI event loop and without an app state lock.
/// Waiting for the WebView2 constructor on its own UI thread would deadlock.
pub fn show(
    app: &AppHandle,
    volume: u8,
    samples: Vec<i16>,
    pulse: bool,
    muted: Arc<AtomicBool>,
) -> Result<(), String> {
    let id = SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let (end, stop) = mpsc::channel();
    let (started, wait) = mpsc::channel();
    let app = app.clone();
    // Replacing a sender disconnects the previous worker, including during startup.
    *ACTIVE.lock().unwrap_or_else(|e| e.into_inner()) = Some((id, end));
    let started = thread::Builder::new()
        .name(format!("alarm-{id}"))
        .spawn(move || run(app, id, volume, samples, pulse, muted, stop, started))
        .map_err(error)
        .and_then(|_| wait.recv_timeout(Duration::from_secs(20)).map_err(error)?);
    if started.is_err() {
        // Delayed WebView2 startup must never surprise the user with a stale
        // warning after this request has timed out. Don't cancel its successor.
        let mut active = ACTIVE.lock().unwrap_or_else(|e| e.into_inner());
        if active.as_ref().is_some_and(|(n, _)| *n == id) {
            active.take();
        }
    }
    started
}

/// Sending on this channel wakes the worker immediately, even during a static tint.
/// No join here: destruction of the WebView windows must stay on Tauri's UI loop.
pub fn hide(_app: &AppHandle) {
    if let Some((_, cancel)) = ACTIVE.lock().unwrap_or_else(|e| e.into_inner()).take() {
        let _ = cancel.send(());
    }
}
