//! Offline JSONL synthesis worker. All public waits run outside the UI thread.
//! Samples and valid cache hits bypass synthesis, even during a model warmup.
#[path = "speech_text.rs"]
mod speech_text;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::VecDeque,
    fs,
    io::{BufRead, BufReader, Write},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
        Arc, Mutex, TryLockError,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
#[path = "stream.rs"]
mod stream;
#[path = "tempo.rs"]
mod tempo;
use windows_sys::Win32::{Media::Audio::*, System::Threading::CREATE_NO_WINDOW};

const TICK: Duration = Duration::from_millis(20);
const IDLE: Duration = Duration::from_secs(90);
const MAX_WAV: u64 = 128 * 1024 * 1024;
const CACHE_LIMIT: u64 = 100 * 1024 * 1024;
const PREFIX: &str = "zipvoice-v1-";
const ENGINE: &str = "ZipVoice.exe";
const REQUIRED: &[&str] = &[
    ENGINE,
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
];
const LOST: &str = "离线语音进程已退出，请检查 ZipVoice 文件夹及处理器支持。";
const MISSING: &str = "找不到 ZipVoice/ZipVoice.exe，请完整解压本地语音包。";
// Exact 1x recordings packaged alongside the default reminder cards.
const RECORDINGS_ZH: &[(&str, &str)] = &[
    (
        "小林，明天就要提交申请材料。今天先检查附件，别拖到最后。",
        "-day.wav",
    ),
    (
        "小林，只剩一小时！马上检查附件。完成后记得打开报名系统。",
        "-hour.wav",
    ),
    ("小林，只剩十分钟！别再等了，马上检查附件！", "-test.wav"),
    (
        "时间到了！提交申请材料已经截止，马上确认报名系统里的提交结果！",
        "-due.wav",
    ),
];
const RECORDINGS_EN: &[(&str, &str)] = &[(
    "Alex, ten minutes left! Check the attachments now!",
    "-test.wav",
)];
type Outcome = Result<(), String>;

pub const DEFAULT_SHORT: u16 = 150;
pub const DEFAULT_LONG: u16 = 350;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rhythm {
    pub speed: f64,
    pub short_ms: u16,
    pub long_ms: u16,
}

impl From<f64> for Rhythm {
    fn from(speed: f64) -> Self {
        Self {
            speed,
            short_ms: DEFAULT_SHORT,
            long_ms: DEFAULT_LONG,
        }
    }
}

impl Rhythm {
    fn split(self, text: &str, id: &str) -> Result<Vec<speech_text::Segment>, String> {
        if !(0.6..=1.6).contains(&self.speed) {
            return Err("语速应在 0.6 到 1.6 倍之间。".into());
        }
        if self.short_ms > 1000 || self.long_ms > 2000 {
            return Err("请检查音量、语速、停顿和时钟大小。".into());
        }
        speech_text::segments(text, id.starts_with("en"), self.short_ms, self.long_ms)
    }
    pub fn validate_text(self, text: &str, id: &str) -> Outcome {
        self.split(text, id).map(|_| ())
    }
}

fn missing_file(root: &Path) -> Option<&'static str> {
    REQUIRED.iter().copied().find(|name| {
        !root.is_absolute()
            || !fs::metadata(root.join(name)).is_ok_and(|m| m.is_file() && m.len() > 0)
    })
}

pub struct Voice {
    voices: PathBuf,
    cache: PathBuf,
    send: Sender<CommandMsg>,
    stopping: Arc<AtomicBool>,
    worker: Mutex<Option<JoinHandle<()>>>,
    playback: Mutex<()>,
}

enum CommandMsg {
    Warm,
    Render(Job),
    Stop,
}

struct Job {
    file: PathBuf,
    input: Value,
    priority: bool,
    cancelled: Arc<AtomicBool>,
    done: Sender<Outcome>,
}

