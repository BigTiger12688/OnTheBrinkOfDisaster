//! All instants are Unix milliseconds. User-supplied durations are whole seconds.
//! Every phase is left-closed and right-open: its successor owns their boundary.
use chrono::{DateTime, Datelike, Local, Timelike};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub title: String,
    pub next_step: String,
    pub started_at: i64,
    pub deadline: i64,
    #[serde(default)]
    pub variables: BTreeMap<String, String>,
    pub reminders: Vec<Reminder>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Reminder {
    pub id: String,
    /// Positive: phase threshold. Zero: deadline. -1: task-wide cadence.
    pub before: i64,
    #[serde(default)]
    pub interval: i64,
    pub template: String,
}

const MAX_SECONDS: i64 = 999 * 86_400;
const ALL_TASK: i64 = -1;
const MAX_TEXT: usize = 2_000;
const MAX_DEPTH: usize = 16;
pub const BUILTINS: &[&str] = &[
    "任务",
    "下一步",
    "剩余时间",
    "截止时间",
    "已超时",
    "已用时间",
    "提醒间隔",
    "总时长",
    "本阶段第几次",
    "task",
    "nextStep",
    "remaining",
    "deadline",
    "overdue",
    "elapsed",
    "interval",
    "duration",
    "count",
];

/// Before zero round up. After zero report only completed seconds of overtime.
pub fn remaining(plan: &Plan, now: i64) -> i64 {
    let ms = plan.deadline.saturating_sub(now);
    ms / 1000 + i64::from(ms % 1000 > 0)
}

type Event = (usize, i64);

fn phase_start(plan: &Plan, r: &Reminder) -> i64 {
    plan.deadline.saturating_sub(r.before.saturating_mul(1000))
}

fn period(r: &Reminder) -> i64 {
    if r.before == 0 {
        0
    } else {
        r.interval.saturating_mul(1000).max(0)
    }
}

/// A phase that began before the task was created starts its *repeat* clock
/// at task creation. Do not replay a missed threshold as a new reminder.
fn first_fire(plan: &Plan, r: &Reminder) -> Option<i64> {
    let start = phase_start(plan, r);
    if r.before != ALL_TASK && start >= plan.started_at {
        Some(start)
    } else if period(r) > 0 {
        plan.started_at.checked_add(period(r))
    } else {
        None
    }
}

/// Nearest occurrences of one series before enforcing phase boundaries.
/// No matter how long the computer sleeps, this takes constant time.
fn series(plan: &Plan, r: &Reminder, t: i64) -> (Option<i64>, Option<i64>) {
    let Some(first) = first_fire(plan, r) else {
        return (None, None);
    };
    if t < first {
        return (None, Some(first));
    }
    let step = period(r);
    if step == 0 {
        return (Some(first), None);
    }
    let last = t - t.saturating_sub(first) % step;
    (Some(last), last.checked_add(step))
}

/// Evaluate the active phase and the independent task-wide interval.
/// A strict comparison keeps phase reminders first on equal timestamps.
fn adjacent(plan: &Plan, t: i64) -> (Option<Event>, Option<Event>) {
    let mut active: Option<Event> = None;
    let mut next: Option<Event> = None;
    let mut all_task = None;
    for (i, r) in plan.reminders.iter().enumerate() {
        if r.before == ALL_TASK {
            all_task = Some(i);
            continue;
        }
        let threshold = phase_start(plan, r);
        if threshold <= t.max(plan.started_at) {
            if active.is_none_or(|(_, at)| threshold > at) {
                active = Some((i, threshold));
            }
        } else if next.is_none_or(|(_, at)| threshold < at) {
            next = Some((i, threshold));
        }
    }
    let mut last = None;
    for i in active.map(|(i, _)| i).into_iter().chain(all_task) {
        let (previous, upcoming) = series(plan, &plan.reminders[i], t);
        if let Some(at) = previous {
            if (at < plan.deadline || plan.reminders[i].before == 0)
                && last.is_none_or(|(_, n)| at > n)
            {
                last = Some((i, at));
            }
        }
        if let Some(at) = upcoming {
            if (at < plan.deadline || plan.reminders[i].before == 0)
                && next.is_none_or(|(_, n)| at < n)
            {
                next = Some((i, at));
            }
        }
    }
    (last, next)
}

/// Return only the latest event in (previous, now]. Keep the last checked
/// timestamp monotonic when the wall clock moves backwards. On initial start
/// only a just-reached second or an already-expired deadline should announce.
pub fn due(plan: &Plan, previous: Option<i64>, now: i64) -> Option<(usize, i64)> {
    let event = adjacent(plan, now).0?;
    let crossed = previous.map_or_else(
        || event.1 == plan.deadline || now.saturating_sub(event.1) < 1000,
        |last| event.1 > last,
    );
    crossed.then_some(event)
}

/// Strictly after the supplied instant, suitable for pre-rendering the next line.
pub fn next_due(plan: &Plan, after: i64) -> Option<(usize, i64)> {
    adjacent(plan, after).1
}

/// Enforce this only on new saves and starts. Previously saved plans must
/// remain readable even if a repeat could never fit before the next stage.
pub fn repeat_error(plan: &Plan) -> Option<String> {
    let thresholds: BTreeSet<i64> = plan
        .reminders
        .iter()
        .map(|r| r.before)
        .filter(|&before| before >= 0)
        .collect();
    for (index, r) in plan.reminders.iter().enumerate() {
        if r.before <= 0 || r.interval <= 0 {
            continue;
        }
        let next = thresholds
            .range(..r.before)
            .next_back()
            .copied()
            .unwrap_or(0);
        let span = r.before - next;
        if r.interval >= span {
            let number = index + 1;
            if span == 1 {
                return Some(format!(
                    "第 {number} 条提醒的阶段只有 1 秒，无法重复，请改为单次提醒。"
                ));
            }
            let mut rest = span;
            let mut parts = Vec::new();
            for (unit, name) in [(86400, "天"), (3600, "小时"), (60, "分钟"), (1, "秒")] {
                if rest >= unit {
                    parts.push(format!("{} {name}", rest / unit));
                    rest %= unit;
                }
            }
            return Some(format!(
                "第 {number} 条提醒的重复间隔须短于本阶段的 {}，也可改为单次提醒。",
                parts.join(" ")
            ));
        }
    }
    None
}

