#![allow(dead_code)]
// Bounded optical QA: two 48x48 solid swatches, no audio, no foreground change.
// Only test swatch pixels are sampled, strictly inside the owned windows.
#[path = "../../src-tauri/src/alarm/native.rs"]
mod native;
use native::*;
use std::{
    ptr::{null, null_mut},
    thread,
    time::{Duration, Instant},
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        Graphics::{Dwm::DwmFlush, Gdi::*},
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::*,
    },
};

struct Solid(HWND);
impl Drop for Solid {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.0);
        }
    }
}
unsafe fn block(x: i32, y: i32, style: u32) -> Solid {
    let window = CreateWindowExW(
        WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
        w!("STATIC"),
        null(),
        WS_POPUP | 0x100 | style,
        x,
        y,
        48,
        48,
        null_mut(),
        null_mut(),
        GetModuleHandleW(null()),
        null(),
    );
    assert!(!window.is_null());
    ShowWindow(window, SW_SHOWNOACTIVATE);
    UpdateWindow(window);
    Solid(window)
}

unsafe fn sample(x: i32, y: i32, owner: HWND) -> [i32; 3] {
    assert_eq!(
        WindowFromPoint(POINT { x, y }),
        owner,
        "Test surface obstructed; no reading"
    );
    let src = GetDC(null_mut());
    let dc = CreateCompatibleDC(src);
    let px = CreateCompatibleBitmap(src, 1, 1);
    let old = SelectObject(dc, px);
    let ok = BitBlt(dc, 0, 0, 1, 1, src, x, y, SRCCOPY | CAPTUREBLT);
    let color = GetPixel(dc, 0, 0);
    SelectObject(dc, old);
    DeleteObject(px);
    DeleteDC(dc);
    ReleaseDC(null_mut(), src);
    assert_ne!(ok, 0);
    assert_ne!(color, u32::MAX);
    [
        (color & 255) as i32,
        ((color >> 8) & 255) as i32,
        ((color >> 16) & 255) as i32,
    ]
}

unsafe extern "system" fn collect(_: HMONITOR, _: HDC, rect: *mut RECT, data: LPARAM) -> i32 {
    let list = &mut *(data as *mut Vec<Area>);
    let r = *rect;
    list.push(Area {
        x: r.left,
        y: r.top,
        width: r.right - r.left,
        height: r.bottom - r.top,
    });
    1
}
fn settle() {
    pump();
    unsafe {
        DwmFlush();
    }
    thread::sleep(Duration::from_millis(35));
    pump();
    unsafe {
        DwmFlush();
    }
}
fn check_audio() {
    let mut samples = [i16::MIN, i16::MAX, -8192, 0];
    prepare(&mut samples, 100).unwrap();
    assert_eq!(samples, [-8191, 8191, -2048, 0]);
    prepare(&mut samples, 0).unwrap();
    assert_eq!(samples, [0; 4]);
    assert!(prepare(&mut [1, 2, 3], 100).is_err());
    assert_eq!(duration(2 * RATE * 9 + RATE), Duration::from_millis(9500));
    assert_eq!(opacity(Duration::from_millis(180), true), 143);
    assert_eq!(opacity(Duration::from_millis(860), true), 151);
    assert_eq!(opacity(Duration::from_millis(1670), true), 107);
    for ms in 0..CYCLE_MS as u64 {
        let a = opacity(Duration::from_millis(ms), true);
        assert!((21..=151).contains(&a));
        assert_eq!(
            a,
            opacity(Duration::from_millis(ms + CYCLE_MS as u64), true)
        );
    }
    println!(
        "PASS stereo gain, silence, file duration and independent light cycle (no audio output)"
    );
}

