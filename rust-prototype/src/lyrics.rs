use crate::{
    model::{self, Event, Media},
    net,
};
use serde::{Deserialize, Serialize};

use std::{
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc, Arc,
    },
    thread,
};
use unicode_normalization::UnicodeNormalization;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Word {
    pub at: f64,
    pub text: String,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Line {
    pub at: f64,
    pub text: String,
    pub words: Vec<Word>,
    pub roman: String,
    pub roman_words: Vec<Word>,
}
impl Line {
    pub fn display(&self, roman: bool) -> (&str, &[Word]) {
        if roman && !self.roman.is_empty() {
            (&self.roman, &self.roman_words)
        } else {
            (&self.text, &self.words)
        }
    }
}

// Prepare once on delivery, keeping the source cache unchanged. An empty end
// marker gives the karaoke renderer a duration for the last sung word.
pub fn prepare_words(lines: &mut [Line], duration: f64) {
    for i in 0..lines.len() {
        let end = lines.get(i + 1).map_or(duration, |next| next.at);
        let line = &mut lines[i];
        for (text, words) in [
            (&line.text, &mut line.words),
            (&line.roman, &mut line.roman_words),
        ] {
            if text.trim().is_empty() {
                continue;
            }
            let text = text.trim();
            // Align by non-space bytes. TTML separators may live outside
            // timed spans, and a span can cover a syllable or a phrase.
            let mut source = String::new();
            let mut times = Vec::new();
            for word in words.iter() {
                times.push((source.len(), word.at));
                source.extend(word.text.split_whitespace());
            }
            let timed = source == text.split_whitespace().collect::<String>()
                && words.windows(2).all(|w| w[0].at <= w[1].at);
            let tokens: Vec<_> = text.split_whitespace().collect();
            // Keep authored boundaries in scripts that don't use spaces.
            if !timed || tokens.len() > 1 {
                let mut anchors = vec![(0, line.at)];
                let mut offset = 0;
                let mut starts = Vec::new();
                let mut rest = text;
                for (i, token) in tokens.iter().enumerate() {
                    starts.push(text.len() - rest.len());
                    rest = rest[token.len()..].trim_start();
                    if timed {
                        if let Some(&(_, at)) = times
                            .get(times.partition_point(|(start, _)| *start < offset))
                            .filter(|(start, _)| *start == offset)
                        {
                            if i == 0 {
                                anchors.clear();
                            }
                            anchors.push((i, at));
                        }
                    }
                    offset += token.len();
                }
                let (index, at) = *anchors.last().unwrap();
                let finish = if end > at {
                    end
                } else {
                    at + 0.45 * (tokens.len() - index) as f64
                };
                anchors.push((tokens.len(), finish));
                starts.push(text.len());
                words.clear();
                for pair in anchors.windows(2) {
                    let (a, from) = pair[0];
                    let (b, to) = pair[1];
                    for j in a..b {
                        words.push(Word {
                            at: from + (to - from) * (j - a) as f64 / (b - a) as f64,
                            text: text[starts[j]..starts[j + 1]].into(),
                        });
                    }
                }
            }
            let last = words.last().unwrap();
            if !last.text.is_empty() {
                let at = if end > last.at {
                    end.min(last.at + 0.65)
                } else {
                    last.at + 0.45
                };
                words.push(Word {
                    at,
                    text: String::new(),
                });
            }
        }
    }
}

pub fn time(value: &str) -> Option<f64> {
    let s = value.trim();
    if let Some(v) = s.strip_suffix("ms") {
        return v.parse::<f64>().ok().map(|n| n / 1000.);
    }
    if let Some(v) = s.strip_suffix('s') {
        return v.parse().ok();
    }
    let parts: Vec<_> = s.split(':').collect();
    if parts.len() < 2 || parts.len() > 3 {
        return None;
    }
    let mut n = 0.;
    for p in parts {
        n = n * 60. + p.parse::<f64>().ok()?;
    }
    Some(n)
}
fn sort(lines: &mut Vec<Line>) {
    lines.retain(|l| !l.text.trim().is_empty());
    lines.sort_by(|a, b| a.at.total_cmp(&b.at));
}
fn repair_fragmented_lines(lines: Vec<Line>) -> Vec<Line> {
    let fragments = lines
        .iter()
        .filter(|line| line.text.chars().last().is_some_and(char::is_whitespace))
        .count();
    if lines.len() < 3
        || fragments * 3 < lines.len()
        || lines.iter().any(|line| {
            !line.words.is_empty() || !line.roman.is_empty() || !line.roman_words.is_empty()
        })
    {
        return lines;
    }
    let mut repaired = Vec::new();
    let mut pending: Option<Line> = None;
    for line in lines {
        let continues = line.text.chars().last().is_some_and(char::is_whitespace);
        if pending.is_none() && !continues {
            repaired.push(line);
            continue;
        }
        let combined = pending.get_or_insert_with(|| Line {
            at: line.at,
            ..Default::default()
        });
        combined.text.push_str(&line.text);
        combined.words.push(Word {
            at: line.at,
            text: line.text.clone(),
        });
        if !continues {
            combined.text = combined.text.trim_end().into();
            if let Some(word) = combined.words.last_mut() {
                word.text = word.text.trim_end().into();
            }
            repaired.push(pending.take().unwrap());
        }
    }
    if let Some(mut line) = pending {
        line.text = line.text.trim_end().into();
        if let Some(word) = line.words.last_mut() {
            word.text = word.text.trim_end().into();
        }
        repaired.push(line);
    }
    repaired
}
pub fn lrc(source: &str) -> Vec<Line> {
    let mut lines = Vec::new();
    let mut offset = 0.;
    for row in source.lines() {
        if let Some(v) = row
            .trim()
            .strip_prefix("[offset:")
            .and_then(|v| v.strip_suffix(']'))
        {
            offset = v.parse::<f64>().unwrap_or(0.) / 1000.;
        }
    }
    for row in source.lines() {
        let mut rest = row.trim();
        let mut times = Vec::new();
        while rest.starts_with('[') {
            let Some(end) = rest.find(']') else { break };
            let Some(at) = time(&rest[1..end]) else { break };
            times.push((at + offset).max(0.));
            rest = &rest[end + 1..];
        }
        if times.is_empty() {
            continue;
        }
        let mut text = String::new();
        let mut words = Vec::new();
        let mut cursor = rest;
        while let Some(open) = cursor.find('<') {
            text.push_str(&cursor[..open]);
            let Some(close) = cursor[open..].find('>').map(|x| x + open) else {
                break;
            };
            if let Some(at) = time(&cursor[open + 1..close]) {
                let tail = &cursor[close + 1..];
                let end = tail.find('<').unwrap_or(tail.len());
                let word = &tail[..end];
                text.push_str(word);
                words.push(Word {
                    at: at + offset,
                    text: word.into(),
                });
                cursor = &tail[end..];
            } else {
                text.push_str(&cursor[open..close + 1]);
                cursor = &cursor[close + 1..];
            }
        }
        text.push_str(cursor);
        if !rest.contains('<') {
            text = rest.into();
        }
        for at in times {
            lines.push(Line {
                at,
                text: text.trim().into(),
                words: words.clone(),
                ..Default::default()
            });
        }
    }
    sort(&mut lines);
    lines
}
fn attr<'a, 'input>(node: roxmltree::Node<'a, 'input>, name: &str) -> Option<&'a str> {
    node.attributes()
        .find(|a| a.name() == name)
        .map(|a| a.value())
}
fn excluded(node: roxmltree::Node) -> bool {
    matches!(
        attr(node, "role"),
        Some("x-roman" | "x-translation" | "x-bg")
    ) || matches!(attr(node, "ruby"), Some("text" | "textContainer"))
}
fn source_nodes<'a, 'b>(root: roxmltree::Node<'a, 'b>) -> Vec<roxmltree::Node<'a, 'b>> {
    root.descendants()
        .filter(|n| {
            n.is_text()
                && !n
                    .ancestors()
                    .skip(1)
                    .take_while(|a| *a != root)
                    .any(excluded)
                && !n.text().unwrap_or("").trim().is_empty()
        })
        .collect()
}
fn text(root: roxmltree::Node) -> String {
    root.descendants()
        .filter(|n| {
            n.is_text()
                && !n
                    .ancestors()
                    .skip(1)
                    .take_while(|a| *a != root)
                    .any(excluded)
        })
        .filter_map(|n| n.text())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}
