use crate::music::{make_song, Note, Song, PIANO_MAX, PIANO_MIN};
use rand::Rng;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiStyle {
    Classical,
    Jazz,
    Pop,
    Hijaz,
    Cinematic,
    Lofi,
}

impl AiStyle {
    pub const ALL: &'static [AiStyle] = &[
        AiStyle::Classical,
        AiStyle::Jazz,
        AiStyle::Pop,
        AiStyle::Hijaz,
        AiStyle::Cinematic,
        AiStyle::Lofi,
    ];

    pub fn name(self) -> &'static str {
        match self {
            AiStyle::Classical => "קלאסי (מוצרט/באך)",
            AiStyle::Jazz => "ג׳אז מאולתר",
            AiStyle::Pop => "פופ מודרני",
            AiStyle::Hijaz => "חיג׳אז (מזרחי)",
            AiStyle::Cinematic => "קולנועי אפּי",
            AiStyle::Lofi => "Lo-Fi Chill",
        }
    }
}

pub fn generate_ai_song(style: AiStyle, root_pc: u8, bars: usize) -> Song {
    let mut rng = rand::thread_rng();
    let (scale, prog, beat): (&[i32], &[&[i32]], f64) = match style {
        AiStyle::Classical => (
            &[0, 2, 4, 5, 7, 9, 11],
            &[&[0, 4, 7], &[5, 9, 12], &[7, 11, 14], &[0, 4, 7]],
            0.42,
        ),
        AiStyle::Jazz => (
            &[0, 2, 3, 5, 7, 9, 10],
            &[&[2, 5, 9, 12], &[7, 11, 14, 17], &[0, 4, 7, 11], &[9, 12, 16, 19]],
            0.44,
        ),
        AiStyle::Pop => (
            &[0, 2, 4, 5, 7, 9, 11],
            &[&[0, 4, 7], &[7, 11, 14], &[9, 12, 16], &[5, 9, 12]],
            0.45,
        ),
        AiStyle::Hijaz => (
            &[0, 1, 4, 5, 7, 8, 10],
            &[&[0, 4, 7], &[1, 5, 8], &[10, 14, 17], &[0, 4, 7]],
            0.40,
        ),
        AiStyle::Cinematic => (
            &[0, 2, 3, 5, 7, 8, 10],
            &[&[0, 3, 7], &[8, 12, 15], &[3, 7, 10], &[7, 10, 14]],
            0.52,
        ),
        AiStyle::Lofi => (
            &[0, 2, 3, 5, 7, 10],
            &[&[0, 3, 7, 10], &[5, 8, 12, 15], &[3, 7, 10, 14], &[7, 10, 14, 17]],
            0.55,
        ),
    };

    let mut notes = Vec::new();
    let mut deg_idx = 0usize;
    let base_rh = 60 + root_pc as i32;
    let base_lh = 48 + root_pc as i32;

    for bar in 0..bars {
        let chord = prog[bar % prog.len()];
        let bar_start = bar as f64 * 4.0 * beat;

        // Left hand accompaniment
        match style {
            AiStyle::Classical | AiStyle::Cinematic => {
                for step in 0..4 {
                    let iv = chord[step % chord.len()];
                    notes.push(Note {
                        midi: (base_lh + iv).clamp(PIANO_MIN as i32, PIANO_MAX as i32) as u8,
                        time: bar_start + step as f64 * beat,
                        duration: beat * 0.9,
                        velocity: 0.52,
                        track: 1,
                    });
                }
            }
            _ => {
                for &iv in chord {
                    notes.push(Note {
                        midi: (base_lh + iv).clamp(PIANO_MIN as i32, PIANO_MAX as i32) as u8,
                        time: bar_start,
                        duration: beat * 3.6,
                        velocity: 0.48,
                        track: 1,
                    });
                }
            }
        }

        // Right hand melody
        let mut t = 0.0_f64;
        while t < 4.0 {
            let dur_beats = if rng.gen_bool(0.35) { 0.5 } else { 1.0 };
            let step: i32 = rng.gen_range(-2..=2);
            deg_idx = ((deg_idx as i32 + step).rem_euclid(scale.len() as i32)) as usize;
            let oct = if rng.gen_bool(0.25) { 12 } else { 0 };
            let midi = (base_rh + scale[deg_idx] + oct).clamp(PIANO_MIN as i32, PIANO_MAX as i32) as u8;
            notes.push(Note {
                midi,
                time: bar_start + t * beat,
                duration: dur_beats * beat * 0.9,
                velocity: rng.gen_range(0.65..0.88),
                track: 0,
            });
            t += dur_beats;
        }
    }

    make_song(format!("יצירת AI · {}", style.name()), notes, None)
}

/// Generates an AI musical response to a phrase the user just played.
pub fn ai_reply_to_phrase(user_midis: &[u8], style: AiStyle) -> Vec<Note> {
    let mut rng = rand::thread_rng();
    let root = user_midis.first().copied().unwrap_or(60) % 12;
    let scale: &[i32] = match style {
        AiStyle::Hijaz => &[0, 1, 4, 5, 7, 8, 10],
        AiStyle::Jazz | AiStyle::Lofi => &[0, 3, 5, 6, 7, 10],
        _ => &[0, 2, 4, 5, 7, 9, 11],
    };
    let count = user_midis.len().clamp(3, 8);
    let mut out = Vec::new();
    let mut t = 0.0;
    let base = 60 + root as i32;
    for i in 0..count {
        let idx = rng.gen_range(0..scale.len());
        let midi = (base + scale[idx]).clamp(PIANO_MIN as i32, PIANO_MAX as i32) as u8;
        let dur = if i + 1 == count { 0.65 } else { 0.28 };
        out.push(Note {
            midi,
            time: t,
            duration: dur * 0.9,
            velocity: 0.72,
            track: 0,
        });
        t += dur;
    }
    out
}
