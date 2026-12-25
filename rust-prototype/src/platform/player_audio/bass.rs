//! Per-player WASAPI loopback. Only bass energy leaves the capture thread.
use std::{sync::mpsc, time::Duration};
use windows::{
    core::*,
    Win32::{Media::Audio::*, System::Variant::VT_BLOB},
};

#[implement(IActivateAudioInterfaceCompletionHandler)]
struct Ready {
    tx: mpsc::Sender<()>,
}
impl IActivateAudioInterfaceCompletionHandler_Impl for Ready_Impl {
    fn ActivateCompleted(&self, _: Option<&IActivateAudioInterfaceAsyncOperation>) -> Result<()> {
        let _ = self.tx.send(());
        Ok(())
    }
}

pub(super) struct BassStream {
    client: IAudioClient,
    capture: IAudioCaptureClient,
    detector: Detector,
    pub pid: u32,
}

impl Drop for BassStream {
    fn drop(&mut self) {
        unsafe {
            let _ = self.client.Stop();
        }
    }
}

impl BassStream {
    pub unsafe fn open(pid: u32) -> Result<Self> {
        let mut params = AUDIOCLIENT_ACTIVATION_PARAMS {
            ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
            Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
                ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                    TargetProcessId: pid,
                    ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
                },
            },
        };
        let mut raw: windows_core::imp::PROPVARIANT = std::mem::zeroed();
        raw.Anonymous.Anonymous.vt = VT_BLOB.0;
        raw.Anonymous.Anonymous.Anonymous.blob = windows_core::imp::BLOB {
            cbSize: std::mem::size_of_val(&params) as u32,
            pBlobData: std::ptr::addr_of_mut!(params).cast(),
        };
        // The variant borrows the stack blob, so PropVariantClear must not free it.
        let variant = std::mem::ManuallyDrop::new(PROPVARIANT::from_raw(raw));
        let (tx, rx) = mpsc::channel();
        let ready: IActivateAudioInterfaceCompletionHandler = Ready { tx }.into();
        let op = ActivateAudioInterfaceAsync(
            VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
            &IAudioClient::IID,
            Some(&*variant),
            &ready,
        )?;
        rx.recv_timeout(Duration::from_secs(3))
            .map_err(|_| Error::empty())?;
        let mut status = HRESULT::default();
        let mut obj = None;
        op.GetActivateResult(&mut status, &mut obj)?;
        status.ok()?;
        let client: IAudioClient = obj.ok_or_else(Error::empty)?.cast()?;
        let format = WAVEFORMATEX {
            wFormatTag: 1,
            nChannels: 2,
            nSamplesPerSec: 48000,
            nAvgBytesPerSec: 192000,
            nBlockAlign: 4,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
            1000000,
            0,
            &format,
            None,
        )?;
        let capture = client.GetService::<IAudioCaptureClient>()?;
        client.Start()?;
        Ok(Self {
            client,
            capture,
            detector: Detector::default(),
            pid,
        })
    }

    pub unsafe fn poll(&mut self) -> Result<Option<f32>> {
        let mut peak = None;
        while self.capture.GetNextPacketSize()? > 0 {
            let (mut ptr, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
            self.capture
                .GetBuffer(&mut ptr, &mut frames, &mut flags, None, None)?;
            if ptr.is_null() || flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 {
                self.detector = Detector::default();
                peak = peak.or(Some(0.));
            } else {
                let data = std::slice::from_raw_parts(ptr.cast::<i16>(), frames as usize * 2);
                for pair in data.chunks_exact(2) {
                    let mono = (pair[0] as f32 + pair[1] as f32) / 65536.;
                    if let Some(level) = self.detector.push(mono) {
                        peak = Some(level.max(peak.unwrap_or(0.)));
                    }
                }
            }
            self.capture.ReleaseBuffer(frames)?;
            if frames == 0 {
                break;
            }
        }
        Ok(peak)
    }
}

// Cascaded Butterworth sections. Reject DC/rumble and roll off sharply
// before the bulk of the vocal range. Use f64 for poles near DC.
struct Filter {
    b: f64,
    sign: f64,
    a1: f64,
    a2: f64,
    z1: f64,
    z2: f64,
}
impl Filter {
    fn new(hz: f64, q: f64, high: bool) -> Self {
        let w = std::f64::consts::TAU * hz / 48000.;
        let alpha = w.sin() / (2. * q);
        let sign = if high { -1. } else { 1. };
        Self {
            b: (1. - sign * w.cos()) / (2. * (1. + alpha)),
            sign,
            a1: -2. * w.cos() / (1. + alpha),
            a2: (1. - alpha) / (1. + alpha),
            z1: 0.,
            z2: 0.,
        }
    }
    fn apply(&mut self, x: f64) -> f64 {
        let y = self.b * x + self.z1;
        self.z1 = 2. * self.sign * self.b * x - self.a1 * y + self.z2;
        self.z2 = self.b * x - self.a2 * y;
        y
    }
}

struct Detector {
    filters: [Filter; 4],
    low: f32,
    full: f32,
    frames: u32,
}
impl Default for Detector {
    fn default() -> Self {
        Self {
            filters: [
                Filter::new(30., 0.7071, true),
                Filter::new(86., 0.517638, false),
                Filter::new(86., 0.707107, false),
                Filter::new(86., 1.931852, false),
            ],
            low: 0.,
            full: 0.,
            frames: 0,
        }
    }
}
impl Detector {
    fn push(&mut self, x: f32) -> Option<f32> {
        let mut bass = x as f64;
        for f in &mut self.filters {
            bass = f.apply(bass);
        }
        // 20 ms moving power, evaluated every 10 ms.
        self.low += (bass as f32 * bass as f32 - self.low) / 960.;
        self.full += (x * x - self.full) / 960.;
        self.frames += 1;
        if self.frames < 480 {
            return None;
        }
        self.frames = 0;
        Some(Self::level(self.low, self.full))
    }
    fn level(low: f32, full: f32) -> f32 {
        let share = low / full.max(1e-8);
        low.sqrt() * ((share - 0.10) / 0.20).clamp(0., 1.)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_vocal_band_preserves_kick() {
        let detector = Detector::default();
        let power = |hz: f64| {
            let w = std::f64::consts::TAU * hz / 48000.;
            detector
                .filters
                .iter()
                .map(|f| {
                    (2. * f.b * (w.cos() + f.sign)).powi(2)
                        / (((1. + f.a2) * w.cos() + f.a1).powi(2) + ((1. - f.a2) * w.sin()).powi(2))
                })
                .product::<f64>()
        };
        assert!(power(55.) > 0.85 && power(75.) > 0.75);
        assert!(power(110.) < 0.06 && power(160.) < 0.001 && power(10.) < 0.02);
        assert_eq!(Detector::level(0.04, 0.5), 0.);
        assert!(Detector::level(0.04, 0.1) > 0.19);
    }
    #[test]
    fn process_loopback_opens_without_system_mix() {
        if std::env::var_os("KIEN_TEST_METER").is_none() {
            return;
        }
        crate::platform::initialize();
        unsafe {
            let mut stream = BassStream::open(std::process::id()).unwrap();
            std::thread::sleep(Duration::from_millis(60));
            assert_eq!(stream.poll().unwrap().unwrap_or(0.), 0.);
        }
    }
}
