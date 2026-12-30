//! Opt-in WASAPI capture. Only the default render mix is opened.
use nspro2_core::audio::{CaptureBuffer, RATE, SAMPLES, apply_volume, stereo_encoder};
use std::io::Write;
use windows::Win32::{Media::Audio::*, System::Com::*};

type Result<T> = std::result::Result<T, &'static str>;

struct Apartment(std::marker::PhantomData<std::rc::Rc<()>>);

impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: One successful CoInitializeEx, including S_FALSE, on this
        // thread. The non-Send guard outlives all interfaces and packet views.
        unsafe { CoUninitialize() };
    }
}

// One row per five minutes of 20 ms requests. Defer console I/O to teardown.
#[derive(Default)]
struct Window {
    frames: usize,
    peak: usize,
    overflow: usize,
    fills: usize,
    breaks: usize,
}

#[derive(Default)]
struct History {
    rows: std::collections::VecDeque<Window>,
    evicted: usize,
}

impl History {
    fn next_frame(&mut self) -> &mut Window {
        if self.rows.back().is_none_or(|w| w.frames == 15_000) {
            if self.rows.len() == 128 {
                self.rows.pop_front();
                self.evicted += 1;
            }
            self.rows.push_back(Window::default());
        }
        let row = self.rows.back_mut().unwrap();
        row.frames += 1;
        row
    }
}

pub struct Loopback {
    capture: IAudioCaptureClient,
    client: IAudioClient,
    _apartment: Apartment,
    encoder: opus::Encoder,
    buffer: CaptureBuffer,
    capacity: u32,
    started: bool,
    gaps: usize,
    dropped: usize,
    discontinuities: usize,
    active: [usize; 2],
    history: History,
}