fn words(root: roxmltree::Node) -> Vec<Word> {
    let mut out: Vec<Word> = Vec::new();
    for n in source_nodes(root) {
        let parent = n
            .ancestors()
            .skip(1)
            .take_while(|a| *a != root)
            .find(|a| a.tag_name().name() == "span" && attr(*a, "begin").is_some());
        if let Some(p) = parent {
            if let Some(at) = attr(p, "begin").and_then(time) {
                let value = n.text().unwrap_or("").replace('\n', " ");
                if let Some(last) = out.last_mut().filter(|w| w.at == at) {
                    last.text.push_str(&value)
                } else {
                    out.push(Word { at, text: value })
                }
            }
        }
    }
    if out
        .iter()
        .flat_map(|w| w.text.split_whitespace())
        .collect::<String>()
        != text(root).split_whitespace().collect::<String>()
    {
        out.clear()
    }
    out
}
pub fn ttml(source: &str) -> Vec<Line> {
    let Ok(doc) = roxmltree::Document::parse(source) else {
        return vec![];
    };
    let tracks: Vec<_> = doc
        .descendants()
        .filter(|n| n.tag_name().name() == "transliteration")
        .collect();
    let mut out = Vec::new();
    for p in doc.descendants().filter(|n| {
        n.tag_name().name() == "p" && n.ancestors().any(|a| a.tag_name().name() == "body")
    }) {
        let Some(at) = attr(p, "begin").and_then(time) else {
            continue;
        };
        let original = text(p);
        if original.is_empty() {
            continue;
        }
        let inline: Vec<_> = p
            .descendants()
            .filter(|n| {
                attr(*n, "role") == Some("x-roman")
                    && !n.ancestors().skip(1).take_while(|a| *a != p).any(excluded)
            })
            .collect();
        let key = attr(p, "key");
        let roman = inline.first().copied().or_else(|| {
            tracks
                .iter()
                .flat_map(|t| t.children())
                .find(|n| n.tag_name().name() == "text" && key.is_some() && attr(*n, "for") == key)
        });
        let reading = if inline.len() > 1 {
            inline
                .iter()
                .map(|n| text(*n))
                .collect::<Vec<_>>()
                .join(" ")
        } else {
            roman.map(text).unwrap_or_default()
        };
        let mut reading_words = roman.map(words).unwrap_or_default();
        if inline.len() > 1 {
            reading_words = inline
                .iter()
                .filter_map(|n| {
                    n.ancestors()
                        .take_while(|a| *a != p)
                        .find_map(|a| attr(a, "begin").and_then(time))
                        .map(|at| Word {
                            at,
                            text: format!("{} ", text(*n)),
                        })
                })
                .collect();
            if let Some(w) = reading_words.last_mut() {
                w.text = w.text.trim_end().into();
            }
        }
        out.push(Line {
            at,
            text: original,
            words: words(p),
            roman: reading,
            roman_words: reading_words,
        });
    }
    sort(&mut out);
    out
}
fn scalar(s: &str) -> String {
    let s = s.trim();
    if s.starts_with('"') {
        serde_json::from_str(s).unwrap_or_else(|_| s.trim_matches('"').into())
    } else {
        s.trim_matches('\'').replace("''", "'")
    }
}
pub fn lyricsfile(source: &str) -> Vec<Line> {
    let mut lines = Vec::new();
    let mut line: Option<Line> = None;
    let mut word: Option<Word> = None;
    let mut in_lines = false;
    for row in source.lines() {
        if row == "lines:" {
            in_lines = true;
            continue;
        }
        if !in_lines {
            continue;
        }
        if let Some(v) = row.strip_prefix("  - text:") {
            if let Some(mut old) = line.take() {
                if let Some(w) = word.take() {
                    old.words.push(w)
                }
                lines.push(old)
            }
            line = Some(Line {
                text: scalar(v),
                ..Default::default()
            });
        } else if let Some(v) = row.strip_prefix("    start_ms:") {
            if let Some(l) = line.as_mut() {
                l.at = v.trim().parse::<f64>().unwrap_or(0.) / 1000.;
            }
        } else if let Some(v) = row.strip_prefix("      - text:") {
            if let Some(w) = word.take() {
                if let Some(l) = line.as_mut() {
                    l.words.push(w)
                }
            }
            word = Some(Word {
                text: scalar(v),
                ..Default::default()
            });
        } else if let Some(v) = row.strip_prefix("        start_ms:") {
            if let Some(w) = word.as_mut() {
                w.at = v.trim().parse::<f64>().unwrap_or(0.) / 1000.;
            }
        }
    }
    if let Some(mut l) = line {
        if let Some(w) = word {
            l.words.push(w)
        }
        lines.push(l)
    }
    sort(&mut lines);
    lines
}
pub(crate) fn normalize(s: &str) -> String {
    s.nfd()
        .filter(|c| !unicode_normalization::char::is_combining_mark(*c) && c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}
fn strip(s: &str) -> &str {
    s.split(['(', '[']).next().unwrap_or(s).trim()
}
pub fn label(lines: &[Line]) -> String {
    let s = lines.iter().map(|l| l.text.as_str()).collect::<String>();
    if s.chars().any(|c| ('\u{3040}'..='\u{30ff}').contains(&c)) {
        "Aあ"
    } else if s.chars().any(|c| ('\u{ac00}'..='\u{d7a3}').contains(&c)) {
        "A한"
    } else {
        "A字"
    }
    .into()
}
fn key(media: &Media) -> String {
    let mut h = DefaultHasher::new();
    media.key.hash(&mut h);
    (media.duration.round() as u64).hash(&mut h);
    format!("{:016x}", h.finish())
}
fn lrclib(media: &Media) -> Option<Vec<Line>> {
    let title = normalize(strip(&media.title));
    let artist = normalize(&media.artist);
    if artist.is_empty() {
        return None;
    }
    let urls = [
        format!(
            "https://lrclib.net/api/search?track_name={}&artist_name={}",
            urlencoding::encode(&media.title),
            urlencoding::encode(&media.artist)
        ),
        format!(
            "https://lrclib.net/api/search?q={}",
            urlencoding::encode(&format!("{} {}", strip(&media.title), media.artist))
        ),
    ];
    for url in urls {
        let Ok(v) = net::json(&url) else { return None };
        let Some(items) = v.as_array() else { continue };
        let mut best: Option<(f64, Vec<Line>)> = None;
        for item in items {
            let ft = normalize(strip(item["trackName"].as_str().unwrap_or("")));
            let fa = normalize(item["artistName"].as_str().unwrap_or(""));
            if ft != title
                || fa.is_empty()
                || (artist.chars().count() < 4 && fa != artist)
                || !(fa.contains(&artist) || artist.contains(&fa))
            {
                continue;
            }
            let diff = (item["duration"].as_f64().unwrap_or(media.duration) - media.duration).abs();
            if media.duration > 0. && diff > 15. {
                continue;
            }
            let mut parsed = item["lyricsfile"]
                .as_str()
                .map(lyricsfile)
                .unwrap_or_default();
            if parsed.is_empty() {
                parsed = item["syncedLyrics"].as_str().map(lrc).unwrap_or_default();
            }
            if parsed.is_empty() {
                continue;
            }
            let score = 100. - diff
                + if fa == artist { 20. } else { 0. }
                + if parsed.iter().any(|l| !l.words.is_empty()) {
                    5.
                } else {
                    0.
                };
            if best.as_ref().map(|(s, _)| score > *s).unwrap_or(true) {
                best = Some((score, parsed))
            }
        }
        if let Some((_, lines)) = best {
            return Some(lines);
        }
    }
    None
}
fn amll(media: &Media) -> Option<Vec<Line>> {
    let query = net::json(&format!(
        "https://api.amll.dev/v1/lyrics/search?musicName={}&pageSize=25",
        urlencoding::encode(strip(&media.title))
    ))
    .ok()?;
    let title = normalize(strip(&media.title));
    let artist = normalize(&media.artist);
    let items = query["data"]["items"].as_array()?;
    for item in items
        .iter()
        .filter(|v| {
            v["musicNames"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .any(|s| normalize(strip(s.as_str().unwrap_or(""))) == title)
                })
                .unwrap_or(false)
                && v["artistNames"]
                    .as_array()
                    .map(|a| {
                        a.iter().any(|s| {
                            let name = normalize(s.as_str().unwrap_or(""));
                            !name.is_empty() && (name.contains(&artist) || artist.contains(&name))
                        })
                    })
                    .unwrap_or(false)
        })
        .take(3)
    {
        let id = item["id"].as_u64()?;
        let Ok(v) = net::json(&format!("https://api.amll.dev/v1/lyrics/get?id={id}")) else {
            continue;
        };
        let Some(content) = v["data"]["lyrics"].as_str() else {
            continue;
        };
        let lines = ttml(content);
        if !lines.is_empty() {
            return Some(lines);
        }
    }
    None
}
pub struct Lookup {
    generation: Arc<AtomicU64>,
}
impl Lookup {
    pub fn new() -> Self {
        Self {
            generation: Arc::new(AtomicU64::new(0)),
        }
    }
    pub fn cancel(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
    }
    pub fn start(&self, media: Media, send: crate::runtime::UiSender) {
        let generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        let current = self.generation.clone();
        thread::spawn(move || {
            crate::platform::initialize();
            let cache = model::data_dir().join("Lyrics");
            let path = cache.join(format!("{}.json", key(&media)));
            let notify = |lines: Vec<Line>, status: &str| {
                if current.load(Ordering::SeqCst) != generation {
                    return;
                }
                let mut lines = repair_fragmented_lines(lines);
                crate::romanize::complete(&mut lines, || {
                    current.load(Ordering::SeqCst) == generation
                });
                if current.load(Ordering::SeqCst) != generation {
                    return;
                }
                let lang = label(&lines);
                send.send(Event::Lyrics {
                    key: media.key.clone(),
                    lines: lines.clone(),
                    label: lang,
                    status: status.into(),
                });
                if !lines.is_empty() {
                    let _ = std::fs::create_dir_all(&cache);
                    if let Ok(bytes) = serde_json::to_vec(&lines) {
                        let _ = std::fs::write(&path, bytes);
                    }
                }
            };
            if media.video {
                notify(vec![], "Subtitles are not supported");
                return;
            }
            if let Ok(bytes) = std::fs::read(&path) {
                if let Ok(lines) = serde_json::from_slice::<Vec<Line>>(&bytes) {
                    if !lines.is_empty() {
                        notify(lines, "Cached lyrics");
                        return;
                    }
                }
            }
            let safe = media
                .title
                .chars()
                .filter(|c| !"<>:\"/\\|?*".contains(*c))
                .collect::<String>();
            for ext in ["ttml", "lrc"] {
                if let Ok(content) = std::fs::read_to_string(
                    model::legacy_dir()
                        .join("Lyrics")
                        .join(format!("{safe}.{ext}")),
                ) {
                    let lines = if ext == "ttml" {
                        ttml(&content)
                    } else {
                        lrc(&content)
                    };
                    if !lines.is_empty() {
                        notify(lines, "Local lyrics");
                        return;
                    }
                }
            }
            let (tx, rx) = mpsc::channel();
            for provider in [false, true] {
                let tx = tx.clone();
                let media = media.clone();
                thread::spawn(move || {
                    let result = if provider {
                        amll(&media)
                    } else {
                        lrclib(&media)
                    };
                    let _ = tx.send((provider, result));
                });
            }
            drop(tx);
            let mut found = false;
            for (provider, result) in rx.iter() {
                if current.load(Ordering::SeqCst) != generation {
                    return;
                }
                if let Some(lines) = result {
                    let has_roman = lines.iter().any(|l| !l.roman.is_empty());
                    if !found || has_roman {
                        notify(
                            lines,
                            if provider {
                                "Lyrics from AMLL"
                            } else {
                                "Lyrics from LRCLIB"
                            },
                        );
                        found = true;
                    }
                    if has_roman {
                        return;
                    }
                }
            }
            if !found {
                notify(vec![], "Synced lyrics unavailable");
            }
        });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lyric_window_tracks_boundaries_and_romanization() {
        let mut lines = lrc("[00:01.00]one  two\n[00:03.00]<00:03.00>three <00:03.20>four");
        lines[1].roman = "san shi".into();
        prepare_words(&mut lines, 5.);
        assert_eq!(lines[0].words[1].at, 2.);
        assert_eq!(lines[1].words[1].at, 3.2);
        assert_eq!(lines[1].display(true).1[1].at, 4.);
        assert_eq!(lines[0].words[0].text, "one  ");
        assert!(lines[1].words.last().unwrap().text.is_empty());
    }

    #[test]
    fn timed_syllables_and_phrases_display_whole_words() {
        let mut lines = lrc("[00:01.00]<00:01.00>sil<00:01.20>ver <00:02.00>clouds drift");
        prepare_words(&mut lines, 4.);
        assert_eq!(lines[0].words[0].text, "silver ");
        assert_eq!(lines[0].words[1].at, 2.);
        assert_eq!(lines[0].words[2].at, 3.);
    }

    #[test]
    fn parses_multiple_lrc_tags() {
        let l = lrc("[00:01.20][00:03.00]hello");
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].at, 1.2);
        assert_eq!(l[1].text, "hello");
    }
    #[test]
    fn word_fragments_are_rebuilt_into_timed_lyric_lines() {
        let fragment = |at, text: &str| Line {
            at,
            text: text.into(),
            ..Default::default()
        };
        let repaired = repair_fragmented_lines(vec![
            fragment(53.39, "But, "),
            fragment(53.64, "mama, "),
            fragment(53.90, "I'm "),
            fragment(54.00, "in "),
            fragment(54.20, "love "),
            fragment(54.82, "a "),
            fragment(55.00, "criminal"),
            fragment(58.16, "And "),
            fragment(58.27, "this "),
            fragment(58.55, "love"),
        ]);
        assert_eq!(repaired.len(), 2);
        assert_eq!(repaired[0].text, "But, mama, I'm in love a criminal");
        assert_eq!(repaired[0].at, 53.39);
        assert_eq!(repaired[0].words.len(), 7);
        assert_eq!(repaired[0].words[6].at, 55.00);
        assert_eq!(repaired[1].text, "And this love");
    }
    #[test]
    fn ttml_excludes_translation() {
        let l = ttml(
            r#"<tt><body><p begin="1s"><span begin="1s">你好</span><span role="x-roman">ni hao</span><span role="x-translation">hello</span></p></body></tt>"#,
        );
        assert_eq!(l[0].text, "你好");
        assert_eq!(l[0].roman, "ni hao");
    }
    #[test]
    fn line_without_word_times_stays_line_only() {
        let l = lrc("[00:05]hello there");
        assert!(l[0].words.is_empty());
    }
}
