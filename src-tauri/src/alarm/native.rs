//! Windows only. The moving red wash and fixed perimeter lights are separate
//! native layers so no full-monitor bitmap is uploaded on animation ticks.
//! Defining the alpha here avoids opaque WebView backgrounds or a disabled CSS
//! animation replacing the desktop below. These windows never install hooks.

use std::{
    io,
    mem::size_of,
    ptr::{null, null_mut},
    sync::OnceLock,
    time::Duration,
};
use windows_sys::{
    core::{w, PCWSTR},
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM},
        Graphics::Gdi::*,
        Media::Audio::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{HiDpi::*, WindowsAndMessaging::*},
    },
};

const CLASS: PCWSTR = w!("OnTheBrinkOfDisaster.RedShade");
pub(super) const RED: u32 = 0x001a10ff; // COLORREF BGR
const HEADER_SIZE: u32 = size_of::<WAVEHDR>() as u32;
pub(super) const RATE: usize = 24_000;
pub(super) const CYCLE_MS: usize = 3600;
const SECOND_MS: usize = 680;
const SUSTAIN_MS: usize = 1360;

fn ease(t: f64) -> f64 {
    let x = t.clamp(0., 1.);
    x * x * (3. - 2. * x)
}

pub(super) fn opacity(elapsed: Duration, pulse: bool) -> u8 {
    if !pulse {
        return 94;
    }
    // Keep both sweeps and the sustained glow independent of recording length.
    const BEACON: [(usize, f64); 10] = [
        (0, 21.),
        (180, 143.),
        (560, 31.),
        (SECOND_MS, 31.),
        (SECOND_MS + 180, 151.),
        (1260, 28.),
        (SUSTAIN_MS, 28.),
        (1670, 107.),
        (2680, 85.),
        (3370, 21.),
    ];
    let t = (elapsed.as_millis() % CYCLE_MS as u128) as usize;
    for pair in BEACON.windows(2) {
        let ((start, a), (end, b)) = (pair[0], pair[1]);
        if t < end {
            let blend = ease((t - start) as f64 / (end - start) as f64);
            return (a + (b - a) * blend).round() as u8;
        }
    }
    21
}