/// Up to five timestamps for a single card, each strictly after `after`.
/// A card's own stage ends at the next smaller nonnegative threshold. The
/// task-wide cadence includes theoretical ties, which adjacent() resolves.
pub fn stage_times(plan: &Plan, index: usize, after: i64) -> Vec<i64> {
    let Some(card) = plan.reminders.get(index) else {
        return vec![];
    };
    if card.before < ALL_TASK || after >= plan.deadline {
        return vec![];
    }
    let Some(first) = series(plan, card, after).1 else {
        return vec![];
    };
    if card.before == 0 {
        return vec![first];
    }
    let end = plan
        .reminders
        .iter()
        .filter(|r| (0..card.before).contains(&r.before))
        .max_by_key(|r| r.before)
        .map_or(plan.deadline, |r| phase_start(plan, r));
    let step = period(card);
    std::iter::successors(Some(first), |at| {
        if step > 0 {
            at.checked_add(step)
        } else {
            None
        }
    })
    .take_while(|&at| at < end)
    .take(5)
    .collect()
}

pub fn validate(plan: &Plan) -> Result<(), String> {
    if plan.title.trim().is_empty() {
        return Err("请填写任务名称。".into());
    }
    if plan.deadline <= plan.started_at {
        return Err("截止时间要晚于开始时间。".into());
    }
    if plan.deadline.saturating_sub(plan.started_at) > MAX_SECONDS * 1000 {
        return Err("倒计时最长为 999 天。".into());
    }
    if DateTime::from_timestamp_millis(plan.deadline).is_none() {
        return Err("截止日期无效。".into());
    }
    for (name, value) in &plan.variables {
        if name.is_empty() || name.trim() != name || name.contains(['{', '}', '\r', '\n']) {
            return Err("请填写变量名，去掉大括号、换行和首尾空格。".into());
        }
        if BUILTINS.contains(&name.as_str()) {
            return Err(format!("「{name}」是内置变量，请换个名字。"));
        }
        if value.trim().is_empty() {
            return Err(format!("请为「{name}」填写变量值。"));
        }
    }
    let mut ids = BTreeSet::new();
    let mut times = BTreeSet::new();
    for (i, r) in plan.reminders.iter().enumerate() {
        let label = format!("第 {} 条提醒", i + 1);
        if r.id.trim().is_empty() || !ids.insert(&r.id) {
            return Err(format!("{label}的编号为空或重复，请重新添加。"));
        }
        if !(ALL_TASK..=MAX_SECONDS).contains(&r.before) {
            return Err(format!("{label}的提前时间应在 0 秒到 999 天之间。"));
        }
        if !times.insert(r.before) {
            if r.before == ALL_TASK {
                return Err("每个任务只能设置一条全程间隔提醒。".into());
            }
            return Err(format!("{label}与前面的提醒时间重复。"));
        }
        if r.before == ALL_TASK && r.interval == 0 {
            return Err("全程间隔提醒至少要间隔 1 秒。".into());
        }
        if !(0..=MAX_SECONDS).contains(&r.interval) {
            return Err(format!(
                "{label}的重复间隔应在 1 秒到 999 天之间，单次提醒请设为 0。"
            ));
        }
        if r.before == 0 && r.interval != 0 {
            return Err("到点提醒只能播放一次，请将重复间隔设为 0。".into());
        }
        let when = first_fire(plan, r).unwrap_or_else(|| phase_start(plan, r));
        render(plan, r, when).map_err(|e| format!("{label}的文案有误。{e}"))?;
    }
    if !times.contains(&0) {
        return Err("请保留一条到点提醒。".into());
    }
    // Check even unused variables so a malformed custom definition cannot
    // silently break the next card that starts using it.
    let mut resolver = Resolver::new(plan, &plan.reminders[0], plan.started_at);
    for key in plan.variables.keys() {
        resolver
            .lookup(key)
            .map_err(|e| format!("变量「{key}」有误。{e}"))?;
    }
    Ok(())
}

/// Expand templates with the same time base for every nested reference.
pub fn render(plan: &Plan, r: &Reminder, now: i64) -> Result<String, String> {
    if r.template.trim().is_empty() {
        return Err("请填写播报内容。".into());
    }
    let output = Resolver::new(plan, r, now).expand(&r.template)?;
    if output.trim().is_empty() {
        return Err("展开后没有可播报的内容。".into());
    }
    Ok(output)
}

struct Resolver<'a> {
    plan: &'a Plan,
    reminder: &'a Reminder,
    now: i64,
    path: Vec<String>,
    cache: BTreeMap<String, String>,
}

impl<'a> Resolver<'a> {
    fn new(plan: &'a Plan, reminder: &'a Reminder, now: i64) -> Self {
        Self {
            plan,
            reminder,
            now,
            path: vec![],
            cache: BTreeMap::new(),
        }
    }

    fn lookup(&mut self, name: &str) -> Result<String, String> {
        if let Some(v) = self.cache.get(name) {
            return Ok(v.clone());
        }
        let p = self.plan;
        let r = self.reminder;
        let left = remaining(p, self.now);
        let value = match name {
            "任务" | "task" => p.title.clone(),
            "下一步" if p.next_step.trim().is_empty() => "从第一步做起".into(),
            "nextStep" if p.next_step.trim().is_empty() => "take the first step".into(),
            "下一步" | "nextStep" => p.next_step.clone(),
            "剩余时间" => duration(left.max(0)),
            "remaining" => english_duration(left.max(0)),
            "截止时间" => spoken_deadline(p.deadline, self.now)?,
            "deadline" => english_deadline(p.deadline, self.now)?,
            "已超时" => duration((-left).max(0)),
            "overdue" => english_duration((-left).max(0)),
            "已用时间" => duration(self.now.saturating_sub(p.started_at).max(0) / 1000),
            "elapsed" => english_duration(self.now.saturating_sub(p.started_at).max(0) / 1000),
            "总时长" => duration(remaining(p, p.started_at).max(0)),
            "duration" => english_duration(remaining(p, p.started_at).max(0)),
            "提醒间隔" if period(r) == 0 => "仅一次".into(),
            "提醒间隔" => duration(r.interval),
            "interval" if period(r) == 0 => "once".into(),
            "interval" => english_duration(r.interval),
            "本阶段第几次" | "count" => {
                let step = period(r);
                let index = if step > 0 {
                    self.now
                        .saturating_sub(first_fire(p, r).unwrap_or(self.now))
                        .max(0)
                        / step
                } else {
                    0
                };
                if name == "count" {
                    english_number(index + 1)
                } else {
                    number(index + 1, false)
                }
            }
            _ => {
                let raw = p
                    .variables
                    .get(name)
                    .ok_or_else(|| format!("找不到变量「{name}」，请先添加或改用已有变量。"))?;
                if self.path.iter().any(|s| s == name) {
                    return Err(format!(
                        "变量循环引用：{} → {name}。",
                        self.path.join(" → ")
                    ));
                }
                if self.path.len() >= MAX_DEPTH {
                    return Err(format!("变量引用超过 {MAX_DEPTH} 层，请简化定义。"));
                }
                self.path.push(name.to_string());
                let nested = self.expand(raw);
                self.path.pop();
                nested?
            }
        };
        if value.chars().count() > MAX_TEXT {
            return Err(format!("变量「{name}」展开后超过 {MAX_TEXT} 字。"));
        }
        self.cache.insert(name.to_string(), value.clone());
        Ok(value)
    }

