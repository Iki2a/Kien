//! Optional higher-resolution artwork for the desktop surface only.
use super::{Arc, Media};
use crate::{lyrics::normalize, net, render};
use std::sync::mpsc::{self, Receiver, TryRecvError};

use std::{
    fs,
    hash::{Hash, Hasher},
    path::Path,
    time::{Duration, Instant},
};
const RETRIES: [u64; 3] = [5, 20, 60];
const MAX_BYTES: usize = 5 * 1024 * 1024;
type Cover = Arc<Vec<u8>>;
#[derive(Default)]
pub(super) struct Lookup {
    track: Option<Media>,
    pending: Option<Receiver<Option<Cover>>>,
    result: Option<Cover>,
    retry: Option<Instant>,
    attempts: usize,
}

fn same_track(a: &Media, b: &Media) -> bool {
    a.source == b.source
        && a.key == b.key
        && a.album == b.album
        && match (&a.artwork, &b.artwork) {
            (Some(x), Some(y)) => Arc::ptr_eq(x, y),
            (None, None) => true,
            _ => false,
        }
}

impl Lookup {
    // One outstanding lookup, even when rapidly skipping songs. The desktop
    // clock polls this while paused too. Never display a previous track's reply.
    pub(super) fn poll(&mut self, media: &Media) -> Option<&Cover> {
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Err(TryRecvError::Empty) => return None,
                Ok(value) => self.result = value,
                Err(TryRecvError::Disconnected) => self.result = None,
            }
            self.pending = None;
            if self.result.is_none() {
                self.retry = RETRIES
                    .get(self.attempts)
                    .map(|&secs| Instant::now() + Duration::from_secs(secs));
                self.attempts += 1;
            }
        }
        if self.track.as_ref().is_some_and(|m| same_track(m, media)) {
            if self.retry.is_none_or(|t| Instant::now() < t) {
                return self.result.as_ref();
            }
        } else {
            self.attempts = 0;
        }
        self.retry = None;
        self.result = None;
        self.track = Some(media.clone());
        if media.video
            || media.title.trim().is_empty()
            || media.artist.trim().is_empty()
            || media.title.len() + media.artist.len() > 512
        {
            return None;
        }
        let song = media.clone();
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        let _ = std::thread::Builder::new()
            .name("desktop-cover".into())
            .spawn(move || {
                let _ = tx.send(fetch(&song));
            });
        None
    }
}

fn high_res(url: &str) -> Option<String> {
    let (host, path) = url.strip_prefix("https://")?.split_once('/')?;
    let server = host.strip_prefix("is")?.strip_suffix("-ssl.mzstatic.com")?;
    if server.is_empty()
        || !server.bytes().all(|b| b.is_ascii_digit())
        || !path.starts_with("image/thumb/")
    {
        return None;
    }
    Some(format!(
        "{}1200x1200bb.jpg",
        url.strip_suffix("100x100bb.jpg")?
    ))
}

// Some services list all contributors while others list only the lead.
// Require a visual match before allowing a partial artist credit.
fn artist_matches(song: &Media, credit: &str) -> bool {
    fn lead(s: &str) -> String {
        let mut first = s.to_lowercase();
        for separator in [", ", " & ", " feat. ", " ft. ", "; "] {
            if let Some(i) = first.find(separator) {
                first.truncate(i);
            }
        }
        normalize(&first)
    }
    normalize(&song.artist) == normalize(credit)
        || (song.artwork.is_some()
            && !lead(credit).is_empty()
            && lead(&song.artist) == lead(credit))
}

