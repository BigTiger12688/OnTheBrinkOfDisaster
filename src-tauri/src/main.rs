#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod alarm;
mod config;
mod desktop;
mod dismissal;
mod events;
mod schedule;
use events::{end_task, select_event};
use schedule::schedule;
use std::collections::HashMap;
mod instance;
mod preview_clock;
mod rules;
mod sounds;
mod startup;
mod voice;
use config::{compose, now, AlertLevel, Saved, Settings};
use serde::Serialize;
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread,
};
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, State, WindowEvent,
};
use voice::{Rhythm, Voice};

impl Settings {
    fn rhythm(&self) -> Rhythm {
        Rhythm {
            speed: self.speed,
            short_ms: self.short_pause_ms,
            long_ms: self.long_pause_ms,
        }
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Alert {
    token: u64,
    title: String,
    next_step: String,
    phrase: String,
    level: Option<AlertLevel>,
    deadline: i64,
    test: bool,
    warning: String,
    input: String,
}
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct View {
    saved: Saved,
    busy: String,
    alert: Option<Alert>,
    screens: usize,
    voice_ready: bool,
    next_at: Option<i64>,
}
#[derive(Default)]
struct Inner {
    owner: Option<u32>,
    saved: Saved,
    // This flag only controls sound for one reminder. Dismissal and
    // cancellation use the ticket and must never be implied by muting.
    muted: Arc<AtomicBool>,
    ticket: u64,
    busy: String,
    alert: Option<Alert>,
    warmed: HashMap<u32, (usize, i64)>,
    last_write: i64,
}
impl Inner {
    fn toggle_mute(&mut self, id: u32) {
        let Some(event) = self.saved.event_mut(id) else {
            return;
        };
        event.settings.muted = !event.settings.muted;
        self.warmed.remove(&id);
        if event.settings.muted
            && self.owner == Some(id)
            && matches!(self.busy.as_str(), "formal" | "test")
        {
            self.muted.store(true, Ordering::Release);
        }
    }
}
struct Engine {
    inner: Mutex<Inner>,
    voice: Voice,
    closing: AtomicBool,
    showing: Mutex<()>,
}
struct Tray([MenuItem<tauri::Wry>; 4]);
fn localize(app: &AppHandle, en: bool) {
    let items = app.state::<Tray>();
    let texts = if en {
        [
            "Open OnTheBrinkOfDisaster",
            "Move clock to primary display",
            "Toggle mute",
            "Quit",
        ]
    } else {
        ["打开迫在眉睫", "时钟移回主屏", "切换静音", "退出"]
    };
    for (item, text) in items.0.iter().zip(texts) {
        let _ = item.set_text(text);
    }
}
#[tauri::command]
fn set_language(app: AppHandle, e: State<Engine>, language: String) -> Result<(), String> {
    let en = language == "en";
    let mut i = e.inner.lock().unwrap();
    if i.alert.is_some() {
        return Err("当前提醒尚未结束。".into());
    }
    let mut next = i.saved.clone();
    next.language = language;
    config::save(&next)?;
    i.saved = next;
    drop(i);
    localize(&app, en);
    refresh(&app);
    Ok(())
}
#[tauri::command]
fn translate(message: String) -> String {
    if let Some(en) = sounds::english_error(&message) {
        return en.to_owned();
    }
    let simple = match message.as_str() {
        "临近时间必须大于紧急时间，紧急时间至少 1 秒。" => {
            "Soon must start before Urgent. Set Urgent to at least one second."
        }
        "没有可用显示器。" => "No display is available.",
        "请重新选择警报音效。" => "Choose an available alarm sound.",
        config::PHRASE_ERROR => {
            "Minimum score 30 (Han characters count as 2, others as 1). Maximum 80 characters."
        }
        "请检查音量、语速、停顿和时钟大小。" => {
            "Check the volume, speed, pauses and clock size."
        }
        "请重新选择本地音色。" | "请选择音色。" => "Select an offline voice.",
        "请在当前提醒结束后保存。" | "当前提醒尚未结束。" => {
            "Wait for the current alert to finish."
        }
        "请输入试听内容。" => "Enter sample text.",
        "未找到对应的提醒。" => "Reminder not found.",
        s if s.contains("由步骤清单提供") => "That name is reserved for step variables.",
        s if s.starts_with("设置保存失败") => {
            "Unable to save settings. Check the local data directory."
        }
        _ => return alarm::english_error(&rules::english_error(&message)),
    };
    simple.into()
}
#[tauri::command]
fn example(english: bool) -> Settings {
    let mut s = Settings::default();
    if english {
        s.phrase = config::DEFAULT_EN.into();
        s.plan.title = "Submit the application".into();
        s.steps = [
            "Check the attachments",
            "Upload the files",
            "Confirm submission",
        ]
        .into_iter()
        .map(|text| config::Step {
            text: text.into(),
            done: false,
        })
        .collect();
        s.plan.next_step = config::active_step(&s);
        s.plan.variables = [
            ("name".into(), "Alex".into()),
            ("portal".into(), "the application portal".into()),
        ]
        .into_iter()
        .collect();
        s.voice = "enm".into();
        let templates = [
            "{name}, {task} by tomorrow. {nextStep} today.",
            "{name}, {remaining} left! {nextStep}, then open {portal}.",
            "{name}, {remaining} left! {nextStep} now!",
            "Time is up! Check the status in {portal} now!",
        ];
        for (r, text) in s.plan.reminders.iter_mut().zip(templates) {
            r.template = text.into();
        }
    }
    s
}
// Only our own controls are modal. Keep the tray exit and other apps usable.
fn alert_active(app: &AppHandle) -> bool {
    app.state::<Engine>().inner.lock().unwrap().alert.is_some()
}
fn refresh(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        // Read current state on dispatch so a delayed refresh cannot undo a newer alert.
        let enabled = !alert_active(&handle);
        if let Some(w) = handle.get_webview_window("main") {
            if w.is_enabled().ok() != Some(enabled) {
                let _ = w.set_enabled(enabled);
            }
        }
        if let Some(tray) = handle.try_state::<Tray>() {
            for item in &tray.0[..3] {
                if item.is_enabled().ok() != Some(enabled) {
                    let _ = item.set_enabled(enabled);
                }
            }
        }
    });
    let _ = app.emit("refresh", ());
}
fn notify(app: &AppHandle, msg: &str) {
    let en = app.state::<Engine>().inner.lock().unwrap().saved.language == "en";
    let _ = app.emit(
        "notice",
        if en {
            translate(msg.to_owned())
        } else {
            msg.to_owned()
        },
    );
}
fn cancel(app: &AppHandle, only_test: bool) {
    let e = app.state::<Engine>();
    let mut i = e.inner.lock().unwrap();
    if only_test && (i.busy == "formal" || i.alert.is_some()) {
        return;
    }
    i.ticket += 1;
    i.busy.clear();
    i.owner = None;
    if i.alert.take().is_some() {
        alarm::hide(app)
    }
    drop(i);
    refresh(app);
}
#[tauri::command]
fn snapshot(app: AppHandle, e: State<Engine>) -> View {
    let screens = app.available_monitors().map(|s| s.len()).unwrap_or(1);
    let i = e.inner.lock().unwrap();
    let next_at = if i.saved.running {
        rules::next_due(&i.saved.settings.plan, now()).map(|x| x.1)
    } else {
        None
    };
    View {
        saved: i.saved.clone(),
        busy: i.busy.clone(),
        alert: i.alert.clone(),
        screens,
        voice_ready: e.voice.available(),
        next_at,
    }
}
#[tauri::command]
async fn warm_voice(e: State<'_, Engine>) -> Result<(), String> {
    e.voice.prime();
    Ok(())
}
#[tauri::command]
async fn alarm_sounds() -> Vec<sounds::SoundInfo> {
    sounds::list()
}
#[tauri::command]
async fn import_alarm_sound(request: tauri::ipc::Request<'_>) -> Result<sounds::SoundInfo, String> {
    match request.body() {
        tauri::ipc::InvokeBody::Raw(bytes) => sounds::import(bytes),
        _ => Err("请重新选择警报音效。".into()),
    }
}
#[tauri::command]
fn remove_alarm_sound(app: AppHandle, e: State<Engine>, id: String) -> Result<(), String> {
    let mut i = e.inner.lock().unwrap();
    if !i.busy.is_empty() {
        return Err("当前提醒尚未结束。".into());
    }
    if !id.is_empty()
        && i.saved
            .events()
            .any(|event| event.settings.alarm_sound == id)
    {
        // Switch only the saved selection, never persist unrelated draft changes.
        let mut next = i.saved.clone();
        for event in next
            .events_mut()
            .filter(|event| event.settings.alarm_sound == id)
        {
            event.settings.alarm_sound.clear();
        }
        config::save(&next)?;
        if let Err(err) = sounds::remove(&id) {
            config::save(&i.saved)?;
            return Err(err);
        }
        i.saved = next;
        drop(i);
        refresh(&app);
        Ok(())
    } else {
        sounds::remove(&id)
    }
}
#[tauri::command]
fn stop_preview(app: AppHandle) {
    cancel(&app, true)
}
#[tauri::command]
fn share_input(app: AppHandle, e: State<Engine>, token: u64, value: String, source: String) {
    let val = value.chars().take(160).collect::<String>();
    let mut i = e.inner.lock().unwrap();
    if let Some(a) = &mut i.alert {
        if token == a.token {
            a.input = val.clone();
            drop(i);
            let _ = app.emit("phrase-input", (token, val, source));
        }
    }
}
#[tauri::command]
fn release_alert(
    app: AppHandle,
    e: State<Engine>,
    token: u64,
    value: String,
) -> Result<bool, String> {
    let mut i = e.inner.lock().unwrap();
    if i.alert.as_ref().map(|a| a.token) != Some(token) {
        return Err(if i.saved.language == "en" {
            "Alert changed. Check the current prompt."
        } else {
            "警报已变化，请核对当前屏幕上的文案。"
        }
        .into());
    }
    if !i.alert.as_ref().is_some_and(|a| a.accepts(token, &value)) {
        return Ok(false);
    }
    if i.busy == "formal" {
        let mut next = i.saved.clone();
        let Some(event) = i.owner.and_then(|id| next.event_mut(id)) else {
            return Err(if i.saved.language == "en" {
                "Event not found."
            } else {
                "未找到对应的事件。"
            }
            .into());
        };
        event.awaiting = None;
        config::save(&next)?;
        i.saved = next;
    }
    i.ticket += 1;
    i.alert = None;
    i.busy.clear();
    i.owner = None;
    // Signal this session before the scheduler may start the next event.
    alarm::hide(&app);
    drop(i);
    refresh(&app);
    Ok(true)
}
fn close_editor(app: &AppHandle) {
    // The same editor stays alive in the tray, including any unsaved draft.
    preview_clock::dismiss(app);
    cancel(app, true);
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.hide();
    }
}
fn quit(app: &AppHandle) {
    let e = app.state::<Engine>();
    if e.closing.swap(true, Ordering::AcqRel) {
        return;
    }
    cancel(app, false);
    {
        let i = e.inner.lock().unwrap();
        if i.saved.any_running() {
            let _ = config::save(&i.saved);
        }
    }
    e.voice.shutdown();
    app.exit(0)
}

