use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap, HashSet};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Note {
    pub midi: u8,
    pub time: f64,
    pub duration: f64,
    pub velocity: f32,
    pub track: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Track {
    pub name: String,
    pub count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Song {
    pub name: String,
    pub notes: Vec<Note>,
    pub duration: f64,
    pub tracks: Vec<Track>,
}

pub fn make_song(name: impl Into<String>, mut notes: Vec<Note>, track_names: Option<Vec<&str>>) -> Song {
    notes.sort_by(|a, b| a.time.partial_cmp(&b.time).unwrap_or(std::cmp::Ordering::Equal));
    let mut duration = 0.0_f64;
    let mut counts: HashMap<usize, usize> = HashMap::new();
    for n in &notes {
        duration = duration.max(n.time + n.duration);
        *counts.entry(n.track).or_insert(0) += 1;
    }
    let mut track_ids: Vec<usize> = counts.keys().copied().collect();
    track_ids.sort();
    let tracks = track_ids
        .into_iter()
        .map(|id| {
            let default_name = match id {
                0 => "יד ימין".to_string(),
                1 => "יד שמאל".to_string(),
                _ => format!("ערוץ {}", id + 1),
            };
            let tname = track_names
                .as_ref()
                .and_then(|names| names.get(id).map(|s| s.to_string()))
                .unwrap_or(default_name);
            Track {
                name: tname,
                count: counts[&id],
            }
        })
        .collect();

    Song {
        name: name.into(),
        notes,
        duration,
        tracks,
    }
}

pub const HE_NAMES: [&str; 12] = [
    "דו", "דו♯", "רה", "רה♯", "מי", "פה", "פה♯", "סול", "סול♯", "לה", "לה♯", "סי",
];

pub const EN_NAMES: [&str; 12] = [
    "C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B",
];

pub const PIANO_MIN: u8 = 21; // A0
pub const PIANO_MAX: u8 = 108; // C8

pub fn short_note_name(m: u8) -> &'static str {
    HE_NAMES[(m % 12) as usize]
}

pub fn en_note_name(m: u8) -> String {
    let oct = (m as i32 / 12) - 1;
    format!("{}{}", EN_NAMES[(m % 12) as usize], oct)
}

pub fn note_name(m: u8) -> String {
    let oct = (m as i32 / 12) - 1;
    format!("{}{}", short_note_name(m), oct)
}

pub fn is_black(m: u8) -> bool {
    matches!(m % 12, 1 | 3 | 6 | 8 | 10)
}

pub fn midi_to_freq(midi: u8) -> f32 {
    440.0 * 2.0_f32.powf((midi as f32 - 69.0) / 12.0)
}

struct ChordType {
    iv: &'static [u8],
    he: &'static str,
    sym: &'static str,
}

const CHORD_TYPES: &[ChordType] = &[
    ChordType { iv: &[0, 4, 7], he: "מז׳ור", sym: "" },
    ChordType { iv: &[0, 3, 7], he: "מינור", sym: "m" },
    ChordType { iv: &[0, 4, 7, 11], he: "מז׳ור 7", sym: "maj7" },
    ChordType { iv: &[0, 3, 7, 10], he: "מינור 7", sym: "m7" },
    ChordType { iv: &[0, 4, 7, 10], he: "7", sym: "7" },
    ChordType { iv: &[0, 5, 7], he: "Sus4", sym: "sus4" },
    ChordType { iv: &[0, 2, 7], he: "Sus2", sym: "sus2" },
    ChordType { iv: &[0, 3, 6], he: "מוקטן", sym: "dim" },
    ChordType { iv: &[0, 4, 8], he: "מוגדל", sym: "aug" },
    ChordType { iv: &[0, 3, 6, 10], he: "חצי מוקטן", sym: "m7♭5" },
    ChordType { iv: &[0, 3, 6, 9], he: "מוקטן 7", sym: "dim7" },
    ChordType { iv: &[0, 2, 4, 7], he: "Add9", sym: "add9" },
    ChordType { iv: &[0, 4, 7, 9], he: "6", sym: "6" },
    ChordType { iv: &[0, 3, 7, 9], he: "מינור 6", sym: "m6" },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScaleId {
    None,
    Major,
    Minor,
    HarmonicMinor,
    Dorian,
    Mixolydian,
    PentatonicMajor,
    PentatonicMinor,
    Blues,
    Hijaz,
    WholeTone,
}

impl ScaleId {
    pub const ALL: &'static [ScaleId] = &[
        ScaleId::None,
        ScaleId::Major,
        ScaleId::Minor,
        ScaleId::HarmonicMinor,
        ScaleId::Dorian,
        ScaleId::Mixolydian,
        ScaleId::PentatonicMajor,
        ScaleId::PentatonicMinor,
        ScaleId::Blues,
        ScaleId::Hijaz,
        ScaleId::WholeTone,
    ];

    pub fn name(self) -> &'static str {
        match self {
            ScaleId::None => "ללא סולם",
            ScaleId::Major => "מז׳ור",
            ScaleId::Minor => "מינור טבעי",
            ScaleId::HarmonicMinor => "מינור הרמוני",
            ScaleId::Dorian => "דוריאן",
            ScaleId::Mixolydian => "מיקסולידי",
            ScaleId::PentatonicMajor => "פנטטוני מז׳ור",
            ScaleId::PentatonicMinor => "פנטטוני מינור",
            ScaleId::Blues => "בלוז",
            ScaleId::Hijaz => "חיג׳אז (מזרחי)",
            ScaleId::WholeTone => "טונים שלמים",
        }
    }

    pub fn intervals(self) -> &'static [u8] {
        match self {
            ScaleId::None => &[],
            ScaleId::Major => &[0, 2, 4, 5, 7, 9, 11],
            ScaleId::Minor => &[0, 2, 3, 5, 7, 8, 10],
            ScaleId::HarmonicMinor => &[0, 2, 3, 5, 7, 8, 11],
            ScaleId::Dorian => &[0, 2, 3, 5, 7, 9, 10],
            ScaleId::Mixolydian => &[0, 2, 4, 5, 7, 9, 10],
            ScaleId::PentatonicMajor => &[0, 2, 4, 7, 9],
            ScaleId::PentatonicMinor => &[0, 3, 5, 7, 10],
            ScaleId::Blues => &[0, 3, 5, 6, 7, 10],
            ScaleId::Hijaz => &[0, 1, 4, 5, 7, 8, 10],
            ScaleId::WholeTone => &[0, 2, 4, 6, 8, 10],
        }
    }
}

