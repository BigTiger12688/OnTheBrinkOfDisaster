//! Local alarm library. All audio is 24 kHz stereo signed 16-bit LE PCM.
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, Metadata, OpenOptions},
    io::{ErrorKind, Read, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex,
    },
};

const ALERT: &[u8] = include_bytes!("alarm/alert.pcm");
const BYTES_PER_MS: usize = 96;
const MAX_AUDIO: usize = 600_000 * BYTES_PER_MS;
const MAX_NAME: usize = 1024;
const MAGIC: &[u8; 8] = b"AL24S16\x01";
const EXT: &str = ".alarm";
static EDIT: Mutex<()> = Mutex::new(());
static SEQUENCE: AtomicU64 = AtomicU64::new(0);

const INVALID: &str = "音频为空或格式不正确，请重新选择音频文件。";
const LENGTH: &str = "警报音效最长为 10 分钟。";
const SILENT: &str = "这段音频完全静音，请选择有声音的文件。";
const MISSING: &str = "找不到这段警报音效，请重新导入。";
const CORRUPT: &str = "警报音效文件已损坏，请重新导入。";
const UNSAFE: &str = "音效编号或存储路径无效。";
const SAVE: &str = "无法保存音效，请检查可用磁盘空间和文件夹权限。";
const DELETE: &str = "无法删除音效副本，请检查文件夹权限后重试。";
const BUILTIN: &str = "内置警报音效不能删除。";

pub fn english_error(message: &str) -> Option<&'static str> {
    Some(match message {
        INVALID => "The audio is empty or invalid. Choose another file.",
        LENGTH => "An alarm sound can be up to 10 minutes long.",
        SILENT => "This recording is silent. Choose a file with audible sound.",
        MISSING => "This alarm sound is missing. Import it again.",
        CORRUPT => "This alarm sound is damaged. Import it again.",
        UNSAFE => "Invalid sound ID or storage location.",
        SAVE => "Cannot save this sound. Check free disk space and folder permissions.",
        DELETE => "Cannot delete this copy. Check folder permissions and try again.",
        BUILTIN => "The built-in alarm sound cannot be deleted.",
        _ => return None,
    })
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SoundInfo {
    pub id: String,
    pub name: String,
    pub duration_ms: u64,
}

impl SoundInfo {
    fn alert() -> Self {
        Self::new("", "Alert", ALERT.len())
    }

    fn new(id: &str, name: &str, bytes: usize) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            duration_ms: bytes.div_ceil(BYTES_PER_MS) as u64,
        }
    }
}

fn directory() -> PathBuf {
    crate::config::home().join("alarm-sounds")
}

fn linked(meta: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & 0x400 != 0 // FILE_ATTRIBUTE_REPARSE_POINT, including junctions
    }
    #[cfg(not(windows))]
    {
        meta.file_type().is_symlink()
    }
}

// Check parents before descending. Never use an imported name as a path.
fn check_dir(dir: &Path, create: bool) -> Result<(), &'static str> {
    for part in dir.ancestors().collect::<Vec<_>>().into_iter().rev() {
        if part.as_os_str().is_empty() {
            continue;
        }
        let meta = match fs::symlink_metadata(part) {
            Err(e) if create && e.kind() == ErrorKind::NotFound => {
                fs::create_dir(part).map_err(|_| SAVE)?;
                fs::symlink_metadata(part).map_err(|_| SAVE)?
            }
            result => result.map_err(|_| MISSING)?,
        };
        if !meta.is_dir() || linked(&meta) {
            return Err(UNSAFE);
        }
    }
    Ok(())
}

fn location(dir: &Path, id: &str) -> Result<PathBuf, &'static str> {
    if id.len() != 64 || !id.bytes().all(|b| matches!(b,b'0'..=b'9'|b'a'..=b'f')) {
        return Err(UNSAFE);
    }
    Ok(dir.join(format!("{id}{EXT}")))
}

fn display_name(bytes: &[u8]) -> Result<&str, &'static str> {
    let name = std::str::from_utf8(bytes).map_err(|_| INVALID)?;
    if bytes.len() > MAX_NAME
        || name.trim().is_empty()
        || name.chars().any(char::is_control)
        || name.contains(['/', '\\'])
    {
        return Err(INVALID);
    }
    Ok(name)
}

fn check_size(len: usize) -> Result<(), &'static str> {
    if len > MAX_AUDIO {
        return Err(LENGTH);
    }
    if len == 0 || !len.is_multiple_of(4) {
        return Err(INVALID);
    }
    Ok(())
}

