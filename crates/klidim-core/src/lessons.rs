use crate::music::{make_song, Song};
use crate::songs::{fur_elise, hatikvah, minuet_in_g, ode_to_joy, seq, twinkle, yonatan};
use std::collections::HashMap;
use std::path::PathBuf;

pub struct Lesson {
    pub id: &'static str,
    pub title: &'static str,
    pub intro: &'static str,
    pub play_tracks: &'static [usize],
    pub make: fn() -> Song,
}

fn drill(name: &str, text: &str, track: usize, beat: f64) -> Song {
    let tname = if track == 0 { "יד ימין" } else { "יד שמאל" };
    make_song(name, seq(text, beat, track, 0.6, 0.78), Some(vec![tname]))
}

fn lesson_do() -> Song {
    drill("הצליל הראשון: דו", "C4 C4 C4:2 C4 C4 C4:2", 0, 0.6)
}
fn lesson_do_re_mi() -> Song {
    drill("דו, רה, מי", "C4 D4 E4:2 E4 D4 C4:2 C4 D4 E4 D4 C4:2", 0, 0.6)
}
fn lesson_scale() -> Song {
    drill(
        "הסולם המלא",
        "C4 D4 E4 F4 G4 A4 B4 C5:2 C5 B4 A4 G4 F4 E4 D4 C4:2",
        0,
        0.5,
    )
}
fn lesson_left() -> Song {
    drill(
        "יד שמאל: הבס",
        "C3 E3 G3:2 G3 E3 C3:2 C3 G3 C3:2",
        1,
        0.6,
    )
}

pub const LESSONS: &[Lesson] = &[
    Lesson {
        id: "do",
        title: "הצליל הראשון: דו",
        intro: "דו הוא הקליד הלבן שנמצא משמאל לזוג הקלידים השחורים. במקלדת המחשב זה המקש Q. כשהקליד מהבהב, לחצו עליו.",
        play_tracks: &[0],
        make: lesson_do,
    },
    Lesson {
        id: "do-re-mi",
        title: "דו, רה, מי",
        intro: "שלושה קלידים צמודים: Q הוא דו, W הוא רה, E הוא מי. כל מקש מימין עולה צליל אחד.",
        play_tracks: &[0],
        make: lesson_do_re_mi,
    },
    Lesson {
        id: "scale",
        title: "הסולם המלא",
        intro: "כל השורה העליונה היא סולם: Q W E R T Y U ואז I שחוזר לדו, אוקטבה אחת למעלה. עלו ואחר כך רדו.",
        play_tracks: &[0],
        make: lesson_scale,
    },
    Lesson {
        id: "left",
        title: "יד שמאל: הבס",
        intro: "יד שמאל מנגנת בשורה האמצעית. A הוא דו נמוך, D הוא מי ו-G הוא סול. יחד הם אקורד דו מז׳ור.",
        play_tracks: &[1],
        make: lesson_left,
    },
    Lesson {
        id: "yonatan-rh",
        title: "יונתן הקטן: יד ימין",
        intro: "שיר ילדים מוכר בסולם דו מז׳ור. יד ימין מנגנת את המנגינה, והמורה מלווה ביד שמאל.",
        play_tracks: &[0],
        make: yonatan,
    },
    Lesson {
        id: "twinkle-rh",
        title: "כוכב קטן: יד ימין",
        intro: "השיר הראשון! אתם מנגנים את המנגינה, והמורה מנגן את יד שמאל. השיר מחכה לכם בכל צליל, אז אין לחץ.",
        play_tracks: &[0],
        make: twinkle,
    },
    Lesson {
        id: "hatikvah-rh",
        title: "התקווה: סולם מינור",
        intro: "שימו לב לתחושה המינורית ולצליל סול♯ בסוף (Shift+T). נגנו בקצב שלכם.",
        play_tracks: &[0],
        make: hatikvah,
    },
    Lesson {
        id: "ode-rh",
        title: "אודה לשמחה: יד ימין",
        intro: "המנגינה המפורסמת של בטהובן. רובה קלידים צמודים, אז שימו את האצבעות על Q W E R T ולא תצטרכו לזוז.",
        play_tracks: &[0],
        make: ode_to_joy,
    },
    Lesson {
        id: "twinkle-both",
        title: "כוכב קטן: שתי ידיים",
        intro: "עכשיו שתי הידיים יחד. כשמהבהבים שני קלידים, לחצו על שניהם. אפשר בזה אחר זה, המורה יחכה.",
        play_tracks: &[0, 1],
        make: twinkle,
    },
    Lesson {
        id: "minuet-rh",
        title: "מינואט בסול: באך",
        intro: "יצירה קלאסית עם פה♯ (Shift+R). שמרו על זרימה נעימה של יד ימין.",
        play_tracks: &[0],
        make: minuet_in_g,
    },
    Lesson {
        id: "elise-rh",
        title: "לאליזה: יד ימין",
        intro: "אתגר: המנגינה מתחילה ב-3 (מי) ו-Shift+2 (רה♯, קליד שחור). נגנו לאט, המורה תמיד מחכה.",
        play_tracks: &[0],
        make: fur_elise,
    },
];

pub fn stars_for(accuracy: f32) -> u8 {
    if accuracy >= 95.0 {
        3
    } else if accuracy >= 80.0 {
        2
    } else {
        1
    }
}

fn progress_path() -> Option<PathBuf> {
    dirs::data_local_dir().map(|d| d.join("klidim").join("lessons.json"))
}

pub fn load_progress() -> HashMap<String, u8> {
    if let Some(p) = progress_path() {
        if let Ok(text) = std::fs::read_to_string(p) {
            if let Ok(map) = serde_json::from_str(&text) {
                return map;
            }
        }
    }
    HashMap::new()
}

pub fn save_stars(id: &str, stars: u8) -> HashMap<String, u8> {
    let mut map = load_progress();
    let cur = map.get(id).copied().unwrap_or(0);
    map.insert(id.to_string(), cur.max(stars));
    if let Some(p) = progress_path() {
        if let Some(parent) = p.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(&map) {
            let _ = std::fs::write(p, json);
        }
    }
    map
}