pub fn scale_pitch_classes(root_pc: u8, scale_id: ScaleId) -> HashSet<u8> {
    scale_id
        .intervals()
        .iter()
        .map(|iv| (root_pc + iv) % 12)
        .collect()
}

#[derive(Debug, Clone)]
pub struct ChordPad {
    pub label: String,
    pub symbol: String,
    pub notes: Vec<u8>,
}

pub fn build_chord_pads(root_pc: u8, minor: bool) -> Vec<ChordPad> {
    let steps: [u8; 7] = if minor {
        [0, 2, 3, 5, 7, 8, 10]
    } else {
        [0, 2, 4, 5, 7, 9, 11]
    };
    let quals = if minor {
        ["m", "dim", "", "m", "m", "", ""]
    } else {
        ["", "m", "m", "", "", "m", "dim"]
    };
    let he_quals = if minor {
        ["מינור", "מוקטן", "מז׳ור", "מינור", "מינור", "מז׳ור", "מז׳ור"]
    } else {
        ["מז׳ור", "מינור", "מינור", "מז׳ור", "מז׳ור", "מינור", "מוקטן"]
    };
    let is_min = if minor {
        [true, true, false, true, true, false, false]
    } else {
        [false, true, true, false, false, true, true]
    };
    let is_dim = if minor {
        [false, true, false, false, false, false, false]
    } else {
        [false, false, false, false, false, false, true]
    };

    steps
        .iter()
        .enumerate()
        .map(|(i, st)| {
            let pc = (root_pc + st) % 12;
            let root = 48 + pc;
            let third = root + if is_min[i] || is_dim[i] { 3 } else { 4 };
            let fifth = root + if is_dim[i] { 6 } else { 7 };
            ChordPad {
                label: format!("{} {}", HE_NAMES[pc as usize], he_quals[i]),
                symbol: format!("{}{}", EN_NAMES[pc as usize], quals[i]),
                notes: vec![root, third, fifth],
            }
        })
        .collect()
}

