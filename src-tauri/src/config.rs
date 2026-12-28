use crate::rules::{self, Plan, Reminder};
use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs,
    ops::{Deref, DerefMut},
    path::{Path, PathBuf},
};
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Step {
    pub text: String,
    pub done: bool,
}

// The discriminants are the persisted positions in phrasesByState.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AlertLevel {
    Normal = 0,
    Soon = 1,
    Urgent = 2,
    Overdue = 3,
}

impl AlertLevel {
    const ALL: [Self; 4] = [Self::Normal, Self::Soon, Self::Urgent, Self::Overdue];
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub plan: Plan,
    pub steps: Vec<Step>,
    pub voice: String,
    pub speed: f64,
    pub short_pause_ms: u16,
    pub long_pause_ms: u16,
    pub muted: bool,
    pub strong: bool,
    pub volume: u8,
    pub alarm_sound: String,
    pub pulse: bool,
    pub phrase: String,
    pub per_state_phrases: bool,
    pub phrases_by_state: Option<[String; 4]>,
    pub scale: f64,
    pub soon_before: i64,
    pub urgent_before: i64,
    pub locked: bool,
    pub duration: i64,
    pub by_duration: bool,
}
impl Default for Settings {
    fn default() -> Self {
        let now = now();
        Self {
            plan: Plan {
                title: "提交申请材料".into(),
                next_step: "检查附件".into(),
                started_at: now,
                deadline: now + 7200000,
                variables: [
                    ("称呼".into(), "小林".into()),
                    ("提交入口".into(), "报名系统".into()),
                ]
                .into_iter()
                .collect(),
                reminders: [
                    (
                        86400,
                        0,
                        "{称呼}，明天就要{任务}。今天先{下一步}，别拖到最后。",
                    ),
                    (
                        3600,
                        0,
                        "{称呼}，只剩{剩余时间}！马上{下一步}。完成后记得打开{提交入口}。",
                    ),
                    (600, 0, "{称呼}，只剩{剩余时间}！别再等了，马上{下一步}！"),
                    (
                        0,
                        0,
                        "时间到了！{任务}已经截止，马上确认{提交入口}里的提交结果！",
                    ),
                ]
                .into_iter()
                .enumerate()
                .map(|(i, (before, interval, text))| Reminder {
                    id: format!("r{i}"),
                    before,
                    interval,
                    template: text.into(),
                })
                .collect(),
            },
            steps: ["检查附件", "上传材料", "确认提交结果"]
                .into_iter()
                .map(|text| Step {
                    text: text.into(),
                    done: false,
                })
                .collect(),
            voice: "m1".into(),
            speed: 1.,
            short_pause_ms: crate::voice::DEFAULT_SHORT,
            long_pause_ms: crate::voice::DEFAULT_LONG,
            muted: false,
            strong: true,
            volume: 25,
            alarm_sound: String::new(),
            pulse: true,
            phrase: DEFAULT_ZH.into(),
            per_state_phrases: false,
            phrases_by_state: None,
            scale: 0.84,
            soon_before: 3600,
            urgent_before: 600,
            locked: false,
            duration: 7200,
            by_duration: true,
        }
    }
}

pub const DEFAULT_EN: &str = "I understand the urgency and will act now";
pub const DEFAULT_ZH: &str = "我已确认这件事很紧急，现在就开始行动";
pub const PHRASE_ERROR: &str = "解除文字至少计 30，汉字计 2，其他字符计 1，最多输入 80 个字。";

// Count Unicode scalars, including supplementary Han, not UTF-8 bytes.
// Keep the existing maximum of 80 typed characters even for all-Han phrases.
pub fn phrase_weight(value: &str) -> usize {
    value
        .trim()
        .chars()
        .map(|c| match c as u32 {
            0x3007
            | 0x3400..=0x4dbf
            | 0x4e00..=0x9fff
            | 0xf900..=0xfaff
            | 0x20000..=0x2a6df
            | 0x2a700..=0x2ee5f
            | 0x2f800..=0x2fa1f
            | 0x30000..=0x3347f => 2,
            _ => 1,
        })
        .sum()
}

