use crate::{model::*, runtime::UiSender};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    time::{Duration, Instant},
};
use windows::{Foundation::TypedEventHandler, Media::Control::*, Storage::Streams::*};
fn active_session_index(playing: &[bool], current: Option<usize>) -> Option<usize> {
    current
        .filter(|i| playing.get(*i) == Some(&true))
        .or_else(|| playing.iter().position(|p| *p))
        .or_else(|| current.filter(|i| *i < playing.len()))
        .or_else(|| (!playing.is_empty()).then_some(0))
}
fn dirty<A: windows::core::RuntimeType + 'static, B: windows::core::RuntimeType + 'static>(
    flag: Arc<AtomicBool>,
) -> TypedEventHandler<A, B> {
    TypedEventHandler::new(move |_, _| {
        flag.store(true, Ordering::Release);
        Ok(())
    })
}
fn artwork_changed(
    changed: Arc<AtomicBool>,
    artwork: Arc<AtomicBool>,
) -> TypedEventHandler<GlobalSystemMediaTransportControlsSession, MediaPropertiesChangedEventArgs> {
    TypedEventHandler::new(move |_, _| {
        artwork.store(true, Ordering::Release);
        changed.store(true, Ordering::Release);
        Ok(())
    })
}
fn read_artwork(
    properties: &GlobalSystemMediaTransportControlsSessionMediaProperties,
) -> Option<Vec<u8>> {
    let stream = properties
        .Thumbnail()
        .ok()?
        .OpenReadAsync()
        .ok()?
        .get()
        .ok()?;
    let size = stream.Size().ok()?;
    if size == 0 || size > 4 * 1024 * 1024 {
        return None;
    }
    let reader = DataReader::CreateDataReader(&stream).ok()?;
    if reader.LoadAsync(size as u32).ok()?.get().ok()? != size as u32 {
        return None;
    }
    let mut bytes = vec![0; size as usize];
    reader.ReadBytes(&mut bytes).ok()?;
    Some(bytes)
}
fn updated_artwork(
    same_track: bool,
    previous: &Option<Arc<Vec<u8>>>,
    bytes: Option<Vec<u8>>,
) -> Option<Arc<Vec<u8>>> {
    match bytes {
        Some(bytes) => {
            if same_track {
                if let Some(old) = previous
                    .as_ref()
                    .filter(|old| old.as_slice() == bytes.as_slice())
                {
                    return Some(old.clone());
                }
            }
            Some(Arc::new(bytes))
        }
        None if same_track => previous.clone(),
        None => None,
    }
}
pub fn start_media(ui: UiSender, stop: Arc<AtomicBool>, rx: mpsc::Receiver<MediaCommand>) {
    std::thread::spawn(move || {
        super::initialize();
        let Ok(manager) =
            GlobalSystemMediaTransportControlsSessionManager::RequestAsync().and_then(|a| a.get())
        else {
            ui.send(Event::Info("Windows media sessions unavailable".into()));
            return;
        };
        let changed = Arc::new(AtomicBool::new(true));
        let art_changed = Arc::new(AtomicBool::new(true));
        let _a = manager.CurrentSessionChanged(&dirty(changed.clone()));
        let _b = manager.SessionsChanged(&dirty(changed.clone()));
        let mut session: Option<GlobalSystemMediaTransportControlsSession> = None;
        let mut tokens = None;
        let mut last = Instant::now() - Duration::from_secs(20);
        let mut old = Media::default();
        let mut last_timeline: Option<(String, i64, i64)> = None;
        while !stop.load(Ordering::Acquire) {
            if let Ok(command) = rx.recv_timeout(Duration::from_millis(80)) {
                if let Some(s) = &session {
                    let result = match command {
                        MediaCommand::Previous => s.TrySkipPreviousAsync(),
                        MediaCommand::Next => s.TrySkipNextAsync(),
                        MediaCommand::Toggle => s.TryTogglePlayPauseAsync(),
                        MediaCommand::Seek(p) => {
                            let start = s
                                .GetTimelineProperties()
                                .and_then(|t| t.StartTime())
                                .map(|t| t.Duration)
                                .unwrap_or(0);
                            s.TryChangePlaybackPositionAsync(start + (p * 10_000_000.) as i64)
                        }
                    };
                    if result.and_then(|a| a.get()).unwrap_or(false) {
                        changed.store(true, Ordering::Release);
                    } else if let Some(key) = match command {
                        MediaCommand::Previous => Some(0xb1),
                        MediaCommand::Next => Some(0xb0),
                        MediaCommand::Toggle => Some(0xb3),
                        _ => None,
                    } {
                        unsafe {
                            crate::native::keybd_event(key, 0, 0, 0);
                            crate::native::keybd_event(key, 0, 2, 0);
                        }
                    }
                }
            }
            if !changed.swap(false, Ordering::AcqRel) && last.elapsed() < Duration::from_secs(10) {
                continue;
            }
            last = Instant::now();
            let sessions = manager
                .GetSessions()
                .ok()
                .map(|v| v.into_iter().collect::<Vec<_>>())
                .unwrap_or_default();
            let current = manager.GetCurrentSession().ok();
            let current_index = current
                .as_ref()
                .and_then(|current| sessions.iter().position(|s| s == current));
            let playing = sessions
                .iter()
                .map(|s| {
                    s.GetPlaybackInfo()
                        .and_then(|i| i.PlaybackStatus())
                        .is_ok_and(|s| {
                            s == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing
                        })
                })
                .collect::<Vec<_>>();
            let chosen = active_session_index(&playing, current_index)
                .and_then(|i| sessions.get(i).cloned())
                .or(current);
            let switched = chosen != session;
            if switched {
                if let (Some(s), Some((a, b, c))) = (&session, tokens.take()) {
                    let _ = s.RemoveMediaPropertiesChanged(a);
                    let _ = s.RemovePlaybackInfoChanged(b);
                    let _ = s.RemoveTimelinePropertiesChanged(c);
                }
                session = chosen;
                if let Some(s) = &session {
                    tokens = Some((
                        s.MediaPropertiesChanged(&artwork_changed(
                            changed.clone(),
                            art_changed.clone(),
                        ))
                        .unwrap_or_default(),
                        s.PlaybackInfoChanged(&dirty(changed.clone()))
                            .unwrap_or_default(),
                        s.TimelinePropertiesChanged(&dirty(changed.clone()))
                            .unwrap_or_default(),
                    ));
                }
            }
            let mut m = Media::default();
            if let Some(s) = &session {
                if let Ok(p) = s.TryGetMediaPropertiesAsync().and_then(|a| a.get()) {
                    m.title = p.Title().map(|s| s.to_string_lossy()).unwrap_or_default();
                    m.artist = p.Artist().map(|s| s.to_string_lossy()).unwrap_or_default();
                    m.album = p
                        .AlbumTitle()
                        .map(|s| s.to_string_lossy())
                        .unwrap_or_default();
                    m.available = !m.title.is_empty();
                    m.source = s
                        .SourceAppUserModelId()
                        .unwrap_or_default()
                        .to_string_lossy();
                    let metadata_refresh = art_changed.swap(false, Ordering::AcqRel);
                    m.video = p
                        .PlaybackType()
                        .and_then(|t| t.Value())
                        .map(|t| t == windows::Media::MediaPlaybackType::Video)
                        .unwrap_or(false);
                    m.key = format!(
                        "{}|{}|{}",
                        s.SourceAppUserModelId().unwrap_or_default(),
                        m.title,
                        m.artist
                    );
                    if !m.video {
                        m.video = if m.key != old.key || switched || metadata_refresh {
                            super::browser_media::is_video(
                                &s.SourceAppUserModelId()
                                    .unwrap_or_default()
                                    .to_string_lossy(),
                                &m.title,
                            )
                        } else {
                            old.video
                        };
                    }
                    m.playing = s
                        .GetPlaybackInfo()
                        .and_then(|i| i.PlaybackStatus())
                        .map(|v| {
                            v == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing
                        })
                        .unwrap_or(false);
                    if let Ok(t) = s.GetTimelineProperties() {
                        let stamp = (
                            m.key.clone(),
                            t.Position().map(|t| t.Duration).unwrap_or(0),
                            t.LastUpdatedTime().map(|t| t.UniversalTime).unwrap_or(0),
                        );
                        let start = t.StartTime().map(|t| t.Duration).unwrap_or(0);
                        m.position = (t.Position().map(|t| t.Duration).unwrap_or(0) - start) as f64
                            / 10_000_000.;
                        m.duration = (t.EndTime().map(|t| t.Duration).unwrap_or(0) - start) as f64
                            / 10_000_000.;
                        if m.playing {
                            if let Ok(updated) = t.LastUpdatedTime() {
                                let elapsed = ((chrono::Utc::now().timestamp_millis()
                                    + 11_644_473_600_000)
                                    * 10_000
                                    - updated.UniversalTime)
                                    as f64
                                    / 10_000_000.;
                                if (0.0..30.0).contains(&elapsed) {
                                    m.position += elapsed;
                                }
                            }
                        }
                        if last_timeline.as_ref() == Some(&stamp)
                            && m.key == old.key
                            && m.playing
                            && old.playing
                        {
                            m.position = old.current_position();
                        }
                        last_timeline = Some(stamp);
                        m.observed = Instant::now();
                    }
                    let refresh =
                        metadata_refresh || switched || m.key != old.key || old.artwork.is_none();
                    m.artwork = if refresh {
                        updated_artwork(m.key == old.key, &old.artwork, read_artwork(&p))
                    } else {
                        old.artwork.clone()
                    };
                }
            }
            old = m.clone();
            ui.send(Event::Media(m));
        }
        if let (Some(s), Some((a, b, c))) = (&session, tokens) {
            let _ = s.RemoveMediaPropertiesChanged(a);
            let _ = s.RemovePlaybackInfoChanged(b);
            let _ = s.RemoveTimelinePropertiesChanged(c);
        }
        if let Ok(t) = _a {
            let _ = manager.RemoveCurrentSessionChanged(t);
        }
        if let Ok(t) = _b {
            let _ = manager.RemoveSessionsChanged(t);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn delayed_thumbnail_replaces_initial_artwork_without_a_track_change() {
        let initial = Some(Arc::new(vec![1, 2, 3]));
        let updated = updated_artwork(true, &initial, Some(vec![4, 5, 6])).unwrap();
        assert_eq!(updated.as_slice(), &[4, 5, 6]);
        assert!(!Arc::ptr_eq(initial.as_ref().unwrap(), &updated));
        let missing = updated_artwork(true, &None, Some(vec![4, 5, 6])).unwrap();
        assert_eq!(missing.as_slice(), &[4, 5, 6]);
    }
    #[test]
    fn unchanged_artwork_reuses_the_image_and_failed_refresh_preserves_it() {
        let initial = Some(Arc::new(vec![1, 2, 3]));
        for bytes in [Some(vec![1, 2, 3]), None] {
            let refreshed = updated_artwork(true, &initial, bytes).unwrap();
            assert!(Arc::ptr_eq(initial.as_ref().unwrap(), &refreshed));
        }
        assert!(updated_artwork(false, &initial, None).is_none());
    }
    #[test]
    fn playback_selection_does_not_pin_a_paused_spotify_session() {
        assert_eq!(active_session_index(&[false, true], Some(0)), Some(1));
        assert_eq!(active_session_index(&[true, false], Some(1)), Some(0));
        assert_eq!(active_session_index(&[true, true], Some(1)), Some(1));
        assert_eq!(active_session_index(&[false, false], Some(1)), Some(1));
        assert_eq!(active_session_index(&[false, false], None), Some(0));
        assert_eq!(active_session_index(&[], None), None);
        assert_eq!(active_session_index(&[true], Some(99)), Some(0));
    }
}
