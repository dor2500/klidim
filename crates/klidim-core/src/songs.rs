use crate::music::{make_song, Note, Song};

fn parse_pitch(s: &str) -> u8 {
    let bytes = s.as_bytes();
    let base = match bytes[0] {
        b'C' => 0,
        b'D' => 2,
        b'E' => 4,
        b'F' => 5,
        b'G' => 7,
        b'A' => 9,
        b'B' => 11,
        _ => 0,
    };
    let mut idx = 1;
    let mut acc = 0i32;
    if idx < bytes.len() {
        if bytes[idx] == b'#' {
            acc = 1;
            idx += 1;
        } else if bytes[idx] == b'b' {
            acc = -1;
            idx += 1;
        }
    }
    let oct: i32 = s[idx..].parse().unwrap_or(4);
    ((oct + 1) * 12 + base + acc).clamp(21, 108) as u8
}

pub fn seq(text: &str, beat: f64, track: usize, start: f64, vel: f32) -> Vec<Note> {
    let mut out = Vec::new();
    let mut t = start;
    for tok in text.split_whitespace() {
        let mut parts = tok.split(':');
        let pitch = parts.next().unwrap_or("-");
        let len: f64 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(1.0);
        let d = len * beat;
        if pitch != "-" {
            for p in pitch.split('+') {
                out.push(Note {
                    midi: parse_pitch(p),
                    time: t,
                    duration: d * 0.95,
                    velocity: vel,
                    track,
                });
            }
        }
        t += d;
    }
    out
}

pub fn ode_to_joy() -> Song {
    let b = 0.45;
    let mut notes = seq(
        "E4 E4 F4 G4 G4 F4 E4 D4 C4 C4 D4 E4 E4:1.5 D4:0.5 D4:2 \
         E4 E4 F4 G4 G4 F4 E4 D4 C4 C4 D4 E4 D4:1.5 C4:0.5 C4:2 \
         D4 D4 E4 C4 D4 E4:0.5 F4:0.5 E4 C4 D4 E4:0.5 F4:0.5 E4 D4 C4 D4 G3:2 \
         E4 E4 F4 G4 G4 F4 E4 D4 C4 C4 D4 E4 D4:1.5 C4:0.5 C4:2",
        b,
        0,
        0.0,
        0.8,
    );
    notes.extend(seq(
        "C3+G3:4 G2+G3:4 C3+G3:4 G2+F3:4 \
         C3+G3:4 G2+G3:4 C3+G3:4 G2+F3:2 C3+E3:2 \
         G2+G3:4 C3+G3:4 G2+G3:4 G2+F3:4 \
         C3+G3:4 G2+G3:4 C3+G3:4 G2+F3:2 C3+E3:2",
        b,
        1,
        0.0,
        0.55,
    ));
    make_song("אודה לשמחה – בטהובן", notes, None)
}

pub fn twinkle() -> Song {
    let b = 0.5;
    let mut notes = seq(
        "C4 C4 G4 G4 A4 A4 G4:2 F4 F4 E4 E4 D4 D4 C4:2 \
         G4 G4 F4 F4 E4 E4 D4:2 G4 G4 F4 F4 E4 E4 D4:2 \
         C4 C4 G4 G4 A4 A4 G4:2 F4 F4 E4 E4 D4 D4 C4:2",
        b,
        0,
        0.0,
        0.78,
    );
    notes.extend(seq(
        "C3:2 E3:2 F3:2 E3:2 D3:2 C3:2 G2:2 C3:2 \
         E3:2 D3:2 C3:2 G2:2 E3:2 D3:2 C3:2 G2:2 \
         C3:2 E3:2 F3:2 E3:2 D3:2 C3:2 G2:2 C3:2",
        b,
        1,
        0.0,
        0.5,
    ));
    make_song("כוכב קטן", notes, None)
}

pub fn fur_elise() -> Song {
    let s = 0.16;
    let a = "E5 D#5 E5 D#5 E5 B4 D5 C5";
    let rh_str = format!(
        "{a} A4:2 - C4 E4 A4 B4:2 - E4 G#4 B4 C5:2 - E4 \
         {a} A4:2 - C4 E4 A4 B4:2 - E4 C5 B4 A4:4 \
         {a} A4:2 - C4 E4 A4 B4:2 - E4 G#4 B4 C5:2 - E4 \
         {a} A4:2 - C4 E4 A4 B4:2 - E4 C5 B4 A4:6"
    );
    let mut notes = seq(&rh_str, s, 0, 0.0, 0.72);
    let bar = 6.0 * s;
    let start = 2.0 * s;
    let lh_bars = ["-", "A", "E", "A", "-", "A", "E", "A", "-", "A", "E", "A", "-", "A", "E", "A"];
    for (i, &c) in lh_bars.iter().enumerate() {
        if c == "-" {
            continue;
        }
        let pat = if c == "A" { "A2 E3 A3" } else { "E2 E3 G#3" };
        notes.extend(seq(pat, s, 1, start + i as f64 * bar, 0.5));
    }
    make_song("לאליזה – בטהובן", notes, None)
}