// File layout: magic, PCM byte count (u32 LE), name length (u16 LE),
// UTF-8 name, header digest bound to the content ID, and interleaved PCM.
fn header_hash(id: &str, name: &str, len: usize) -> [u8; 32] {
    Sha256::new()
        .chain_update(id)
        .chain_update((len as u32).to_le_bytes())
        .chain_update(name)
        .finalize()
        .into()
}

struct Stored {
    file: File,
    info: SoundInfo,
    bytes: usize,
}

impl Stored {
    fn open(dir: &Path, id: &str) -> Result<Self, &'static str> {
        let path = location(dir, id)?;
        let meta = fs::symlink_metadata(&path).map_err(|e| {
            if e.kind() == ErrorKind::NotFound {
                MISSING
            } else {
                UNSAFE
            }
        })?;
        if !meta.is_file() || linked(&meta) {
            return Err(UNSAFE);
        }
        let mut opts = OpenOptions::new();
        opts.read(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            opts.custom_flags(0x0020_0000); // FILE_FLAG_OPEN_REPARSE_POINT
        }
        let mut file = opts.open(path).map_err(|_| UNSAFE)?;
        let meta = file.metadata().map_err(|_| UNSAFE)?;
        if !meta.is_file() || linked(&meta) {
            return Err(UNSAFE);
        }
        let mut head = [0u8; 14];
        file.read_exact(&mut head).map_err(|_| CORRUPT)?;
        let bytes = u32::from_le_bytes(head[8..12].try_into().unwrap()) as usize;
        let n = u16::from_le_bytes([head[12], head[13]]) as usize;
        if &head[..8] != MAGIC
            || n > MAX_NAME
            || check_size(bytes).is_err()
            || meta.len() != (head.len() + n + 32 + bytes) as u64
        {
            return Err(CORRUPT);
        }
        let mut name = vec![0; n];
        let mut hash = [0u8; 32];
        file.read_exact(&mut name)
            .and_then(|_| file.read_exact(&mut hash))
            .map_err(|_| CORRUPT)?;
        let name = display_name(&name).map_err(|_| CORRUPT)?;
        if hash != header_hash(id, name, bytes) {
            return Err(CORRUPT);
        }
        Ok(Self {
            file,
            info: SoundInfo::new(id, name, bytes),
            bytes,
        })
    }

    // Stream the hash and optionally collect samples. No second full PCM buffer.
    fn verify(&mut self, mut samples: Option<&mut Vec<i16>>) -> Result<(), &'static str> {
        let mut rest = self.bytes;
        let mut block = [0u8; 32 * 1024];
        let mut hash = Sha256::new();
        while rest > 0 {
            let n = rest.min(block.len());
            self.file.read_exact(&mut block[..n]).map_err(|_| CORRUPT)?;
            hash.update(&block[..n]);
            if let Some(out) = &mut samples {
                out.extend(decode(&block[..n]));
            }
            rest -= n;
        }
        if format!("{:x}", hash.finalize()) != self.info.id {
            return Err(CORRUPT);
        }
        Ok(())
    }
}

fn decode(data: &[u8]) -> impl Iterator<Item = i16> + '_ {
    data.chunks_exact(2)
        .map(|x| i16::from_le_bytes([x[0], x[1]]))
}

pub fn list() -> Vec<SoundInfo> {
    list_in(&directory())
}

fn list_in(dir: &Path) -> Vec<SoundInfo> {
    let mut sounds = vec![SoundInfo::alert()];
    if check_dir(dir, false).is_ok() {
        if let Ok(files) = fs::read_dir(dir) {
            for entry in files.flatten() {
                let name = entry.file_name();
                if let Some(id) = name.to_str().and_then(|s| s.strip_suffix(EXT)) {
                    if let Ok(sound) = Stored::open(dir, id) {
                        sounds.push(sound.info);
                    }
                }
            }
        }
    }
    sounds[1..].sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
    sounds
}

pub fn import(payload: &[u8]) -> Result<SoundInfo, String> {
    import_in(&directory(), payload).map_err(String::from)
}

