use moment_voice_check::Voice;
use std::{
    fs,
    path::PathBuf,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};
fn log() -> PathBuf {
    std::env::current_exe()
        .unwrap()
        .parent()
        .unwrap()
        .join("ZipVoice/test.log")
}
fn fixtures() -> Arc<Voice> {
    let dir = log().parent().unwrap().to_path_buf();
    fs::create_dir_all(dir.join("Samples")).unwrap();
    fs::create_dir_all(dir.join("References")).unwrap();
    fs::copy(env!("CARGO_BIN_EXE_mockspeech"), dir.join("ZipVoice.exe")).unwrap();
    for file in [
        "sherpa-onnx-c-api.dll",
        "onnxruntime.dll",
        "encoder.int8.onnx",
        "decoder.int8.onnx",
        "vocos_24khz.onnx",
        "tokens.txt",
        "lexicon.txt",
        "lexicon-en-us.txt",
        "References/m1.wav",
        "References/f1.wav",
        "References/enm.wav",
        "References/enf.wav",
    ] {
        fs::write(dir.join(file), b"mock fixture").unwrap();
    }
    let _ = fs::remove_file(log());
    Arc::new(Voice::new(
        dir.join(format!("本地 缓存-{}", std::process::id())),
    ))
}
fn count() -> usize {
    fs::read_to_string(log()).unwrap().lines().count()
}
#[test]
fn worker() {
    let voice = fixtures();
    assert!(voice.available());
    let reference = log().parent().unwrap().join("References/enm.wav");
    fs::remove_file(&reference).unwrap();
    assert!(!voice.available());
    assert!(voice
        .prepare("Ready", "enm", 1.)
        .unwrap_err()
        .contains("References/enm.wav"));
    fs::write(&reference, b"").unwrap();
    assert!(!voice.available());
    fs::write(&reference, b"mock fixture").unwrap();
    assert!(voice.available());
    let origin = log()
        .parent()
        .unwrap()
        .join(format!("本地 缓存-{}", std::process::id()));
    assert!(voice.prepare("你好", "../abc", 1.).is_err());
    assert!(voice.prepare("你好", "m1", 1.8).is_err());
    assert!(voice.prepare("你好", "m1", f64::NAN).is_err());
    voice.prepare("只剩十分钟了", "f1", 1.).unwrap();
    let sample = fs::read_dir(&origin)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    fs::copy(&sample, log().parent().unwrap().join("Samples/f1.wav")).unwrap();
    let bytes = fs::read(&sample).unwrap();
    assert!(bytes.len() == 48044 && bytes[44..].iter().all(|&x| x == 0));
    assert!(sample
        .file_name()
        .unwrap()
        .to_str()
        .unwrap()
        .starts_with("zipvoice-v1-"));
    for id in ["m1", "f1"] {
        for (suffix, line) in [
            ("-test", "小林，只剩十分钟！别再等了，马上检查附件！"),
            (
                "-day",
                "小林，明天就要提交申请材料。今天先检查附件，别拖到最后。",
            ),
            (
                "-hour",
                "小林，只剩一小时！马上检查附件。完成后记得打开报名系统。",
            ),
            (
                "-due",
                "时间到了！提交申请材料已经截止，马上确认报名系统里的提交结果！",
            ),
        ] {
            fs::copy(
                &sample,
                log()
                    .parent()
                    .unwrap()
                    .join(format!("Samples/{id}{suffix}.wav")),
            )
            .unwrap();
            voice.prepare(line, id, 1.0).unwrap();
        }
    }
    assert_eq!(count(), 1);
    let cache = Instant::now();
    voice.prepare("只剩十分钟了", "f1", 1.).unwrap();
    println!("cache {:?}", cache.elapsed());
    assert_eq!(count(), 1);
    let mut batch = vec![];
    for _ in 0..6 {
        let v = voice.clone();
        batch.push(thread::spawn(move || {
            v.prepare("只剩五分钟了", "f1", 1.).unwrap()
        }));
    }
    for task in batch {
        task.join().unwrap();
    }
    assert_eq!(count(), 2);
    voice.prepare("只剩十分钟了", "f1", 1.1).unwrap();
    assert_eq!(count(), 2, "Speed changes must reuse the original audio");
    voice.prepare("只剩十分钟了", "m1", 1.).unwrap();
    assert_eq!(count(), 3);
    assert!(voice
        .prepare("reject", "m1", 1.)
        .unwrap_err()
        .contains("找不到指定的音色"));
    assert!(voice
        .prepare("truncated", "m1", 1.)
        .unwrap_err()
        .contains("不完整"));
    assert!(voice.prepare("crash", "m1", 1.).is_err());
    voice.prepare("重启", "m1", 1.).unwrap();
    assert_eq!(count(), 5);
    let begin = Instant::now();
    voice
        .play("只剩十分钟了", "f1", 1., false, || true)
        .unwrap();
    println!("silence {:?}", begin.elapsed());
    assert!(begin.elapsed() > Duration::from_millis(900));
    let begin = Instant::now();
    voice
        .play("", "f1", 1., true, || begin.elapsed().as_millis() < 100)
        .unwrap();
    println!("cancel silence {:?}", begin.elapsed());
    assert!(begin.elapsed() < Duration::from_secs(1));
    let begin = Instant::now();
    voice
        .play("hang", "m1", 1., false, || {
            begin.elapsed().as_millis() < 180
        })
        .unwrap();
    println!("cancel hang {:?}", begin.elapsed());
    assert!(begin.elapsed() < Duration::from_secs(1));
    voice.prepare("再次重启", "f1", 1.).unwrap();
    let mut bytes = fs::read(&sample).unwrap();
    bytes.truncate(49);
    fs::write(&sample, bytes).unwrap();
    assert_eq!(count(), 6);
    voice.prepare("只剩十分钟了", "f1", 1.).unwrap();
    assert_eq!(count(), 7);
    let logtext = fs::read_to_string(log()).unwrap();
    let pids: Vec<_> = logtext
        .lines()
        .map(|line| line.split_whitespace().next().unwrap())
        .collect();
    assert!(
        pids[0] == pids[1]
            && pids[1] == pids[2]
            && pids[2] == pids[3]
            && pids[3] != pids[4]
            && pids[4] != pids[5]
    );
    println!("jobs {:?}", logtext);
    let begin = Instant::now();
    voice
        .prepare_if("hang", "m1", 1., || begin.elapsed().as_millis() < 100)
        .unwrap();
    assert!(begin.elapsed() < Duration::from_secs(1));
    voice
        .prepare("小林，只剩十分钟！别再等了，马上检查附件！", "f1", 1.1)
        .unwrap();
    voice
        .prepare("小林，只剩十分钟！别再等了，马上检查附件。", "f1", 1.0)
        .unwrap();
    assert_eq!(count(), 11);
    let test = "Alex, ten minutes left! Check the attachments now!";
    for id in ["enf", "enm"] {
        for (text, suffix) in [(test, "-test.wav")] {
            fs::copy(
                &sample,
                log()
                    .parent()
                    .unwrap()
                    .join(format!("Samples/{id}{suffix}")),
            )
            .unwrap();
            voice.prepare(text, id, 1.0).unwrap();
        }
    }
    assert_eq!(count(), 11);
    // A matching filename alone must never select the wrong language.
    voice.prepare(test, "f1", 1.0).unwrap();
    voice
        .prepare("小林，只剩十分钟！别再等了，马上检查附件！", "enf", 1.0)
        .unwrap();
    voice.prepare(test, "enm", 1.1).unwrap();
    assert_eq!(count(), 21);
    // Inspect the actual JSON reaching the worker, including non-English emoji
    // and custom pauses. Changing just the pauses should hit the phrase cache.
    let pacing = moment_voice_check::Rhythm {
        speed: 1.25,
        short_ms: 200,
        long_ms: 500,
    };
    let script = "🚨小林，检查《附件》！[停顿0.75秒]马上提交！";
    voice.prepare_if(script, "m1", pacing, || true).unwrap();
    let payload = fs::read_to_string(log()).unwrap();
    let lines: Vec<_> = payload
        .lines()
        .skip(21)
        .map(|s| s.split_once(' ').unwrap().1)
        .collect();
    assert_eq!(lines, ["小林", "检查 附件", "马上提交"]);
    voice
        .prepare_if("小林！检查《附件》[pause 2s]马上提交", "m1", 0.8, || true)
        .unwrap();
    assert_eq!(count(), 24);
    assert!(voice.prepare("！⚠️ [停顿1秒]", "m1", 1.).is_err());
    assert_eq!(count(), 24);
    // Two 1 s clips, one late by ~550 ms. Do not mark completion on
    // starvation or charge the 1.25 s pause again when playback resumes.
    let start = Instant::now();
    voice
        .play("注意[停顿1.25秒]delayed", "m1", 1., false, || true)
        .unwrap();
    let elapsed = start.elapsed().as_millis();
    println!("underrun recovery {elapsed} ms");
    assert!(
        (3700..4900).contains(&elapsed),
        "underrun recovery {elapsed} ms"
    );
    let v = voice.clone();
    let handle = thread::spawn(move || v.prepare("hang", "m1", 1.));
    thread::sleep(Duration::from_millis(150));
    let begin = Instant::now();
    voice.shutdown();
    println!("shutdown {:?}", begin.elapsed());
    assert!(begin.elapsed() < Duration::from_secs(1));
    let _ = handle.join().unwrap();
    voice.shutdown();
}