impl Settings {
    // Upgrade saved phrases before validation so even an active legacy timer
    // with a short phrase is retained. Never adjust an editor submission.
    fn upgrade_phrases(&mut self, en: bool) {
        self.trim_phrases();
        let upgrade = |p: &mut String| {
            if phrase_weight(p) >= 30 {
                return;
            }
            if p.is_empty() {
                *p = if en { DEFAULT_EN } else { DEFAULT_ZH }.to_owned();
            } else if en {
                p.push_str(" — I will act on this reminder now");
            } else {
                p.push_str("。我已确认截止时间并会立即采取行动");
            }
        };
        upgrade(&mut self.phrase);
        if let Some(values) = &mut self.phrases_by_state {
            values.iter_mut().for_each(upgrade);
        }
    }

    pub fn alert_level(&self, remaining_seconds: i64) -> AlertLevel {
        if remaining_seconds <= 0 {
            AlertLevel::Overdue
        } else if remaining_seconds <= self.urgent_before {
            AlertLevel::Urgent
        } else if remaining_seconds <= self.soon_before {
            AlertLevel::Soon
        } else {
            AlertLevel::Normal
        }
    }

    pub fn dismissal_phrase(&self, level: AlertLevel) -> &str {
        if self.per_state_phrases {
            if let Some(phrases) = &self.phrases_by_state {
                return &phrases[level as usize];
            }
        }
        &self.phrase
    }

    pub fn trim_phrases(&mut self) {
        self.phrase = self.phrase.trim().to_owned();
        if let Some(phrases) = &mut self.phrases_by_state {
            for phrase in phrases {
                *phrase = phrase.trim().to_owned();
            }
        }
    }