    fn expand(&mut self, text: &str) -> Result<String, String> {
        if text.chars().take(MAX_TEXT + 1).count() > MAX_TEXT {
            return Err(format!("单条文案或变量值不能超过 {MAX_TEXT} 字。"));
        }
        let mut out = String::new();
        let mut size = 0;
        let mut chars = text.chars().enumerate().peekable();
        while let Some((position, c)) = chars.next() {
            if (c == '{' || c == '}') && chars.peek().is_some_and(|&(_, ch)| ch == c) {
                chars.next();
                out.push(c);
                size += 1;
            } else if c == '}' {
                return Err(format!("第 {} 个字符处多了一个右大括号。", position + 1));
            } else if c == '{' {
                let mut key = String::new();
                loop {
                    match chars.next() {
                        Some((_, '}')) => break,
                        Some((_, '{')) => return Err("请在每对大括号里填写一个变量名。".into()),
                        Some((_, ch)) => key.push(ch),
                        None => {
                            return Err(format!("第 {} 个字符处的左大括号没有闭合。", position + 1))
                        }
                    }
                }
                let name = key.trim();
                if name.is_empty() {
                    return Err("请在每对大括号里填写一个变量名。".into());
                }
                let value = self.lookup(name)?;
                size += value.chars().count();
                out.push_str(&value);
            } else {
                out.push(c);
                size += 1;
            }
            if size > MAX_TEXT {
                return Err(format!("文案展开后超过 {MAX_TEXT} 字，请缩短变量或文案。"));
            }
        }
        Ok(out)
    }
}

fn number(n: i64, liang: bool) -> String {
    const D: [char; 10] = ['零', '一', '二', '三', '四', '五', '六', '七', '八', '九'];
    if liang && n == 2 {
        return "两".into();
    }
    if !(0..100_000_000).contains(&n) {
        return n.to_string();
    }
    if n < 10 {
        return D[n as usize].to_string();
    }
    if n >= 10_000 {
        let lower = n % 10_000;
        let mut result = number(n / 10_000, false) + "万";
        if lower > 0 {
            if lower < 1000 {
                result.push('零');
            }
            if (10..20).contains(&lower) {
                result.push('一');
            }
            result.push_str(&number(lower, false));
        }
        return result;
    }
    let mut out = String::new();
    let mut gap = false;
    for (base, unit) in [(1000, "千"), (100, "百"), (10, "十"), (1, "")] {
        let digit = (n / base) % 10;
        if digit == 0 {
            gap |= !out.is_empty();
            continue;
        }
        if gap {
            out.push('零');
            gap = false;
        }
        if !(base == 10 && digit == 1 && out.is_empty()) {
            out.push(if base >= 100 && digit == 2 {
                '两'
            } else {
                D[digit as usize]
            });
        }
        out.push_str(unit);
    }
    out
}

fn duration(seconds: i64) -> String {
    if seconds == 0 {
        return "零秒".into();
    }
    let mut out = String::new();
    let mut rest = seconds;
    for (unit, label) in [
        (86400, "天"),
        (3600, "小时"),
        (60, if seconds % 60 > 0 { "分" } else { "分钟" }),
        (1, "秒"),
    ] {
        let value = rest / unit;
        if value > 0 {
            out.push_str(&number(value, true));
            out.push_str(label);
        }
        rest %= unit;
    }
    out
}

fn english_number(n: i64) -> String {
    const SMALL: [&str; 20] = [
        "zero",
        "one",
        "two",
        "three",
        "four",
        "five",
        "six",
        "seven",
        "eight",
        "nine",
        "ten",
        "eleven",
        "twelve",
        "thirteen",
        "fourteen",
        "fifteen",
        "sixteen",
        "seventeen",
        "eighteen",
        "nineteen",
    ];
    const TENS: [&str; 10] = [
        "", "", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
    ];
    if n < 20 {
        return SMALL[n.max(0) as usize].into();
    }
    if n < 100 {
        let tens = TENS[(n / 10) as usize];
        return if n % 10 == 0 {
            tens.into()
        } else {
            format!("{tens}-{}", SMALL[(n % 10) as usize])
        };
    }
    for (base, unit) in [
        (1_000_000_000_000, "trillion"),
        (1_000_000_000, "billion"),
        (1_000_000, "million"),
        (1000, "thousand"),
        (100, "hundred"),
    ] {
        if n >= base {
            let prefix = format!("{} {unit}", english_number(n / base));
            return if n % base == 0 {
                prefix
            } else {
                format!("{prefix} {}", english_number(n % base))
            };
        }
    }
    n.to_string()
}

fn english_duration(seconds: i64) -> String {
    let mut rest = seconds;
    let mut parts = vec![];
    for (unit, label) in [
        (86400, "day"),
        (3600, "hour"),
        (60, "minute"),
        (1, "second"),
    ] {
        let value = rest / unit;
        rest %= unit;
        if value > 0 {
            parts.push(format!(
                "{} {label}{}",
                english_number(value),
                if value == 1 { "" } else { "s" }
            ));
        }
    }
    match parts.pop() {
        None => "zero seconds".into(),
        Some(last) if parts.is_empty() => last,
        Some(last) => format!("{} and {last}", parts.join(", ")),
    }
}

fn local(ms: i64) -> Result<DateTime<Local>, String> {
    DateTime::from_timestamp_millis(ms)
        .map(|t| t.with_timezone(&Local))
        .ok_or_else(|| "时间无效。".to_string())
}

fn english_deadline(deadline: i64, now: i64) -> Result<String, String> {
    let (end, current) = (local(deadline)?, local(now)?);
    let day = match (end.date_naive() - current.date_naive()).num_days() {
        -1 => "yesterday".into(),
        0 => "today".into(),
        1 => "tomorrow".into(),
        _ => {
            let ordinal = match end.day() {
                1 | 21 | 31 => "st",
                2 | 22 => "nd",
                3 | 23 => "rd",
                _ => "th",
            };
            let mut date = format!("{} {}{ordinal}", end.format("%B"), end.day());
            if end.year() != current.year() {
                date.push_str(&format!(", {}", end.year()));
            }
            date
        }
    };
    let (pm, hour) = end.hour12();
    let minute = match end.minute() {
        0 => String::new(),
        m @ 1..=9 => format!(" oh {}", english_number(i64::from(m))),
        m => format!(" {}", english_number(i64::from(m))),
    };
    let time = match (end.hour(), end.minute()) {
        (0, 0) => "midnight".into(),
        (12, 0) => "noon".into(),
        _ => format!(
            "{}{minute} {}",
            english_number(i64::from(hour)),
            if pm { "PM" } else { "AM" }
        ),
    };
    if end.second() == 0 {
        Ok(format!("{day} at {time}"))
    } else {
        Ok(format!(
            "{day} at {} past {time}",
            english_duration(i64::from(end.second()))
        ))
    }
}

