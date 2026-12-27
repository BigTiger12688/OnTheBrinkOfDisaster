use serde_json::Value;
use std::io::{self, BufRead, Write};
fn main() {
    assert!(std::env::current_dir().unwrap().ends_with("ZipVoice"));
    for line in io::stdin().lock().lines() {
        let q: Value = serde_json::from_str(&line.unwrap()).unwrap();
        assert_eq!(q.as_object().unwrap().len(), 4);
        assert!(matches!(
            q["voice"].as_str(),
            Some("m1" | "f1" | "enm" | "enf")
        ));
        assert!(q["speed"].is_number());
        let path = q["path"].as_str().unwrap();
        assert!(std::path::Path::new(path).is_absolute());
        assert!(path.contains("本地 缓存") && path.ends_with(".part.wav"));
        let text = q["text"].as_str().unwrap();
        assert!(!text.trim().is_empty());
        assert!(text.chars().all(|c| c.is_alphanumeric() || c == ' '));
        if text == "crash" {
            std::process::exit(1);
        }
        if text == "delayed" {
            std::thread::sleep(std::time::Duration::from_millis(2800));
        }
        if text == "hang" {
            std::thread::sleep(std::time::Duration::from_secs(15));
        }
        if text == "reject" {
            println!(r#"{{"ok":false,"error":"Unknown voice"}}"#);
            continue;
        }
        let mut out = Vec::new();
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&(48036u32).to_le_bytes());
        out.extend_from_slice(b"WAVEfmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&24000u32.to_le_bytes());
        out.extend_from_slice(&48000u32.to_le_bytes());
        out.extend_from_slice(&2u16.to_le_bytes());
        out.extend_from_slice(&16u16.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&48000u32.to_le_bytes());
        out.resize(48044, 0);
        let dest = q["path"].as_str().unwrap();
        if text == "truncated" {
            out.truncate(48);
        }
        std::fs::write(dest, &out).unwrap();
        let mut log = std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open("test.log")
            .unwrap();
        writeln!(log, "{} {}", std::process::id(), text).unwrap();
        println!(r#"{{"ok":true}}"#);
    }
}
