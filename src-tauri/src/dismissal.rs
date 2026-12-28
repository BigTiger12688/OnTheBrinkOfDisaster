//! Resolve the required text once, when the alert opens, for every monitor.
use crate::{
    config::{compose, AlertLevel, Settings},
    rules::{self, Reminder},
    Alert,
};

// Keep in sync with comparisonUnits in phrase.ts. Never drop punctuation,
// change case, or accept a missing character.
fn comparable(text: &str) -> impl Iterator<Item = char> + '_ {
    text.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}')
        .chars()
        .map(|c| match c {
            '！'..='～' => char::from_u32(c as u32 - 0xfee0).unwrap(),
            '。' => '.',
            '\u{3000}' => ' ',
            _ => c,
        })
}

impl Alert {
    pub fn open(
        settings: &Settings,
        token: u64,
        test_level: Option<AlertLevel>,
        restored: Option<AlertLevel>,
        warning: String,
        shown_at: i64,
    ) -> Self {
        let level = test_level
            .or(restored)
            .unwrap_or_else(|| settings.alert_level(rules::remaining(&settings.plan, shown_at)));
        Self {
            token,
            title: settings.plan.title.clone(),
            next_step: compose(settings)
                .map(|plan| plan.next_step)
                .unwrap_or_else(|_| crate::config::active_step(settings)),
            phrase: settings.dismissal_phrase(level).trim().to_owned(),
            level: settings.per_state_phrases.then_some(level),
            deadline: settings.plan.deadline,
            test: test_level.is_some(),
            warning,
            input: String::new(),
        }
    }

    pub fn accepts(&self, token: u64, value: &str) -> bool {
        self.token == token
            && !value.is_empty()
            && !self.phrase.trim().is_empty()
            && comparable(&self.phrase).eq(comparable(value))
    }
}

// Alert levels are independent of reminder cards. A level with no matching
// card can still be tested, without changing the saved timer or its schedule.
pub fn rehearsal(
    settings: &mut Settings,
    requested: Option<AlertLevel>,
    at: i64,
) -> Result<(String, AlertLevel), String> {
    use AlertLevel::*;
    settings.trim_phrases();
    let mut plan = compose(settings)?;
    let card = plan
        .reminders
        .iter()
        .filter(|r| {
            r.before >= 0 && requested.is_none_or(|level| settings.alert_level(r.before) == level)
        })
        .min_by_key(|r| (r.before == 0, r.before))
        .cloned();
    let level = requested
        .or_else(|| card.as_ref().map(|r| settings.alert_level(r.before)))
        .unwrap_or(Urgent);
    settings.validate_phrase(level)?;
    let card = card.unwrap_or_else(|| {
        let before = match level {
            Normal => settings.soon_before.saturating_add(60),
            Soon => settings.soon_before,
            Urgent => settings.urgent_before,
            Overdue => 0,
        };
        let template = match (settings.voice.starts_with("en"), level) {
            (false, Normal) => "{任务}还有{剩余时间}，现在先{下一步}。",
            (false, Soon) => "{任务}临近截止，还剩{剩余时间}。请马上{下一步}。",
            (false, Urgent) => "只剩{剩余时间}，马上{下一步}！",
            (false, Overdue) => "时间到了！{任务}已经截止，请马上确认结果！",
            (true, Normal) => "{task}, {remaining} remaining. First, {nextStep}.",
            (true, Soon) => "{task} is due soon. {remaining} left. {nextStep}.",
            (true, Urgent) => "Only {remaining} left! {nextStep} now!",
            (true, Overdue) => "Time is up! Check the result for {task} now!",
        };
        Reminder {
            id: "demo".into(),
            before,
            interval: 0,
            template: template.into(),
        }
    });
    let duration = plan.deadline.saturating_sub(plan.started_at).max(1000);
    let offset = card.before.clamp(0, 1000 * 86400) * 1000;
    plan.deadline = at.saturating_add(offset);
    plan.started_at = plan.deadline.saturating_sub(duration.max(offset));
    settings.plan.deadline = plan.deadline;
    Ok((rules::render(&plan, &card, at)?, level))
}

#[cfg(test)]
mod tests {
    use super::*;
    use AlertLevel::*;

    fn settings() -> Settings {
        let mut settings = Settings {
            per_state_phrases: true,
            phrases_by_state: Some(
                [
                    " 开始这件事我会立刻处理并确认完成结果 ",
                    "快做这件事我会立刻处理并确认完成结果",
                    "交付这件事我会立刻处理并确认完成结果",
                    "确认这件事我会立刻处理并确认完成结果",
                ]
                .map(str::to_owned),
            ),
            ..Settings::default()
        };
        settings.plan.deadline = 100_000_000;
        settings
    }

