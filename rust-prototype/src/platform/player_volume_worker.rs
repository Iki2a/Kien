use super::*;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Request {
    Volume(i32),
    Mute(bool),
}
const WRITE_INTERVAL: Duration = Duration::from_millis(40);
fn flush_ready(queue: &[(Request, PlayerVolumeScope)], elapsed: Duration) -> bool {
    elapsed >= WRITE_INTERVAL
        || queue
            .iter()
            .any(|(request, _)| matches!(request, Request::Mute(_)))
}
fn enqueue(
    queue: &mut Vec<(Request, PlayerVolumeScope)>,
    request: Request,
    scope: PlayerVolumeScope,
) {
    if let (Some((Request::Volume(previous), last_scope)), Request::Volume(next)) =
        (queue.last_mut(), request)
    {
        if *last_scope == scope {
            *previous = next;
            return;
        }
    }
    queue.push((request, scope));
}
fn write_resolved(
    request: Request,
    before: (i32, bool),
    actual: (i32, bool),
    elapsed: Duration,
) -> bool {
    elapsed >= Duration::from_secs(4)
        || match request {
            Request::Volume(p) => {
                (actual.0 == p && actual.1 == (p == 0))
                    || (p == 0 && actual.1)
                    || (actual != before && elapsed >= Duration::from_millis(600))
            }
            Request::Mute(m) => actual.1 == m,
        }
}
fn deferred_value(request: Request, restore: i32) -> (i32, bool) {
    match request {
        Request::Volume(p) => (p, p == 0),
        Request::Mute(true) => (0, true),
        Request::Mute(false) => (restore, false),
    }
}
fn command_matches(
    key: &str,
    request_key: &str,
    scope: PlayerVolumeScope,
    request_scope: PlayerVolumeScope,
) -> bool {
    !key.is_empty()
        && key == request_key
        && scope != PlayerVolumeScope::Unavailable
        && scope == request_scope
}
fn restore_volume(
    memory: &HashMap<(String, PlayerVolumeScope), i32>,
    source: &str,
    scope: PlayerVolumeScope,
) -> i32 {
    memory
        .get(&(source.into(), scope))
        .copied()
        .unwrap_or(50)
        .clamp(1, 100)
}
unsafe fn read_sessions(bindings: &[Binding]) -> Option<(i32, bool)> {
    let read = |b: &Binding| {
        b.volume.GetMasterVolume().ok().map(|v| {
            let percent = (v * 100.).round() as i32;
            (
                percent,
                percent == 0 || b.volume.GetMute().map(|v| v.as_bool()).unwrap_or(false),
            )
        })
    };
    bindings
        .iter()
        .filter(|b| b.control.GetState().ok() == Some(AudioSessionStateActive))
        .find_map(read)
        .or_else(|| bindings.iter().find_map(read))
}
pub(super) fn start(ui: UiSender, stop: Arc<AtomicBool>, rx: mpsc::Receiver<PlayerAudioCommand>) {
    std::thread::spawn(move || unsafe {
        crate::platform::initialize();
        let Ok(enumerator) =
            CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)
        else {
            return;
        };
        let rescan = Arc::new(AtomicBool::new(true));
        let dirty = Arc::new(AtomicBool::new(true));
        let devices: IMMNotificationClient = crate::platform::audio::Devices {
            changed: rescan.clone(),
        }
        .into();
        let _ = enumerator.RegisterEndpointNotificationCallback(&devices);
        let mut source = String::new();
        let mut title = String::new();
        let mut key = String::new();
        let mut bindings = Vec::<Binding>::new();
        let mut managers = Vec::<Manager>::new();
        let mut last_scan = Instant::now();
        let mut last_read = Instant::now();
        let mut last_sent: Option<PlayerVolume> = None;
        let mut active_scope = PlayerVolumeScope::Unavailable;
        let mut memory = HashMap::new();
        let mut controls = crate::platform::control_volume::ControlVolume::new();
        let mut reset_control = true;
        let mut last_internal: Option<((i32, bool), Instant)> = None;
        let mut awaiting: Option<(Request, (i32, bool), Instant)> = None;
        let diagnostics = std::env::args().any(|a| a == "--diagnostics");
        let mut pending = Vec::new();
        let mut last_write = Instant::now() - WRITE_INTERVAL;
        let mut last_command = Instant::now() - Duration::from_secs(1);
        let mut last_report = Instant::now() - Duration::from_secs(1);
        while !stop.load(Ordering::Acquire) {
            let wait = if pending.is_empty() {
                Duration::from_millis(80)
            } else {
                WRITE_INTERVAL.saturating_sub(last_write.elapsed())
            };
            let first = rx.recv_timeout(wait).ok();
            let mut refresh = false;
            for command in first.into_iter().chain(rx.try_iter()) {
                match command {
                    PlayerAudioCommand::Target {
                        source: next,
                        title: next_title,
                        key: next_key,
                    } => {
                        if next_key != key || next != source {
                            let keep_awaiting = next == source && controls.defer_readback();
                            reset_control |= next != source;
                            source = next;
                            title = next_title;
                            key = next_key;
                            pending.clear();
                            if !keep_awaiting {
                                awaiting = None;
                            }
                            last_internal = None;
                            last_sent = None;
                            active_scope = PlayerVolumeScope::Unavailable;
                            rescan.store(true, Ordering::Release);
                            refresh = true;
                        }
                    }
                    PlayerAudioCommand::Set {
                        key: requested,
                        percent,
                        scope,
                    } => {
                        if command_matches(&key, &requested, active_scope, scope) {
                            last_command = Instant::now();
                            enqueue(&mut pending, Request::Volume(percent.clamp(0, 100)), scope);
                        } else {
                            refresh = true;
                            last_sent = None;
                        }
                    }
                    PlayerAudioCommand::Mute {
                        key: requested,
                        muted,
                        scope,
                    } => {
                        if command_matches(&key, &requested, active_scope, scope) {
                            last_command = Instant::now();
                            enqueue(&mut pending, Request::Mute(muted), scope);
                        } else {
                            refresh = true;
                            last_sent = None;
                        }
                    }
                    PlayerAudioCommand::Refresh { key: requested } => {
                        if requested == key {
                            refresh = true;
                            last_sent = None;
                        }
                    }
                }
            }
            // Retain the latest drag position across iterations. No accessibility
            // calls are needed for intermediate mouse events inside the cadence.
            if !pending.is_empty() && !flush_ready(&pending, last_write.elapsed()) {
                continue;
            }
            if rescan.swap(false, Ordering::AcqRel)
                || (last_scan.elapsed() > Duration::from_secs(15)
                    && last_command.elapsed() > Duration::from_millis(350))
            {
                bindings.clear();
                managers.clear();
                let windows;
                let browser;
                (bindings, managers, windows, browser) =
                    bind(&enumerator, &source, &title, &dirty, &rescan);
                controls.target(windows, &title, browser, reset_control);
                reset_control = false;
                last_scan = Instant::now();
                refresh = true;
            }
            if !refresh
                && pending.is_empty()
                && !dirty.swap(false, Ordering::AcqRel)
                && last_read.elapsed() < Duration::from_millis(80)
            {
                continue;
            }
            last_read = Instant::now();
            // The requested control is the player's own slider, never Volume Mixer.
            let mut value = if key.is_empty() {
                None
            } else {
                controls.read()
            };
            if let Some(v) = value {
                last_internal = Some((v, Instant::now()));
            }
            value = value.or_else(|| {
                last_internal
                    .filter(|(_, at)| {
                        at.elapsed() < Duration::from_secs(if awaiting.is_some() { 4 } else { 1 })
                    })
                    .map(|(v, _)| v)
            });
            let scope = if value.is_some() {
                PlayerVolumeScope::Player
            } else {
                PlayerVolumeScope::Unavailable
            };
            if scope != active_scope {
                active_scope = scope;
                last_sent = None;
                awaiting = None;
            }
            if let Some((p, _)) = value.filter(|(p, _)| *p > 0 && awaiting.is_none()) {
                memory.insert((source.clone(), scope), p);
            }
            if !pending.is_empty() {
                last_write = Instant::now();
            }
            for (request, requested_scope) in std::mem::take(&mut pending) {
                if scope != requested_scope {
                    continue;
                }
                let restore = restore_volume(&memory, &source, scope);
                let before = value.unwrap_or((restore, false));
                let applied = match request {
                    Request::Volume(p) => controls.set(p),
                    Request::Mute(m) => controls.mute(m, restore),
                };
                if applied {
                    awaiting = Some((request, before, Instant::now()));
                    if let Request::Volume(p) = request {
                        if p > 0 {
                            memory.insert((source.clone(), scope), p);
                        }
                    }
                } else {
                    awaiting = None;
                    rescan.store(true, Ordering::Release);
                }
                last_sent = None;
            }
            if let Some((request, before, at)) = awaiting {
                if let Some(actual) = value {
                    if controls.defer_readback() && actual == before {
                        // Start the normal readback deadline when the window is
                        // restored, allowing Chromium's frozen tree to refresh.
                        awaiting = Some((request, before, Instant::now()));
                        let request = match request {
                            Request::Volume(p) => Request::Volume(controls.expected_percent(p)),
                            other => other,
                        };
                        value = Some(deferred_value(
                            request,
                            controls.expected_percent(restore_volume(&memory, &source, scope)),
                        ));
                    } else if !write_resolved(request, before, actual, at.elapsed()) {
                        continue;
                    } else {
                        awaiting = None;
                        controls.finish_gesture();
                    }
                } else {
                    awaiting = None;
                    controls.finish_gesture();
                }
            }
            let state = PlayerVolume {
                source: source.clone(),
                key: key.clone(),
                scope,
                percent: value.map(|v| v.0),
                muted: value.is_some_and(|v| v.1),
            };
            if diagnostics && last_report.elapsed() >= Duration::from_secs(1) {
                last_report = Instant::now();
                let report = serde_json::json!({"source":source,"key":key,"scope":format!("{scope:?}"),"percent":state.percent,"muted":state.muted,"readback_deferred":awaiting.is_some()&&controls.defer_readback(),"session":read_sessions(&bindings),"control":controls.diagnostics()});
                let _ = std::fs::write(
                    data_dir().join("player-volume-diagnostics.json"),
                    report.to_string(),
                );
            }
            if last_sent.as_ref() != Some(&state) {
                ui.send(Event::PlayerVolume(state.clone()));
                last_sent = Some(state);
            }
        }
        bindings.clear();
        managers.clear();
        let _ = enumerator.UnregisterEndpointNotificationCallback(&devices);
    });
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hidden_spotify_retains_written_volume_and_mute_while_accessibility_is_stale() {
        assert_eq!(deferred_value(Request::Volume(30), 70), (30, false));
        assert_eq!(deferred_value(Request::Volume(0), 70), (0, true));
        assert_eq!(deferred_value(Request::Mute(true), 30), (0, true));
        assert_eq!(deferred_value(Request::Mute(false), 30), (30, false));
    }
    #[test]
    fn continuous_drag_is_rate_limited_keeps_last_position_and_never_holds_mute() {
        let scope = PlayerVolumeScope::Player;
        let mut queue = Vec::new();
        let mut last = 0u64;
        let mut writes = Vec::new();
        for time in 0..1000u64 {
            enqueue(&mut queue, Request::Volume((time / 10) as i32), scope);
            if flush_ready(&queue, Duration::from_millis(time - last)) {
                writes.extend(std::mem::take(&mut queue));
                last = time;
            }
        }
        enqueue(&mut queue, Request::Volume(100), scope);
        assert!(!flush_ready(&queue, Duration::from_millis(1)));
        assert!(flush_ready(&queue, WRITE_INTERVAL));
        writes.extend(std::mem::take(&mut queue));
        assert!(writes.len() <= 25);
        assert_eq!(writes.last(), Some(&(Request::Volume(100), scope)));
        enqueue(&mut queue, Request::Volume(37), scope);
        enqueue(&mut queue, Request::Mute(true), scope);
        assert!(flush_ready(&queue, Duration::ZERO));
        assert_eq!(
            queue,
            vec![(Request::Volume(37), scope), (Request::Mute(true), scope)]
        );
    }
    #[test]
    fn rapid_drags_are_coalesced_but_mute_order_is_preserved() {
        use PlayerVolumeScope::Player;
        let mut queue = Vec::new();
        for p in 0..=100 {
            enqueue(&mut queue, Request::Volume(p), Player);
        }
        enqueue(&mut queue, Request::Mute(true), Player);
        enqueue(&mut queue, Request::Volume(37), Player);
        assert_eq!(
            queue,
            vec![
                (Request::Volume(100), Player),
                (Request::Mute(true), Player),
                (Request::Volume(37), Player)
            ]
        );
    }
    #[test]
    fn delayed_clamped_and_failed_provider_updates_do_not_leave_optimistic_values_stuck() {
        let before = (40, false);
        // Chromium acknowledges writes before its accessible range updates. Do
        // not roll back or change backend when an old value persists past 1 s.
        assert!(!write_resolved(
            Request::Volume(65),
            before,
            before,
            Duration::from_millis(1500)
        ));
        assert!(!write_resolved(
            Request::Volume(65),
            before,
            (50, false),
            Duration::from_millis(200)
        ));
        assert!(!write_resolved(
            Request::Volume(65),
            before,
            before,
            Duration::from_millis(200)
        ));
        assert!(write_resolved(
            Request::Volume(65),
            before,
            (70, false),
            Duration::from_millis(700)
        ));
        assert!(write_resolved(
            Request::Volume(42),
            before,
            before,
            Duration::from_millis(4001)
        ));
        assert!(!write_resolved(
            Request::Mute(true),
            before,
            before,
            Duration::from_millis(100)
        ));
        assert!(write_resolved(
            Request::Mute(true),
            before,
            (40, true),
            Duration::from_millis(100)
        ));
        assert!(write_resolved(
            Request::Volume(0),
            before,
            (40, true),
            Duration::from_millis(100)
        ));
    }
    #[test]
    fn stale_song_player_and_backend_commands_are_rejected() {
        use PlayerVolumeScope::*;
        assert!(command_matches(
            "chrome|song-a",
            "chrome|song-a",
            Player,
            Player
        ));
        assert!(!command_matches(
            "chrome|song-b",
            "chrome|song-a",
            Player,
            Player
        ));
        assert!(!command_matches(
            "spotify|song-a",
            "chrome|song-a",
            Player,
            Player
        ));
        assert!(!command_matches(
            "chrome|song-a",
            "chrome|song-a",
            Application,
            Player
        ));
        assert!(!command_matches("", "", Player, Player));
        assert!(!command_matches("a", "a", Unavailable, Unavailable));
    }
    #[test]
    fn unmute_restores_each_player_and_backend_independently() {
        use PlayerVolumeScope::*;
        let mut memory = HashMap::new();
        memory.insert(("spotify".into(), Player), 37);
        memory.insert(("chrome".into(), Player), 70);
        memory.insert(("chrome".into(), Application), 25);
        assert_eq!(restore_volume(&memory, "spotify", Player), 37);
        assert_eq!(restore_volume(&memory, "chrome", Player), 70);
        assert_eq!(restore_volume(&memory, "chrome", Application), 25);
        assert_eq!(restore_volume(&memory, "apple", Player), 50);
    }
}