pub(super) fn init_thread() {
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Area {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Area {
    pub fn centered(self, scale: f64) -> Self {
        let width = ((560.0 * scale).round() as i32).min(self.width);
        let height = ((480.0 * scale).round() as i32).min(self.height);
        Self {
            width,
            height,
            x: self.x + (self.width - width) / 2,
            y: self.y + (self.height - height) / 2,
        }
    }
}

thread_local! {
    static SCREEN_CHANGE: std::cell::Cell<bool> = const {std::cell::Cell::new(false)};
}

unsafe extern "system" fn dispatch(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut paint = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut paint);
            // Only the wash has a prompt handle. The edge lights paint
            // their own bitmaps. Both layers let desktop input pass through.
            if GetWindowLongPtrW(hwnd, GWLP_USERDATA) != 0 {
                SetDCBrushColor(dc, RED);
                FillRect(dc, &paint.rcPaint, GetStockObject(DC_BRUSH));
            }
            EndPaint(hwnd, &paint);
            0
        }
        WM_DISPLAYCHANGE | WM_DPICHANGED => {
            SCREEN_CHANGE.set(true);
            0
        }
        WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_CLOSE => {
            // Forward a normal click or close to this screen's actual prompt.
            let prompt = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as HWND;
            if !prompt.is_null() && IsWindow(prompt) != 0 {
                if msg == WM_CLOSE {
                    PostMessageW(prompt, WM_CLOSE, 0, 0);
                } else {
                    SetForegroundWindow(prompt);
                }
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

pub(super) fn pump() -> bool {
    unsafe {
        let mut msg = MSG::default();
        while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    SCREEN_CHANGE.replace(false)
}

struct Layer(HWND);

impl Drop for Layer {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.0);
        }
    }
}

// Per-pixel premultiplied BGRA. A soft border frames a very narrow, broken
// band of warning lights. Keep the brightest point translucent too.
fn rim_pixel(x: i32, y: i32, area: Area, depth: i32) -> u32 {
    let dx = x.min(area.width - 1 - x);
    let dy = y.min(area.height - 1 - y);
    let edge = dx.min(dy);
    let falloff = |d: i32| (1. - d as f32 / depth as f32).max(0.).powi(3);
    let glow = falloff(dx) + falloff(dy);
    let mut a = (81. * glow.min(1.22)) as u32;
    let unit = (depth / 36).max(1);
    let along = if dy < dx { dx } else { dy };
    let lamp = (unit..3 * unit).contains(&edge)
        && along > 4 * unit
        && (along + edge) % (34 * unit) < 29 * unit;
    if lamp {
        a = 125;
    }
    // Max combined coverage is 79.3%, reached only along the thin lamps.
    let g = if lamp { 43 } else { a / 24 };
    let b = if lamp { 38 } else { a / 12 };
    a << 24 | a << 16 | g << 8 | b
}

// Upload four narrow edge strips once. All their pixels are click-through.
// A 4K display needs about a third of a full-screen BGRA layer this way.
fn perimeter(screen: Area) -> Result<Vec<Layer>, String> {
    let depth = (screen.width.min(screen.height) / 9).max(1);
    let (w, h) = (screen.width, screen.height);
    let mut strips = Vec::with_capacity(4);
    for (x, y, width, height) in [
        (0, 0, w, depth),
        (0, h - depth, w, depth),
        (0, depth, depth, h - depth * 2),
        (w - depth, depth, depth, h - depth * 2),
    ] {
        if width <= 0 || height <= 0 {
            continue;
        }
        let dest = POINT {
            x: screen.x + x,
            y: screen.y + y,
        };
        unsafe {
            let hwnd = CreateWindowExW(
                WS_EX_LAYERED
                    | WS_EX_TRANSPARENT
                    | WS_EX_NOACTIVATE
                    | WS_EX_TOOLWINDOW
                    | WS_EX_TOPMOST,
                CLASS,
                w!("迫在眉睫 · 警戒灯"),
                WS_POPUP,
                dest.x,
                dest.y,
                width,
                height,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            if hwnd.is_null() {
                return Err(io::Error::last_os_error().to_string());
            }
            strips.push(Layer(hwnd));
            let dc = CreateCompatibleDC(null_mut());
            if dc.is_null() {
                return Err(io::Error::last_os_error().to_string());
            }
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width,
                    biHeight: -height,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut pixels = null_mut();
            let dib = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut pixels, null_mut(), 0);
            if dib.is_null() {
                let err = io::Error::last_os_error();
                DeleteDC(dc);
                return Err(err.to_string());
            }
            let image = std::slice::from_raw_parts_mut(
                pixels.cast::<u32>(),
                width as usize * height as usize,
            );
            for (row, line) in image.chunks_exact_mut(width as usize).enumerate() {
                for (col, pixel) in line.iter_mut().enumerate() {
                    *pixel = rim_pixel(x + col as i32, y + row as i32, screen, depth);
                }
            }
            let saved = SelectObject(dc, dib);
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let ok = UpdateLayeredWindow(
                hwnd,
                null_mut(),
                &dest,
                &SIZE {
                    cx: width,
                    cy: height,
                },
                dc,
                &POINT { x: 0, y: 0 },
                0,
                &blend,
                ULW_ALPHA,
            );
            let err = (ok == 0).then(io::Error::last_os_error);
            SelectObject(dc, saved);
            DeleteObject(dib);
            DeleteDC(dc);
            if let Some(err) = err {
                return Err(err.to_string());
            }
        }
    }
    Ok(strips)
}

pub(super) struct Shade {
    wash: Layer,
    rim: Vec<Layer>,
    visible: std::cell::Cell<bool>,
}

impl Shade {
    pub fn new(area: Area, prompt: HWND) -> Result<Self, String> {
        static REGISTER: OnceLock<Result<(), String>> = OnceLock::new();
        unsafe {
            let instance = GetModuleHandleW(null());
            REGISTER
                .get_or_init(|| {
                    let class = WNDCLASSW {
                        hInstance: instance,
                        lpszClassName: CLASS,
                        lpfnWndProc: Some(dispatch),
                        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                        ..Default::default()
                    };
                    if RegisterClassW(&class) == 0 {
                        return Err(format!("注册警报窗口失败，{}", io::Error::last_os_error()));
                    }
                    Ok(())
                })
                .clone()?;
            let h = CreateWindowExW(
                WS_EX_LAYERED
                    | WS_EX_TRANSPARENT
                    | WS_EX_NOACTIVATE
                    | WS_EX_TOOLWINDOW
                    | WS_EX_TOPMOST,
                CLASS,
                w!("迫在眉睫 · 红光提示"),
                WS_POPUP,
                area.x,
                area.y,
                area.width,
                area.height,
                null_mut(),
                null_mut(),
                instance,
                null(),
            );
            if h.is_null() {
                return Err(format!("创建红光窗口失败，{}", io::Error::last_os_error()));
            }
            let mut shade = Self {
                wash: Layer(h),
                rim: Vec::new(),
                visible: std::cell::Cell::new(false),
            };
            SetWindowLongPtrW(h, GWLP_USERDATA, prompt as isize);
            // Set alpha BEFORE first paint. If Windows rejects layering no
            // solid-color surface should ever cover the monitor.
            shade.alpha(0)?;
            if SetWindowPos(
                h,
                HWND_TOPMOST,
                area.x,
                area.y,
                area.width,
                area.height,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            ) == 0
            {
                return Err(format!("定位红光窗口失败，{}", io::Error::last_os_error()));
            }
            UpdateWindow(h);
            // If the GPU or GDI budget is exhausted, the principal animated
            // full-monitor wash still works without the decorative edge.
            match perimeter(area) {
                Ok(lights) => shade.rim = lights,
                Err(e) => eprintln!("警戒灯不可用，{e}"),
            }
            Ok(shade)
        }
    }

    pub fn alpha(&self, value: u8) -> Result<(), String> {
        if unsafe { SetLayeredWindowAttributes(self.hwnd(), 0, value, LWA_ALPHA) } == 0 {
            return Err(format!(
                "设置红光透明度失败，{}",
                io::Error::last_os_error()
            ));
        }
        let visible = value != 0;
        if self.visible.replace(visible) != visible {
            for light in &self.rim {
                unsafe {
                    ShowWindow(light.0, if visible { SW_SHOWNOACTIVATE } else { SW_HIDE });
                }
            }
        }
        Ok(())
    }
    pub fn hwnd(&self) -> HWND {
        self.wash.0
    }
}

// Keep prompts on top of their backgrounds without looping SetForegroundWindow.
// Use physical coordinates after crossing displays with different system DPI.
pub(super) fn position_prompt(hwnd: HWND, rect: Area, show: bool) -> Result<(), String> {
    let flags = SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS | if show { SWP_SHOWWINDOW } else { 0 };
    if unsafe {
        SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            rect.x,
            rect.y,
            rect.width,
            rect.height,
            flags,
        )
    } == 0
    {
        return Err(format!("定位输入窗口失败，{}", io::Error::last_os_error()));
    }
    Ok(())
}