fn main() {
    check_audio();
    if std::env::args().any(|s| s == "--audio-only") {
        return;
    }
    init_thread();
    let mut screens: Vec<Area> = vec![];
    unsafe {
        EnumDisplayMonitors(
            null_mut(),
            null(),
            Some(collect),
            &mut screens as *mut _ as isize,
        );
    }
    assert!(!screens.is_empty());
    let focus = unsafe { GetForegroundWindow() };
    let mut swatches = vec![];
    for a in screens {
        let dialog = a.centered(1.);
        assert_eq!(dialog.x * 2 + dialog.width, a.x * 2 + a.width);
        assert_eq!(dialog.y * 2 + dialog.height, a.y * 2 + a.height);
        let x = a.x + a.width - 200;
        let y = a.y + a.height - 160;
        let black = unsafe { block(x, y, 4) };
        let white = unsafe { block(x + 48, y, 6) };
        println!("monitor {a:?}  prompt {dialog:?}");
        swatches.push((
            Area {
                x,
                y,
                width: 96,
                height: 48,
            },
            black,
            white,
        ));
    }
    settle();
    let mut masks = vec![];
    let mut baseline = vec![];
    for (i, (r, black, white)) in swatches.iter().enumerate() {
        let a = unsafe { sample(r.x + 24, r.y + 24, black.0) };
        let b = unsafe { sample(r.x + 72, r.y + 24, white.0) };
        println!("baseline x={} {:?}/{:?}", r.x, a, b);
        assert_eq!(i, baseline.len());
        assert!(b[0] - a[0] > 100);
        baseline.push((a, b));
        let shade = Shade::new(*r, null_mut()).unwrap();
        masks.push((*r, shade));
    }
    let mut minima = vec![255i32; masks.len()];
    let mut maxima = vec![0i32; masks.len()];
    let t = Instant::now();
    let mut samples = 0;
    while t.elapsed().as_secs_f64() < 3.6 {
        let alpha = opacity(t.elapsed(), true);
        for (_, s) in &masks {
            s.alpha(alpha).unwrap();
        }
        settle();
        for (i, (r, s)) in masks.iter().enumerate() {
            let a = unsafe { sample(r.x + 24, r.y + 24, s.hwnd()) };
            let b = unsafe { sample(r.x + 72, r.y + 24, s.hwnd()) };
            // The dark background shows red; the bright backing is still visible at peak.
            if samples < 3 || alpha >= 139 || alpha < 25 {
                println!("pulse #{i}: alpha={alpha} observed {a:?}/{b:?}");
            }
            let (base, bright) = baseline[i];
            assert!(b[1] - a[1] > (bright[1] - base[1]) / 3, "opaque background");
            let observed = (255 * (a[0] - base[0])) / (255 - base[0]);
            assert!((observed - alpha as i32).abs() < 18, "incorrect alpha");
            minima[i] = minima[i].min(observed);
            maxima[i] = maxima[i].max(observed);
        }
        samples += 1;
    }
    for (_, s) in &masks {
        s.alpha(opacity(Duration::ZERO, false)).unwrap();
    }
    settle();
    for (i, (r, s)) in masks.iter().enumerate() {
        let pixel = unsafe { sample(r.x + 24, r.y + 24, s.hwnd()) };
        let edge = unsafe { sample(r.x + 24, r.y, s.hwnd()) };
        let lamp = unsafe { sample(r.x + 24, r.y + 1, s.hwnd()) };
        println!("monitor #{i} center {pixel:?}, edge {edge:?}, lamp {lamp:?}");
        assert!(edge[0] > pixel[0] + 15 && edge[0] < 248);
        assert!(lamp[0] > edge[0] && lamp[0] < 248);
        let base = baseline[i].0[0];
        assert!((255 * (pixel[0] - base) / (255 - base) - 94).abs() < 15);
    }
    drop(masks);
    settle();
    for (i, (r, black, white)) in swatches.iter().enumerate() {
        assert_eq!(
            unsafe { sample(r.x + 24, r.y + 24, black.0) },
            baseline[i].0
        );
        assert_eq!(
            unsafe { sample(r.x + 72, r.y + 24, white.0) },
            baseline[i].1
        );
    }
    assert!(
        minima.iter().all(|n| *n < 45) && maxima.iter().all(|n| *n > 132),
        "pulse undetectable"
    );
    drop(swatches);
    println!("PASS {samples} samples per monitor. Observed alpha range {minima:?}–{maxima:?}. Static tint and removal passed. Original foreground unchanged: {}",unsafe{GetForegroundWindow()}==focus);
}