#[derive(Debug, Clone)]
pub struct DetectedChord {
    pub label: String,
    pub symbol: String,
    pub root_pc: u8,
}

pub fn detect_chord(midis: &[u8]) -> Option<DetectedChord> {
    if midis.len() < 3 {
        return None;
    }
    let mut sorted = midis.to_vec();
    sorted.sort_unstable();
    let bass = sorted[0] % 12;
    let pcs_set: BTreeSet<u8> = sorted.iter().map(|m| m % 12).collect();
    if pcs_set.len() < 3 || pcs_set.len() > 5 {
        return None;
    }
    let pcs: Vec<u8> = pcs_set.into_iter().collect();
    let mut candidates = vec![bass];
    for &p in &pcs {
        if p != bass {
            candidates.push(p);
        }
    }

    for root in candidates {
        let mut ivs: Vec<u8> = pcs.iter().map(|&p| (p + 12 - root) % 12).collect();
        ivs.sort_unstable();
        for c in CHORD_TYPES {
            if c.iv == ivs.as_slice() {
                let inv = root != bass;
                let he = if inv {
                    format!("{} {} / {}", HE_NAMES[root as usize], c.he, HE_NAMES[bass as usize])
                } else {
                    format!("{} {}", HE_NAMES[root as usize], c.he)
                };
                let symbol = if inv {
                    format!("{}{}/{}", EN_NAMES[root as usize], c.sym, EN_NAMES[bass as usize])
                } else {
                    format!("{}{}", EN_NAMES[root as usize], c.sym)
                };
                return Some(DetectedChord {
                    label: he,
                    symbol,
                    root_pc: root,
                });
            }
        }
    }
    None
}

pub const CIRCLE_OF_FIFTHS: [(u8, &str, &str); 12] = [
    (0, "C", "דו"),
    (7, "G", "סול"),
    (2, "D", "רה"),
    (9, "A", "לה"),
    (4, "E", "מי"),
    (11, "B", "סי"),
    (6, "F♯", "פה♯"),
    (1, "D♭", "רה♭"),
    (8, "A♭", "לה♭"),
    (3, "E♭", "מי♭"),
    (10, "B♭", "סי♭"),
    (5, "F", "פה"),
];

const WHITE_STEPS: [i32; 14] = [0, 2, 4, 5, 7, 9, 11, 12, 14, 16, 17, 19, 21, 23];

pub struct KeyRow {
    pub codes: &'static [&'static str],
    pub octave: i32,
}

pub const KEY_ROWS: &[KeyRow] = &[
    KeyRow {
        codes: &["Digit1", "Digit2", "Digit3", "Digit4", "Digit5", "Digit6", "Digit7", "Digit8", "Digit9", "Digit0", "Minus", "Equal"],
        octave: 3,
    },
    KeyRow {
        codes: &["KeyQ", "KeyW", "KeyE", "KeyR", "KeyT", "KeyY", "KeyU", "KeyI", "KeyO", "KeyP", "BracketLeft", "BracketRight"],
        octave: 2,
    },
    KeyRow {
        codes: &["KeyA", "KeyS", "KeyD", "KeyF", "KeyG", "KeyH", "KeyJ", "KeyK", "KeyL", "Semicolon", "Quote"],
        octave: 1,
    },
    KeyRow {
        codes: &["KeyZ", "KeyX", "KeyC", "KeyV", "KeyB", "KeyN", "KeyM", "Comma", "Period", "Slash"],
        octave: 0,
    },
];

