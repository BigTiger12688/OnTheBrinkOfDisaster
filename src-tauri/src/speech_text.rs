//! Normalize only the text destined for the offline speech engine.
use regex::Regex;
use std::sync::LazyLock;

const INVALID_TEXT: &str = "请填写可朗读的语音内容，最多 2000 字。";
const INVALID_PAUSE: &str = "停顿时长应为 0 到 5 秒。";
const TOO_MANY: &str = "停顿过多，请将文案缩短到 64 段以内。";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Segment {
    pub text: String,
    /// Silence before this segment. The first segment always starts immediately.
    pub pause_ms: u16,
}

// Consume numeric syntax and control tags before interpreting punctuation.
// Keep letters and digits separate so that “还剩10:05” still matches a time.
static TOKENS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?isx)
        (?P<mark>\[\s*(?:停顿|pause)[^\]\r\n]*\]?)
      | (?P<br><br\s*/?>)
      | (?P<format></?[a-z][^<>\r\n]*>|\]\([^)\r\n]*\)|[0-9]\u{fe0f}?\u{20e3})
      | (?P<time>(?:[01]?[0-9]|2[0-3]):[0-5][0-9](?::[0-5][0-9])?)
      | (?P<num>(?:[0-9]{1,3}(?:,[0-9]{3})+|[0-9]+)(?:\.[0-9]+)?%?)
      | (?P<word>\p{L}+|\p{Nd}+)
      | .
    ",
    )
    .unwrap()
});

static PAUSE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^\[\s*(停顿|pause)\s*([0-9]+(?:\.[0-9]+)?)\s*(秒|s)\s*\]$").unwrap()
});

fn manual_ms(tag: &str) -> Result<u16, String> {
    let c = PAUSE.captures(tag).ok_or(INVALID_PAUSE)?;
    if (&c[1] == "停顿") != (&c[3] == "秒") {
        return Err(INVALID_PAUSE.into());
    }
    let seconds: f64 = c[2].parse().map_err(|_| INVALID_PAUSE)?;
    if !(0.0..=5.0).contains(&seconds) {
        return Err(INVALID_PAUSE.into());
    }
    Ok((seconds * 1000.0).round() as u16)
}

fn clock(token: &str, english: bool) -> String {
    let mut parts = token.split(':').map(|p| p.parse::<u8>().unwrap());
    let (h, m, s) = (parts.next().unwrap(), parts.next().unwrap(), parts.next());
    if english {
        let mut out = match m {
            0 => format!("{h} o clock"),
            1..=9 => format!("{h} oh {m}"),
            _ => format!("{h} {m}"),
        };
        if let Some(s) = s {
            out += &format!(" and {s} second{}", if s == 1 { "" } else { "s" });
        }
        out
    } else {
        let mut out = match (m, s) {
            (0, None) => format!("{h}点整"),
            (0, Some(_)) => format!("{h}点零分"),
            (1..=9, _) => format!("{h}点零{m}分"),
            _ => format!("{h}点{m}分"),
        };
        if let Some(s) = s {
            out += &format!("{}{s}秒", if (1..=9).contains(&s) { "零" } else { "" });
        }
        out
    }
}

fn number(token: &str, english: bool) -> String {
    let percent = token.ends_with('%');
    let raw = token.trim_end_matches('%').replace(',', "");
    let mut out = if percent && !english {
        "百分之".to_owned()
    } else {
        String::new()
    };
    if let Some((integer, fraction)) = raw.split_once('.') {
        out += integer;
        // Adjacent digits after a decimal point must not become one integer.
        out += if english { " point" } else { "点" };
        for d in fraction.chars() {
            if english {
                out.push(' ');
                out.push(d);
            } else {
                out.push(
                    "零一二三四五六七八九"
                        .chars()
                        .nth(d as usize - '0' as usize)
                        .unwrap(),
                );
            }
        }
    } else {
        out += &raw;
    }
    if percent && english {
        out += " percent";
    }
    out
}

// A pending boundary takes effect only when another spoken token arrives.
// This avoids empty segments, leading/trailing silence and stacked pauses.
#[derive(Default)]
struct Boundary {
    space: bool,
    automatic: u16,
    manual: Option<u16>,
}