    pub fn validate_phrase(&self, level: AlertLevel) -> Result<(), String> {
        let phrase = self.dismissal_phrase(level);
        if phrase_weight(phrase) < 30
            || phrase.chars().count() > 80
            || phrase.contains(['\n', '\r', '\t', '\u{85}', '\u{2028}', '\u{2029}'])
        {
            return Err(PHRASE_ERROR.into());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Event {
    pub id: u32,
    pub settings: Settings,
    pub running: bool,
    pub position: Option<(i32, i32)>,
    pub checked: Option<i64>,
    pub pending: Option<(usize, i64)>,
    // A displayed alert keeps its original level across restart. Its phrase
    // comes from the frozen saved settings, never from partial user input.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub awaiting: Option<AlertLevel>,
}

impl Default for Event {
    fn default() -> Self {
        Self {
            id: 1,
            settings: Settings::default(),
            running: false,
            position: None,
            checked: None,
            pending: None,
            awaiting: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Saved {
    pub language: String,
    // Retain the original single-event keys at the root of config.json.
    #[serde(flatten)]
    pub active: Event,
    pub others: Vec<Event>,
    pub next_id: u32,
}

impl Default for Saved {
    fn default() -> Self {
        Self {
            language: String::new(),
            active: Event::default(),
            others: Vec::new(),
            next_id: 2,
        }
    }
}

impl Deref for Saved {
    type Target = Event;
    fn deref(&self) -> &Self::Target {
        &self.active
    }
}

impl DerefMut for Saved {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.active
    }
}

impl Saved {
    pub fn events(&self) -> impl Iterator<Item = &Event> {
        std::iter::once(&self.active).chain(&self.others)
    }

    pub fn events_mut(&mut self) -> impl Iterator<Item = &mut Event> {
        std::iter::once(&mut self.active).chain(&mut self.others)
    }

    pub fn event(&self, id: u32) -> Option<&Event> {
        self.events().find(|e| e.id == id)
    }

    pub fn event_mut(&mut self, id: u32) -> Option<&mut Event> {
        self.events_mut().find(|e| e.id == id)
    }

    pub fn any_running(&self) -> bool {
        self.events().any(|e| e.running)
    }

    pub fn select(&mut self, id: u32) -> bool {
        if self.active.id == id {
            return true;
        }
        let Some(event) = self.others.iter_mut().find(|e| e.id == id) else {
            return false;
        };
        std::mem::swap(&mut self.active, event);
        self.others.sort_unstable_by_key(|event| event.id);
        true
    }

    /// Zero is reserved for ID exhaustion and is never assigned to an event.
    pub fn add(&mut self, settings: Settings) -> u32 {
        let id = self
            .events()
            .fold(self.next_id.max(2), |n, e| n.max(e.id.saturating_add(1)));
        let Some(next) = id.checked_add(1) else {
            return 0;
        };
        self.next_id = next;
        let event = Event {
            id,
            settings,
            ..Event::default()
        };
        self.others.push(std::mem::replace(&mut self.active, event));
        self.others.sort_unstable_by_key(|event| event.id);
        id
    }

    pub fn remove(&mut self, id: u32) -> bool {
        if self.others.is_empty() || self.event(id).is_none_or(|e| e.running) {
            return false;
        }
        if self.active.id == id {
            self.active = self.others.remove(0);
        } else {
            self.others.retain(|e| e.id != id);
        }
        true
    }
}

pub fn now() -> i64 {
    Local::now().timestamp_millis()
}
pub fn home() -> PathBuf {
    std::env::var_os("BRINK_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default())
                .join("OnTheBrinkOfDisaster")
        })
}
pub fn active_step(s: &Settings) -> String {
    s.steps
        .iter()
        .find(|x| !x.done && !x.text.trim().is_empty())
        .map(|x| x.text.trim().to_owned())
        .unwrap_or_else(|| {
            if s.steps.iter().any(|x| !x.text.trim().is_empty()) {
                "确认任务是否已完成"
            } else {
                "现在就开始"
            }
            .into()
        })
}
pub fn compose(s: &Settings) -> Result<Plan, String> {
    let mut p = s.plan.clone();
    p.next_step = active_step(s);
    let items: Vec<_> = s
        .steps
        .iter()
        .filter(|x| !x.text.trim().is_empty())
        .collect();
    let done = items.iter().filter(|x| x.done).count();
    let total = items.len();
    let index = items
        .iter()
        .position(|s| !s.done)
        .map(|i| i + 1)
        .unwrap_or(total);
    let mut extra = vec![
        ("progress".into(), format!("{done} of {total} completed")),
        ("stepCount".into(), total.to_string()),
        ("completed".into(), done.to_string()),
        ("stepIndex".into(), index.to_string()),
        ("进度".to_string(), format!("已完成{done}项，共{total}项")),
        ("步骤总数".into(), total.to_string()),
        ("已完成数".into(), done.to_string()),
        ("当前步骤序号".into(), index.to_string()),
    ];
    for (i, item) in items.iter().enumerate() {
        extra.push((
            format!("步骤{}", i + 1),
            item.text.trim().replace('{', "{{").replace('}', "}}"),
        ));
    }
    for (i, item) in items.iter().enumerate() {
        extra.push((
            format!("step{}", i + 1),
            item.text.trim().replace('{', "{{").replace('}', "}}"),
        ));
    }
    if s.voice.starts_with("en") && items.iter().all(|x| x.done) {
        p.next_step = if total > 0 {
            "confirm completion"
        } else {
            "get started"
        }
        .into();
    }
    for (k, v) in extra {
        if p.variables.insert(k.clone(), v).is_some() {
            return Err(format!("「{k}」由步骤清单提供，请改用其他变量名。"));
        }
    }
    Ok(p)
}
pub fn validate(s: &Settings) -> Result<(), String> {
    if !(2..=999 * 86400).contains(&s.soon_before) || !(1..s.soon_before).contains(&s.urgent_before)
    {
        return Err("临近时间必须大于紧急时间，紧急时间至少 1 秒。".into());
    }
    if s.strong {
        for level in AlertLevel::ALL {
            s.validate_phrase(level)?;
        }
    }
    if s.volume > 100
        || !(0.45..=1.65).contains(&s.scale)
        || !(0.6..=1.6).contains(&s.speed)
        || s.short_pause_ms > 1000
        || s.long_pause_ms > 2000
    {
        return Err("请检查音量、语速、停顿和时钟大小。".into());
    }
    if !matches!(s.voice.as_str(), "m1" | "f1" | "enm" | "enf") {
        return Err("请重新选择本地音色。".into());
    }
    rules::validate(&compose(s)?)
}
pub fn save(s: &Saved) -> Result<(), String> {
    save_in(&home(), s)
}
fn save_in(dir: &Path, s: &Saved) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let tmp = dir.join("config.tmp");
    fs::write(
        &tmp,
        serde_json::to_vec_pretty(s).map_err(|e| e.to_string())?,
    )
    .and_then(|_| fs::rename(tmp, dir.join("config.json")))
    .map_err(|e| format!("设置保存失败，{e}"))
}
pub fn load() -> Saved {
    let dir = home();
    let legacy = dir
        .parent()
        .map(|p| p.join("MomentClock/state.json"))
        .filter(|_| std::env::var_os("BRINK_HOME").is_none());
    load_in(&dir, legacy.as_deref(), || unsafe {
        windows_sys::Win32::Globalization::GetUserDefaultUILanguage()
    })
}

fn load_in(dir: &Path, legacy: Option<&Path>, user_ui_language: impl FnOnce() -> u16) -> Saved {
    let file = dir.join("config.json");
    let bytes = match fs::read(&file) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            // Only a missing settings file denotes a first run. Never use the
            // system locale to replace an existing preference on upgrade.
            let mut s = Saved::default();
            let ui = user_ui_language();
            // PRIMARYLANGID: all Chinese sublanguages, including Hans and Hant.
            s.language = if ui == 0 || ui & 0x03ff == 4 {
                "zh"
            } else {
                "en"
            }
            .into();
            if let Some(data) = legacy.and_then(|p| fs::read(p).ok()) {
                import_legacy(&mut s, &data);
            } else if s.language == "en" {
                s.settings = crate::example(true);
                s.settings.phrase = DEFAULT_EN.into();
            }
            if let Err(err) = save_in(dir, &s) {
                eprintln!("{err}")
            }
            return s;
        }
        Err(err) => {
            eprintln!("Unable to read saved settings: {err}");
            return Saved::default();
        }
    };
    let (saved, damaged) = decode_events(&bytes);
    if damaged {
        let _ = fs::copy(&file, dir.join(format!("config.{}.bak", now())));
    }
    saved
}

// Decode one event at a time. A malformed entry must not reset other timers.
// The first surviving event becomes active if the selected one is corrupt.
fn decode_events(bytes: &[u8]) -> (Saved, bool) {
    use serde_json::Value;
    let Ok(Value::Object(mut root)) = serde_json::from_slice(bytes) else {
        return (Saved::default(), true);
    };
    let mut damaged = false;
    let others = match root.remove("others") {
        Some(Value::Array(events)) => events,
        None => Vec::new(),
        _ => {
            damaged = true;
            Vec::new()
        }
    };
    let mut saved = Saved::default();
    if let Some(Value::String(language)) = root.remove("language") {
        saved.language = language;
    }
    if let Some(value) = root.remove("nextId") {
        match serde_json::from_value::<u32>(value) {
            Ok(n) if n >= 2 => saved.next_id = n,
            _ => damaged = true,
        }
    }
    let mut ids = BTreeSet::new();
    let mut valid = Vec::new();
    for entry in std::iter::once(Value::Object(root)).chain(others) {
        if !entry["settings"].is_object() {
            damaged = true;
            continue;
        }
        let Ok(mut event) = serde_json::from_value::<Event>(entry) else {
            damaged = true;
            continue;
        };
        saved.next_id = saved.next_id.max(event.id.saturating_add(1));
        event.settings.upgrade_phrases(saved.language == "en");
        if !event.running || !event.settings.strong {
            event.awaiting = None;
        }
        if validate(&event.settings).is_err() {
            damaged = true;
            continue;
        }
        if event.pending.is_some_and(|(index, _)| {
            !event.running || index >= event.settings.plan.reminders.len()
        }) {
            event.pending = None;
            damaged = true;
        }
        if event.id == 0 || !ids.insert(event.id) {
            // Assign replacement IDs only after accounting for all original IDs.
            event.id = 0;
            damaged = true;
        }
        valid.push(event);
    }
    let mut events = valid.into_iter().filter_map(|mut event| {
        if event.id == 0 {
            event.id = saved.next_id;
            saved.next_id = saved.next_id.checked_add(1)?;
        }
        Some(event)
    });
    if let Some(active) = events.next() {
        saved.active = active;
        saved.others = events.collect();
    }
    (saved, damaged)
}

// Read legacy configuration once. Never overwrite the old application's files or start its timer.
fn import_legacy(s: &mut Saved, bytes: &[u8]) {
    if let Ok(v) = serde_json::from_slice::<serde_json::Value>(bytes) {
        let en = s.language == "en";
        let cfg = &mut s.settings;
        let p = &v["Plan"];
        if let Some(title) = p["Title"].as_str() {
            cfg.plan.title = title.into()
        }
        if let Some(t) = p["NextStep"].as_str() {
            cfg.steps = vec![Step {
                text: t.into(),
                done: false,
            }];
            cfg.plan.next_step = t.into();
        }
        if let Some(arr) = p["Reminders"].as_array() {
            cfg.plan.reminders = arr
                .iter()
                .enumerate()
                .filter_map(|(i, r)| {
                    Some(Reminder {
                        id: format!("r{i}"),
                        before: r["BeforeSeconds"].as_i64()?,
                        interval: 0,
                        template: r["Template"].as_str()?.to_string(),
                    })
                })
                .collect();
        }
        if let Ok(vars) = serde_json::from_value(p["Variables"].clone()) {
            cfg.plan.variables = vars;
        }
        cfg.duration = v["DurationSeconds"]
            .as_i64()
            .unwrap_or(7200)
            .clamp(1, 999 * 86400);
        cfg.plan.deadline = cfg.plan.started_at + cfg.duration * 1000;
        cfg.scale = v["Scale"].as_f64().unwrap_or(0.84);
        cfg.muted = p["Muted"].as_bool().unwrap_or(false);
        cfg.strong = v["Strong"].as_bool().unwrap_or(true);
        cfg.phrase = v["Phrase"].as_str().unwrap_or(DEFAULT_ZH).into();
        cfg.upgrade_phrases(en);
        cfg.pulse = v["Pulse"].as_bool().unwrap_or(true);
        cfg.volume = v["Volume"].as_u64().unwrap_or(25).min(100) as u8;
        if let Some(dt) = p["Deadline"]
            .as_str()
            .and_then(|t| DateTime::parse_from_rfc3339(t).ok())
        {
            if dt.timestamp_millis() > now() {
                cfg.by_duration = v["ByDuration"].as_bool().unwrap_or(true);
                if !cfg.by_duration {
                    cfg.plan.deadline = dt.timestamp_millis();
                }
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn first_upgrade_reads_flat_timer_without_overwriting_it() {
        let dir = std::env::temp_dir().join(format!("brink-flat-{}-{}", std::process::id(), now()));
        fs::create_dir(&dir).unwrap();
        let file = dir.join("config.json");
        let mut original = Settings::default();
        original.plan.title = "正在运行的旧事件".into();
        original.per_state_phrases = true;
        original.phrases_by_state = Some(["一", "二", "三", "四"].map(String::from));
        let checked = original.plan.started_at + 123;
        let before = serde_json::to_vec(&serde_json::json!({
            "language":"en", "settings": original, "running":true,
            "position":[-1920,80], "checked":checked,
        }))
        .unwrap();
        fs::write(&file, &before).unwrap();
        let s = load_in(&dir, None, || panic!("unexpected first launch"));
        assert_eq!(fs::read(&file).unwrap(), before);
        assert_eq!((s.id, s.next_id, s.pending), (1, 2, None));
        assert!(s.others.is_empty() && s.running);
        assert_eq!(s.language, "en");
        assert_eq!(s.position, Some((-1920, 80)));
        assert_eq!(s.checked, Some(checked));
        let json = serde_json::to_value(&s).unwrap();
        assert!(json.get("active").is_none());
        original.upgrade_phrases(true);
        assert_eq!(json["settings"], serde_json::to_value(original).unwrap());
        let mut typed: Saved = serde_json::from_slice(&before).unwrap();
        typed.settings.upgrade_phrases(true);
        assert_eq!(serde_json::to_value(typed).unwrap(), json);
        fs::remove_file(file).unwrap();
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn selecting_and_reloading_preserves_independent_event_state() {
        let mut s = Saved::default();
        s.language = "zh".into();
        s.running = true;
        s.position = Some((-800, 60));
        s.checked = Some(s.settings.plan.deadline);
        s.pending = Some((3, s.settings.plan.deadline));
        let original = serde_json::to_value(&s.active).unwrap();
        let mut next = Settings::default();
        next.plan.title = "第二个".into();
        assert_eq!(s.add(next), 2);
        assert!(s.any_running() && !s.running);
        assert_eq!((s.position, s.checked, s.pending), (None, None, None));
        s.position = Some((123, 456));
        s.running = true;
        assert!(!s.select(99));
        assert!(s.select(1));
        assert_eq!(serde_json::to_value(&s.active).unwrap(), original);
        assert!(s.select(2));
        let encoded = serde_json::to_vec(&s).unwrap();
        let (mut restored, damaged) = decode_events(&encoded);
        assert!(!damaged);
        assert_eq!(serde_json::to_vec(&restored).unwrap(), encoded);
        assert_eq!(restored.id, 2);
        assert_eq!(restored.settings.plan.title, "第二个");
        assert_eq!(restored.position, Some((123, 456)));
        assert_eq!(
            serde_json::to_value(restored.event(1).unwrap()).unwrap(),
            original
        );
        restored.event_mut(1).unwrap().running = false;
        assert!(restored.any_running());
        for event in restored.events_mut() {
            event.running = false;
        }
        assert!(!restored.any_running());
    }

    #[test]
    fn deletion_preserves_order_and_never_reuses_saved_ids() {
        let mut s = Saved::default();
        let ids = |s: &Saved| s.events().map(|e| e.id).collect::<Vec<_>>();
        assert!(!s.remove(1));
        for id in 2..=4 {
            assert_eq!(s.add(Settings::default()), id);
        }
        assert_eq!(ids(&s), [4, 1, 2, 3]);
        s.event_mut(2).unwrap().running = true;
        s.running = true;
        assert!(!s.remove(2) && !s.remove(4) && !s.remove(99));
        assert!(s.remove(1));
        assert_eq!(ids(&s), [4, 2, 3]);
        s.running = false;
        assert!(s.remove(4));
        assert_eq!(ids(&s), [2, 3]);
        assert!(s.running);
        let (mut restored, damaged) = decode_events(&serde_json::to_vec(&s).unwrap());
        assert!(!damaged);
        assert_eq!(restored.add(Settings::default()), 5);
        assert_eq!(ids(&restored), [5, 2, 3]);
    }

    #[test]
    fn malformed_events_do_not_discard_valid_timers_or_reuse_ids() {
        let mut s = Saved::default();
        s.language = "en".into();
        s.running = true;
        s.position = Some((50, 80));
        for _ in 0..4 {
            s.add(Settings::default());
        }
        let mut json = serde_json::to_value(&s).unwrap();
        json["settings"]["voice"] = 42.into();
        json["others"][0]["pending"] = serde_json::json!([999, 123]);
        json["others"][1]["settings"]["volume"] = 110.into();
        json["others"][2]["id"] = 1.into();
        json["nextId"] = 70.into();
        let (mut recovered, damaged) = decode_events(&serde_json::to_vec(&json).unwrap());
        assert!(damaged && recovered.running);
        assert_eq!(recovered.language, "en");
        assert_eq!(recovered.id, 1);
        assert_eq!(recovered.position, Some((50, 80)));
        assert_eq!(recovered.pending, None);
        assert_eq!(
            recovered.events().map(|e| e.id).collect::<Vec<_>>(),
            [1, 70, 4]
        );
        assert_eq!(recovered.add(Settings::default()), 71);
    }

    #[test]
    fn alert_levels_follow_clock_thresholds_and_serialize_in_state_order() {
        use AlertLevel::*;
        let s = Settings {
            soon_before: 240,
            urgent_before: 90,
            ..Settings::default()
        };
        for (seconds, level) in [
            (241, Normal),
            (240, Soon),
            (91, Soon),
            (90, Urgent),
            (1, Urgent),
            (0, Overdue),
            (-1, Overdue),
        ] {
            assert_eq!(s.alert_level(seconds), level);
        }
        let wire = serde_json::json!(["normal", "soon", "urgent", "overdue"]);
        assert_eq!(serde_json::to_value(AlertLevel::ALL).unwrap(), wire);
        assert_eq!(
            serde_json::from_value::<[AlertLevel; 4]>(wire).unwrap(),
            AlertLevel::ALL
        );
    }

    #[test]
    fn old_and_missing_state_phrases_use_the_original_phrase() {
        let mut s: Settings = serde_json::from_str(r#"{"phrase":"旧版文字"}"#).unwrap();
        s.upgrade_phrases(false);
        assert!(!s.per_state_phrases);
        assert_eq!(s.phrases_by_state, None);
        for enabled in [false, true] {
            s.per_state_phrases = enabled;
            for level in AlertLevel::ALL {
                assert!(s.dismissal_phrase(level).starts_with("旧版文字"));
                assert!(phrase_weight(s.dismissal_phrase(level)) >= 30);
            }
            validate(&s).unwrap();
        }
        s.phrase.clear();
        assert!(validate(&s).is_err());
    }

    #[test]
    fn only_active_phrases_are_required_and_previews_validate_one_level() {
        use AlertLevel::*;
        let mut s = Settings {
            phrase: String::new(),
            per_state_phrases: true,
            phrases_by_state: Some([
                "始".repeat(15),
                "快".repeat(15),
                "紧".repeat(15),
                "🎯".repeat(80),
            ]),
            ..Settings::default()
        };
        validate(&s).unwrap();
        for level in AlertLevel::ALL {
            for bad in [
                "",
                "  ",
                "a\nb",
                "a\rb",
                "a\tb",
                "a\u{2028}b",
                &"字".repeat(81),
            ] {
                s.phrases_by_state.as_mut().unwrap()[level as usize] = bad.into();
                assert_eq!(s.validate_phrase(level).unwrap_err(), PHRASE_ERROR);
                assert_eq!(validate(&s).unwrap_err(), PHRASE_ERROR);
                s.validate_phrase(if level == Normal { Soon } else { Normal })
                    .unwrap();
            }
            s.phrases_by_state.as_mut().unwrap()[level as usize] = "可用".repeat(8);
        }
        s.strong = false;
        s.phrases_by_state.as_mut().unwrap()[Overdue as usize].clear();
        validate(&s).unwrap();
        assert!(s.validate_phrase(Overdue).is_err());
        s.strong = true;
        s.per_state_phrases = false;
        assert!(validate(&s).is_err());
        s.phrase = DEFAULT_ZH.into();
        validate(&s).unwrap();
    }

    #[test]
    fn state_phrases_survive_saving_and_switching_modes() {
        let dir =
            std::env::temp_dir().join(format!("brink-phrases-{}-{}", std::process::id(), now()));
        assert!(!dir.exists());
        let mut saved = Saved::default();
        saved.settings.phrase = " 统一文字　".into();
        saved.settings.phrases_by_state =
            Some([" 正常 ", " 临近 ", " 紧急 ", " 已 超时 "].map(String::from));
        saved.settings.trim_phrases();
        saved.settings.upgrade_phrases(false);
        let shared = saved.settings.phrase.clone();
        let expected = saved.settings.phrases_by_state.clone().unwrap();
        for enabled in [true, false, true] {
            saved.settings.per_state_phrases = enabled;
            save_in(&dir, &saved).unwrap();
            saved = load_in(&dir, None, || panic!("unexpected first launch"));
            let s = &saved.settings;
            let wire = serde_json::to_value(s).unwrap();
            assert_eq!(wire["perStatePhrases"], enabled);
            assert_eq!(wire["phrasesByState"], serde_json::json!(expected));
            assert_eq!(s.phrase, shared);
            for (i, level) in AlertLevel::ALL.into_iter().enumerate() {
                assert_eq!(
                    s.dismissal_phrase(level),
                    if enabled { &expected[i] } else { &shared }
                );
            }
        }
        fs::remove_file(dir.join("config.json")).unwrap();
        fs::remove_dir(&dir).unwrap();
    }

    #[test]
    fn phrase_boundaries_and_migration() {
        for (input, weight) in [
            ("字".repeat(14) + "a", 29),
            ("字".repeat(15), 30),
            ("a".repeat(30), 30),
            ("𠀀".repeat(15), 30),
            ("  你好abc　".into(), 7),
            ("a".repeat(29), 29),
        ] {
            let mut s = Settings {
                phrase: input,
                ..Settings::default()
            };
            assert_eq!(phrase_weight(&s.phrase), weight);
            assert_eq!(validate(&s).is_ok(), weight >= 30);
            s.upgrade_phrases(false);
            let once = s.phrase.clone();
            s.upgrade_phrases(false);
            assert_eq!(s.phrase, once);
            validate(&s).unwrap();
        }
    }

    #[test]
    fn windows_ui_language_only_on_first_launch() {
        for (ui, expected) in [
            (0x0804, "zh"),
            (0x0404, "zh"),
            (0x0c04, "zh"),
            (0x0409, "en"),
            (0x0411, "en"),
        ] {
            let dir = std::env::temp_dir().join(format!(
                "brink-language-{}-{ui}-{}",
                std::process::id(),
                now()
            ));
            assert!(!dir.exists());
            let first = load_in(&dir, None, || ui);
            assert_eq!(first.language, expected);
            assert!(validate(&first.settings).is_ok());
            let mut next = load_in(&dir, None, || panic!("read system locale on second run"));
            assert_eq!(next.language, expected);
            next.language = if expected == "en" { "zh" } else { "en" }.into();
            save_in(&dir, &next).unwrap();
            let existing = load_in(&dir, None, || panic!("replaced manual choice"));
            assert_eq!(existing.language, next.language);
            assert_eq!(existing.settings.plan.title, first.settings.plan.title);
            fs::remove_file(dir.join("config.json")).unwrap();
            fs::remove_dir(&dir).unwrap();
        }
    }
    #[test]
    fn rhythm_is_saved_with_the_original_script() {
        let mut s = Settings::default();
        s.plan.reminders[0].template = "注意！{任务}，[停顿0.5秒]别再拖了。".into();
        s.short_pause_ms = 0;
        s.long_pause_ms = 2000;
        s.speed = 1.6;
        let stored = serde_json::to_vec(&s).unwrap();
        let mut restored: Settings = serde_json::from_slice(&stored).unwrap();
        assert_eq!(
            restored.plan.reminders[0].template,
            s.plan.reminders[0].template
        );
        assert_eq!(
            (
                restored.speed,
                restored.short_pause_ms,
                restored.long_pause_ms
            ),
            (1.6, 0, 2000)
        );
        assert!(validate(&restored).is_ok());
        restored.short_pause_ms = 1001;
        assert!(validate(&restored).is_err());
        restored.short_pause_ms = 1000;
        restored.long_pause_ms = 2001;
        assert!(validate(&restored).is_err());
        restored.long_pause_ms = 0;
        restored.speed = 0.6;
        assert!(validate(&restored).is_ok());
    }
    #[test]
    fn old_sirens_upgrade_to_alert_and_local_selection_round_trips() {
        for preset in 0..=2 {
            let mut old = serde_json::to_value(Settings::default()).unwrap();
            old.as_object_mut().unwrap().remove("alarmSound");
            old["siren"] = preset.into();
            old["volume"] = 37.into();
            let mut settings: Settings = serde_json::from_value(old).unwrap();
            assert!(settings.alarm_sound.is_empty());
            assert_eq!(settings.volume, 37);
            assert!(validate(&settings).is_ok());
            settings.alarm_sound = "ab".repeat(32);
            let encoded = serde_json::to_value(&settings).unwrap();
            assert!(encoded.get("siren").is_none());
            let restored: Settings = serde_json::from_value(encoded).unwrap();
            assert_eq!(restored.alarm_sound, settings.alarm_sound);
        }
    }

    #[test]
    fn clock_thresholds_and_male_default_are_independent_of_reminders() {
        let mut s: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(s.voice, "m1");
        assert_eq!((s.short_pause_ms, s.long_pause_ms), (150, 350));
        assert_eq!((s.soon_before, s.urgent_before), (3600, 600));
        s.soon_before = 240;
        s.urgent_before = 90;
        s.voice = "f1".into();
        assert!(validate(&s).is_ok());
        let copy: Settings = serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
        assert_eq!((copy.soon_before, copy.urgent_before), (240, 90));
        assert_eq!(copy.voice, "f1");
        assert_eq!(copy.plan.reminders[2].before, 600);
        for urgent in [0, 240, 241] {
            s.urgent_before = urgent;
            assert!(validate(&s).is_err());
        }
    }

    #[test]
    fn steps_drive_spoken_variables() {
        let mut s = Settings::default();
        s.plan
            .variables
            .insert("催办".into(), "{下一步}，{进度}".into());
        let r = Reminder {
            id: "q".into(),
            before: 20,
            interval: 0,
            template: "{催办}，{步骤2}".into(),
        };
        let line = |s: &Settings| rules::render(&compose(s).unwrap(), &r, now()).unwrap();
        assert_eq!(line(&s), "检查附件，已完成0项，共3项，上传材料");
        s.steps[0].done = true;
        assert_eq!(line(&s), "上传材料，已完成1项，共3项，上传材料");
        assert!(validate(&s).is_ok());
    }
}