fn spoken_deadline(deadline: i64, now: i64) -> Result<String, String> {
    let (end, current) = (local(deadline)?, local(now)?);
    let day = match (end.date_naive() - current.date_naive()).num_days() {
        -1 => "昨天".into(),
        0 => "今天".into(),
        1 => "明天".into(),
        2 => "后天".into(),
        _ => format!(
            "{}月{}号",
            number(end.month() as i64, false),
            number(end.day() as i64, false)
        ),
    };
    let h = end.hour() as i64;
    let period = match h {
        0..=5 => "凌晨",
        6..=8 => "早上",
        9..=11 => "上午",
        12 => "中午",
        13..=17 => "下午",
        _ => "晚上",
    };
    let hour = number(if h > 12 { h - 12 } else { h }, true);
    let mut time = format!("{day}{period}{hour}点");
    let (m, s) = (end.minute() as i64, end.second() as i64);
    if m == 0 && s == 0 {
        time.push('整');
        return Ok(time);
    }
    if (1..10).contains(&m) {
        time.push('零');
    }
    time.push_str(&number(m, false));
    time.push('分');
    if s != 0 {
        time.push_str(&number(s, false));
        time.push('秒');
    }
    Ok(time)
}

/// The legacy API returns Chinese diagnostics as strings. Translate only known
/// message shapes, so user-defined names, cycle paths and OS details survive.
pub fn english_error(message: &str) -> String {
    if let Some((index, span)) = message
        .strip_prefix("第 ")
        .and_then(|s| s.strip_suffix("，也可改为单次提醒。"))
        .and_then(|s| s.split_once(" 条提醒的重复间隔须短于本阶段的 "))
    {
        let length = span
            .replace(" 天", "d")
            .replace(" 小时", "h")
            .replace(" 分钟", "m")
            .replace(" 秒", "s");
        return format!(
            "Reminder {index} has a {length} window. Choose a shorter interval or play it once."
        );
    }
    if let Some((index, detail)) = message
        .strip_prefix("第 ")
        .and_then(|s| s.split_once(" 条提醒的文案有误。"))
    {
        return format!(
            "Check the text for reminder {index}. {}",
            plain_error(detail)
        );
    }
    if let Some((name, detail)) = message
        .strip_prefix("变量「")
        .and_then(|s| s.split_once("」有误。"))
    {
        return format!("Check the variable “{name}”. {}", plain_error(detail));
    }
    if let Some(detail) = message.strip_prefix("语音合成失败。") {
        return format!("Speech generation failed. {}", plain_error(detail));
    }
    plain_error(message)
}

fn plain_error(message: &str) -> String {
    let translation = match message {
        "请填写任务名称。" => "Enter a task name.",
        "截止时间要晚于开始时间。" => "Choose a deadline after the start time.",
        "倒计时最长为 999 天。" => "The maximum countdown is 999 days.",
        "截止日期无效。" => "Choose a valid deadline.",
        "请填写变量名，去掉大括号、换行和首尾空格。" => {
            "Enter a variable name without braces, line breaks or surrounding spaces."
        }
        "每个任务只能设置一条全程间隔提醒。" => {
            "You can set only one repeating reminder for the entire task."
        }
        "全程间隔提醒至少要间隔 1 秒。" => {
            "The repeat interval for the entire task must be at least one second."
        }
        "到点提醒只能播放一次，请将重复间隔设为 0。" => {
            "The deadline reminder plays once. Set its interval to zero."
        }
        "请保留一条到点提醒。" => "Keep one reminder at the deadline.",
        "请填写播报内容。" => "Enter the text to read aloud.",
        "展开后没有可播报的内容。" => {
            "The reminder is empty after filling in its variables."
        }
        "请在每对大括号里填写一个变量名。" => {
            "Enter one variable name inside each pair of braces."
        }
        "时间无效。" => "Invalid date or time.",
        "离线语音进程已退出，请检查 ZipVoice 文件夹及处理器支持。" => {
            "The offline speech engine stopped. Check the ZipVoice folder and CPU compatibility."
        }
        "语音播放已中断，请重新启动软件。" => {
            "Speech playback was interrupted. Restart the app."
        }
        "请选择有效的音色。" | "请选择有效的中文音色。" => {
            "Select a valid voice."
        }
        "缺少试听文件，请检查 ZipVoice/Samples 文件夹。" => {
            "The voice sample is missing. Check the ZipVoice/Samples folder."
        }
        "停顿时长应为 0 到 5 秒。" => "Set the pause between 0 and 5 seconds.",
        "停顿过多，请将文案缩短到 64 段以内。" => {
            "Too many pauses. Use up to 64 speech segments."
        }
        "请填写可朗读的语音内容，最多 2000 字。" => {
            "Enter up to 2,000 characters of text to read aloud."
        }
        "语速应在 0.6 到 1.6 倍之间。" | "语速应介于零点六到一点六倍。" => {
            "Set the speech speed between 0.6× and 1.6×."
        }
        "无法启动本地合成队列，请重新打开软件。" => {
            "The speech queue could not start. Restart the app."
        }
        "找不到 ZipVoice/ZipVoice.exe，请完整解压本地语音包。" => {
            "ZipVoice/ZipVoice.exe is missing. Extract the entire offline voice package."
        }
        "找不到本地语音缓存目录。" => "The speech cache folder is missing.",
        "语音合成已停止。" => "Speech generation stopped.",
        "本机语音合成超时，请缩短文案再试。" => {
            "Speech generation timed out. Shorten the reminder and try again."
        }
        "请检查本地模型文件。" => "Check the local voice model files.",
        "请检查 ZipVoice/References 中的参考音频。" => {
            "Check the reference audio in ZipVoice/References."
        }
        "请检查模型文件和语音缓存目录的访问权限。" => {
            "Check access to the model files and the speech cache folder."
        }
        "找不到语音文件，或文件过大。" => "The speech file is missing or too large.",
        "语音文件不完整或格式错误，请检查离线语音包。" => {
            "The speech file is incomplete or invalid. Check the offline voice package."
        }
        "无法创建语音播放事件。" => "Could not initialize speech playback.",
        "无法打开音频设备，请检查耳机或扬声器。" => {
            "Could not open an audio device. Check your headphones or speakers."
        }
        "无法准备语音输出。" => "Could not prepare the audio output.",
        "播放失败，请检查音频设备。" => "Playback failed. Check your audio device.",
        "音频设备未返回播放完成状态，请检查默认输出设备。" => {
            "The audio device did not confirm playback finished. Check your default output device."
        }
        // The packaged processor reports its own diagnostics through JSONL.
        "缺少必填参数。" => "A required speech parameter is missing.",
        "语音参数不能为空。" => "Speech parameters cannot be empty.",
        "未生成有效语音，请尝试更完整的文案。" => {
            "No usable speech was generated. Try a full sentence."
        }
        "生成的语音没有可识别的声音。" => "The generated speech was silent.",
        "无法写入语音缓存，请检查目录权限。" => {
            "Cannot write to the speech cache. Check folder permissions."
        }
        "无法读取语音请求。" => "Could not read the speech request.",
        "需要 WAV 文件绝对路径。" => "Provide an absolute path to a WAV file.",
        "单条文案最多支持两千字。" => {
            "Each reminder can contain up to 2,000 characters."
        }
        "找不到指定的音色。" | "不支持的音色" => {
            "The selected voice is unavailable."
        }
        "缺少语音模型，请完整解压 ZipVoice 目录。" => {
            "A voice model is missing. Extract the entire ZipVoice folder."
        }
        "语音模型加载失败，请检查内存与模型文件。" => {
            "The voice model could not load. Check available memory and model files."
        }
        "离线合成失败，请检查文案和语音模型。" => {
            "Check the reminder text and the offline voice model."
        }
        "播报文案过长，未能读完。请分句后重试。" => {
            "The reminder was too long to finish. Split it into shorter sentences."
        }
        "合成结果异常，请重试。" => {
            "The voice engine returned invalid audio. Try again."
        }
        "合成失败，请检查输出路径、磁盘和内存。" => {
            "Check the output path, free disk space and available memory."
        }
        _ => return formatted_error(message),
    };
    translation.into()
}