impl Voice {
    pub fn new(cache: PathBuf) -> Self {
        let voices = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|dir| dir.join("ZipVoice")))
            .unwrap_or_default();
        Self::at(voices, cache, IDLE)
    }
    fn at(voices: PathBuf, cache: PathBuf, idle: Duration) -> Self {
        let cache = std::path::absolute(&cache).unwrap_or(cache);
        let stopping = Arc::new(AtomicBool::new(false));
        let (send, receive) = mpsc::channel();
        let flag = stopping.clone();
        let root = voices.clone();
        let worker = thread::Builder::new()
            .name("offline-voice".into())
            .spawn(move || work(root, receive, flag, idle))
            .ok();
        Voice {
            voices,
            cache,
            send,
            stopping,
            worker: Mutex::new(worker),
            playback: Mutex::new(()),
        }
    }

    pub fn available(&self) -> bool {
        missing_file(&self.voices).is_none()
    }

    #[allow(dead_code)]
    pub fn prepare(&self, text: &str, id: &str, speed: f64) -> Outcome {
        self.prepare_if(text, id, speed, || true)
    }

    /// An edited or stopped timer need not occupy the processor until the
    /// old reminder has finished rendering.
    pub fn prepare_if(
        &self,
        text: &str,
        id: &str,
        rhythm: impl Into<Rhythm>,
        alive: impl Fn() -> bool,
    ) -> Outcome {
        self.render(text, id, rhythm.into(), false, &alive, None)
    }

    pub fn prime(&self) {
        if !self.stopping.load(Ordering::Acquire) {
            let _ = self.send.send(CommandMsg::Warm);
        }
    }

    pub fn play(
        &self,
        text: &str,
        id: &str,
        rhythm: impl Into<Rhythm>,
        sample: bool,
        alive: impl Fn() -> bool,
    ) -> Outcome {
        let active = || !self.stopping.load(Ordering::Acquire) && alive();
        let _lock = loop {
            if !active() {
                return Ok(());
            }
            match self.playback.try_lock() {
                Ok(g) => break g,
                Err(TryLockError::WouldBlock) => thread::sleep(TICK),
                Err(TryLockError::Poisoned(_)) => {
                    return Err("语音播放已中断，请重新启动软件。".into())
                }
            }
        };
        let mut output = stream::Stream::new();
        self.render(
            text,
            id,
            rhythm.into(),
            sample,
            &active,
            Some(&mut |wave| output.push(wave, active)),
        )?;
        // Only a completed synthesis loop AND a drained device queue mean
        // speech is over. An empty device queue between two clips never does.
        output.finish(active)
    }

    fn render(
        &self,
        text: &str,
        id: &str,
        rhythm: Rhythm,
        sample: bool,
        alive: &impl Fn() -> bool,
        mut sink: Option<&mut dyn FnMut(Wave) -> Outcome>,
    ) -> Outcome {
        if self.stopping.load(Ordering::Acquire) || !alive() {
            return Ok(());
        }
        if !matches!(id, "m1" | "f1" | "enm" | "enf") {
            return Err("请选择有效的音色。".into());
        }
        if sample {
            let path = self.voices.join("Samples").join(format!("{id}.wav"));
            if !path.is_file() {
                return Err("缺少试听文件，请检查 ZipVoice/Samples 文件夹。".into());
            }
            if let Some(play) = sink {
                play(Wave::read(&path)?)?;
            }
            return Ok(());
        }
        let parts = rhythm.split(text, id)?;
        if rhythm == Rhythm::from(1.) {
            let recordings = if id.starts_with("en") {
                RECORDINGS_EN
            } else {
                RECORDINGS_ZH
            };
            if let Some((_, suffix)) = recordings.iter().find(|(line, _)| *line == text) {
                let path = self.voices.join("Samples").join(format!("{id}{suffix}"));
                if let Ok(wave) = Wave::read(&path) {
                    if let Some(play) = sink {
                        play(wave)?
                    }
                    return Ok(());
                }
            }
        }
        // Treat only uncached phrases as model work. Repeated fragments need
        // just one inference, even when their adjoining pauses are different.
        let mut unique = std::collections::HashSet::new();
        let plan: Vec<_> = parts
            .iter()
            .map(|part| {
                let input = json!({"text":part.text,"voice":id,"speed":1.0});
                let key = Sha256::digest(format!("{PREFIX}plain-2:{input}"));
                let file = self.cache.join(format!("{PREFIX}{key:x}.wav"));
                let cost = if sink.is_some() && unique.insert(&part.text) && !file.is_file() {
                    estimate_ms(&part.text)
                } else {
                    0
                };
                (file, input, cost)
            })
            .collect();
        let mut pending_ms = plan.iter().map(|x| x.2).sum::<u64>();
        let mut buffer = Preroll::default();
        for (i, (file, input, cost)) in plan.into_iter().enumerate() {
            if self.stopping.load(Ordering::Acquire) || !alive() {
                return Ok(());
            }
            let begin = Instant::now();
            let result = self.phrase(file, input, sink.is_some(), alive)?;
            if let Some(play) = sink.as_deref_mut() {
                let Some(mut clip) = result else {
                    return Ok(());
                };
                if !alive() {
                    return Ok(());
                }
                pending_ms -= cost;
                buffer.observe(cost, begin.elapsed());
                let gap = parts.get(i + 1).map_or(0, |next| next.pause_ms);
                clip.set_pacing(rhythm.speed, gap)?;
                buffer.queue(clip, pending_ms, play)?;
            }
        }
        Ok(())
    }

    fn phrase(
        &self,
        file: PathBuf,
        input: Value,
        priority: bool,
        alive: &impl Fn() -> bool,
    ) -> Result<Option<Wave>, String> {
        if let Ok(wave) = Wave::read(&file) {
            return Ok(Some(wave));
        }
        let cancelled = Arc::new(AtomicBool::new(false));
        let (done, wait) = mpsc::channel();
        self.send
            .send(CommandMsg::Render(Job {
                file: file.clone(),
                input,
                priority,
                cancelled: cancelled.clone(),
                done,
            }))
            .map_err(|_| "无法启动本地合成队列，请重新打开软件。")?;
        loop {
            if self.stopping.load(Ordering::Acquire) || !alive() {
                cancelled.store(true, Ordering::Release);
                return Ok(None);
            }
            match wait.recv_timeout(TICK) {
                Ok(result) => {
                    result?;
                    return priority.then(|| Wave::read(&file)).transpose();
                }
                Err(RecvTimeoutError::Disconnected) => return Err(LOST.into()),
                Err(RecvTimeoutError::Timeout) => (),
            }
        }
    }

    pub fn shutdown(&self) {
        self.stopping.store(true, Ordering::Release);
        let _ = self.send.send(CommandMsg::Stop);
        if let Ok(mut lock) = self.worker.lock() {
            if let Some(worker) = lock.take() {
                let _ = worker.join();
            }
        }
    }
}
impl Drop for Voice {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn work(root: PathBuf, rx: Receiver<CommandMsg>, stopping: Arc<AtomicBool>, idle: Duration) {
    let mut engine = None;
    let mut queue: VecDeque<Job> = VecDeque::new();
    while !stopping.load(Ordering::Acquire) {
        if queue.is_empty() {
            match rx.recv_timeout(idle) {
                Ok(CommandMsg::Render(job)) => queue.push_back(job),
                Ok(CommandMsg::Warm) => {
                    if engine.is_none() {
                        engine = Engine::start(&root).ok();
                    }
                    continue;
                }
                Err(RecvTimeoutError::Timeout) => {
                    engine = None;
                    continue;
                }
                _ => break,
            }
        }
        // Synthesis is serialized. A foreground miss jumps ahead of all queued
        // background jobs; a duplicate waits only for the first cache publish.
        while let Ok(cmd) = rx.try_recv() {
            match cmd {
                CommandMsg::Stop => return,
                CommandMsg::Warm => (),
                CommandMsg::Render(job) => queue.push_back(job),
            }
        }
        let i = queue.iter().position(|j| j.priority).unwrap_or(0);
        let Some(job) = queue.remove(i) else {
            continue;
        };
        if stopping.load(Ordering::Acquire) {
            break;
        }
        if job.cancelled.load(Ordering::Acquire) {
            continue;
        }
        let result = if Wave::read(&job.file).is_ok() {
            Ok(())
        } else {
            generate(&root, &mut engine, &job, &stopping)
        };
        let published = result.is_ok();
        let _ = job.done.send(result);
        if published {
            trim_cache(&job.file, CACHE_LIMIT);
        }
    }
}

/// Only regular files this subsystem names and publishes. Never recurse into
/// subdirectories, touch bundled samples, or remove a file currently returned.
fn trim_cache(keep: &Path, limit: u64) {
    let Some(dir) = keep.parent() else {
        return;
    };
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut files = Vec::new();
    let mut total = 0u64;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(hash) = name
            .to_str()
            .and_then(|s| s.strip_prefix(PREFIX))
            .and_then(|s| s.strip_suffix(".wav"))
        else {
            continue;
        };
        if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if !meta.file_type().is_file() {
            continue;
        }
        total = total.saturating_add(meta.len());
        let path = entry.path();
        if path != keep {
            files.push((meta.modified().ok(), path, meta.len()));
        }
    }
    if total <= limit {
        return;
    }
    files.sort_unstable();
    for (_, path, size) in files {
        if fs::remove_file(path).is_ok() {
            total = total.saturating_sub(size);
        }
        if total <= limit {
            break;
        }
    }
}

