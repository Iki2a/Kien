use crate::model::Event;
use crate::{model::*, runtime::UiSender};
use std::{
    sync::{
        atomic::{AtomicBool, AtomicI64, Ordering},
        mpsc, Arc,
    },
    time::{Duration, Instant},
};
use windows::{
    core::*,
    Win32::{
        Media::Audio::{Endpoints::*, *},
        System::Com::*,
    },
};
#[implement(IAudioEndpointVolumeCallback)]
struct Callback {
    ui: UiSender,
    suppress_until: Arc<AtomicI64>,
}
impl IAudioEndpointVolumeCallback_Impl for Callback_Impl {
    fn OnNotify(&self, p: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        unsafe {
            if let Some(p) = p.as_ref() {
                self.ui.send(Event::Volume {
                    percent: (p.fMasterVolume * 100.).round() as i32,
                    muted: p.bMuted.as_bool(),
                    changed: now_ms() >= self.suppress_until.load(Ordering::Relaxed),
                });
            }
        }
        Ok(())
    }
}
#[implement(IMMNotificationClient)]
pub(super) struct Devices {
    pub(super) changed: Arc<AtomicBool>,
}
impl IMMNotificationClient_Impl for Devices_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        self.changed.store(true, Ordering::Release);
        Ok(())
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        self.changed.store(true, Ordering::Release);
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        self.changed.store(true, Ordering::Release);
        Ok(())
    }
    fn OnDefaultDeviceChanged(&self, flow: EDataFlow, role: ERole, _: &PCWSTR) -> Result<()> {
        if flow == eRender && role == eMultimedia {
            self.changed.store(true, Ordering::Release);
        }
        Ok(())
    }
    fn OnPropertyValueChanged(
        &self,
        _: &PCWSTR,
        _: &windows::Win32::UI::Shell::PropertiesSystem::PROPERTYKEY,
    ) -> Result<()> {
        Ok(())
    }
}
pub fn start_audio(ui: UiSender, stop: Arc<AtomicBool>, rx: mpsc::Receiver<AudioCommand>) {
    std::thread::spawn(move || unsafe {
        super::initialize();
        let Ok(enumerator) =
            CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)
        else {
            return;
        };
        let suppress_until = Arc::new(AtomicI64::new(0));
        let callback: IAudioEndpointVolumeCallback = Callback {
            ui: ui.clone(),
            suppress_until: suppress_until.clone(),
        }
        .into();
        let changed = Arc::new(AtomicBool::new(true));
        let devices: IMMNotificationClient = Devices {
            changed: changed.clone(),
        }
        .into();
        let notifications = enumerator
            .RegisterEndpointNotificationCallback(&devices)
            .is_ok();
        let mut endpoint: Option<IAudioEndpointVolume> = None;
        let mut id = String::new();
        let mut check = Instant::now() - Duration::from_secs(60);
        while !stop.load(Ordering::Acquire) {
            if changed.swap(false, Ordering::AcqRel)
                || check.elapsed() > Duration::from_secs(if notifications { 30 } else { 1 })
            {
                check = Instant::now();
                if let Ok(device) = enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia) {
                    let raw = device.GetId().unwrap_or(PWSTR::null());
                    let next = raw.to_string().unwrap_or_default();
                    CoTaskMemFree(Some(raw.0 as _));
                    if next != id {
                        if !id.is_empty() {
                            suppress_until.store(now_ms() + 3000, Ordering::Relaxed);
                        }
                        if let Some(e) = endpoint.take() {
                            let _ = e.UnregisterControlChangeNotify(&callback);
                        }
                        endpoint = device.Activate(CLSCTX_ALL, None).ok();
                        id = next;
                        if let Some(e) = &endpoint {
                            let _ = e.RegisterControlChangeNotify(&callback);
                            ui.send(Event::Volume {
                                percent: (e.GetMasterVolumeLevelScalar().unwrap_or(0.) * 100.)
                                    .round() as i32,
                                muted: e.GetMute().map(|v| v.as_bool()).unwrap_or(false),
                                changed: false,
                            });
                        }
                    }
                }
            }
            if let Ok(command) = rx.recv_timeout(Duration::from_millis(100)) {
                suppress_until.store(0, Ordering::Relaxed);
                if let Some(e) = &endpoint {
                    match command {
                        AudioCommand::Mute => {
                            let _ = e.SetMute(
                                !e.GetMute().map(|v| v.as_bool()).unwrap_or(false),
                                std::ptr::null(),
                            );
                        }
                        AudioCommand::Step(n) => {
                            let _ = e.SetMute(false, std::ptr::null());
                            let old = (e.GetMasterVolumeLevelScalar().unwrap_or(0.) * 100.).round()
                                as i32;
                            let _ = e.SetMasterVolumeLevelScalar(
                                (old + n).clamp(0, 100) as f32 / 100.,
                                std::ptr::null(),
                            );
                        }
                        AudioCommand::Set(n) => {
                            let _ = e.SetMasterVolumeLevelScalar(
                                n.clamp(0, 100) as f32 / 100.,
                                std::ptr::null(),
                            );
                        }
                    }
                }
            }
        }
        if let Some(e) = endpoint {
            let _ = e.UnregisterControlChangeNotify(&callback);
        }
        let _ = enumerator.UnregisterEndpointNotificationCallback(&devices);
    });
}