    #[test]
    fn actual_alarm_follows_clock_at_open_and_stays_fixed_until_dismissed() {
        let s = settings();
        for (ms, level, phrase) in [
            (3600001, Normal, "开始这件事我会立刻处理并确认完成结果"),
            (3600000, Soon, "快做这件事我会立刻处理并确认完成结果"),
            (600001, Soon, "快做这件事我会立刻处理并确认完成结果"),
            (600000, Urgent, "交付这件事我会立刻处理并确认完成结果"),
            (1, Urgent, "交付这件事我会立刻处理并确认完成结果"),
            (0, Overdue, "确认这件事我会立刻处理并确认完成结果"),
            (-1500, Overdue, "确认这件事我会立刻处理并确认完成结果"),
        ] {
            let a = Alert::open(&s, 78, None, None, String::new(), s.plan.deadline - ms);
            assert_eq!(a.level, Some(level));
            assert!(a.accepts(78, phrase));
            assert!(!a.accepts(78, &s.phrase));
            assert!(!a.accepts(77, phrase));
            assert!(!a.accepts(78, ""));
        }
        let a = Alert::open(&s, 1, None, None, String::new(), s.plan.deadline - 1);
        assert!(!a.accepts(1, "确认这件事我会立刻处理并确认完成结果"));
        assert!(a.accepts(1, "交付这件事我会立刻处理并确认完成结果"));
    }

    #[test]
    fn test_uses_requested_card_and_phrase_even_if_speech_crosses_threshold() {
        for (level, phrase) in [
            (Normal, "开始这件事我会立刻处理并确认完成结果"),
            (Soon, "快做这件事我会立刻处理并确认完成结果"),
            (Urgent, "交付这件事我会立刻处理并确认完成结果"),
            (Overdue, "确认这件事我会立刻处理并确认完成结果"),
        ] {
            let mut s = settings();
            for (index, r) in s.plan.reminders.iter_mut().enumerate() {
                r.template = format!("card {index}");
            }
            let (msg, selected) = rehearsal(&mut s, Some(level), 8000).unwrap();
            assert_eq!(msg, format!("card {}", level as usize));
            let a = Alert::open(
                &s,
                88,
                Some(selected),
                None,
                String::new(),
                s.plan.deadline + 1,
            );
            assert!(a.test && a.accepts(88, phrase));
        }
    }

    #[test]
    fn missing_card_and_empty_other_text_do_not_block_selected_test() {
        let mut s = settings();
        s.urgent_before = 20;
        s.soon_before = 75;
        s.phrases_by_state.as_mut().unwrap()[0].clear();
        let (script, selected) = rehearsal(&mut s, Some(Soon), 1200).unwrap();
        assert_eq!(selected, Soon);
        assert!(script.contains("临近截止"));
        assert_eq!(s.plan.deadline, 76200);
        assert!(rehearsal(&mut s, Some(Normal), 1200).is_err());
        s.plan.reminders.clear();
        s.voice = "enm".into();
        assert!(rehearsal(&mut s, Some(Overdue), 1200)
            .unwrap()
            .0
            .starts_with("Time is up"));
    }

    #[test]
    fn shared_mode_keeps_previous_test_and_phrase() {
        let mut s = Settings::default();
        let (msg, level) = rehearsal(&mut s, None, 1200).unwrap();
        assert_eq!(msg, "小林，只剩十分钟！别再等了，马上检查附件！");
        let a = Alert::open(&s, 9, Some(level), None, String::new(), 1200);
        assert!(a.level.is_none());
        assert!(a.accepts(9, crate::config::DEFAULT_ZH));
        assert!(a.accepts(9, &format!("{} ", crate::config::DEFAULT_ZH)));
    }

    #[test]
    fn long_ime_input_accepts_width_variants_but_checks_every_character() {
        let mut a = Alert::open(&Settings::default(), 9, None, None, String::new(), 1200);
        a.phrase = "字".repeat(70) + "，AI 30。";
        let correct = "字".repeat(70) + ",ＡＩ　３０.";
        assert!(a.accepts(9, &correct));
        assert!(!a.accepts(8, &correct));
        for suffix in [
            "AI 30。",
            "，Ai 30。",
            "，AI 31。",
            "，AI 30",
            "，AI 30。多",
        ] {
            assert!(!a.accepts(9, &("字".repeat(70) + suffix)));
        }
    }
}