#[tauri::command]
fn persist(
    app: AppHandle,
    e: State<Engine>,
    mut settings: Settings,
    start: bool,
    keep: bool,
    event_id: Option<u32>,
) -> Result<(), String> {
    let mut i = e.inner.lock().unwrap();
    if i.busy == "formal" || i.busy == "test" || i.saved.awaiting.is_some() {
        return Err("请在当前提醒结束后保存。".into());
    }
    if event_id.is_some_and(|id| id != i.saved.id) {
        return Err(if i.saved.language == "en" {
            "The active event changed. Please try again."
        } else {
            "当前事件已切换，请重新保存。"
        }
        .into());
    }
    let time = now();
    let same = keep && i.saved.running;
    if same {
        settings.plan.started_at = i.saved.settings.plan.started_at;
        settings.plan.deadline = i.saved.settings.plan.deadline;
    } else {
        settings.plan.started_at = time;
        if settings.by_duration {
            settings.plan.deadline = time + settings.duration.clamp(0, 999 * 86400 + 1) * 1000;
        }
    }
    settings.trim_phrases();
    settings.plan.title = settings.plan.title.trim().into();
    settings.plan.next_step = config::active_step(&settings);
    config::validate(&settings)?;
    if let Some(message) = rules::repeat_error(&settings.plan) {
        return Err(message);
    }
    for (index, card) in resolve_cards(settings.clone(), same)?
        .into_iter()
        .enumerate()
    {
        card.line
            .map_err(|err| format!("第 {} 条提醒的文案有误。{err}", index + 1))?;
    }
    let mut next = i.saved.clone();
    next.running = start;
    if !same || !start || next.settings.plan.reminders != settings.plan.reminders {
        next.pending = None;
    }
    next.settings = settings;
    if !same {
        next.checked = if start { Some(time - 1) } else { None };
    }
    config::save(&next)?;
    i.saved = next;
    let id = i.saved.id;
    i.warmed.remove(&id);
    i.ticket += 1;
    i.busy.clear();
    i.owner = None;
    drop(i);
    preview_clock::dismiss(&app);
    refresh(&app);
    desktop::place(&app, false);
    if start {
        if let Some(w) = app.get_webview_window("main") {
            let _ = w.hide();
        }
    }
    Ok(())
}
#[derive(Serialize)]
struct CardPreview {
    line: Result<String, String>,
    remaining: Vec<i64>,
}