impl Loopback {
    pub fn open() -> Result<Self> {
        let encoder = stereo_encoder().map_err(|_| "Cannot initialize Opus")?;
        let format = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: 2,
            nSamplesPerSec: RATE,
            nAvgBytesPerSec: RATE * 4,
            nBlockAlign: 4,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        // SAFETY: The capture thread owns all COM objects until drop. The
        // format is valid through Initialize. Shared conversion requests
        // stereo i16 regardless of the render endpoint's native format.
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED)
                .ok()
                .map_err(|_| "COM initialization failed")?;
            let apartment = Apartment(std::marker::PhantomData);
            let devices: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                    .map_err(|_| "No audio device enumerator")?;
            let device = devices
                .GetDefaultAudioEndpoint(eRender, eConsole)
                .map_err(|_| "No default render endpoint")?;
            let client: IAudioClient = device
                .Activate(CLSCTX_ALL, None)
                .map_err(|_| "Cannot activate render endpoint")?;
            client
                .Initialize(
                    AUDCLNT_SHAREMODE_SHARED,
                    AUDCLNT_STREAMFLAGS_LOOPBACK
                        | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
                        | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
                    1_000_000,
                    0,
                    &format,
                    None,
                )
                .map_err(|err| {
                    eprintln!("WASAPI Initialize HRESULT: {:?}", err.code());
                    "Cannot initialize 48 kHz stereo loopback"
                })?;
            let capacity = client
                .GetBufferSize()
                .map_err(|_| "Cannot query capture buffer")?;
            let capture = client
                .GetService()
                .map_err(|_| "No loopback capture service")?;
            Ok(Self {
                capture,
                client,
                _apartment: apartment,
                encoder,
                buffer: CaptureBuffer::new(RATE)?,
                capacity,
                started: false,
                gaps: 0,
                dropped: 0,
                discontinuities: 0,
                active: [0; 2],
                history: History::default(),
            })
        }
    }

    pub fn start(&mut self) -> Result<()> {
        // SAFETY: Initialized shared stream, started once on its owning thread.
        unsafe { self.client.Start() }.map_err(|_| "Cannot start loopback")?;
        self.started = true;
        Ok(())
    }

    pub fn stop(&mut self) -> Result<()> {
        if std::mem::take(&mut self.started) {
            // SAFETY: No packet is borrowed and the owning COM thread is alive.
            unsafe { self.client.Stop() }.map_err(|_| "WASAPI stop unconfirmed")?;
        }
        Ok(())
    }

    fn drain(&mut self, overflow: &mut usize) -> Result<()> {
        let mut read = 0;
        while read < self.capacity {
            // SAFETY: No packet is held between iterations. GetBuffer fills
            // writable locals. Consume at most the endpoint capacity, never
            // dereference silent packets and release before any await/return.
            unsafe {
                if self
                    .capture
                    .GetNextPacketSize()
                    .map_err(|_| "Capture endpoint unavailable")?
                    == 0
                {
                    break;
                }
                let mut ptr = std::ptr::null_mut();
                let (mut count, mut flags) = (0, 0);
                self.capture
                    .GetBuffer(&mut ptr, &mut count, &mut flags, None, None)
                    .map_err(|_| "Capture read failed")?;
                if count == 0 {
                    break;
                }
                let silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0;
                let valid = count <= self.capacity && (silent || !ptr.is_null());
                if valid {
                    if flags & AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY.0 as u32 != 0 {
                        self.discontinuities += 1;
                        self.dropped += self.buffer.reset();
                    }
                    // A stereo frame contains four bytes. WASAPI owns them
                    // until ReleaseBuffer. An i16-aligned pointer isn't required.
                    for i in 0..count as usize {
                        let pair = if silent {
                            [0; 2]
                        } else {
                            ptr.cast::<[i16; 2]>().add(i).read_unaligned()
                        };
                        let lost = self.buffer.push(&[pair]);
                        self.dropped += lost;
                        *overflow += lost;
                    }
                }
                self.capture
                    .ReleaseBuffer(count)
                    .map_err(|_| "Capture release failed")?;
                if !valid {
                    return Err("Invalid capture packet");
                }
                read += count;
            }
        }
        Ok(())
    }

    pub fn frame(&mut self, gain: u8) -> Result<[u8; 240]> {
        let before = self.discontinuities;
        let mut overflow = 0;
        let result = self.drain(&mut overflow);
        let window = self.history.next_frame();
        window.overflow += overflow;
        window.breaks += self.discontinuities - before;
        result?;
        window.peak = window.peak.max(self.buffer.queued_pairs());
        let mut pcm = self.buffer.pop_frame().unwrap_or_else(|| {
            self.gaps += 1;
            window.fills += 1;
            [0; SAMPLES * 2]
        });
        apply_volume(&mut pcm, gain)?;
        for (side, active) in self.active.iter_mut().enumerate() {
            *active += usize::from(pcm[side..].iter().step_by(2).any(|s| s.unsigned_abs() > 4));
        }
        let mut packet = [0; 240];
        let len = self
            .encoder
            .encode(&pcm, &mut packet)
            .map_err(|_| "Live Opus encode failed")?;
        if len != packet.len() {
            return Err("Unexpected live Opus size");
        }
        Ok(packet)
    }
}

impl Drop for Loopback {
    fn drop(&mut self) {
        if self.stop().is_err() {
            eprintln!("WASAPI stop unconfirmed");
        }
        let mut out = std::io::stdout().lock();
        for (i, w) in self.history.rows.iter().enumerate() {
            let _ = writeln!(
                out,
                "AudioWindow,{},{},{},{},{},{}",
                self.history.evicted + i + 1,
                w.frames,
                w.peak,
                w.overflow,
                w.fills,
                w.breaks
            );
        }
        let _ = writeln!(
            out,
            "Active 20 ms frames L/R {:?}, peak queued sample pairs {}, silence fills {}, dropped sample pairs {}, capture discontinuities {}",
            self.active,
            self.buffer.peak_pairs(),
            self.gaps,
            self.dropped,
            self.discontinuities
        );
    }
}

#[test]
fn playback_history_is_bounded_and_counts_partial_windows() {
    let mut history = History::default();
    for _ in 0..128 {
        history.next_frame().frames = 15_000;
    }
    history.next_frame().fills += 1;
    assert_eq!(history.evicted, 1);
    assert_eq!(history.rows.len(), 128);
    assert_eq!(history.rows.back().unwrap().frames, 1);
    assert_eq!(history.rows.back().unwrap().fills, 1);
}
