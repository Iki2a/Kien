//! Word animation in song time. Seeking and pausing do not require a second clock.
use crate::lyrics::{Line, Word};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose<'a> {
    pub text: &'a str,
    pub x: f32,
    pub y: f32,
    pub em: f32,
    pub lean: f32,
    pub angle: f32,
    pub opacity: f32,
    pub panel: f32,
    pub icon: Option<Icon>,
    pub after: bool,
}

pub(crate) fn spring(age: f64) -> f32 {
    if age <= 0. {
        return 0.;
    }
    if age >= 0.33 {
        return 1.;
    }
    let t = age as f32;
    let (s, c) = (20.97 * t).sin_cos();
    1. - (-23.775 * t).exp() * (c + 1.134 * s)
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Icon {
    Brain,
    Music,
    Sun,
    Moon,
    Star,
    Cloud,
    Drop,
    Fire,
    Bolt,
    Bulb,
    Heart,
    Broken,
    Smile,
    Eye,
    Clock,
    Home,
    Earth,
    Car,
    Plane,
    Walk,
    Phone,
    Mail,
    Camera,
    Person,
    People,
    Lock,
    Key,
    Bell,
    Coffee,
    Book,
    Up,
    Down,
    Left,
    Right,
    Crown,
    Diamond,
    Flower,
    Leaf,
    Tree,
    Mountain,
    Wave,
    Butterfly,
    Bird,
    Snow,
    Umbrella,
    Wind,
    Lips,
    Hand,
    Sad,
    Laugh,
    Ghost,
    Skull,
    Infinity,
    Ring,
    Gift,
    Headphones,
    Mic,
    City,
    Rocket,
    Bed,
}

pub(crate) fn symbol(text: &str) -> Option<Icon> {
    use Icon::*;
    let key = text.trim_matches(|c: char| !c.is_alphanumeric());
    let mut folded = [0u8; 48];
    let bytes = folded.get_mut(..key.len())?;
    bytes.copy_from_slice(key.as_bytes());
    bytes.make_ascii_lowercase();
    Some(match std::str::from_utf8(bytes).ok()? {
        "brain" | "brains" | "mind" | "minds" | "otak" | "pikiran" | "thoughts" | "thought"
        | "thinking" | "think" | "memory" | "memories" | "remember" | "forget" | "forgot"
        | "forgotten" | "reason" | "soul" | "kenangan" | "ingat" | "mengingat" | "lupa"
        | "berpikir" | "jiwa" => Brain,
        "music" | "song" | "songs" | "sing" | "melody" | "dance" | "lagu" | "musik" | "nada"
        | "menari" | "rhythm" | "beat" | "beats" | "bass" | "tune" | "dancing" | "dancer"
        | "danced" | "lagu-lagu" | "irama" | "bernyanyi" => Music,
        "sun" | "sunrise" | "morning" | "summer" | "pagi" | "matahari" | "mentari" | "sunny"
        | "sunshine" | "sunlight" | "day" | "days" | "daylight" | "dawn" | "sunset"
        | "afternoon" | "today" | "hari" | "siang" | "senja" | "fajar" => Sun,
        "night" | "tonight" | "moon" | "dream" | "bulan" | "mimpi" | "midnight" | "nights"
        | "darkness" | "dark" | "evening" | "dreams" | "dreaming" | "dreamer" | "nightmare"
        | "shadow" | "shadows" | "malam" | "gelap" | "bayangan" | "bermimpi" => Moon,
        "star" | "stars" | "starlight" | "bintang" | "shining" | "shine" | "shines" | "shiny"
        | "sparkle" | "sparkling" | "bright" | "bintangku" | "bersinar" | "kilau" => Star,
        "cloud" | "clouds" | "sky" | "heaven" | "awan" | "langit" | "heavens" | "skies"
        | "paradise" | "surga" => Cloud,
        "cry" | "water" | "air" | "tear" | "crying" | "cried" | "weep" | "weeping" | "drop"
        | "drops" | "blood" | "tears" | "air-mata" | "menangis" | "darah" => Drop,
        "fire" | "flame" | "burn" | "api" | "fires" | "flames" | "burning" | "burned" | "burnt"
        | "hot" | "heat" | "warm" | "warmth" | "smoke" | "ashes" | "kebakaran" | "panas"
        | "hangat" | "terbakar" => Fire,
        "lightning" | "thunder" | "kilat" | "petir" | "electric" | "electricity" | "energy"
        | "power" | "flash" | "spark" | "sparks" | "listrik" | "energi" => Bolt,
        "lights" | "light" | "lamp" | "idea" | "cahaya" | "terang" | "glow" | "glowing" | "lit"
        | "lampu" | "sinar" => Bulb,
        "love" | "heart" | "hati" | "sayang" | "kasih" | "loves" | "loving" | "loved" | "lover"
        | "lovers" | "darling" | "sweetheart" | "dear" | "babe" | "baby" | "honey" | "romance"
        | "romantic" | "beloved" | "cinta" | "mencintai" | "kucinta" | "cintaku" | "hatiku"
        | "hatimu" | "kasihku" | "sayangku" | "mencintaimu" => Heart,
        "broken" | "heartbreak" | "patah" | "heartbroken" | "heartbreaks" | "break"
        | "breaking" | "broke" | "shattered" | "hancur" | "terluka" => Broken,
        "smile" | "happy" | "senyum" | "bahagia" | "smiles" | "smiling" | "happiness"
        | "happier" | "senyuman" | "tersenyum" => Smile,
        "eye" | "eyes" | "mata" | "see" | "seeing" | "saw" | "seen" | "look" | "looking"
        | "watch" | "watching" | "stare" | "blind" | "sight" | "vision" | "matamu" | "mataku"
        | "lihat" | "melihat" | "pandang" => Eye,
        "time" | "clock" | "waktu" | "jam" | "times" | "hours" | "hour" | "second" | "seconds"
        | "minute" | "minutes" | "yesterday" | "tomorrow" | "past" | "future" | "late"
        | "later" | "forevermore" | "detik" | "menit" | "kemarin" | "besok" | "nanti" => Clock,
        "home" | "house" | "rumah" | "homes" | "hometown" | "apartment" | "room" | "rumahku"
        | "kamar" => Home,
        "world" | "bumi" | "planet" | "worlds" | "earth" | "dunia" | "duniaku" => Earth,
        "car" | "drive" | "mobil" | "cars" | "driving" | "ride" | "riding" | "highway" | "road"
        | "roads" | "mengemudi" => Car,
        "plane" | "pesawat" | "airplane" | "flight" | "airport" | "penerbangan" => Plane,
        "walk" | "walking" | "jalan" | "berjalan" | "walked" | "running" | "run" | "runaway"
        | "steps" | "step" | "feet" | "langkah" | "lari" | "berlari" => Walk,
        "phone" | "call" | "telepon" | "calling" | "called" | "calls" | "telephone"
        | "cellphone" | "ponsel" | "menelpon" => Phone,
        "mail" | "letter" | "surat" | "letters" | "message" | "messages" | "text" | "texts"
        | "pesan" => Mail,
        "camera" | "photo" | "foto" | "pictures" | "picture" | "photos" | "photograph"
        | "photographs" | "gambar" => Camera,
        "person" | "someone" | "seseorang" | "boy" | "girl" | "man" | "woman" | "somebody"
        | "stranger" | "boyfriend" | "girlfriend" | "gadis" | "lelaki" | "pria" | "wanita" => {
            Person
        }
        "people" | "friends" | "teman" | "friend" | "family" | "together" | "everybody"
        | "everyone" | "crowd" | "sahabat" | "keluarga" | "bersama" => People,
        "lock" | "locked" | "terkunci" | "secret" | "secrets" | "hidden" | "rahasia" => Lock,
        "key" | "kunci" | "keys" | "unlock" | "open" | "membuka" => Key,
        "bell" | "lonceng" | "bells" | "alarm" | "ringing" => Bell,
        "coffee" | "tea" | "drink" | "drinks" | "drinking" | "wine" | "kopi" | "teh" | "minum" => {
            Coffee
        }
        "book" | "buku" | "stories" | "story" | "words" | "word" | "read" | "reading" | "page"
        | "pages" | "write" | "writing" | "kata" | "cerita" | "membaca" | "menulis" => Book,
        "up" | "atas" | "above" | "higher" | "high" | "rise" | "rising" | "naik" | "tinggi" => Up,
        "down" | "bawah" | "below" | "fall" | "falling" | "fell" | "low" | "jatuh" | "turun" => {
            Down
        }
        "left" | "kiri" => Left,
        "right" | "kanan" => Right,
        "king" | "queen" | "prince" | "princess" | "crown" | "royal" | "throne" | "raja"
        | "ratu" | "mahkota" | "putri" | "pangeran" => Crown,
        "diamond" | "diamonds" | "jewel" | "jewels" | "crystal" | "gold" | "golden"
        | "precious" | "permata" | "berlian" | "emas" => Diamond,
        "flower" | "flowers" | "rose" | "roses" | "bloom" | "blooming" | "blossom" | "petals"
        | "garden" | "bunga" | "mawar" | "mekar" | "taman" => Flower,
        "leaf" | "leaves" | "grass" | "green" | "nature" | "daun" | "rumput" | "hijau" => Leaf,
        "tree" | "trees" | "forest" | "woods" | "pohon" | "hutan" => Tree,
        "mountain" | "mountains" | "hills" | "hill" | "peak" | "climb" | "gunung" | "bukit"
        | "mendaki" => Mountain,
        "waves" | "wave" | "ocean" | "oceans" | "sea" | "seas" | "tide" | "shore" | "beach"
        | "river" | "flow" | "flowing" | "laut" | "ombak" | "pantai" | "sungai" | "mengalir" => {
            Wave
        }
        "butterfly" | "butterflies" | "kupu-kupu" => Butterfly,
        "bird" | "birds" | "wings" | "wing" | "dove" | "freedom" | "free" | "soar" | "fly"
        | "flying" | "burung" | "sayap" | "merpati" | "bebas" | "terbang" => Bird,
        "snow" | "snowfall" | "winter" | "cold" | "frozen" | "ice" | "icy" | "freeze" | "salju"
        | "beku" | "dingin" | "es" => Snow,
        "rain" | "rains" | "rainy" | "raining" | "storm" | "storms" | "umbrella" | "hujan"
        | "badai" | "payung" => Umbrella,
        "wind" | "winds" | "breeze" | "breath" | "breathe" | "breathing" | "windy" | "angin"
        | "napas" | "nafas" | "bernapas" | "bernafas" => Wind,
        "kiss" | "kisses" | "kissed" | "kissing" | "lips" | "lip" | "mouth" | "cium" | "ciuman"
        | "bibir" | "mulut" => Lips,
        "hand" | "hands" | "touch" | "touching" | "hold" | "holding" | "fingers" | "reach"
        | "palm" | "tangan" | "jemari" | "genggam" | "sentuh" | "peluk" => Hand,
        "sad" | "sadness" | "lonely" | "alone" | "hurt" | "pain" | "sorrow" | "sorry"
        | "unhappy" | "hurting" | "miss" | "missing" | "lost" | "sedih" | "sendiri" | "sepi"
        | "sakit" | "rindu" | "luka" | "kehilangan" => Sad,
        "laugh" | "laughing" | "laughter" | "fun" | "joy" | "joyful" | "tertawa" | "tawa" => Laugh,
        "ghost" | "ghosts" | "haunted" | "haunting" | "invisible" | "disappear" | "hantu"
        | "menghilang" => Ghost,
        "death" | "dead" | "die" | "dies" | "dying" | "died" | "killer" | "kill" | "poison"
        | "mati" | "kematian" | "racun" => Skull,
        "forever" | "always" | "eternity" | "eternal" | "infinite" | "infinity" | "endless"
        | "timeless" | "selamanya" | "selalu" | "abadi" => Infinity,
        "ring" | "rings" | "marry" | "married" | "wedding" | "bride" | "groom" | "cincin"
        | "menikah" | "nikah" | "pengantin" => Ring,
        "gift" | "birthday" | "present" | "party" | "celebrate" | "celebration" | "hadiah"
        | "pesta" => Gift,
        "headphones" | "headphone" | "listen" | "listening" | "hear" | "sound" | "sounds"
        | "radio" | "audio" | "dengar" | "mendengar" | "suara" => Headphones,
        "mic" | "microphone" | "singer" | "singing" | "sings" | "sang" | "voice" | "voices"
        | "scream" | "screaming" | "shout" | "whisper" | "nyanyi" | "menyanyi" | "penyanyi"
        | "teriak" | "bisik" => Mic,
        "city" | "cities" | "town" | "skyline" | "building" | "buildings" | "streets"
        | "street" | "kota" | "gedung" | "jalanan" => City,
        "rocket" | "space" | "galaxy" | "universe" | "cosmic" | "galaxies" | "spaceship"
        | "roket" | "angkasa" | "semesta" | "galaksi" => Rocket,
        "bed" | "sleeping" | "asleep" | "sleep" | "pillow" | "rest" | "tired" | "awake"
        | "wake" | "waking" | "blanket" | "tidur" | "bantal" | "lelah" | "terbangun" | "bangun" => {
            Bed
        }
        _ => return None,
    })
}

pub(crate) fn pose(word: &Word, place: f32, lens: bool, fade: f32) -> Option<Pose<'_>> {
    if !(-2.0..2.0).contains(&place) || fade <= 0. {
        return None;
    }
    // Interpolate baseline, scale and brightness independently at each seat.
    let k = ((place + 2.).floor() as usize).min(3);
    let t = place + 2. - k as f32;
    let sample = |v: [f32; 5]| v[k] + (v[k + 1] - v[k]) * t;
    let (baseline, scale, alpha) = if lens {
        (
            sample([-0.28, -0.161, 0.087, 0.221, 0.291]),
            sample([0.45, 0.508, 1., 0.388, 0.388]),
            sample([-0.5, 0.56, 1., 1., -0.3]),
        )
    } else {
        (
            sample([-0.296, -0.177, 0.093, 0.238, 0.308]),
            sample([0.29, 0.332, 1., 0.332, 0.332]),
            sample([-0.5, 0.64, 1., 1., -0.3]),
        )
    };
    if alpha <= 0. {
        return None;
    }
    let original = word.text.trim();
    let bare = original.trim_matches(
        &[
            ',', '.', ';', ':', '"', '(', ')', '[', ']', '\u{201c}', '\u{201d}',
        ][..],
    );
    let text = if bare.is_empty() { original } else { bare };
    let seed = text.bytes().fold((word.at * 1000.) as u32, |a, b| {
        a.wrapping_mul(16777619) ^ u32::from(b)
    });
    let hash = seed.wrapping_mul(0x9e3779b9);
    let drift = (hash & 65535) as f32 / 32767.5 - 1.;
    let tilt = (hash >> 16) as f32 / 32767.5 - 1.;
    let em = scale * if lens { 0.229 } else { 0.26 };
    Some(Pose {
        text,
        x: drift * 0.1575 * (0.65 + 0.35 * place.abs().min(1.)),
        y: baseline - 0.36 * em,
        em,
        lean: 0.2 * place.clamp(0., 1.),
        angle: tilt * 0.01571,
        opacity: alpha * fade,
        panel: if lens {
            smooth(1. - 2. * place.abs())
        } else {
            0.
        },
        icon: symbol(text),
        after: hash & 1 == 1,
    })
}