struct Engine {
    child: Child,
    input: Option<Sender<String>>,
    output: Receiver<Value>,
}

impl Engine {
    fn start(root: &Path) -> Result<Self, String> {
        let executable = root.join(ENGINE);
        if let Some(missing) = missing_file(root) {
            return Err(if missing == ENGINE {
                MISSING.into()
            } else {
                format!("语音包缺少有效文件 ZipVoice/{missing}，请重新完整解压。")
            });
        }
        let mut child = Command::new(executable)
            .arg("--preload")
            .current_dir(root)
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("无法启动离线语音引擎。{e}"))?;
        let mut stdin = child.stdin.take().ok_or(LOST)?;
        let mut stdout = BufReader::new(child.stdout.take().ok_or(LOST)?);
        let (input, requests) = mpsc::channel::<String>();
        let (answer, output) = mpsc::channel::<Value>();
        // Keep pipe reads and writes off the worker; it can still cancel a
        // stalled or starting model even if a pipe is full.
        thread::spawn(move || {
            while let Ok(line) = requests.recv() {
                if writeln!(stdin, "{line}")
                    .and_then(|_| stdin.flush())
                    .is_err()
                {
                    break;
                }
                let mut response = String::new();
                if !matches!(stdout.read_line(&mut response),Ok(n) if n>0) {
                    break;
                }
                let Ok(json) = serde_json::from_str(response.trim_start_matches('\u{feff}')) else {
                    break;
                };
                if answer.send(json).is_err() {
                    break;
                }
            }
        });
        Ok(Engine {
            child,
            input: Some(input),
            output,
        })
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.input.take();
        // Give the native processor a short opportunity to release its model.
        for _ in 0..10 {
            if matches!(self.child.try_wait(), Ok(Some(_))) {
                return;
            }
            thread::sleep(TICK);
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

// Keep the UI's Chinese diagnostics and English localization in sync with
// the native ZipVoice JSONL replies. Preserve unknown details for diagnosis.
fn processor_error(detail: &str) -> &str {
    match detail {
        "Missing speech parameter" => "缺少必填参数。",
        "Invalid speech parameter" | "Invalid UTF-8 JSON" => "无法读取语音请求。",
        "Incomplete ZipVoice model or lexicon" => "缺少语音模型，请完整解压 ZipVoice 目录。",
        "ZipVoice initialization failed" => "语音模型加载失败，请检查内存与模型文件。",
        "Invalid speech output" | "Invalid waveform" => "未生成有效语音，请尝试更完整的文案。",
        "Silent speech output" => "生成的语音没有可识别的声音。",
        "Cannot open output WAV" | "Failed to write output WAV" => {
            "无法写入语音缓存，请检查目录权限。"
        }
        "Expected an absolute WAV filename" => "需要 WAV 文件绝对路径。",
        "The speech text exceeds 2000 characters" => "单条文案最多支持两千字。",
        "Invalid speech rate" => "语速应在 0.6 到 1.6 倍之间。",
        "Unknown voice" => "找不到指定的音色。",
        "Missing reference audio" | "Invalid reference audio" => {
            "请检查 ZipVoice/References 中的参考音频。"
        }
        "Could not access speech model or WAV folder" => "请检查模型文件和语音缓存目录的访问权限。",
        "ZipVoice could not synthesize this text" | "Speech synthesis failed" | "Speech failed" => {
            "离线合成失败，请检查文案和语音模型。"
        }
        other => other,
    }
}

fn generate(root: &Path, engine: &mut Option<Engine>, job: &Job, stopping: &AtomicBool) -> Outcome {
    let parent = job.file.parent().ok_or("找不到本地语音缓存目录。")?;
    fs::create_dir_all(parent).map_err(|e| format!("无法创建语音缓存目录。{e}"))?;
    let temp = job
        .file
        .with_extension(format!("{}.part.wav", std::process::id()));
    let mut request = job.input.clone();
    request["path"] = json!(temp);
    let request = request.to_string();
    let _ = fs::remove_file(&temp);
    if let Some(s) = engine {
        if !matches!(s.child.try_wait(), Ok(None)) {
            *engine = None;
        }
    }
    if engine.is_none() {
        *engine = Some(Engine::start(root)?);
    }
    let response = (|| {
        let s = engine.as_ref().ok_or(LOST)?;
        s.input
            .as_ref()
            .ok_or(LOST)?
            .send(request)
            .map_err(|_| LOST)?;
        let started = Instant::now();
        loop {
            if stopping.load(Ordering::Acquire) || job.cancelled.load(Ordering::Acquire) {
                return Err("语音合成已停止。".to_string());
            }
            if started.elapsed() > Duration::from_secs(180) {
                return Err("本机语音合成超时，请缩短文案再试。".to_string());
            }
            match s.output.recv_timeout(TICK) {
                Ok(reply) => return Ok(reply),
                Err(RecvTimeoutError::Disconnected) => return Err(LOST.to_string()),
                Err(RecvTimeoutError::Timeout) => (),
            }
        }
    })();
    let result = (|| {
        let reply = response.inspect_err(|_| *engine = None)?;
        if reply["ok"] != true {
            let detail = processor_error(reply["error"].as_str().unwrap_or("请检查本地模型文件。"));
            return Err(format!("语音合成失败。{detail}"));
        }
        let output = Wave::read(&temp)?;
        if output.format.nChannels != 1 || output.format.nSamplesPerSec != 24_000 {
            return Err("语音文件不完整或格式错误，请检查离线语音包。".into());
        }
        fs::rename(&temp, &job.file).map_err(|e| format!("无法保存语音缓存。{e}"))
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

// Conservative forecast for the 4-step CPU model. The reference voice is
// processed on every call, so even very short phrases have a fixed cost.
fn estimate_ms(text: &str) -> u64 {
    1300 + text
        .chars()
        .map(|c| if c.is_ascii() { 18 } else { 65 })
        .sum::<u64>()
}

#[derive(Default)]
struct Preroll {
    ready: Vec<Wave>,
    bytes: usize,
    started: bool,
    scale: f64,
}
impl Preroll {
    fn observe(&mut self, cost: u64, elapsed: Duration) {
        if cost == 0 {
            return;
        }
        // Slow machines need more lead time. Leave headroom for jitter and
        // decay the one-time model initialization cost on subsequent clips.
        let ratio = elapsed.as_secs_f64() * 1000. / cost as f64;
        self.scale = (self.scale * 0.78).max(ratio * 1.25).max(1.2);
    }
    fn queue(
        &mut self,
        clip: Wave,
        remaining_ms: u64,
        emit: &mut dyn FnMut(Wave) -> Outcome,
    ) -> Outcome {
        if self.started {
            return emit(clip);
        }
        self.bytes += clip.pcm.len();
        if self.bytes > MAX_WAV as usize {
            return Err("播报文案过长，未能读完。请分句后重试。".into());
        }
        self.ready.push(clip);
        // At 24 kHz mono PCM16, each ms is 48 bytes. Wait for full synthesis
        // if the queued audio cannot cover the estimated remaining work.
        if remaining_ms != 0
            && (self.bytes as f64 / 48.) < remaining_ms as f64 * self.scale.max(1.2) + 120.
        {
            return Ok(());
        }
        self.started = true;
        for wave in self.ready.drain(..) {
            emit(wave)?
        }
        Ok(())
    }
}

struct Wave {
    format: WAVEFORMATEX,
    pcm: Vec<u8>,
}
impl Wave {
    fn fade_edges(&mut self) -> Outcome {
        if self.format.nChannels != 1 || self.format.nSamplesPerSec != 24_000 {
            return Err("语音文件不完整或格式错误，请检查离线语音包。".into());
        }
        // 4 ms ramps at each join avoid discontinuities without changing timing.
        let frames = self.pcm.len() / 2;
        let ramp = 96.min(frames / 2);
        for i in 0..ramp {
            for offset in [i * 2, (frames - 1 - i) * 2] {
                let pair = &mut self.pcm[offset..offset + 2];
                let v = i16::from_le_bytes([pair[0], pair[1]]);
                pair.copy_from_slice(
                    &((i32::from(v) * i as i32 / ramp as i32) as i16).to_le_bytes(),
                );
            }
        }
        Ok(())
    }
    fn set_pacing(&mut self, speed: f64, pause_ms: u16) -> Outcome {
        if self.format.nSamplesPerSec != 24000 || self.format.nChannels != 1 {
            return Err("语音文件不完整或格式错误，请检查离线语音包。".into());
        }
        tempo::change(&mut self.pcm, speed);
        self.fade_edges()?;
        // Silence goes on the END of the preceding packet. A late packet
        // therefore only extends the gap and never adds the pause twice.
        self.pcm
            .resize(self.pcm.len() + usize::from(pause_ms) * 48, 0);
        Ok(())
    }
    fn read(file: &Path) -> Result<Self, String> {
        if !matches!(fs::metadata(file),Ok(info) if info.len()<=MAX_WAV) {
            return Err("找不到语音文件，或文件过大。".into());
        }
        let bytes = fs::read(file).map_err(|e| format!("无法读取本地语音。{e}"))?;
        Self::parse(&bytes).ok_or_else(|| "语音文件不完整或格式错误，请检查离线语音包。".into())
    }

    fn parse(bytes: &[u8]) -> Option<Self> {
        let word = |i| Some(u16::from_le_bytes(bytes.get(i..i + 2)?.try_into().ok()?));
        let dword = |i| Some(u32::from_le_bytes(bytes.get(i..i + 4)?.try_into().ok()?));
        let end = dword(4)? as usize + 8;
        if bytes.get(..4)? != b"RIFF" || bytes.get(8..12)? != b"WAVE" || end > bytes.len() {
            return None;
        }
        let (mut pos, mut format) = (12, None);
        while pos + 8 <= end {
            let id = bytes.get(pos..pos + 4)?;
            let len = dword(pos + 4)? as usize;
            pos += 8;
            if len > end - pos {
                return None;
            }
            if id == b"fmt " && len >= 16 {
                let channels = word(pos + 2)?;
                let rate = dword(pos + 4)?;
                let align = channels.checked_mul(2)?;
                if word(pos)? != WAVE_FORMAT_PCM as u16
                    || !(1..=2).contains(&channels)
                    || !(8000..=192000).contains(&rate)
                    || word(pos + 12)? != align
                    || word(pos + 14)? != 16
                    || dword(pos + 8)? != rate * u32::from(align)
                {
                    return None;
                }
                format = Some(WAVEFORMATEX {
                    wFormatTag: 1,
                    nChannels: channels,
                    nSamplesPerSec: rate,
                    nAvgBytesPerSec: rate * u32::from(align),
                    nBlockAlign: align,
                    wBitsPerSample: 16,
                    cbSize: 0,
                });
            } else if id == b"data" && len > 0 {
                let format = format?;
                if !len.is_multiple_of(usize::from(format.nBlockAlign)) {
                    return None;
                }
                return Some(Self {
                    format,
                    pcm: bytes[pos..pos + len].to_vec(),
                });
            }
            pos += len + (len & 1);
        }
        None
    }
}

#[cfg(test)]
mod voice_tests {
    use super::*;

    #[test]
    fn clips_are_buffered_until_there_is_enough_speech() {
        let wave = |ms: usize| Wave {
            format: WAVEFORMATEX {
                nSamplesPerSec: 24000,
                nChannels: 1,
                ..Default::default()
            },
            pcm: vec![1; ms * 48],
        };
        let mut q = Preroll::default();
        let mut lengths = Vec::new();
        let mut sink = |w: Wave| {
            lengths.push(w.pcm.len() / 48);
            Ok(())
        };
        q.observe(1500, Duration::from_millis(1620));
        q.queue(wave(400), 3000, &mut sink).unwrap();
        assert!(!q.started);
        q.queue(wave(2100), 1500, &mut sink).unwrap();
        assert!(q.started);
        q.queue(wave(1800), 0, &mut sink).unwrap();
        assert_eq!(lengths, [400, 2100, 1800]);

        let mut slow = Preroll::default();
        slow.observe(1500, Duration::from_secs(6));
        slow.queue(wave(2700), 1500, &mut |_| panic!("played too early"))
            .unwrap();
        assert!(!slow.started);
        let mut count = 0;
        slow.queue(wave(1250), 0, &mut |_| {
            count += 1;
            Ok(())
        })
        .unwrap();
        assert_eq!(count, 2);
    }

    #[test]
    fn pause_silence_comes_after_stretch_and_only_once() {
        for speed in [0.6, 1.0, 1.25, 1.6] {
            let mut wave = Wave {
                format: WAVEFORMATEX {
                    nChannels: 1,
                    nSamplesPerSec: 24000,
                    ..Default::default()
                },
                pcm: vec![10; 48000],
            };
            wave.set_pacing(speed, 500).unwrap();
            let voice = (24000. / speed).round() as usize * 2;
            assert_eq!(wave.pcm.len(), voice + 24000);
            assert!(wave.pcm[voice..].iter().all(|b| *b == 0));
            assert!(wave.pcm[..voice].iter().any(|b| *b != 0));
        }
    }

    #[test]
    fn missing_engine_reports_actionable_error_without_fallback() {
        let cache = std::env::temp_dir().join(format!("zipvoice-missing-{}", std::process::id()));
        fs::create_dir(&cache).unwrap();
        let voice = Voice::at(cache.join("ZipVoice"), cache.clone(), IDLE);
        assert!(!voice.available());
        assert_eq!(voice.prepare("立即行动。", "m1", 1.).unwrap_err(), MISSING);
        assert!(voice.prepare("立即行动。", "unknown", 1.).is_err());
        voice.shutdown();
        fs::remove_dir(cache).unwrap();
    }

    #[test]
    fn cache_quota_only_touches_our_older_outputs() {
        let dir = std::env::temp_dir().join(format!(
            "zipvoice-trim-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&dir).unwrap();
        let file = |c: &str| dir.join(format!("{PREFIX}{}.wav", c.repeat(64)));
        let oldest = file("a");
        let recent = file("b");
        let current = file("c");
        let foreign = dir.join("recording.wav");
        let partial = dir.join(format!("{PREFIX}{}.part.wav", "a".repeat(64)));
        let fixture = [&oldest, &recent, &current, &foreign, &partial];
        for f in fixture {
            fs::write(f, [0u8; 20]).unwrap();
        }
        let timestamp = std::time::SystemTime::now() - Duration::from_secs(60);
        fs::File::options()
            .write(true)
            .open(&oldest)
            .unwrap()
            .set_modified(timestamp)
            .unwrap();
        trim_cache(&current, 40);
        assert!(
            !oldest.exists()
                && recent.exists()
                && current.exists()
                && foreign.exists()
                && partial.exists()
        );
        trim_cache(&current, 1);
        assert!(!recent.exists() && current.exists() && foreign.exists() && partial.exists());
        for f in fixture {
            let _ = fs::remove_file(f);
        }
        fs::remove_dir(dir).unwrap();
    }
}
