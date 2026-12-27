use crate::rules::{self, Plan, Reminder};
use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Step {
    pub text: String,
    pub done: bool,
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
            phrase: "我现在就开始".into(),
            scale: 0.84,
            soon_before: 3600,
            urgent_before: 600,
            locked: false,
            duration: 7200,
            by_duration: true,
        }
    }
}
#[derive(Default, Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Saved {
    pub language: String,
    pub settings: Settings,
    pub running: bool,
    pub position: Option<(i32, i32)>,
    pub checked: Option<i64>,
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
    if s.strong
        && (s.phrase.trim().is_empty()
            || s.phrase.chars().count() > 80
            || s.phrase.contains(['\n', '\t', '\r']))
    {
        return Err("请填写 1 到 80 字的解除文字。".into());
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
                s.settings.phrase = "I will start now".into();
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
    {
        if let Ok(s) = serde_json::from_slice::<Saved>(&bytes) {
            if validate(&s.settings).is_ok() {
                return s;
            }
        }
        let _ = fs::copy(&file, dir.join(format!("config.{}.bak", now())));
        Saved::default()
    }
}
// Read legacy configuration once. Never overwrite the old application's files or start its timer.
fn import_legacy(s: &mut Saved, bytes: &[u8]) {
    if let Ok(v) = serde_json::from_slice::<serde_json::Value>(bytes) {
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
        cfg.phrase = v["Phrase"].as_str().unwrap_or("我现在就开始").into();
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