pub fn yonatan() -> Song {
    let b = 0.44;
    let mut notes = seq(
        "G4 E4 E4:2 F4 D4 D4:2 C4 D4 E4 F4 G4 G4 G4:2 \
         G4 E4 E4:2 F4 D4 D4:2 C4 E4 G4 G4 C4:4 \
         D4 D4 D4 D4 D4 E4 F4:2 E4 E4 E4 E4 E4 F4 G4:2 \
         G4 E4 E4:2 F4 D4 D4:2 C4 E4 G4 G4 C4:4",
        b,
        0,
        0.0,
        0.78,
    );
    notes.extend(seq(
        "C3+G3:4 G2+F3:4 C3+G3:4 G2+F3:2 C3+E3:2 \
         C3+G3:4 G2+F3:4 C3+G3:4 C3+E3:4 \
         G2+F3:4 G2+F3:4 C3+E3:4 C3+G3:4 \
         C3+G3:4 G2+F3:4 C3+G3:4 C3+E3:4",
        b,
        1,
        0.0,
        0.5,
    ));
    make_song("יונתן הקטן", notes, None)
}

pub fn hatikvah() -> Song {
    let b = 0.48;
    let mut notes = seq(
        "A4 B4 C5 D5 E5:1.5 E5:0.5 E5:2 \
         F5 E5 F5 A5 E5:4 \
         D5:1.5 D5:0.5 D5:1 C5:1 B4 A4 B4 C5 \
         A4:1.5 A4:0.5 B4:1 C5:1 E4:4 \
         A5:2 A5:2 G5 F5 E5:2 \
         F5:1.5 G5:0.5 A5:1 G5:1 F5:2 E5:2 \
         D5:1.5 D5:0.5 D5:1 C5:1 B4 A4 B4 C5 \
         A4:1.5 A4:0.5 B4:1 G#4:1 A4:4",
        b,
        0,
        0.0,
        0.78,
    );
    notes.extend(seq(
        "A2+E3:4 A2+E3:4 \
         D3+A3:4 A2+E3:4 \
         D3+F3:4 E3+G#3:4 \
         A2+E3:4 E2+E3:4 \
         A2+E3:4 C3+G3:4 \
         D3+A3:4 A2+E3:4 \
         D3+F3:4 E3+G#3:4 \
         A2+E3:2 E2+E3:2 A2+E3:4",
        b,
        1,
        0.0,
        0.48,
    ));
    make_song("התקווה", notes, None)
}

pub fn minuet_in_g() -> Song {
    let b = 0.42;
    let mut notes = seq(
        "D5 G4 A4 B4 C5 D5 G4:2 G4:2 \
         E5 C5 D5 E5 F#5 G5 G4:2 G4:2 \
         C5 D5 C5 B4 A4 B4 C5 B4 A4 G4 F#4 G4 A4 B4 G4:2 A4:4 \
         D5 G4 A4 B4 C5 D5 G4:2 G4:2 \
         E5 C5 D5 E5 F#5 G5 G4:2 G4:2 \
         C5 D5 C5 B4 A4 B4 C5 B4 A4 G4 A4 B4 A4:1.5 G4:0.5 G4:4",
        b,
        0,
        0.0,
        0.76,
    );
    notes.extend(seq(
        "G3+B3:4 A3+D4:2 B3:4 \
         C4:4 B3:2 G3:4 \
         A3:2 F#3:2 G3:4 D3:6 \
         G3+B3:4 A3+D4:2 B3:4 \
         C4:4 B3:2 G3:4 \
         A3:2 F#3:2 G3:2 D3:4 G2+G3:4",
        b,
        1,
        0.0,
        0.48,
    ));
    make_song("מינואט בסול – באך", notes, None)
}

pub fn canon_in_d() -> Song {
    let b = 0.44;
    let mut notes = seq(
        "F#5:2 E5:2 D5:2 C#5:2 B4:2 A4:2 B4:2 C#5:2 \
         D5:2 C#5:2 B4:2 A4:2 G4:2 F#4:2 G4:2 E4:2 \
         D4 F#4 A4 G4 F#4 D4 F#4 E4 D4 B3 D4 A4 G4 B4 A4 G4 \
         F#4 D4 E4 C#5 D5 F#5 A5 A4 B4 G4 A4 F#4 D4 D5 D5:1.5 C#5:0.5 D5:4",
        b,
        0,
        0.0,
        0.78,
    );
    notes.extend(seq(
        "D3+A3:2 A2+E3:2 B2+F#3:2 F#2+C#3:2 G2+D3:2 D2+A2:2 G2+D3:2 A2+E3:2 \
         D3+A3:2 A2+E3:2 B2+F#3:2 F#2+C#3:2 G2+D3:2 D2+A2:2 G2+D3:2 A2+E3:2 \
         D3+A3:2 A2+E3:2 B2+F#3:2 F#2+C#3:2 G2+D3:2 D2+A2:2 G2+D3:2 A2+E3:2 \
         D3+A3:2 A2+E3:2 B2+F#3:2 F#2+C#3:2 G2+D3:2 D2+A2:2 A2+E3:2 D3+F#3+A3:4",
        b,
        1,
        0.0,
        0.48,
    ));
    make_song("קנון ברה – פכלבל", notes, None)
}