fn candidates(song: &Media, results: &serde_json::Value) -> Vec<String> {
    let artist = normalize(&song.artist);
    let title = normalize(&song.title);
    let album = normalize(&song.album);
    if artist.is_empty() || title.is_empty() {
        return vec![];
    }
    let mut matches = Vec::new();
    for row in results["results"].as_array().into_iter().flatten() {
        let field = |key: &str| row[key].as_str().unwrap_or_default();
        if normalize(field("trackName")) != title || !artist_matches(song, field("artistName")) {
            continue;
        }
        let exact = !album.is_empty() && normalize(field("collectionName")) == album;
        if !exact && song.artwork.is_none() {
            continue;
        }
        if let Some(ms) = row["trackTimeMillis"].as_f64() {
            if song.duration > 0. && (ms / 1000. - song.duration).abs() > 6. {
                continue;
            }
        }
        if let Some(url) = high_res(field("artworkUrl100")) {
            matches.push((!exact, url));
        }
    }
    matches.sort_by_key(|pair| pair.0);
    let mut urls = Vec::new();
    for (_, url) in matches {
        if !urls.contains(&url) {
            urls.push(url);
        }
        if urls.len() == 6 {
            break;
        }
    }
    urls
}

fn similar(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() || a.is_empty() {
        return false;
    }
    let error: u64 = a
        .iter()
        .zip(b)
        .map(|(&x, &y)| u64::from(x.abs_diff(y)).pow(2))
        .sum();
    error <= 22 * 22 * 3 * (a.len() / 4) as u64
}

fn fingerprint(bytes: &[u8]) -> Option<Vec<u8>> {
    // The catalog may return a slightly rectangular scan even for a square
    // request. Normalize only the comparison grid, never the displayed image.
    let (w, h, p) = unsafe { render::cover_pixels(bytes, 64.) }?;
    if w.min(h) < 16 {
        return None;
    }
    let mut grid = Vec::with_capacity(16 * 16 * 4);
    for y in 0..16 {
        for x in 0..16 {
            let mut sums = [0u32; 4];
            let mut count = 0;
            for j in y * h / 16..(y + 1) * h / 16 {
                for i in x * w / 16..(x + 1) * w / 16 {
                    let k = ((j * w + i) * 4) as usize;
                    for c in 0..4 {
                        sums[c] += p[k + c] as u32;
                    }
                    count += 1;
                }
            }
            grid.extend(sums.map(|sum| (sum / count) as u8));
        }
    }
    Some(grid)
}

