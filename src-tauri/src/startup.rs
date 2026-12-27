//! Per-user Windows sign-in. Leave the user's Windows startup preferences intact.
use std::{ffi::OsStr, io, os::windows::ffi::OsStrExt};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_SUCCESS},
        System::Registry::{
            RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_NOEXPAND, RRF_RT_ANY,
        },
    },
};

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain([0]).collect()
}

fn command(exe: &OsStr) -> Vec<u16> {
    std::iter::once(b'"' as u16)
        .chain(exe.encode_wide())
        .chain(wide("\" --autostart"))
        .collect()
}

// The subkey is supplied separately so tests never touch the actual Run key.
fn ensure_value(key: &str, exe: &OsStr) -> io::Result<bool> {
    let key = wide(key);
    let name = w!("OnTheBrinkOfDisaster");
    let expected = command(exe);
    let bytes = (expected.len() * 2) as u32;
    let mut current = vec![0u16; expected.len()];
    let mut size = bytes;
    let mut kind = 0;
    // Both buffers include the terminating NUL. Registry data sizes are in bytes.
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name,
            RRF_RT_ANY | RRF_NOEXPAND,
            &mut kind,
            current.as_mut_ptr().cast(),
            &mut size,
        )
    };
    match result {
        ERROR_SUCCESS if kind == REG_SZ && size == bytes && current == expected => {
            return Ok(false)
        }
        ERROR_SUCCESS | ERROR_FILE_NOT_FOUND | ERROR_MORE_DATA => {}
        code => return Err(io::Error::from_raw_os_error(code as i32)),
    }
    let result = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name,
            REG_SZ,
            expected.as_ptr().cast(),
            bytes,
        )
    };
    if result == ERROR_SUCCESS {
        Ok(true)
    } else {
        Err(io::Error::from_raw_os_error(result as i32))
    }
}

pub fn ensure() -> io::Result<()> {
    // Development builds and isolated test profiles must not register a temporary executable.
    if cfg!(any(debug_assertions, test, feature = "qa-alarm"))
        || std::env::var_os("BRINK_HOME").is_some()
    {
        return Ok(());
    }
    ensure_value(RUN, std::env::current_exe()?.as_os_str())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::System::Registry::RegDeleteKeyW;

    #[test]
    fn quotes_the_unicode_executable_and_keeps_the_switch_outside() {
        let path = OsStr::new(r"C:\My Apps\迫在眉睫.exe");
        assert_eq!(
            command(path),
            wide(r#""C:\My Apps\迫在眉睫.exe" --autostart"#)
        );
    }

    #[test]
    fn creates_once_and_repairs_a_moved_executable_in_an_isolated_key() {
        let key = format!(
            r"Software\OnTheBrinkOfDisaster-Tests-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_micros()
        );
        let first = OsStr::new(r"C:\My Apps\迫在眉睫.exe");
        let moved = OsStr::new(r"D:\迫在眉睫.exe");
        assert!(ensure_value(&key, first).unwrap());
        assert!(!ensure_value(&key, first).unwrap());
        assert!(ensure_value(&key, moved).unwrap());
        assert!(!ensure_value(&key, moved).unwrap());
        assert!(ensure_value(&key, first).unwrap());
        assert_eq!(
            unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, wide(&key).as_ptr()) },
            ERROR_SUCCESS
        );
    }
}