/// Interleaved 24 kHz, signed 16-bit stereo. Length is measured in samples,
/// two per frame, not bytes or visual alert cycles.
pub(super) fn duration(sample_count: usize) -> Duration {
    Duration::from_secs_f64(sample_count as f64 / (RATE * 2) as f64)
}

/// Use one gain across both channels and the whole track. This preserves the
/// stereo image and dynamics, and never amplifies quieter recordings.
pub(super) fn prepare(samples: &mut [i16], volume: u8) -> Result<(), String> {
    if samples.is_empty()
        || samples.len() % 2 != 0
        || samples.len() > u32::MAX as usize / size_of::<i16>()
    {
        return Err("警报音频数据无效。".into());
    }
    if volume == 0 {
        samples.fill(0);
        return Ok(());
    }
    const LIMIT: u16 = 8191; // -12 dBFS
    let peak = samples.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0);
    let gain = f32::from(volume.min(100)) / 100. * f32::from(LIMIT) / f32::from(peak.max(LIMIT));
    if gain < 1. {
        for sample in samples {
            *sample = (f32::from(*sample) * gain).round() as i16;
        }
    }
    Ok(())
}

#[cfg(test)]
mod sound_tests {
    use super::*;

    #[test]
    fn gain_preserves_low_levels_and_limits_both_channels_together() {
        let quiet = [1, -1, 2000, -4100];
        let mut samples = quiet;
        prepare(&mut samples, 100).unwrap();
        assert_eq!(samples, quiet);
        prepare(&mut samples, 25).unwrap();
        assert_eq!(samples, [0, 0, 500, -1025]);
        let mut loud = [i16::MIN, i16::MAX, -8192, 0];
        prepare(&mut loud, 255).unwrap();
        assert_eq!(loud, [-8191, 8191, -2048, 0]);
        prepare(&mut loud, 0).unwrap();
        assert_eq!(loud, [0; 4]);
    }

