//! Reopening the executable brings back the existing settings window, even if hidden.
use std::thread;
use tauri::{AppHandle, Manager};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, WAIT_OBJECT_0},
        System::Threading::{CreateEventW, SetEvent, WaitForSingleObject},
    },
};

pub enum Launch {
    First(usize),
    AlreadyOpen,
    Standalone,
}
pub fn register(at_login: bool) -> Launch {
    if std::env::var_os("BRINK_HOME").is_some() {
        return Launch::Standalone;
    }
    unsafe {
        let handle = CreateEventW(
            std::ptr::null(),
            0,
            0,
            w!("Local\\OnTheBrinkOfDisaster.OpenEditor"),
        );
        if handle.is_null() {
            return Launch::Standalone;
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            if !at_login {
                SetEvent(handle);
            }
            CloseHandle(handle);
            Launch::AlreadyOpen
        } else {
            Launch::First(handle as usize)
        }
    }
}
pub fn watch(app: AppHandle, launch: Launch) {
    if let Launch::First(handle) = launch {
        thread::spawn(move || {
            let h = handle as windows_sys::Win32::Foundation::HANDLE;
            while !app
                .state::<crate::Engine>()
                .closing
                .load(std::sync::atomic::Ordering::Acquire)
            {
                if unsafe { WaitForSingleObject(h, 1000) } == WAIT_OBJECT_0 {
                    crate::desktop::open(&app);
                }
            }
            unsafe {
                CloseHandle(h);
            }
        });
    }
}