fn import_in(dir: &Path, payload: &[u8]) -> Result<SoundInfo, &'static str> {
    let Some((&[lo, hi], body)) = payload.split_first_chunk::<2>() else {
        return Err(INVALID);
    };
    let (name, pcm) = body
        .split_at_checked(u16::from_le_bytes([lo, hi]) as usize)
        .ok_or(INVALID)?;
    let name = display_name(name)?;
    check_size(pcm.len())?;
    if pcm == ALERT {
        return Ok(SoundInfo::alert());
    }
    if pcm.iter().all(|&b| b == 0) {
        return Err(SILENT);
    }
    let id = format!("{:x}", Sha256::digest(pcm));
    let _lock = EDIT.lock().map_err(|_| SAVE)?;
    check_dir(dir, true)?;
    let path = location(dir, &id)?;
    match Stored::open(dir, &id) {
        Ok(mut old) => {
            if old.verify(None).is_ok() {
                return Ok(old.info);
            }
        }
        Err(MISSING | CORRUPT) => (),
        Err(e) => return Err(e),
    }
    let temp = dir.join(format!(
        ".{}-{}.part",
        std::process::id(),
        SEQUENCE.fetch_add(1, Ordering::Relaxed)
    ));
    let mut output = File::create_new(&temp).map_err(|_| SAVE)?;
    let result = (|| -> std::io::Result<()> {
        output.write_all(MAGIC)?;
        output.write_all(&(pcm.len() as u32).to_le_bytes())?;
        output.write_all(&payload[..2 + name.len()])?;
        output.write_all(&header_hash(&id, name, pcm.len()))?;
        output.write_all(pcm)?;
        output.sync_all()?;
        drop(output);
        fs::rename(&temp, &path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp);
        return Err(SAVE);
    }
    Ok(SoundInfo::new(&id, name, pcm.len()))
}

pub fn samples(id: &str) -> Result<Vec<i16>, String> {
    samples_in(&directory(), id).map_err(String::from)
}

fn samples_in(dir: &Path, id: &str) -> Result<Vec<i16>, &'static str> {
    if id.is_empty() {
        return Ok(decode(ALERT).collect());
    }
    check_dir(dir, false)?;
    let mut sound = Stored::open(dir, id)?;
    let mut out = Vec::with_capacity(sound.bytes / 2);
    sound.verify(Some(&mut out))?;
    Ok(out)
}

pub fn remove(id: &str) -> Result<(), String> {
    remove_in(&directory(), id).map_err(String::from)
}