    #[test]
    fn complete_stereo_frames_are_required_and_duration_follows_file() {
        assert!(prepare(&mut [], 100).is_err());
        assert!(prepare(&mut [1, 2, 3], 100).is_err());
        assert_eq!(
            duration(2 * RATE * 13 + RATE / 2),
            Duration::from_millis(13250)
        );
    }
}

// A private waveOut handle lets the countdown voice use its own player.
// The sample buffer and header stay at stable addresses until waveOutReset.
pub(super) struct Siren {
    device: HWAVEOUT,
    header: Box<WAVEHDR>,
    samples: Vec<i16>,
    prepared: bool,
}

impl Siren {
    pub(super) fn stream(
        volume: u8,
        mut samples: Vec<i16>,
        repeat: bool,
        live: impl Fn() -> bool,
    ) -> Result<Option<Self>, String> {
        prepare(&mut samples, volume)?;
        if !live() {
            return Ok(None);
        }
        let format = WAVEFORMATEX {
            wFormatTag: 1,
            nChannels: 2,
            nSamplesPerSec: RATE as u32,
            nAvgBytesPerSec: 4 * RATE as u32,
            nBlockAlign: 4,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        let header = Box::new(WAVEHDR {
            lpData: samples.as_mut_ptr().cast(),
            dwBufferLength: (size_of::<i16>() * samples.len()) as u32,
            ..Default::default()
        });
        unsafe {
            let mut device = null_mut();
            if waveOutOpen(&mut device, WAVE_MAPPER, &format, 0, 0, CALLBACK_NULL) != 0 {
                return Err("警报输出设备不可用，请检查系统音频。".into());
            }
            let mut result = Self {
                device,
                header,
                samples,
                prepared: false,
            };
            let h = result.header.as_mut();
            if waveOutPrepareHeader(device, h, HEADER_SIZE) != 0 {
                return Err("无法准备警报音频。".into());
            }
            result.prepared = true;
            if repeat {
                h.dwLoops = u32::MAX;
                h.dwFlags |= WHDR_BEGINLOOP | WHDR_ENDLOOP;
            }
            if !live() {
                return Ok(None);
            }
            if waveOutWrite(device, h, HEADER_SIZE) != 0 {
                return Err("无法播放警报音频。".into());
            }
            Ok(Some(result))
        }
    }

    // The driver owns this header during playback. Ask it whether the
    // buffer is releasable instead of inspecting flags it mutates.
    pub(super) fn complete(&mut self) -> Result<bool, String> {
        if !self.prepared {
            return Ok(true);
        }
        match unsafe { waveOutUnprepareHeader(self.device, self.header.as_mut(), HEADER_SIZE) } {
            WAVERR_STILLPLAYING => Ok(false),
            0 => {
                self.prepared = false;
                Ok(true)
            }
            _ => Err("无法读取警报音频状态。".into()),
        }
    }
}
impl Drop for Siren {
    fn drop(&mut self) {
        unsafe {
            waveOutReset(self.device);
            if self.prepared
                && waveOutUnprepareHeader(self.device, self.header.as_mut(), HEADER_SIZE) != 0
            {
                // A faulty device may still hold both pointers. Never free live driver memory.
                std::mem::forget(std::mem::take(&mut self.header));
                std::mem::forget(std::mem::take(&mut self.samples));
            }
            waveOutClose(self.device);
        }
    }
}