#[tauri::command]
fn resolve_cards(settings: Settings, keep: bool) -> Result<Vec<CardPreview>, String> {
    let p = compose(&settings)?;
    let after = if keep {
        now()
    } else {
        p.started_at.saturating_sub(1)
    };
    Ok(p.reminders
        .iter()
        .enumerate()
        .map(|(index, r)| {
            let times = rules::stage_times(&p, index, after);
            let at = times.first().copied().unwrap_or_else(|| {
                if r.before < 0 {
                    p.started_at.saturating_add(r.interval.saturating_mul(1000))
                } else {
                    p.deadline.saturating_sub(r.before.saturating_mul(1000))
                }
            });
            CardPreview {
                line: rules::render(&p, r, at).and_then(|original| {
                    // Validate a separate copy. The editor previews the exact expanded script.
                    settings
                        .rhythm()
                        .validate_text(&original, &settings.voice)?;
                    Ok(original)
                }),
                remaining: times.iter().map(|&t| rules::remaining(&p, t)).collect(),
            }
        })
        .collect())
}
fn finish_job(app: &AppHandle, ticket: u64, msg: Option<String>) {
    let e = app.state::<Engine>();
    let mut i = e.inner.lock().unwrap();
    if i.ticket != ticket {
        return;
    }
    i.alert = None;
    i.busy.clear();
    i.owner = None;
    drop(i);
    refresh(app);
    if let Some(text) = msg {
        notify(app, &text)
    }
}
#[derive(Clone, Copy)]
enum Playback {
    Sample,
    Siren,
    Line,
    Test(AlertLevel),
    Formal(schedule::Due),
    Resume(u32, AlertLevel),
}
fn play(app: &AppHandle, s: Settings, text: String, playback: Playback) -> Result<(), String> {
    let e = app.state::<Engine>();
    let kind = match playback {
        Playback::Sample => "sample",
        Playback::Siren => "siren",
        Playback::Line => "line",
        Playback::Test(_) => "test",
        Playback::Formal(_) | Playback::Resume(..) => "formal",
    };
    let sample = matches!(playback, Playback::Sample);
    let kind_siren = matches!(playback, Playback::Siren);
    let formal = matches!(playback, Playback::Formal(_) | Playback::Resume(..));
    let restored = if let Playback::Resume(_, level) = playback {
        Some(level)
    } else {
        None
    };
    let test_level = if let Playback::Test(level) = playback {
        Some(level)
    } else {
        None
    };
    let test = test_level.is_some();
    let mut i = e.inner.lock().unwrap();
    if i.busy == "formal" || (!formal && i.busy == "test") {
        return Err("当前提醒尚未结束。".into());
    }
    let owner = if let Playback::Resume(id, level) = playback {
        if !i
            .saved
            .event(id)
            .is_some_and(|ev| ev.running && ev.awaiting == Some(level))
        {
            return Ok(());
        }
        id
    } else if let Playback::Formal(job) = playback {
        let Some(event) = i.saved.event_mut(job.id) else {
            return Ok(());
        };
        if !event.running
            || event.pending != Some((job.index, job.at))
            || event.settings.plan.started_at != s.plan.started_at
        {
            return Ok(());
        }
        // Keep a spoken strong reminder queued until its prompt is durably recorded.
        if !s.strong {
            event.pending = None;
            let _ = config::save(&i.saved);
        }
        job.id
    } else {
        i.saved.id
    };
    i.owner = Some(owner);
    let replacing = i.alert.take().is_some();
    i.ticket += 1;
    let ticket = i.ticket;
    i.busy = kind.into();
    let muted = Arc::new(AtomicBool::new(if formal {
        s.muted
    } else {
        test && s.muted
    }));
    i.muted = Arc::clone(&muted);
    drop(i);
    if formal || test {
        preview_clock::dismiss(app);
    }
    if replacing {
        alarm::hide(app);
    }
    refresh(app);
    let app = app.clone();
    thread::spawn(move || {
        let e = app.state::<Engine>();
        let live =
            || !e.closing.load(Ordering::Acquire) && e.inner.lock().unwrap().ticket == ticket;
        if kind_siren {
            let res = sounds::samples(&s.alarm_sound)
                .and_then(|samples| alarm::audition(s.volume, samples, live));
            finish_job(&app, ticket, res.err());
            return;
        }
        let mut warning = String::new();
        let audible = || !muted.load(Ordering::Acquire) && live();
        if restored.is_none() && audible() {
            if let Err(err) = e.voice.play(&text, &s.voice, s.rhythm(), sample, audible) {
                if !formal || !s.strong {
                    finish_job(&app, ticket, Some(err));
                    return;
                }
                warning = if e.inner.lock().unwrap().saved.language == "en" {
                    translate(err)
                } else {
                    err
                };
            }
        }
        if !live() {
            return;
        }
        if !(test || formal && s.strong) {
            finish_job(&app, ticket, None);
            return;
        }
        let samples = match sounds::samples(if muted.load(Ordering::Acquire) || s.volume == 0 {
            ""
        } else {
            &s.alarm_sound
        }) {
            Ok(samples) => samples,
            Err(_) => {
                if !warning.is_empty() {
                    warning.push(' ');
                }
                warning.push_str(if e.inner.lock().unwrap().saved.language == "en" {
                    "Custom sound unavailable. Using the built-in alert."
                } else {
                    "自定义音效不可用，已改用内置警报音。"
                });
                sounds::samples("").expect("embedded alert")
            }
        };
        let _show = e.showing.lock().unwrap();
        let mut i = e.inner.lock().unwrap();
        if i.ticket != ticket {
            return;
        }
        let mut a = Alert::open(&s, ticket, test_level, restored, warning, now());
        if formal {
            let Some(event) = i.saved.event_mut(owner) else {
                return;
            };
            if restored.is_none() {
                event.pending = None;
                event.awaiting = Some(a.level.unwrap_or(AlertLevel::Normal));
            }
            if let Err(err) = config::save(&i.saved) {
                a.warning = if i.saved.language == "en" {
                    translate(err)
                } else {
                    err
                };
            }
        }
        i.alert = Some(a);
        drop(i);
        refresh(&app);
        let result = alarm::show(&app, s.volume, samples, s.pulse, muted);
        if !live() {
            if e.inner.lock().unwrap().alert.is_none() {
                alarm::hide(&app)
            }
            return;
        }
        if let Err(err) = result {
            alarm::hide(&app);
            finish_job(&app, ticket, Some(err));
        }
    });
    Ok(())
}
#[tauri::command]
fn preview(
    app: AppHandle,
    mut settings: Settings,
    kind: String,
    id: String,
    text: String,
    keep: bool,
    test_level: Option<AlertLevel>,
) -> Result<(), String> {
    if settings.voice.is_empty()
        || !settings
            .voice
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return Err("请选择音色。".into());
    }
    if kind == "siren" {
        return play(&app, settings, String::new(), Playback::Siren);
    }
    if kind == "sample" {
        return play(&app, settings, String::new(), Playback::Sample);
    }
    if kind == "line" {
        if text.trim().is_empty() {
            return Err("请输入试听内容。".into());
        }
        return play(&app, settings, text, Playback::Line);
    }
    let t = now();
    if kind == "test" {
        let (msg, level) = dismissal::rehearsal(&mut settings, test_level, t)?;
        return play(&app, settings, msg, Playback::Test(level));
    }
    let p = compose(&settings)?;
    let r = p
        .reminders
        .iter()
        .find(|r| r.id == id)
        .ok_or("未找到对应的提醒。")?;
    let at = if r.before < 0 {
        p.started_at.saturating_add(r.interval.saturating_mul(1000))
    } else {
        p.deadline.saturating_sub(r.before.saturating_mul(1000))
    };
    let at = if kind == "card" {
        p.reminders
            .iter()
            .position(|item| item.id == r.id)
            .and_then(|i| {
                rules::stage_times(
                    &p,
                    i,
                    if keep {
                        t
                    } else {
                        p.started_at.saturating_sub(1)
                    },
                )
                .first()
                .copied()
            })
            .unwrap_or(at)
    } else {
        at
    };
    let msg = rules::render(&p, r, at)?;
    play(&app, settings, msg, Playback::Line)
}
#[cfg(test)]
mod reminder_tests {
    use super::*;
    #[test]
    fn tray_mute_preserves_the_reminder_and_its_dismissal_token() {
        let mut state = Inner {
            saved: Saved::default(),
            muted: Arc::new(AtomicBool::new(false)),
            ticket: 7,
            busy: "formal".into(),
            alert: None,
            owner: Some(1),
            warmed: HashMap::from([(1, (1, 10))]),
            last_write: 0,
        };
        let playback = Arc::clone(&state.muted);
        state.toggle_mute(1);
        assert!(playback.load(Ordering::Acquire));
        assert_eq!(state.ticket, 7);
        assert_eq!(state.busy, "formal");
        state.alert = Some(Alert {
            token: 7,
            title: String::new(),
            next_step: String::new(),
            phrase: "ok".into(),
            level: None,
            deadline: 123,
            test: false,
            warning: String::new(),
            input: "o".into(),
        });
        state.toggle_mute(1);
        assert!(!state.saved.settings.muted);
        state.toggle_mute(1);
        assert_eq!(state.alert.as_ref().unwrap().input, "o");
        assert_eq!(state.ticket, state.alert.as_ref().unwrap().token);
    }
}