pub fn segments(
    text: &str,
    english: bool,
    short_ms: u16,
    long_ms: u16,
) -> Result<Vec<Segment>, String> {
    if text.chars().take(2001).count() > 2000 {
        return Err(INVALID_TEXT.into());
    }
    let input: String = text
        .chars()
        .map(|c| match c {
            '！'..='～' => char::from_u32(c as u32 - 0xfee0).unwrap(),
            '【' => '[',
            '】' => ']',
            _ => c,
        })
        .collect();
    let mut out = Vec::<Segment>::new();
    let mut gap = Boundary::default();
    for token in TOKENS.captures_iter(&input) {
        let m = token.get(0).unwrap();
        let raw = m.as_str();
        let spoken = if token.name("word").is_some() {
            raw.to_owned()
        } else if token.name("time").is_some() {
            clock(raw, english)
        } else if token.name("num").is_some() {
            number(raw, english)
        } else {
            if matches!(raw, "'" | "’" | ".") {
                let prev = input[..m.start()].chars().next_back();
                let next = input[m.end()..].chars().next();
                if raw != "."
                    && prev.is_some_and(|c| c.is_ascii_alphabetic())
                    && next.is_some_and(|c| c.is_ascii_alphabetic())
                {
                    continue;
                }
                // File extensions and domains are word boundaries, not sentences.
                if raw == "."
                    && prev.is_some_and(char::is_alphanumeric)
                    && next.is_some_and(|c| c.is_ascii_alphanumeric())
                {
                    gap.space = true;
                    continue;
                }
            }
            gap.space = true;
            if token.name("mark").is_some() {
                gap.manual = Some(manual_ms(raw)?);
            } else {
                let ms = match raw {
                    "," | "、" | ";" | ":" => short_ms,
                    "." | "。" | "!" | "?" | "…" | "⋯" | "\n" | "\r" | "\u{2028}" | "\u{2029}" => {
                        long_ms
                    }
                    _ if token.name("br").is_some() => long_ms,
                    _ => 0,
                };
                gap.automatic = gap.automatic.max(ms);
            }
            continue;
        };
        let pause = gap.manual.unwrap_or(gap.automatic);
        if out.is_empty() || pause != 0 {
            if out.len() == 64 {
                return Err(TOO_MANY.into());
            }
            out.push(Segment {
                text: spoken,
                pause_ms: if out.is_empty() { 0 } else { pause },
            });
        } else if let Some(last) = out.last_mut() {
            if gap.space {
                last.text.push(' ');
            }
            last.text += &spoken;
        }
        gap = Boundary::default();
    }
    if out.is_empty() || out.iter().map(|s| s.text.chars().count()).sum::<usize>() > 2000 {
        return Err(INVALID_TEXT.into());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(input: &str, en: bool, expected: &[(&str, u16)]) {
        let got = segments(input, en, 230, 550).unwrap();
        assert_eq!(
            got.iter()
                .map(|s| (s.text.as_str(), s.pause_ms))
                .collect::<Vec<_>>(),
            expected
        );
        for s in got {
            assert_eq!(
                s.text,
                s.text.split_whitespace().collect::<Vec<_>>().join(" ")
            );
            assert!(s.text.chars().all(|c| c.is_alphanumeric() || c == ' '));
        }
    }

    #[test]
    fn punctuation_and_markup() {
        check(
            "🚨 **小林**，、现在！？，\r\n请打开 <b>材料.docx</b>；检查：OK…",
            false,
            &[
                ("小林", 0),
                ("现在", 230),
                ("请打开 材料 docx", 550),
                ("检查", 230),
                ("OK", 230),
            ],
        );
        check(
            "Don't skip Alex’s [file](https://example.org)!<br/>Review v2.pdf.",
            true,
            &[("Dont skip Alexs file", 0), ("Review v2 pdf", 550)],
        );
        check(
            "👩‍💻 1️⃣ Hello + 你好 💯 <br> NOW",
            true,
            &[("Hello 你好", 0), ("NOW", 550)],
        );
    }

    #[test]
    fn numeric_phrases() {
        check(
            "１０：０５，10:05:30！１２．５％、3.14 和 1,000 件",
            false,
            &[
                ("10点零5分", 0),
                ("10点零5分30秒", 230),
                ("百分之12点五", 550),
                ("3点一四 和 1000 件", 230),
            ],
        );
        check(
            "At 10:05:30, 12.5% of 1,000.25!",
            true,
            &[
                ("At 10 oh 5 and 30 seconds", 0),
                ("12 point 5 percent of 1000 point 2 5", 230),
            ],
        );
    }

    #[test]
    fn manual_boundaries_and_zero() {
        check(
            "[停顿2秒]先做！ [pause 0.5s]，再做…[停顿0秒]最后[停顿5秒]完成[pause 2s]",
            false,
            &[("先做", 0), ("再做 最后", 500), ("完成", 5000)],
        );
        check(
            "A【停顿０．２５秒】B[PAUSE 1S]C",
            true,
            &[("A", 0), ("B", 250), ("C", 1000)],
        );
        let s = segments("A！B， C… D", false, 0, 0).unwrap();
        assert_eq!(
            s,
            [Segment {
                text: "A B C D".into(),
                pause_ms: 0
            }]
        );
    }

    #[test]
    fn malformed_markers_and_limits() {
        for invalid in [
            "[停顿5.1秒]",
            "[pause -1s]",
            "[pause 2]",
            "[停顿x秒]",
            "[停顿2秒",
        ] {
            assert_eq!(segments(invalid, false, 1, 1).unwrap_err(), INVALID_PAUSE);
        }
        for empty in ["", "⚠️📌", "！[停顿0.5秒]…", "<b></b>"] {
            assert_eq!(segments(empty, false, 1, 1).unwrap_err(), INVALID_TEXT);
        }
        assert_eq!(
            segments(&"测".repeat(2001), false, 1, 1).unwrap_err(),
            INVALID_TEXT
        );
        assert_eq!(segments(&"测".repeat(2000), false, 1, 1).unwrap().len(), 1);
        assert_eq!(
            segments(&"1% ".repeat(300), true, 1, 1).unwrap_err(),
            INVALID_TEXT
        );
        assert_eq!(segments(&"a!".repeat(64), false, 1, 1).unwrap().len(), 64);
        assert_eq!(
            segments(&"a!".repeat(65), false, 1, 1).unwrap_err(),
            TOO_MANY
        );
    }
}