fn remove_in(dir: &Path, id: &str) -> Result<(), &'static str> {
    if id.is_empty() {
        return Err(BUILTIN);
    }
    let path = location(dir, id)?;
    let _lock = EDIT.lock().map_err(|_| DELETE)?;
    check_dir(dir, false)?;
    drop(Stored::open(dir, id)?);
    fs::remove_file(path).map_err(|_| DELETE)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_dir() -> PathBuf {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!(
            "alarm-test-{}-{nonce}-{}",
            std::process::id(),
            SEQUENCE.fetch_add(1, Ordering::Relaxed)
        ))
    }

    fn payload(name: &str, pcm: &[u8]) -> Vec<u8> {
        [&(name.len() as u16).to_le_bytes()[..], name.as_bytes(), pcm].concat()
    }

    #[test]
    fn identical_alert_pcm_reuses_builtin_without_writing_any_copy() {
        let dir = test_dir();
        let sound = import_in(&dir, &payload("我的警报.mp3", ALERT)).unwrap();
        assert_eq!(sound.id, "");
        assert_eq!(sound.name, "Alert");
        assert_eq!(sound.duration_ms, list_in(&dir)[0].duration_ms);
        assert_eq!(list_in(&dir).len(), 1);
        assert!(!dir.exists());
    }

    #[test]
    fn alert_is_first_imports_sort_and_duplicate_keeps_original_name() {
        let dir = test_dir();
        assert_eq!(list_in(&dir)[0].name, "Alert");
        assert!(!dir.exists());
        assert_eq!(samples_in(&dir, "").unwrap().len() * 2, ALERT.len());
        assert_eq!(remove_in(&dir, "").unwrap_err(), BUILTIN);
        let pcm = [1, 0, 0xfe, 0xff].repeat(24_000);
        let first = import_in(&dir, &payload("提醒音.wav", &pcm)).unwrap();
        let same = import_in(&dir, &payload("Copy.mp3", &pcm)).unwrap();
        assert_eq!((same.id, same.name), (first.id.clone(), first.name.clone()));
        let second = import_in(&dir, &payload("Beep.wav", &[4, 0, 0, 0])).unwrap();
        let items = list_in(&dir);
        assert_eq!(
            items
                .iter()
                .map(|item| item.name.as_str())
                .collect::<Vec<_>>(),
            ["Alert", "Beep.wav", "提醒音.wav"]
        );
        assert_eq!(items[0].id, "");
        assert_eq!(items[2].duration_ms, 1000);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
        assert_eq!(samples_in(&dir, &first.id).unwrap(), [1, -2].repeat(24_000));
        remove_in(&dir, &first.id).unwrap();
        assert_eq!(samples_in(&dir, &first.id).unwrap_err(), MISSING);
        remove_in(&dir, &second.id).unwrap();
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn corrupt_payload_fails_on_playback_then_reimport_repairs_it() {
        let dir = test_dir();
        let data = payload("Alert.wav", &[1, 0, 2, 0]);
        let id = import_in(&dir, &data).unwrap().id;
        let path = location(&dir, &id).unwrap();
        let mut stored = fs::read(&path).unwrap();
        *stored.last_mut().unwrap() ^= 1;
        fs::write(&path, &stored).unwrap();
        assert_eq!(list_in(&dir).len(), 2); // List reads just the intact header.
        assert_eq!(samples_in(&dir, &id).unwrap_err(), CORRUPT);
        import_in(&dir, &data).unwrap();
        assert_eq!(samples_in(&dir, &id).unwrap(), [1, 2]);
        stored[14] ^= 1;
        fs::write(&path, &stored).unwrap();
        assert_eq!(list_in(&dir).len(), 1);
        assert_eq!(remove_in(&dir, &id).unwrap_err(), CORRUPT);
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn malformed_inputs_are_rejected_before_any_write() {
        let dir = test_dir();
        for data in [
            vec![],
            vec![1],
            vec![255, 255],
            vec![1, 0, 0xff, 1, 2, 3, 4],
            payload("", &[1, 2, 3, 4]),
            payload("a", &[]),
            payload("x", &[1, 2]),
            payload("../escape", &[1, 2, 3, 4]),
            payload("..\\escape", &[1, 2, 3, 4]),
            payload("a\0b", &[1, 2, 3, 4]),
            payload(&"x".repeat(MAX_NAME + 1), &[1, 2, 3, 4]),
        ] {
            assert_eq!(import_in(&dir, &data).unwrap_err(), INVALID);
        }
        assert_eq!(
            import_in(&dir, &payload("silent", &[0; 96])).unwrap_err(),
            SILENT
        );
        assert!(check_size(57_600_000).is_ok());
        assert_eq!(check_size(57_600_004).unwrap_err(), LENGTH);
        for invalid in ["../bad", "a", &"Z".repeat(64), &"a".repeat(65)] {
            assert_eq!(remove_in(&dir, invalid).unwrap_err(), UNSAFE);
        }
        for err in [
            INVALID, LENGTH, SILENT, MISSING, CORRUPT, UNSAFE, SAVE, DELETE, BUILTIN,
        ] {
            assert!(english_error(err).is_some());
        }
        assert!(english_error("unrelated").is_none());
        assert!(!dir.exists());
    }

    #[cfg(windows)]
    #[test]
    fn links_cannot_redirect_import_read_or_delete() {
        let dir = test_dir();
        fs::create_dir(&dir).unwrap();
        let foreign = dir.join("foreign.wav");
        fs::write(&foreign, b"untouched").unwrap();
        let pcm = [1, 0, 1, 0];
        let id = format!("{:x}", Sha256::digest(pcm));
        let link = location(&dir, &id).unwrap();
        match std::os::windows::fs::symlink_file(&foreign, &link) {
            Ok(()) => {
                assert_eq!(samples_in(&dir, &id).unwrap_err(), UNSAFE);
                assert_eq!(remove_in(&dir, &id).unwrap_err(), UNSAFE);
                assert_eq!(
                    import_in(&dir, &payload("alarm", &pcm)).unwrap_err(),
                    UNSAFE
                );
                assert_eq!(fs::read(&foreign).unwrap(), b"untouched");
                fs::remove_file(link).unwrap();
                let alias = dir.join("redirect");
                std::os::windows::fs::symlink_dir(&dir, &alias).unwrap();
                assert_eq!(
                    import_in(&alias, &payload("alarm", &pcm)).unwrap_err(),
                    UNSAFE
                );
                assert_eq!(samples_in(&alias, &id).unwrap_err(), UNSAFE);
                assert_eq!(remove_in(&alias, &id).unwrap_err(), UNSAFE);
                fs::remove_dir(alias).unwrap();
            }
            Err(e) if e.raw_os_error() == Some(1314) => {
                eprintln!("Windows denied temporary symlink creation")
            }
            Err(e) => panic!("{e}"),
        }
        fs::remove_file(foreign).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