fn formatted_error(message: &str) -> String {
    // Exactly one variable per pattern. Never translate inside the value.
    for (pattern, english) in [
        ("第 {} 条提醒的阶段只有 1 秒，无法重复，请改为单次提醒。", "Reminder {} has only one second. Set it to play once."),
        ("语音包缺少有效文件 ZipVoice/{}，请重新完整解压。", "ZipVoice/{} is missing or empty. Extract the entire voice package again."),
        ("「{}」是内置变量，请换个名字。", "“{}” is a built-in variable. Choose another name."),
        ("请为「{}」填写变量值。", "Enter a value for “{}”."),
        ("第 {} 条提醒的编号为空或重复，请重新添加。", "Reminder {} has a missing or duplicate ID. Add it again."),
        ("第 {} 条提醒的提前时间应在 0 秒到 999 天之间。", "Choose a time between zero seconds and 999 days before the deadline for reminder {}."),
        ("第 {} 条提醒与前面的提醒时间重复。", "Reminder {} has the same time as an earlier reminder."),
        ("第 {} 条提醒的重复间隔应在 1 秒到 999 天之间，单次提醒请设为 0。", "Set the interval for reminder {} between one second and 999 days, or zero to play once."),
        ("找不到变量「{}」，请先添加或改用已有变量。", "Unknown variable “{}”. Add it or choose an existing variable."),
        ("变量循环引用：{}。", "Circular variable reference detected ({})."),
        ("变量引用超过 {} 层，请简化定义。", "Variables can be nested up to {} levels. Simplify their definitions."),
        ("变量「{}」展开后超过 2000 字。", "The expanded value of “{}” exceeds 2,000 characters."),
        ("单条文案或变量值不能超过 {} 字。", "Each reminder or variable value can contain up to {} characters."),
        ("第 {} 个字符处多了一个右大括号。", "Unexpected closing brace at character {}."),
        ("第 {} 个字符处的左大括号没有闭合。", "Missing closing brace for the opening brace at character {}."),
        ("文案展开后超过 {} 字，请缩短变量或文案。", "The expanded reminder exceeds {} characters. Shorten the text or variable values."),
        ("无法启动离线语音引擎。{}", "Could not start the offline speech engine. {}"),
        ("无法创建语音缓存目录。{}", "Could not create the speech cache folder. {}"),
        ("无法保存语音缓存。{}", "Could not save the generated speech. {}"),
        ("无法读取本地语音。{}", "Could not read the local speech file. {}"),
    ] {
        let Some((prefix, suffix)) = pattern.split_once("{}") else { continue };
        if let Some(field) = message.strip_prefix(prefix).and_then(|s| s.strip_suffix(suffix)) {
            return english.replacen("{}", field, 1);
        }
    }
    message.into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn card(id: &str, before: i64, interval: i64) -> Reminder {
        Reminder {
            id: id.into(),
            before,
            interval,
            template: "{任务}，还剩{剩余时间}。".into(),
        }
    }
    fn task() -> Plan {
        Plan {
            title: "提交材料".into(),
            next_step: "核对附件".into(),
            started_at: 10_123,
            deadline: 130_123,
            variables: BTreeMap::from([
                ("称呼".into(), "小林".into()),
                (
                    "行动".into(),
                    "{称呼}，别再等了。{剩余时间}后就要{任务}，马上{下一步}。".into(),
                ),
            ]),
            reminders: vec![
                card("last", 20, 5),
                card("deadline", 0, 0),
                card("early", 100, 20),
            ],
        }
    }
    fn speak(p: &Plan, text: &str, now: i64) -> Result<String, String> {
        let mut r = p.reminders[0].clone();
        r.template = text.into();
        render(p, &r, now)
    }

    #[test]
    fn serde_contract() {
        let p = task();
        validate(&p).unwrap();
        let mut json = serde_json::to_value(&p).unwrap();
        assert_eq!(json["nextStep"], "核对附件");
        assert_eq!(json["startedAt"], 10_123);
        assert_eq!(json["reminders"][0]["interval"], 5);
        json["reminders"][0]
            .as_object_mut()
            .unwrap()
            .remove("interval");
        let restored: Plan = serde_json::from_value(json).unwrap();
        assert_eq!(restored.reminders[0].interval, 0);
        validate(&restored).unwrap();
    }

    #[test]
    fn precise_seconds() {
        let p = task();
        for (offset, s) in [
            (-1001, 2),
            (-1000, 1),
            (-1, 1),
            (0, 0),
            (1, 0),
            (999, 0),
            (1000, -1),
        ] {
            assert_eq!(remaining(&p, p.deadline + offset), s);
        }
    }

    #[test]
    fn no_restart_burst_or_tick_drift() {
        let p = task();
        assert_eq!(due(&p, None, 30_122), None);
        assert_eq!(due(&p, None, 30_124), Some((2, 30_123)));
        assert_eq!(due(&p, None, 31_123), None);
        assert_eq!(due(&p, Some(30_122), 30_123), Some((2, 30_123)));
        assert_eq!(due(&p, Some(30_123), 45_789), None);
        assert_eq!(due(&p, Some(30_123), 51_000), Some((2, 50_123)));
        assert_eq!(next_due(&p, 51_000), Some((2, 70_123)));
        assert_eq!(due(&p, Some(110_123), 110_122), None);
        assert_eq!(due(&p, Some(20_000), 129_901), Some((0, 125_123)));
        assert_eq!(due(&p, Some(20_000), 900_000), Some((1, 130_123)));
        assert_eq!(due(&p, None, 900_000), Some((1, 130_123)));
        assert_eq!(due(&p, Some(130_123), 900_000), None);
        assert_eq!(next_due(&p, 900_000), None);
    }

    #[test]
    fn one_card_owns_shared_boundary() {
        let p = task();
        assert_eq!(next_due(&p, 90_123), Some((0, 110_123)));
        assert_eq!(due(&p, Some(110_122), 110_123), Some((0, 110_123)));
        assert_eq!(next_due(&p, 110_123), Some((0, 115_123)));
        assert_eq!(next_due(&p, 125_123), Some((1, 130_123)));
        assert_eq!(due(&p, Some(125_123), 130_123), Some((1, 130_123)));
    }

    #[test]
    fn task_interval_runs_across_phases_and_yields_on_ties() {
        let mut p = task();
        p.reminders.insert(0, card("throughout", ALL_TASK, 10));
        validate(&p).unwrap();
        assert_eq!(next_due(&p, 0), Some((0, 20_123)));
        assert_eq!(due(&p, None, p.started_at), None);
        assert_eq!(due(&p, None, 20_123), Some((0, 20_123)));
        // Threshold, periodic repeat, next threshold and deadline all coincide.
        for (i, at) in [
            (3, 30_123),
            (3, 50_123),
            (1, 110_123),
            (1, 120_123),
            (2, 130_123),
        ] {
            assert_eq!(next_due(&p, at - 1), Some((i, at)));
            assert_eq!(due(&p, Some(at - 1), at), Some((i, at)));
            assert_eq!(due(&p, Some(at), at + 1), None);
        }
        assert_eq!(next_due(&p, 30_123), Some((0, 40_123)));
        assert_eq!(due(&p, Some(0), 41_000), Some((0, 40_123)));
        assert_eq!(due(&p, Some(0), 101_999), Some((0, 100_123)));
        assert_eq!(due(&p, Some(0), 500_000), Some((2, 130_123)));
        assert_eq!(next_due(&p, p.deadline), None);
        assert_eq!(due(&p, Some(p.deadline), 500_000), None);
    }

    #[test]
    fn task_interval_template_and_short_timer() {
        let mut p = task();
        let mut global = card("throughout", ALL_TASK, 11);
        global.template =
            "每{提醒间隔}一次，第{本阶段第几次}次。已用{已用时间}，还剩{剩余时间}。".into();
        p.reminders = vec![global, card("deadline", 0, 0)];
        validate(&p).unwrap();
        assert_eq!(next_due(&p, 10_123), Some((0, 21_123)));
        assert_eq!(
            render(&p, &p.reminders[0], 43_123).unwrap(),
            "每十一秒一次，第三次。已用三十三秒，还剩一分二十七秒。"
        );
        p.started_at = p.deadline - 11_000;
        assert_eq!(next_due(&p, 0), Some((1, p.deadline)));
        p.started_at += 1;
        assert_eq!(next_due(&p, p.started_at), Some((1, p.deadline)));
        assert_eq!(
            due(&p, Some(p.started_at), p.deadline),
            Some((1, p.deadline))
        );
        p.reminders[0].interval = 0;
        assert!(validate(&p).unwrap_err().contains("间隔"));
        p.reminders[0].interval = 2;
        p.reminders.push(card("duplicate", ALL_TASK, 3));
        assert!(validate(&p).unwrap_err().contains("只能设置一条"));
    }

    #[test]
    fn start_in_middle_of_repeat() {
        let mut p = task();
        p.started_at = 38_560;
        assert_eq!(due(&p, None, p.started_at), None);
        assert_eq!(next_due(&p, 0), Some((2, 58_560)));
        assert_eq!(due(&p, Some(38_560), 95_000), Some((2, 78_560)));
        assert_eq!(next_due(&p, 98_560), Some((0, 110_123)));
        p.started_at = 30_123;
        assert_eq!(due(&p, None, p.started_at), Some((2, 30_123)));
        p.started_at += 1;
        assert_eq!(due(&p, None, p.started_at), None);
        assert_eq!(next_due(&p, p.started_at), Some((2, 50_124)));
        p.reminders[2].interval = 0;
        assert_eq!(next_due(&p, p.started_at), Some((0, 110_123)));
        p.started_at = 127_800;
        assert_eq!(next_due(&p, p.started_at), Some((1, 130_123)));
    }

    #[test]
    fn repeat_validation_uses_the_whole_phase_and_preserves_old_plans() {
        let mut p = task();
        p.reminders = vec![
            card("global", ALL_TASK, 8 * 86400),
            card("deadline", 0, 0),
            card("urgent", 360, 3 * 86400),
            card("earlier", 425, 64),
        ];
        // A saved legacy configuration is still valid for loading.
        validate(&p).unwrap();
        let message = repeat_error(&p).unwrap();
        assert!(message.contains("第 3 条提醒") && message.contains("6 分钟"));
        assert_eq!(
            english_error(&message),
            "Reminder 3 has a 6m window. Choose a shorter interval or play it once."
        );
        p.reminders[2].interval = 360;
        assert_eq!(repeat_error(&p).unwrap(), message);
        p.reminders[2].interval = 359;
        assert_eq!(repeat_error(&p), None);
        // The earlier stage lasts only 65 seconds, not 425.
        p.reminders[3].interval = 65;
        let message = repeat_error(&p).unwrap();
        assert!(message.contains("第 4 条提醒") && message.contains("1 分钟 5 秒"));
        assert!(english_error(&message).contains("1m 5s"));
        p.reminders[3].interval = 0;
        assert!(repeat_error(&p).is_none());
        // A missing deadline card still implies a zero threshold in the editor.
        p.reminders = vec![card("last", 1, 1)];
        assert_eq!(
            english_error(&repeat_error(&p).unwrap()),
            "Reminder 1 has only one second. Set it to play once."
        );
        p.reminders[0].interval = 0;
        assert!(repeat_error(&p).is_none());
    }

    #[test]
    fn phase_preview_handles_entry_times_deadline_and_global_ties() {
        let mut p = task();
        let before_start = p.started_at - 1;
        assert_eq!(
            stage_times(&p, 2, before_start),
            [30_123, 50_123, 70_123, 90_123]
        );
        assert_eq!(stage_times(&p, 2, 50_123), [70_123, 90_123]);
        assert!(stage_times(&p, 2, 90_123).is_empty());
        assert_eq!(stage_times(&p, 0, 110_123), [115_123, 120_123, 125_123]);
        assert_eq!(stage_times(&p, 1, p.deadline - 1), [p.deadline]);
        assert!(stage_times(&p, 1, p.deadline).is_empty());
        assert!(stage_times(&p, usize::MAX, before_start).is_empty());
        p.reminders.push(card("global", ALL_TASK, 10));
        assert_eq!(
            stage_times(&p, 3, before_start),
            [20_123, 30_123, 40_123, 50_123, 60_123]
        );
        assert_eq!(stage_times(&p, 3, 110_123), [120_123]);
        assert!(stage_times(&p, 3, 120_123).is_empty());
        p.started_at = 38_560;
        assert_eq!(
            stage_times(&p, 2, p.started_at - 1),
            [58_560, 78_560, 98_560]
        );
        p.reminders[2].interval = 0;
        assert!(stage_times(&p, 2, p.started_at - 1).is_empty());
        p.started_at = 30_123;
        assert_eq!(stage_times(&p, 2, p.started_at - 1), [p.started_at]);
        p.started_at = 111_000;
        p.reminders[2].interval = 1;
        assert!(stage_times(&p, 2, p.started_at - 1).is_empty());
    }

    #[test]
    fn long_sleep_does_not_iterate_through_missed_seconds() {
        let mut p = task();
        p.deadline = p.started_at + MAX_SECONDS * 1000;
        p.reminders = vec![card("every", MAX_SECONDS, 1), card("deadline", 0, 0)];
        validate(&p).unwrap();
        assert_eq!(
            due(&p, Some(p.started_at), p.deadline - 1),
            Some((0, p.deadline - 1000))
        );
        assert_eq!(next_due(&p, p.deadline - 1000), Some((1, p.deadline)));
        assert_eq!(
            stage_times(&p, 0, p.deadline - 3456),
            [p.deadline - 3000, p.deadline - 2000, p.deadline - 1000]
        );
    }

    /// Enumerate actual events independently, then check both optimized lookups
    /// against that list at 1ms before, at and after every boundary.
    #[test]
    fn reference_timeline() {
        let mut p = task();
        for offset in [0, 20_000, 20_001, 35_008, 94_000, 100_000, 111_555, 119_999] {
            p.started_at = 10_123 + offset;
            for i in [0, 1, 3, 5, 20, 70, 125] {
                for j in [0, 1, 4, 7, 20, 90] {
                    p.reminders[0].interval = i;
                    p.reminders[2].interval = j;
                    let mut expected = vec![];
                    for (index, threshold, end) in [(2, 30_123, 110_123), (0, 110_123, 130_123)] {
                        let step = p.reminders[index].interval * 1000;
                        let mut at = if threshold < p.started_at {
                            if step == 0 {
                                continue;
                            }
                            p.started_at + step
                        } else {
                            threshold
                        };
                        while at < end {
                            expected.push((index, at));
                            if step == 0 {
                                break;
                            }
                            at += step;
                        }
                    }
                    expected.push((1, p.deadline));
                    for interval in [0, 1, 5, 13, 20, 120] {
                        p.reminders.truncate(3);
                        let mut expected = expected.clone();
                        if interval > 0 {
                            p.reminders.push(card("throughout", ALL_TASK, interval));
                            let mut at = p.started_at + interval * 1000;
                            while at < p.deadline {
                                if !expected.iter().any(|&(_, n)| n == at) {
                                    expected.push((3, at));
                                }
                                at += interval * 1000;
                            }
                            expected.sort_unstable_by_key(|&(_, n)| n);
                        }
                        for t in expected
                            .iter()
                            .flat_map(|&(_, n)| [n - 1, n, n + 1])
                            .chain([0, p.started_at, 180_000])
                        {
                            let wanted = expected.iter().find(|&&(_, when)| when > t).copied();
                            assert_eq!(
                                next_due(&p, t),
                                wanted,
                                "offset {offset}, {i}/{j}/{interval}, after {t}"
                            );
                            // Global events can be suppressed. Positive stages and
                            // the deadline must still exactly match the scheduler.
                            for card_index in 0..3 {
                                let preview: Vec<_> = expected
                                    .iter()
                                    .filter(|&&(idx, when)| idx == card_index && when > t)
                                    .take(5)
                                    .map(|&(_, when)| when)
                                    .collect();
                                assert_eq!(stage_times(&p, card_index, t), preview);
                            }
                            for last in [0, t - 30_000, t - 1, t, t + 1] {
                                let wanted = expected
                                    .iter()
                                    .rev()
                                    .find(|&&(_, when)| when > last && when <= t)
                                    .copied();
                                assert_eq!(
                                    due(&p, Some(last), t),
                                    wanted,
                                    "offset {offset}, {i}/{j}/{interval}, {last}..{t}"
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn nested_variables_and_counters() {
        let mut p = task();
        p.variables
            .insert("通知".into(), "这是第{本阶段第几次}次提醒。{行动}".into());
        assert_eq!(
            speak(&p, "{ 通知 }", 115_123).unwrap(),
            "这是第二次提醒。小林，别再等了。十五秒后就要提交材料，马上核对附件。"
        );
        assert_eq!(
            speak(
                &p,
                "{总时长}/{已用时间}/{提醒间隔}/{剩余时间}/{已超时}",
                115_123
            )
            .unwrap(),
            "两分钟/一分四十五秒/五秒/十五秒/零秒"
        );
        assert_eq!(
            speak(&p, "{剩余时间}/{已超时}", 132_123).unwrap(),
            "零秒/两秒"
        );
        p.next_step.clear();
        assert_eq!(speak(&p, "{下一步}", 0).unwrap(), "从第一步做起");
        p.title = "{任务}".into();
        p.variables.insert("例子".into(), "{{任务}}".into());
        assert_eq!(
            speak(&p, "{任务}{{{ 称呼 }}}{例子}", 0).unwrap(),
            "{任务}{小林}{任务}"
        );
    }

    #[test]
    fn english_templates_work_alongside_chinese() {
        let mut p = task();
        p.title = "Submit the application".into();
        p.next_step = "Check the attachments".into();
        p.variables.insert("name".into(), "Alex".into());
        p.variables.insert(
            "line".into(),
            "{name}, {remaining} left! {nextStep} now!".into(),
        );
        validate(&p).unwrap();
        assert_eq!(
            speak(&p, "{line}", p.deadline - 600_000).unwrap(),
            "Alex, ten minutes left! Check the attachments now!"
        );
        assert_eq!(
            speak(&p, "{task} ({count}/{本阶段第几次})", 115_123).unwrap(),
            "Submit the application (two/二)"
        );
        assert_eq!(speak(&p, "{duration}/{elapsed}/{interval}/{remaining}/{overdue}", 115_123).unwrap(),
            "two minutes/one minute and forty-five seconds/five seconds/fifteen seconds/zero seconds");
        assert_eq!(
            speak(&p, "{remaining}/{已超时}/{overdue}", 131_123).unwrap(),
            "zero seconds/一秒/one second"
        );
        assert_eq!(
            english_duration(86400 + 3600 + 120 + 31),
            "one day, one hour, two minutes and thirty-one seconds"
        );
        assert_eq!(
            english_number(1_025_349),
            "one million twenty-five thousand three hundred forty-nine"
        );
        p.next_step.clear();
        p.reminders[0].interval = 0;
        assert_eq!(
            speak(&p, "{nextStep}/{interval}", 110_123).unwrap(),
            "take the first step/once"
        );
        for &name in BUILTINS {
            p.variables.insert(name.to_string(), "reserved".into());
            let error = english_error(&validate(&p).unwrap_err());
            assert!(error.contains("built-in") && error.contains(name));
            p.variables.remove(name);
        }
    }

    #[test]
    fn local_english_dates_preserve_seconds() {
        let at = |day, h, m, s| {
            Local
                .with_ymd_and_hms(2026, 12, day, h, m, s)
                .single()
                .unwrap()
                .timestamp_millis()
        };
        let mut p = task();
        let now = at(27, 10, 0, 0);
        for (deadline, expected) in [
            (at(28, 14, 5, 0), "tomorrow at two oh five PM"),
            (at(27, 12, 0, 0), "today at noon"),
            (at(26, 0, 0, 1), "yesterday at one second past midnight"),
            (
                at(31, 9, 42, 5),
                "December 31st at five seconds past nine forty-two AM",
            ),
        ] {
            p.deadline = deadline;
            assert_eq!(speak(&p, "{deadline}", now).unwrap(), expected);
        }
    }

    #[test]
    fn english_errors_preserve_indices_variable_names_and_details() {
        let mut p = task();
        p.reminders[2].template = "{称呼} {missingName}".into();
        assert_eq!(english_error(&validate(&p).unwrap_err()), "Check the text for reminder 3. Unknown variable “missingName”. Add it or choose an existing variable.");
        p.reminders[2].template = "中文{task".into();
        assert_eq!(english_error(&validate(&p).unwrap_err()), "Check the text for reminder 3. Missing closing brace for the opening brace at character 3.");
        p.reminders[2].template = "{task}".into();
        p.variables.insert("A".into(), "{B}".into());
        p.variables.insert("B".into(), "{A}".into());
        assert_eq!(
            english_error(&validate(&p).unwrap_err()),
            "Check the variable “A”. Circular variable reference detected (A → B → A)."
        );
        assert_eq!(
            english_error("语音合成失败。找不到指定的音色。"),
            "Speech generation failed. The selected voice is unavailable."
        );
        assert_eq!(
            english_error("无法读取本地语音。test.wav (error 5)"),
            "Could not read the local speech file. test.wav (error 5)"
        );
        assert_eq!(english_error("An external error"), "An external error");
    }

    #[test]
    fn local_spoken_date_and_duration() {
        let at = |day| {
            Local
                .with_ymd_and_hms(2026, 12, day, 14, 5, 8)
                .single()
                .unwrap()
                .timestamp_millis()
        };
        assert_eq!(
            spoken_deadline(at(28), at(28)).unwrap(),
            "今天下午两点零五分八秒"
        );
        assert_eq!(
            spoken_deadline(at(28), at(27)).unwrap(),
            "明天下午两点零五分八秒"
        );
        assert_eq!(
            spoken_deadline(at(28), at(23)).unwrap(),
            "十二月二十八号下午两点零五分八秒"
        );
        assert_eq!(duration(999 * 86400), "九百九十九天");
        assert_eq!(
            duration(202 * 86400 + 2 * 3600 + 11 * 60 + 2),
            "两百零二天两小时十一分两秒"
        );
        assert_eq!(duration(142), "两分二十二秒");
        assert_eq!(duration(120), "两分钟");
    }

    #[test]
    fn rejects_bad_names_syntax_and_cycles() {
        let p = task();
        for (text, error) in [
            ("{}", "变量名"),
            ("{a{b}", "变量名"),
            ("}", "右大括号"),
            ("{a", "闭合"),
            ("{错误}", "找不到变量"),
        ] {
            assert!(speak(&p, text, 0).unwrap_err().contains(error));
        }
        let mut p = task();
        p.variables.insert("a".into(), "{b}".into());
        p.variables.insert("b".into(), "{a}".into());
        assert!(validate(&p).unwrap_err().contains("a → b → a"));
        assert!(speak(&p, "{b}", 0).unwrap_err().contains("b → a → b"));
        p.variables.clear();
        p.variables.insert("任务".into(), "覆盖".into());
        assert!(validate(&p).unwrap_err().contains("内置变量"));
    }

    #[test]
    fn bounded_expansion() {
        let mut p = task();
        p.variables.insert("0".into(), "字".into());
        for n in 1..=15 {
            let s = format!("{{{}}}", n - 1);
            p.variables.insert(n.to_string(), s.repeat(2));
        }
        assert!(speak(&p, "{15}", 0).unwrap_err().contains("2000"));
        for n in 1..=20 {
            p.variables.insert(n.to_string(), format!("{{{}}}", n - 1));
        }
        assert!(speak(&p, "{20}", 0).unwrap_err().contains("层"));
        assert_eq!(speak(&p, "{15}", 0).unwrap(), "字");
    }

    #[test]
    fn invalid_plans() {
        let reject = |f: fn(&mut Plan), message: &str| {
            let mut p = task();
            f(&mut p);
            assert!(validate(&p).unwrap_err().contains(message));
        };
        reject(|p| p.title.clear(), "任务名称");
        reject(|p| p.deadline = p.started_at, "晚于");
        reject(
            |p| p.deadline = p.started_at + MAX_SECONDS * 1000 + 1,
            "999",
        );
        reject(|p| p.reminders.remove(1).template.clear(), "到点");
        reject(|p| p.reminders[0].before = 100, "重复");
        reject(|p| p.reminders[1].interval = 1, "到点");
        reject(|p| p.reminders[2].interval = -1, "间隔");
        reject(|p| p.reminders[0].before = -100, "提前时间");
        reject(|p| p.reminders[0].id.clear(), "编号");
        reject(|p| p.reminders[1].template.clear(), "播报");
    }
}