pub fn hava_nagila() -> Song {
    let b = 0.42;
    let mut notes = seq(
        "E4:2 E4:1 G#4:1 F4:0.5 E4:0.5 G#4:2 \
         G#4:2 G#4:1 B4:1 A4:0.5 G#4:0.5 F4:2 \
         F4:2 F4:1 A4:1 G#4:0.5 F4:0.5 E4:2 \
         G#4:0.5 F4:0.5 E4:0.5 F4:0.5 E4:4 \
         G#4:1 G#4:1 F4:1 G#4:1 A4:1 A4:1 G#4:1 A4:1 \
         B4:1 B4:1 A4:1 G#4:1 F4:1 G#4:1 E4:2 \
         E5:2 D5:1 C5:1 B4:1 A4:1 G#4:2 \
         G#4:0.5 F4:0.5 E4:0.5 F4:0.5 E4:4",
        b,
        0,
        0.0,
        0.8,
    );
    notes.extend(seq(
        "E3+G#3:2 E3+B3:2 E3+G#3:2 E3+B3:2 \
         E3+G#3:2 E3+B3:2 F3+A3:2 F3+C4:2 \
         F3+A3:2 F3+C4:2 E3+G#3:2 E3+B3:2 \
         E3+G#3:2 F3+A3:2 E3+G#3:4 \
         E3+G#3:2 F3+A3:2 A2+E3:2 F3+A3:2 \
         E3+G#3:2 F3+A3:2 F3+A3:2 E3+G#3:2 \
         A2+E3:2 F3+A3:2 E3+G#3:2 E3+B3:2 \
         E3+G#3:2 F3+A3:2 E2+E3:4",
        b,
        1,
        0.0,
        0.5,
    ));
    make_song("הבה נגילה", notes, None)
}

pub fn swan_lake() -> Song {
    let b = 0.46;
    let mut notes = seq(
        "E5:4 B4:1 C5:1 D5:1 E5:1 C5:2 B4:2 A4:4 \
         E5:4 B4:1 C5:1 D5:1 E5:1 C5:2 B4:2 A4:4",
        b,
        0,
        0.0,
        0.78,
    );
    notes.extend(seq(
        "A2+E3+A3:4 G2+D3+G3:4 F2+C3+F3:4 E2+B2+E3:4 \
         A2+E3+A3:4 G2+D3+G3:4 F2+C3+F3:4 A2+E3+A3:4",
        b,
        1,
        0.0,
        0.48,
    ));
    make_song("אגם הברבורים – צ׳ייקובסקי", notes, None)
}

pub fn jazz_blues() -> Song {
    let b = 0.42;
    let mut notes = seq(
        "C5:1.5 Eb5:0.5 F5:1 F#5:0.5 G5:1.5 Bb4:1 C5:1.5 \
         Eb5:1 F5:1 F#5:1 G5:1 Bb5:1.5 G5:0.5 F5:1 Eb5:1 C5:2",
        b,
        0,
        0.0,
        0.8,
    );
    notes.extend(seq(
        "C3+E3+Bb3:4 F3+A3+Eb4:4 C3+E3+Bb3:4 G3+B3+F4:4",
        b,
        1,
        0.0,
        0.52,
    ));
    make_song("ג׳אז בלוז בדו", notes, None)
}

pub struct BuiltinSong {
    pub id: &'static str,
    pub title: &'static str,
    pub make: fn() -> Song,
}

pub const BUILTIN_SONGS: &[BuiltinSong] = &[
    BuiltinSong { id: "yonatan", title: "יונתן הקטן", make: yonatan },
    BuiltinSong { id: "twinkle", title: "כוכב קטן", make: twinkle },
    BuiltinSong { id: "hatikvah", title: "התקווה", make: hatikvah },
    BuiltinSong { id: "ode", title: "אודה לשמחה – בטהובן", make: ode_to_joy },
    BuiltinSong { id: "minuet", title: "מינואט בסול – באך", make: minuet_in_g },
    BuiltinSong { id: "elise", title: "לאליזה – בטהובן", make: fur_elise },
    BuiltinSong { id: "canon", title: "קנון ברה – פכלבל", make: canon_in_d },
    BuiltinSong { id: "hava", title: "הבה נגילה", make: hava_nagila },
    BuiltinSong { id: "swan", title: "אגם הברבורים – צ׳ייקובסקי", make: swan_lake },
    BuiltinSong { id: "blues", title: "ג׳אז בלוז בדו", make: jazz_blues },
];
