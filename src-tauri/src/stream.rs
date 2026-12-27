//! One WinMM device per utterance. Queue complete PCM segments (including
//! their trailing silence) while the next segment is being synthesized.
use super::{Outcome, Wave};
use std::{
    cell::UnsafeCell,
    collections::VecDeque,
    mem::{forget, size_of},
    ptr::null_mut,
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::Media::Audio::*;

const HEADER_SIZE: u32 = size_of::<WAVEHDR>() as u32;
const MAX_QUEUED: usize = 16;
const INVALID: &str = "语音文件不完整或格式错误，请检查离线语音包。";
const STALLED: &str = "音频设备未返回播放完成状态，请检查默认输出设备。";

// Moving a packet through the queue never moves either allocation. WinMM
// can modify the header while queued, so Rust never inspects its flags.
struct Packet {
    header: Box<UnsafeCell<WAVEHDR>>,
    _pcm: Vec<u8>,
    expected_end: Instant,
}

pub(super) struct Stream {
    device: HWAVEOUT,
    format: Option<(u32, u16)>,
    pending: VecDeque<Packet>,
}

impl Stream {
    pub(super) fn new() -> Self {
        Self {
            device: null_mut(),
            format: None,
            pending: VecDeque::new(),
        }
    }

    pub(super) fn push(&mut self, wave: Wave, alive: impl Fn() -> bool) -> Outcome {
        let result = self.submit(wave, &alive);
        if result.is_err() {
            self.close();
        }
        result
    }

    fn submit(&mut self, mut wave: Wave, alive: &impl Fn() -> bool) -> Outcome {
        if !self.wait_for_room(MAX_QUEUED, alive)? {
            self.close();
            return Ok(());
        }
        let format = &wave.format;
        let (rate, channels) = (format.nSamplesPerSec, format.nChannels);
        let bytes = u32::try_from(wave.pcm.len()).map_err(|_| INVALID)?;
        if format.wFormatTag != WAVE_FORMAT_PCM as u16
            || format.wBitsPerSample != 16
            || !(1..=2).contains(&channels)
            || !(8000..=192000).contains(&rate)
            || format.nBlockAlign != channels * 2
            || format.nAvgBytesPerSec != rate * u32::from(channels) * 2
            || bytes == 0
            || !bytes.is_multiple_of(u32::from(format.nBlockAlign))
            || self.format.is_some_and(|f| f != (rate, channels))
        {
            return Err(INVALID.into());
        }
        if self.device.is_null() {
            let mut device = null_mut();
            if unsafe { waveOutOpen(&mut device, WAVE_MAPPER, format, 0, 0, CALLBACK_NULL) } != 0 {
                return Err("无法打开音频设备，请检查耳机或扬声器。".into());
            }
            self.device = device;
            self.format = Some((rate, channels));
        }

        #[cfg(feature = "qa-alarm")]
        wave.pcm.fill(0);
        let header = Box::new(UnsafeCell::new(WAVEHDR {
            lpData: wave.pcm.as_mut_ptr(),
            dwBufferLength: bytes,
            ..Default::default()
        }));
        let length = Duration::from_nanos(
            (u64::from(bytes) * 1_000_000_000).div_ceil(u64::from(format.nAvgBytesPerSec)),
        );
        let now = Instant::now();
        let start = self
            .pending
            .back()
            .map_or(now, |last| last.expected_end.max(now));
        let ptr = header.get();
        self.pending.push_back(Packet {
            header,
            _pcm: wave.pcm,
            expected_end: start + length,
        });
        if unsafe { waveOutPrepareHeader(self.device, ptr, HEADER_SIZE) } != 0 {
            self.pending.pop_back();
            return Err("无法准备语音输出。".into());
        }
        if !alive() {
            self.close();
            return Ok(());
        }
        if unsafe { waveOutWrite(self.device, ptr, HEADER_SIZE) } != 0 {
            return Err("播放失败，请检查音频设备。".into());
        }
        Ok(())
    }

    // Successful unprepare is the completion signal. During normal pushes,
    // only block if synthesis has run well ahead of the playback device.
    fn wait_for_room(&mut self, limit: usize, alive: &impl Fn() -> bool) -> Result<bool, String> {
        while alive() {
            let Some(front) = self.pending.front() else {
                return Ok(true);
            };
            match unsafe { waveOutUnprepareHeader(self.device, front.header.get(), HEADER_SIZE) } {
                0 => {
                    self.pending.pop_front();
                }
                WAVERR_STILLPLAYING => {
                    if front.expected_end.elapsed() > Duration::from_secs(10) {
                        return Err(STALLED.into());
                    }
                    if self.pending.len() < limit {
                        return Ok(true);
                    }
                    thread::sleep(Duration::from_millis(10));
                }
                _ => return Err(STALLED.into()),
            }
        }
        Ok(false)
    }

    pub(super) fn finish(&mut self, alive: impl Fn() -> bool) -> Outcome {
        let result = self.wait_for_room(1, &alive);
        self.close();
        result.map(|_| ())
    }

    fn close(&mut self) {
        if self.device.is_null() {
            return;
        }
        unsafe {
            if !self.pending.is_empty() {
                waveOutReset(self.device);
            }
            for packet in self.pending.drain(..) {
                if waveOutUnprepareHeader(self.device, packet.header.get(), HEADER_SIZE) != 0 {
                    // A malfunctioning driver may still retain both pointers.
                    forget(packet);
                }
            }
            waveOutClose(self.device);
        }
        self.device = null_mut();
        self.format = None;
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        self.close();
    }
}