fn near_square(w: u32, h: u32) -> bool {
    w.min(h) as f64 >= 0.95 * w.max(h) as f64
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Catalog {
    Apple,
    Deezer,
    Spotify,
}

fn order(source: &str, spotify_enabled: bool) -> Vec<Catalog> {
    use Catalog::*;
    let source = source.to_ascii_lowercase();
    if source.contains("deezer") {
        vec![Deezer, Apple]
    } else if source.contains("spotify") && spotify_enabled {
        vec![Spotify, Apple, Deezer]
    } else {
        vec![Apple, Deezer]
    }
}

fn other_candidates(song: &Media, catalog: Catalog, data: &serde_json::Value) -> Vec<String> {
    let spotify = catalog == Catalog::Spotify;
    let rows = if spotify {
        &data["tracks"]["items"]
    } else {
        &data["data"]
    };
    let mut matches = Vec::new();
    let title = normalize(&song.title);
    let artist = normalize(&song.artist);
    let album = normalize(&song.album);
    if title.is_empty() || artist.is_empty() {
        return vec![];
    }
    for row in rows.as_array().into_iter().flatten() {
        let field = |path: &str| {
            row.pointer(path)
                .and_then(|v| v.as_str())
                .unwrap_or_default()
        };
        let (name, performer, release, duration) = if spotify {
            (
                field("/name"),
                field("/artists/0/name"),
                field("/album/name"),
                row["duration_ms"].as_f64().map(|ms| ms / 1000.),
            )
        } else {
            (
                field("/title"),
                field("/artist/name"),
                field("/album/title"),
                row["duration"].as_f64(),
            )
        };
        let exact = !album.is_empty() && normalize(release) == album;
        if normalize(name) != title
            || !artist_matches(song, performer)
            || (!exact && song.artwork.is_none())
            || duration.is_some_and(|d| song.duration > 0. && (song.duration - d).abs() > 6.)
        {
            continue;
        }
        let url = if spotify {
            row["album"]["images"]
                .as_array()
                .into_iter()
                .flatten()
                .max_by_key(|i| i["width"].as_u64().unwrap_or(0))
                .and_then(|i| i["url"].as_str())
                .unwrap_or_default()
        } else {
            field("/album/cover_xl")
        };
        let valid = if spotify {
            url.starts_with("https://i.scdn.co/image/")
        } else {
            url.starts_with("https://cdn-images.dzcdn.net/images/cover/")
                || url.starts_with("https://e-cdns-images.dzcdn.net/images/cover/")
        };
        if valid && !matches.iter().any(|(_, u)| u == url) {
            matches.push((!exact, url.to_owned()));
        }
    }
    matches.sort_by_key(|p| p.0);
    matches.into_iter().take(4).map(|p| p.1).collect()
}

fn search(song: &Media, catalog: Catalog, token: Option<&str>) -> Option<Vec<String>> {
    let query = format!("{} {}", song.artist, song.title);
    let term = urlencoding::encode(&query);
    let bytes = match catalog {
        Catalog::Apple => net::get(
            &format!("https://itunes.apple.com/search?term={term}&entity=song&limit=50"),
            1024 * 1024,
        ),
        Catalog::Deezer => net::get(
            &format!("https://api.deezer.com/search?q={term}&limit=25"),
            1024 * 1024,
        ),
        Catalog::Spotify => net::spotify_search(&query, token?),
    }
    .ok()?;
    let data = serde_json::from_slice(&bytes).ok()?;
    Some(if catalog == Catalog::Apple {
        candidates(song, &data)
    } else {
        other_candidates(song, catalog, &data)
    })
}

fn cache_name(song: &Media, spotify_enabled: bool) -> String {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (
        &song.source,
        &song.artist,
        &song.title,
        &song.album,
        spotify_enabled,
    )
        .hash(&mut h);
    format!("{:016x}.cover", h.finish())
}

fn save(dir: &Path, name: &str, bytes: &[u8]) -> std::io::Result<()> {
    fs::create_dir_all(dir)?;
    let path = dir.join(name);
    let tmp = path.with_extension("part");
    fs::write(&tmp, bytes)?;
    fs::rename(tmp, &path)?;
    let mut entries: Vec<_> = fs::read_dir(dir)?
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            if path.extension()?.to_str()? != "cover" {
                return None;
            }
            let m = entry.metadata().ok()?;
            Some((m.modified().ok()?, m.len(), path))
        })
        .collect();
    entries.sort_by_key(|e| std::cmp::Reverse(e.0));
    let mut total = 0;
    for (time, len, path) in entries {
        total += len;
        if total > 128 * 1024 * 1024
            || time.elapsed().unwrap_or_default() > Duration::from_secs(30 * 86400)
        {
            let _ = fs::remove_file(path);
        }
    }
    Ok(())
}

fn cached(dir: &Path, name: &str) -> Option<Vec<u8>> {
    let path = dir.join(name);
    let m = fs::metadata(&path).ok()?;
    if m.len() > MAX_BYTES as u64
        || m.modified().ok()?.elapsed().unwrap_or_default() > Duration::from_secs(30 * 86400)
    {
        return None;
    }
    fs::read(path).ok()
}

fn quality(bytes: &[u8], original: u32, reference: Option<&[u8]>) -> Option<u32> {
    let (w, h) = unsafe { render::cover_size(bytes) }?;
    if !near_square(w, h) || w.min(h) <= original || w.min(h) < 600 || w.max(h) > 4096 {
        return None;
    }
    let check = fingerprint(bytes)?;
    reference
        .is_none_or(|p| similar(p, &check))
        .then_some(w.min(h))
}

