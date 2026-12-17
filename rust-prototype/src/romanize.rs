use crate::lyrics::Line;
use pinyin::ToPinyin;
use unicode_normalization::UnicodeNormalization;

static CONVERSION_GATE: std::sync::Mutex<()> = std::sync::Mutex::new(());
fn mandarin(text: &str, tones: bool) -> String {
    let mut result = String::new();
    for c in text.chars() {
        if let Some(p) = c.to_pinyin() {
            if !result.is_empty() && !result.ends_with(' ') {
                result.push(' ');
            }
            result.push_str(if tones { p.with_tone() } else { p.plain() });
            result.push(' ');
        } else {
            result.push(c);
        }
    }
    result.split_whitespace().collect::<Vec<_>>().join(" ")
}
pub fn complete(lines: &mut [Line], current: impl Fn() -> bool) {
    let Ok(_guard) = CONVERSION_GATE.lock() else {
        return;
    };
    if !current() {
        return;
    }
    let japanese = lines.iter().any(|l| {
        l.text
            .chars()
            .any(|c| ('\u{3040}'..='\u{30ff}').contains(&c))
    });
    let needs_dictionary = japanese
        && lines.iter().any(|l| {
            l.roman.is_empty()
                && l.text.chars().any(|c| {
                    ('\u{3040}'..='\u{30ff}').contains(&c) || ('\u{3400}'..='\u{9fff}').contains(&c)
                })
        });
    let dictionary = if needs_dictionary {
        japanese_dictionary()
    } else {
        None
    };
    for line in lines.iter_mut() {
        if !current() {
            return;
        }
        if !line.roman.is_empty() {
            // Upgrade the old local cache only when it exactly matches our former
            // plain conversion. Authored readings/word timing stay intact.
            if !japanese
                && line.roman_words.is_empty()
                && line
                    .text
                    .chars()
                    .any(|c| ('\u{3400}'..='\u{9fff}').contains(&c))
                && line.roman == mandarin(&line.text, false)
            {
                line.roman = mandarin(&line.text, true);
            }
            continue;
        }
        if line
            .text
            .chars()
            .any(|c| ('\u{ac00}'..='\u{d7a3}').contains(&c))
        {
            line.roman = korean(&line.text);
        } else if japanese
            && line.text.chars().any(|c| {
                ('\u{3040}'..='\u{30ff}').contains(&c) || ('\u{3400}'..='\u{9fff}').contains(&c)
            })
        {
            line.roman = japanese_with_dictionary(&line.text, dictionary.as_ref());
        } else if line
            .text
            .chars()
            .any(|c| ('\u{3400}'..='\u{9fff}').contains(&c))
        {
            line.roman = mandarin(&line.text, true);
        }
        if line.roman.trim() == line.text.trim() {
            line.roman.clear();
        }
    }
}
#[cfg(test)]
fn japanese_reading(text: &str) -> String {
    japanese_with_dictionary(text, japanese_dictionary().as_ref())
}
fn japanese_dictionary() -> Option<notmecab::Dict> {
    let executable = std::env::current_exe().ok()?;
    let manifest = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut roots = vec![
        executable.parent()?.join("IpaDic"),
        manifest.join("../app/IpaDic"),
    ];
    if cfg!(test) {
        roots.push(manifest.join("../.nuget/libnmecab.ipadicbin/0.10.0/content/IpaDic"));
        if let Ok(nuget) = std::env::var("NUGET_PACKAGES") {
            roots.push(
                std::path::PathBuf::from(nuget).join("libnmecab.ipadicbin/0.10.0/content/IpaDic"),
            );
        }
        if let Ok(profile) = std::env::var("USERPROFILE") {
            roots.push(
                std::path::PathBuf::from(profile)
                    .join(".nuget/packages/libnmecab.ipadicbin/0.10.0/content/IpaDic"),
            );
        }
    }
    for root in roots {
        if root.join("sys.dic").exists() {
            return notmecab::Dict::load(
                notmecab::Blob::open(root.join("sys.dic")).ok()?,
                notmecab::Blob::open(root.join("unk.dic")).ok()?,
                notmecab::Blob::open(root.join("matrix.bin")).ok()?,
                notmecab::Blob::open(root.join("char.bin")).ok()?,
            )
            .ok();
        }
    }
    None
}
fn japanese_with_dictionary(text: &str, dictionary: Option<&notmecab::Dict>) -> String {
    if let Some(dict) = dictionary {
        if let Ok((tokens, _)) = dict.tokenize(text) {
            let mut result = String::new();
            let mut end = 0;
            for token in tokens {
                if token.range.start > end {
                    result.push_str(&text[end..token.range.start]);
                }
                let original = &text[token.range.clone()];
                let feature = dict.read_feature_string(&token);
                let reading = feature
                    .split(',')
                    .nth(7)
                    .filter(|s| *s != "*")
                    .unwrap_or(original);
                let roman = kana(reading);
                if !result.is_empty()
                    && !result.ends_with(char::is_whitespace)
                    && roman
                        .chars()
                        .next()
                        .map(|c| c.is_alphanumeric())
                        .unwrap_or(false)
                {
                    result.push(' ');
                }
                result.push_str(&roman);
                end = token.range.end;
            }
            result.push_str(&text[end..]);
            return result;
        }
    }
    let mut reading = String::new();
    if let Ok(words) = windows::Globalization::JapanesePhoneticAnalyzer::GetWords(
        &windows::core::HSTRING::from(text),
    ) {
        for word in words {
            if let Ok(value) = word.YomiText() {
                reading.push_str(&value.to_string());
            }
        }
    }
    if reading.is_empty() {
        reading = text.into();
    }
    kana(&reading)
}
fn kana(text: &str) -> String {
    let hiragana: String = text
        .chars()
        .map(|c| {
            if ('ァ'..='ヶ').contains(&c) {
                char::from_u32(c as u32 - 0x60).unwrap_or(c)
            } else {
                c
            }
        })
        .collect();
    let table = [
        ("きゃ", "kya"),
        ("きゅ", "kyu"),
        ("きょ", "kyo"),
        ("しゃ", "sha"),
        ("しゅ", "shu"),
        ("しょ", "sho"),
        ("ちゃ", "cha"),
        ("ちゅ", "chu"),
        ("ちょ", "cho"),
        ("にゃ", "nya"),
        ("にゅ", "nyu"),
        ("にょ", "nyo"),
        ("ひゃ", "hya"),
        ("ひゅ", "hyu"),
        ("ひょ", "hyo"),
        ("みゃ", "mya"),
        ("みゅ", "myu"),
        ("みょ", "myo"),
        ("りゃ", "rya"),
        ("りゅ", "ryu"),
        ("りょ", "ryo"),
        ("ぎゃ", "gya"),
        ("ぎゅ", "gyu"),
        ("ぎょ", "gyo"),
        ("じゃ", "ja"),
        ("じゅ", "ju"),
        ("じょ", "jo"),
        ("びゃ", "bya"),
        ("びゅ", "byu"),
        ("びょ", "byo"),
        ("ぴゃ", "pya"),
        ("ぴゅ", "pyu"),
        ("ぴょ", "pyo"),
        ("ふぁ", "fa"),
        ("ふぃ", "fi"),
        ("ふぇ", "fe"),
        ("ふぉ", "fo"),
        ("てぃ", "ti"),
        ("でぃ", "di"),
        ("うぃ", "wi"),
        ("うぇ", "we"),
        ("うぉ", "wo"),
    ];
    let characters="あいうえおかきくけこさしすせそたちつてとなにぬねのはひふへほまみむめもやゆよらりるれろわをんがぎぐげござじずぜぞだぢづでどばびぶべぼぱぴぷぺぽぁぃぅぇぉゔ";
    let sounds = [
        "a", "i", "u", "e", "o", "ka", "ki", "ku", "ke", "ko", "sa", "shi", "su", "se", "so", "ta",
        "chi", "tsu", "te", "to", "na", "ni", "nu", "ne", "no", "ha", "hi", "fu", "he", "ho", "ma",
        "mi", "mu", "me", "mo", "ya", "yu", "yo", "ra", "ri", "ru", "re", "ro", "wa", "o", "n",
        "ga", "gi", "gu", "ge", "go", "za", "ji", "zu", "ze", "zo", "da", "ji", "zu", "de", "do",
        "ba", "bi", "bu", "be", "bo", "pa", "pi", "pu", "pe", "po", "a", "i", "u", "e", "o", "vu",
    ];
    let chars: Vec<char> = characters.chars().collect();
    let mut out = String::new();
    let mut rest = hiragana.as_str();
    let mut double = false;
    while !rest.is_empty() {
        let c = rest.chars().next().unwrap();
        if c == 'っ' {
            double = true;
            rest = &rest[c.len_utf8()..];
            continue;
        }
        if c == 'ー' {
            if let Some(v) = out.chars().rev().find(|c| "aeiou".contains(*c)) {
                out.push(v)
            }
            rest = &rest[c.len_utf8()..];
            continue;
        }
        let pair = table.iter().find(|(k, _)| rest.starts_with(k));
        let owned;
        let (consume, sound) = if let Some((k, v)) = pair {
            (k.len(), *v)
        } else if let Some(i) = chars.iter().position(|v| *v == c) {
            (c.len_utf8(), sounds[i])
        } else {
            owned = c.to_string();
            (c.len_utf8(), owned.as_str())
        };
        if double {
            if let Some(first) = sound
                .chars()
                .next()
                .filter(|c| c.is_ascii_alphabetic() && !"aeioun".contains(*c))
            {
                out.push(first)
            }
            double = false;
        }
        out.push_str(sound);
        rest = &rest[consume..];
    }
    out
}
pub fn korean(text: &str) -> String {
    const I: [&str; 19] = [
        "g", "kk", "n", "d", "tt", "r", "m", "b", "pp", "s", "ss", "", "j", "jj", "ch", "k", "t",
        "p", "h",
    ];
    const V: [&str; 21] = [
        "a", "ae", "ya", "yae", "eo", "e", "yeo", "ye", "o", "wa", "wae", "oe", "yo", "u", "wo",
        "we", "wi", "yu", "eu", "ui", "i",
    ];
    const F: [&str; 28] = [
        "", "k", "k", "k", "n", "n", "n", "t", "l", "k", "m", "l", "l", "l", "p", "l", "m", "p",
        "p", "t", "t", "ng", "t", "t", "k", "t", "p", "t",
    ];
    let chars: Vec<char> = text.nfc().collect();
    let mut out = String::new();
    let mut index = 0;
    while index < chars.len() {
        if !('\u{ac00}'..='\u{d7a3}').contains(&chars[index]) {
            out.push(chars[index]);
            index += 1;
            continue;
        }
        let mut end = index;
        while end < chars.len() && ('\u{ac00}'..='\u{d7a3}').contains(&chars[end]) {
            end += 1
        }
        let mut initials = Vec::new();
        let mut vowels = Vec::new();
        let mut finals = Vec::new();
        let mut initial_text = vec![None; end - index];
        for c in &chars[index..end] {
            let s = *c as usize - 0xac00;
            initials.push(s / 588);
            vowels.push(s % 588 / 28);
            finals.push(s % 28);
        }
        for j in 0..initials.len().saturating_sub(1) {
            let c = finals[j];
            let mut n = initials[j + 1];
            if c == 0 {
                continue;
            }
            if n == 11 && c != 21 {
                let (left, right) = match c {
                    3 => (1, 9),
                    5 => (4, 12),
                    6 => (0, 2),
                    9 => (8, 0),
                    10 => (8, 6),
                    11 => (8, 7),
                    12 => (8, 9),
                    13 => (8, 16),
                    14 => (8, 17),
                    15 => (0, 5),
                    18 => (17, 9),
                    27 => (0, 11),
                    _ => (
                        0,
                        match c {
                            1 => 0,
                            2 => 1,
                            4 => 2,
                            7 => 3,
                            8 => 5,
                            16 => 6,
                            17 => 7,
                            19 => 9,
                            20 => 10,
                            22 => 12,
                            23 => 14,
                            24 => 15,
                            25 => 16,
                            26 => 17,
                            _ => 11,
                        },
                    ),
                };
                finals[j] = left;
                initials[j + 1] = right;
                if vowels[j + 1] == 20 && (c == 7 || c == 25) {
                    initials[j + 1] = if c == 7 { 12 } else { 14 }
                }
                continue;
            }
            if [6, 15, 27].contains(&c) && [0, 3, 12].contains(&n) {
                finals[j] = if c == 6 {
                    4
                } else if c == 15 {
                    8
                } else {
                    0
                };
                initials[j + 1] = if n == 0 {
                    15
                } else if n == 3 {
                    16
                } else {
                    14
                };
                continue;
            }
            if n == 18 && [1, 7, 17, 22, 25].contains(&c) {
                finals[j] = 0;
                initials[j + 1] = if c == 1 {
                    15
                } else if c == 17 {
                    17
                } else if c == 22 || vowels[j + 1] == 20 {
                    14
                } else {
                    16
                };
                continue;
            }
            let sound = F[c];
            if (sound == "n" && n == 5) || (sound == "l" && n == 2) {
                finals[j] = 8;
                initial_text[j + 1] = Some("l");
            } else if sound == "l" && n == 5 {
                initial_text[j + 1] = Some("l");
            } else {
                if n == 5 && ["k", "t", "p", "m", "ng"].contains(&sound) {
                    initials[j + 1] = 2;
                    n = 2;
                }
                if n == 2 || n == 6 {
                    finals[j] = match sound {
                        "k" => 21,
                        "t" => 4,
                        "p" => 16,
                        _ => finals[j],
                    };
                }
            }
        }
        for j in 0..initials.len() {
            out.push_str(initial_text[j].unwrap_or(I[initials[j]]));
            out.push_str(V[vowels[j]]);
            out.push_str(F[finals[j]]);
        }
        index = end;
    }
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mandarin_tones_upgrade_plain_cache_without_changing_timing() {
        let mut lines = vec![Line {
            at: 7.5,
            text: "你好世界".into(),
            roman: "ni hao shi jie".into(),
            ..Default::default()
        }];
        complete(&mut lines, || true);
        assert_eq!(lines[0].roman, "nǐ hǎo shì jiè");
        assert_eq!(lines[0].at, 7.5);
        let before = lines[0].roman.clone();
        complete(&mut lines, || true);
        assert_eq!(lines[0].roman, before);
    }
    #[test]
    fn korean_sound_rules() {
        assert_eq!(korean("한국말"), "hangungmal");
        assert_eq!(korean("안녕"), "annyeong");
    }
    #[test]
    fn japanese_kana() {
        assert_eq!(kana("キョウ"), "kyou");
        assert_eq!(kana("がっこう"), "gakkou");
    }
    #[test]
    fn japanese_native_reading() {
        crate::platform::initialize();
        let reading = japanese_reading("夜に駆ける");
        assert!(
            !reading.contains('夜') && !reading.contains('駆'),
            "Windows returned no kanji reading: {reading}"
        );
    }
}