// Project the panel through a 16:10 radial lens. Solve the inverse
// magnification for the distance from the optical center.
pub fn bend(x: f32, y: f32) -> (f32, f32) {
    let r = 0.55 * ((x / 0.8).powi(2) + (y * 2.).powi(2));
    let mut s = 1.;
    for _ in 0..4 {
        s -= (s + r * s * s * s - 1.) / (1. + 3. * r * s * s);
    }
    (x * s, y * s)
}

pub fn frame<'a>(
    lines: &'a [Line],
    roman: bool,
    pos: f64,
    lens: bool,
    mut draw: impl FnMut(Pose<'a>),
) {
    // Center the Lens glide on each timestamp. Its zero end velocity
    // keeps text still between cues without a bounce or trailing copies.
    let now = pos + if lens { 0.13 } else { 0.045 };
    let slide = |age: f64| {
        if lens {
            smooth((age / 0.26) as f32)
        } else {
            spring(age)
        }
    };
    let words = |i: usize| lines[i].display(roman).1;
    let start = |i: usize| words(i).first().map_or(lines[i].at, |w| w.at);
    let end = |i: usize| words(i).last().map_or(lines[i].at, |w| w.at);
    let n = lines.partition_point(|l| l.at <= now);
    // Join nearby lines so the next word glides up even at a line break.
    let mut lo = n.saturating_sub(4);
    let stop = (n + 3).min(lines.len());
    while lo < stop {
        let mut hi = lo + 1;
        while hi < stop && start(hi) - end(hi - 1) <= 1.4 {
            hi += 1;
        }
        let begin = start(lo);
        let next = if hi < lines.len() {
            start(hi)
        } else {
            f64::INFINITY
        };
        let finish = end(hi - 1);
        let clear = if next - finish > 1. {
            finish + 0.4
        } else {
            next
        };
        let age = now - begin;
        let previous = if lo == 0 {
            f64::NEG_INFINITY
        } else {
            words(lo - 1)
                .iter()
                .rev()
                .find(|w| !w.text.trim().is_empty())
                .map_or(lines[lo - 1].at, |w| w.at)
        };
        let cues = || {
            (lo..hi)
                .flat_map(words)
                .filter(|w| !w.text.trim().is_empty())
        };
        let mut emit = |word: &'a Word, p, f| {
            if let Some(v) = pose(word, p, lens, f) {
                draw(v)
            }
        };
        if age < 0. {
            let preview = now - (begin - 1.2).max(previous);
            if preview >= 0. {
                if let Some(w) = cues().next() {
                    emit(w, 2. - slide(preview), 1.);
                }
            }
        } else if now < clear + 0.25 && now < next + 0.14 {
            let fade = (1. - ((now.min(next) - clear) / 0.25).clamp(0., 1.))
                * (1. - ((now - next) / 0.14).clamp(0., 1.));
            let moved: f32 = cues()
                .skip(1)
                .take_while(|w| w.at <= now.min(next))
                .map(|w| slide(now.min(next) - w.at))
                .sum();
            for (i, w) in cues().enumerate() {
                if i as f32 > moved + 2. {
                    break;
                }
                let place = i as f32 - moved + 1. - slide(age);
                if now < next || place < 1. {
                    emit(w, place, fade as f32);
                }
            }
        }
        lo = hi;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn filled_icons_match_lyrics_without_partial_matches() {
        use Icon::*;
        for (word, icon) in [
            ("ROSES!", Flower),
            ("‘forever’", Infinity),
            ("Kupu-kupu", Butterfly),
            ("PANTAI", Wave),
            ("breathe", Wind),
            ("Kisses", Lips),
            ("kenangan", Brain),
        ] {
            assert_eq!(symbol(word), Some(icon));
        }
        for word in ["", "!!!", "preview", "fallacy", "breakfast", "heartily"] {
            assert_eq!(symbol(word), None);
        }
    }

    #[test]
    fn brain_icon_matches_whole_words_in_both_styles() {
        for lens in [false, true] {
            for text in ["brain", "MIND!", "minds", "Brains", "otak", "pikiran…"] {
                let word = Word {
                    at: 0.,
                    text: text.into(),
                };
                assert_eq!(pose(&word, 0., lens, 1.).unwrap().icon, Some(Icon::Brain));
            }
        }
        assert_eq!(symbol("reminder"), None);
    }
    #[test]
    fn lens_bends_edges_and_spring_settles() {
        assert_eq!(bend(0., 0.), (0., 0.));
        let (x, y) = bend(0.6, -0.3);
        assert!(x < 0.6 && y > -0.3 && (x + 2. * y).abs() < 0.001);
        assert!(spring(0.15) > 1.);
        assert_eq!(spring(0.33), 1.);
    }
    #[test]
    fn lens_glides_through_line_boundaries() {
        let mut lines = crate::lyrics::lrc("[00:02.00]one two\n[00:04.00]three four");
        crate::lyrics::prepare_words(&mut lines, 6.);
        let mut previous = 1.;
        for step in -15..=15 {
            let mut current = None;
            let mut panels = 0;
            frame(&lines, false, 4. + step as f64 * 0.01, true, |p| {
                if p.panel > 0. {
                    panels += 1;
                }
                if p.text == "three" {
                    current = Some(p);
                }
            });
            assert!(panels <= 1);
            let p = current.unwrap();
            assert!(p.y <= previous + 0.0001);
            if step > -15 {
                assert!(previous - p.y < 0.014);
            }
            if step == 0 {
                assert!(p.panel < 0.001);
            }
            previous = p.y;
        }
    }

    #[test]
    fn line_change_and_preview() {
        let mut lines = crate::lyrics::lrc("[00:02.00]one two\n[00:04.00]three four");
        crate::lyrics::prepare_words(&mut lines, 6.);
        let view = |time, lens| {
            let mut result = Vec::new();
            frame(&lines, false, time, lens, |p| {
                result.push((p.text.to_owned(), p.panel))
            });
            result
        };
        assert!(view(0., true).is_empty());
        assert_eq!(view(1.5, true), vec![("one".into(), 0.)]);
        assert_eq!(
            view(4.5, true),
            vec![
                ("two".into(), 0.),
                ("three".into(), 1.),
                ("four".into(), 0.)
            ]
        );
        assert_eq!(
            view(4.5, false),
            vec![
                ("two".into(), 0.),
                ("three".into(), 0.),
                ("four".into(), 0.)
            ]
        );
        assert!(view(8., false).is_empty());
        assert_eq!(
            view(3.4, true),
            vec![("one".into(), 0.), ("two".into(), 1.), ("three".into(), 0.)]
        );
    }
}