fn fetch(song: &Media) -> Option<Cover> {
    let _graphics = unsafe { render::Decoder::new().ok()? };
    let token = std::env::var("KIEN_SPOTIFY_ACCESS_TOKEN")
        .ok()
        .filter(|t| !t.is_empty() && song.source.to_ascii_lowercase().contains("spotify"));
    let dir = crate::model::data_dir().join("artwork-v1");
    let name = cache_name(song, token.is_some());
    let (mut best, reference) = if let Some(bytes) = &song.artwork {
        let (w, h) = unsafe { render::cover_size(bytes) }?;
        if !near_square(w, h) {
            return None;
        }
        // Player-supplied full size art always wins; no network request.
        if w.min(h) >= 800 {
            if w.max(h) <= 4096 && cached(&dir, &name).as_deref() != Some(bytes.as_slice()) {
                let _ = save(&dir, &name, bytes);
            }
            return Some(bytes.clone());
        }
        (w.max(h), Some(fingerprint(bytes)?))
    } else {
        (0, None)
    };
    let mut fallback = None;
    if let Some(bytes) = cached(&dir, &name) {
        if let Some(size) = quality(&bytes, best, reference.as_deref()) {
            if size >= 800 {
                return Some(Arc::new(bytes));
            }
            best = size;
            fallback = Some(bytes);
        }
    }
    for catalog in order(&song.source, token.is_some()) {
        let Some(urls) = search(song, catalog, token.as_deref()) else {
            continue;
        };
        for url in urls {
            if catalog == Catalog::Apple {
                if let Some(reference) = &reference {
                    let small = url.replace("1200x1200bb", "100x100bb");
                    if net::get(&small, 256 * 1024)
                        .ok()
                        .and_then(|b| fingerprint(&b))
                        .is_some_and(|p| !similar(reference, &p))
                    {
                        continue;
                    }
                }
            }
            let Ok(bytes) = net::get(&url, MAX_BYTES) else {
                continue;
            };
            let Some(size) = quality(&bytes, best, reference.as_deref()) else {
                continue;
            };
            if size >= 800 {
                let _ = save(&dir, &name, &bytes);
                return Some(Arc::new(bytes));
            }
            best = size;
            fallback = Some(bytes);
            break;
        }
    }
    fallback.map(Arc::new)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn song() -> Media {
        Media {
            artist: "Keane".into(),
            title: "Somewhere Only We Know".into(),
            album: "Hopes and Fears".into(),
            duration: 237.,
            ..Default::default()
        }
    }
    #[test]
    fn album_scans_can_have_small_aspect_differences() {
        assert!(near_square(1200, 1189) && near_square(297, 300));
        assert!(!near_square(1600, 900));
    }
    #[test]
    fn prefer_correct_release_and_reject_unrelated_results() {
        let mut track = song();
        track.artwork = Some(Arc::new(vec![]));
        let row = |album: &str, name: &str, path: &str| serde_json::json!({"collectionName":album,"artistName":"Keane","trackName":name,"artworkUrl100":format!("https://is1-ssl.mzstatic.com/image/thumb/{path}/100x100bb.jpg")});
        let results = serde_json::json!({"results":[row("EP",&track.title,"ep"),row(&track.album,"Live","live"),row(&track.album,&track.title,"album")]});
        let urls = candidates(&track, &results);
        assert_eq!(urls.len(), 2);
        assert!(urls[0].ends_with("/album/1200x1200bb.jpg"));
        track.artwork = None;
        assert_eq!(candidates(&track, &results).len(), 1);
        assert!(
            high_res("https://is1-ssl.mzstatic.com.evil.com/image/thumb/100x100bb.jpg").is_none()
        );
        assert!(!similar(&[0, 0, 0, 255], &[200, 200, 200, 255]));
    }
    #[test]
    fn stale_or_failed_lookup_keeps_windows_art() {
        let (tx, rx) = mpsc::channel();
        let mut lookup = Lookup {
            track: Some(song()),
            pending: Some(rx),
            result: None,
            ..Default::default()
        };
        let next = Media {
            key: "other".into(),
            artist: String::new(),
            ..Default::default()
        };
        assert!(lookup.poll(&next).is_none());
        tx.send(Some(Arc::new(vec![1]))).unwrap();
        assert!(lookup.poll(&next).is_none());
        assert!(lookup.poll(&next).is_none());
    }
    #[test]
    fn service_order_and_matching() {
        use Catalog::*;
        assert_eq!(order("Spotify.exe", true), [Spotify, Apple, Deezer]);
        assert_eq!(order("Spotify.exe", false), [Apple, Deezer]);
        assert_eq!(order("Deezer", false), [Deezer, Apple]);
        assert_eq!(order("AppleMusic", true), [Apple, Deezer]);
        let song = song();
        let spotify = serde_json::json!({"tracks":{"items":[{"name":song.title,"artists":[{"name":song.artist}],"album":{"name":song.album,"images":[{"url":"https://i.scdn.co/image/s","width":64},{"url":"https://i.scdn.co/image/l","width":640}]}}]}});
        assert_eq!(
            other_candidates(&song, Spotify, &spotify),
            ["https://i.scdn.co/image/l"]
        );
        let mut deezer = serde_json::json!({"data":[{"title":song.title,"artist":{"name":song.artist},"album":{"title":song.album,"cover_xl":"https://cdn-images.dzcdn.net/images/cover/a"}}]});
        assert_eq!(other_candidates(&song, Deezer, &deezer).len(), 1);
        deezer["data"][0]["duration"] = serde_json::json!(50);
        assert!(other_candidates(&song, Deezer, &deezer).is_empty());
    }
    #[test]
    fn partial_artist_needs_artwork() {
        let mut s = song();
        s.artist = "Keane & Guest".into();
        assert!(!artist_matches(&s, "Keane"));
        s.artwork = Some(Arc::new(vec![0]));
        assert!(artist_matches(&s, "Keane"));
        assert!(!artist_matches(&s, "Other"));
    }
    #[test]
    fn local_cache_is_release_specific() {
        let dir = std::env::temp_dir().join(format!("kien-cover-test-{}", std::process::id()));
        let mut song = song();
        let key = cache_name(&song, false);
        save(&dir, &key, b"test").unwrap();
        assert_eq!(cached(&dir, &key).unwrap(), b"test");
        song.album.push_str(" Deluxe");
        assert_ne!(cache_name(&song, false), key);
        fs::remove_file(dir.join(key)).unwrap();
        fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn failed_request_schedules_backoff() {
        let (tx, rx) = mpsc::channel();
        let mut lookup = Lookup {
            track: Some(song()),
            pending: Some(rx),
            ..Default::default()
        };
        tx.send(None).unwrap();
        assert!(lookup.poll(&song()).is_none());
        assert!(lookup.retry.unwrap() > Instant::now());
        assert!(lookup.pending.is_none());
    }
    #[test]
    fn catalog_smoke_test() {
        if std::env::var_os("KIEN_TEST_HD").is_none() {
            return;
        }
        let _graphics = unsafe { render::Decoder::new().unwrap() };
        let mut track = song();
        let results=net::json("https://itunes.apple.com/search?term=Keane%20Somewhere%20Only%20We%20Know&entity=song&limit=50").unwrap();
        let url = candidates(&track, &results).into_iter().next().unwrap();
        let thumbnail = net::get(&url.replace("1200x1200bb", "300x300bb"), 256 * 1024).unwrap();
        track.artwork = Some(Arc::new(thumbnail));
        let bytes = fetch(&track).expect("catalog HD cover");
        let (w, h) = unsafe { render::cover_size(&bytes) }.unwrap();
        assert!(near_square(w, h) && w.max(h) == 1200);
        assert_eq!(fetch(&track).unwrap(), bytes);
        track.artwork = Some(bytes.clone());
        assert!(Arc::ptr_eq(&fetch(&track).unwrap(), &bytes));
    }

    #[test]
    fn deezer_artwork_and_cache_smoke_test() {
        if std::env::var_os("KIEN_TEST_HD").is_none() {
            return;
        }
        let _graphics = unsafe { render::Decoder::new().unwrap() };
        let mut track = song();
        track.source = "Deezer".into();
        let urls = search(&track, Catalog::Deezer, None).unwrap();
        let bytes = net::get(urls.first().unwrap(), MAX_BYTES).unwrap();
        assert!(quality(&bytes, 0, None).unwrap() >= 800);
        let dir = crate::model::data_dir().join("artwork-v1");
        let name = cache_name(&track, false);
        save(&dir, &name, &bytes).unwrap();
        assert_eq!(fetch(&track).unwrap().as_slice(), bytes.as_slice());
    }
}