pub fn build_keymap(octave: i32, transpose: i32) -> HashMap<&'static str, u8> {
    let base = 36 + octave * 12 + transpose;
    let mut map = HashMap::new();
    for row in KEY_ROWS {
        for (i, &code) in row.codes.iter().enumerate() {
            let m = base + row.octave * 12 + WHITE_STEPS[i];
            if m >= PIANO_MIN as i32 && m <= PIANO_MAX as i32 {
                map.insert(code, m as u8);
            }
        }
    }
    map
}

pub fn key_note(base: u8, shift: bool) -> u8 {
    if shift && base < PIANO_MAX && is_black(base + 1) {
        base + 1
    } else {
        base
    }
}

pub fn code_label(code: &str) -> &str {
    if let Some(rest) = code.strip_prefix("Key") {
        rest
    } else if let Some(rest) = code.strip_prefix("Digit") {
        rest
    } else {
        match code {
            "Comma" => ",",
            "Period" => ".",
            "Slash" => "/",
            "Semicolon" => ";",
            "Quote" => "'",
            "BracketLeft" => "[",
            "BracketRight" => "]",
            "Equal" => "=",
            "Minus" => "-",
            _ => code,
        }
    }
}

#[derive(Debug, Clone)]
pub struct KeyRect {
    pub midi: u8,
    pub x: f32,
    pub w: f32,
    pub black: bool,
}

pub fn piano_layout(lo: u8, hi: u8) -> (Vec<KeyRect>, usize) {
    let mut keys = Vec::new();
    let mut wi = 0usize;
    for m in lo..=hi {
        if is_black(m) {
            keys.push(KeyRect {
                midi: m,
                x: wi as f32 - 0.31,
                w: 0.62,
                black: true,
            });
        } else {
            keys.push(KeyRect {
                midi: m,
                x: wi as f32,
                w: 1.0,
                black: false,
            });
            wi += 1;
        }
    }
    (keys, wi)
}

pub fn piano_range(extra: &[u8]) -> (u8, u8) {
    let mut lo = 36u8; // C2
    let mut hi = 96u8; // C7
    for &m in extra {
        if m < lo {
            lo = m;
        }
        if m > hi {
            hi = m;
        }
    }
    lo = (lo - (lo % 12)).max(PIANO_MIN);
    hi = (hi + ((12 - (hi % 12)) % 12)).min(PIANO_MAX);
    (lo, hi)
}

pub fn fmt_time(s: f64) -> String {
    let s = s.max(0.0).floor() as u64;
    let m = s / 60;
    let sec = s % 60;
    format!("{}:{:02}", m, sec)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_chord_detection() {
        let c_maj = detect_chord(&[60, 64, 67]).expect("C major");
        assert_eq!(c_maj.symbol, "C");
        let a_min = detect_chord(&[57, 60, 64]).expect("A minor");
        assert_eq!(a_min.symbol, "Am");
        let inv = detect_chord(&[64, 67, 72]).expect("C/E inversion");
        assert_eq!(inv.symbol, "C/E");
    }

    #[test]
    fn test_scale_hijaz() {
        let pcs = scale_pitch_classes(0, ScaleId::Hijaz);
        assert!(pcs.contains(&1)); // Db
        assert!(pcs.contains(&4)); // E
        assert!(!pcs.contains(&2));
    }

    #[test]
    fn test_keymap_range() {
        let km = build_keymap(0, 0);
        assert_eq!(km.get("KeyQ"), Some(&60)); // C4
        assert_eq!(km.get("KeyZ"), Some(&36)); // C2
    }
}