fn main() {
    let at_login = std::env::args_os().skip(1).any(|arg| arg == "--autostart");
    // Check even when relaunching an existing tray instance from a new location.
    if let Err(err) = startup::ensure() {
        eprintln!("Could not register for Windows sign-in: {err}");
    }
    let launch = instance::register(at_login);
    if matches!(launch, instance::Launch::AlreadyOpen) {
        return;
    }
    let state = config::load();
    let engine = Engine {
        inner: Mutex::new(Inner {
            saved: state,
            muted: Arc::new(AtomicBool::new(false)),
            ticket: 0,
            busy: String::new(),
            alert: None,
            owner: None,
            warmed: HashMap::new(),
            last_write: 0,
        }),
        voice: Voice::new(config::home().join("speech")),
        closing: AtomicBool::new(false),
        showing: Mutex::new(()),
    };
    tauri::Builder::default()
        .manage(engine)
        .setup(move |app| {
            let app = app.handle().clone();
            let edit = MenuItem::with_id(&app, "edit", "打开迫在眉睫", true, None::<&str>)?;
            let home = MenuItem::with_id(&app, "home", "时钟移回主屏", true, None::<&str>)?;
            let mute = MenuItem::with_id(&app, "mute", "切换静音", true, None::<&str>)?;
            let exit = MenuItem::with_id(&app, "quit", "退出", true, None::<&str>)?;
            let menu = Menu::with_items(&app, &[&edit, &home, &mute, &exit])?;
            TrayIconBuilder::new()
                .icon(app.default_window_icon().unwrap().clone())
                .tooltip("迫在眉睫 · OnTheBrinkOfDisaster")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| {
                    let _ = desktop::window_action(
                        app.clone(),
                        event.id().as_ref().to_string(),
                        None,
                        None,
                    );
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        desktop::open(tray.app_handle())
                    }
                })
                .build(&app)?;
            if let Some(w) = app.get_webview_window("clock") {
                let _ = w.set_ignore_cursor_events(true);
            }
            app.manage(Tray([edit, home, mute, exit]));
            let (running, en) = {
                let i = app.state::<Engine>();
                let j = i.inner.lock().unwrap();
                (j.saved.any_running(), j.saved.language == "en")
            };
            localize(&app, en);
            if running {
                desktop::place(&app, false)
            } else if !at_login {
                desktop::open(&app)
            }
            instance::watch(app.clone(), launch);
            desktop::track(app.clone());
            schedule(app);
            Ok(())
        })
        .on_window_event(|w, event| {
            let app = w.app_handle();
            match event {
                WindowEvent::CloseRequested { api, .. } => {
                    if app.state::<Engine>().closing.load(Ordering::Acquire) {
                        return;
                    }
                    api.prevent_close();
                    // Closing a monitor's prompt is not an acknowledgement.
                    // Normal application exit stays available from the system tray.
                    if w.label().starts_with("alarm-") || alert_active(app) {
                        return;
                    } else if w.label() == "clock-preview" {
                        preview_clock::dismiss(app);
                    } else if let Some(id) = desktop::clock_id(w.label()) {
                        let _ = select_event(app, id);
                        desktop::open(app);
                    } else {
                        close_editor(app);
                    }
                }
                WindowEvent::Resized(_)
                    if w.label() == "main" && w.is_minimized().unwrap_or(false) =>
                {
                    preview_clock::dismiss(app);
                }
                WindowEvent::Moved(pos) => {
                    if let Some(id) = desktop::clock_id(w.label()) {
                        if let Ok(mut i) = app.state::<Engine>().inner.try_lock() {
                            if let Some(event) = i.saved.event_mut(id).filter(|event| event.running)
                            {
                                event.position = Some((pos.x, pos.y));
                            }
                        }
                    }
                }
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            snapshot,
            events::manage_event,
            example,
            translate,
            set_language,
            persist,
            resolve_cards,
            preview,
            warm_voice,
            alarm_sounds,
            import_alarm_sound,
            remove_alarm_sound,
            stop_preview,
            share_input,
            release_alert,
            preview_clock::show_clock_preview,
            desktop::window_action
        ])
        .run(tauri::generate_context!())
        .expect("无法启动迫在眉睫");
}
