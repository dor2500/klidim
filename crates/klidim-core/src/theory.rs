use crate::instruments::DrumPadId;
use rand::Rng;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RhythmPattern {
    None,
    PopRock,
    Ballad,
    BossaNova,
    HipHop,
    Waltz,
    Electronic,
}

impl RhythmPattern {
    pub const ALL: &'static [RhythmPattern] = &[
        RhythmPattern::None,
        RhythmPattern::PopRock,
        RhythmPattern::Ballad,
        RhythmPattern::BossaNova,
        RhythmPattern::HipHop,
        RhythmPattern::Waltz,
        RhythmPattern::Electronic,
    ];

    pub fn name(self) -> &'static str {
        match self {
            RhythmPattern::None => "ללא מקצב",
            RhythmPattern::PopRock => "פופ / רוק",
            RhythmPattern::Ballad => "בלדה",
            RhythmPattern::BossaNova => "בוסה נובה",
            RhythmPattern::HipHop => "היפ-הופ / טראפ",
            RhythmPattern::Waltz => "וואלס (3/4)",
            RhythmPattern::Electronic => "אלקטרוני (4/4)",
        }
    }

    pub fn hits_for_step(self, step_16th: usize) -> Vec<(DrumPadId, f32)> {
        let s = step_16th % 16;
        match self {
            RhythmPattern::None => vec![],
            RhythmPattern::PopRock => {
                let mut v = Vec::new();
                if matches!(s, 0 | 6 | 8) {
                    v.push((DrumPadId::Kick, 0.9));
                }
                if matches!(s, 4 | 12) {
                    v.push((DrumPadId::Snare, 0.85));
                }
                if s % 2 == 0 {
                    v.push((DrumPadId::HatClosed, 0.5));
                }
                v
            }
            RhythmPattern::Ballad => {
                let mut v = Vec::new();
                if matches!(s, 0 | 10) {
                    v.push((DrumPadId::Kick, 0.75));
                }
                if matches!(s, 4 | 12) {
                    v.push((DrumPadId::Rim, 0.7));
                }
                if s % 4 == 0 {
                    v.push((DrumPadId::Shaker, 0.4));
                }
                v
            }
            RhythmPattern::BossaNova => {
                let mut v = Vec::new();
                if matches!(s, 0 | 3 | 8 | 11) {
                    v.push((DrumPadId::Kick, 0.8));
                }
                if matches!(s, 0 | 3 | 6 | 10 | 12) {
                    v.push((DrumPadId::Clave, 0.65));
                }
                if s % 2 == 0 {
                    v.push((DrumPadId::Shaker, 0.45));
                }
                v
            }
            RhythmPattern::HipHop => {
                let mut v = Vec::new();
                if matches!(s, 0 | 3 | 10) {
                    v.push((DrumPadId::Kick, 0.95));
                }
                if matches!(s, 4 | 12) {
                    v.push((DrumPadId::Clap, 0.85));
                }
                v.push((DrumPadId::HatClosed, if s % 2 == 0 { 0.55 } else { 0.3 }));
                v
            }
            RhythmPattern::Waltz => {
                let w = step_16th % 12;
                let mut v = Vec::new();
                if w == 0 {
                    v.push((DrumPadId::Kick, 0.85));
                }
                if matches!(w, 4 | 8) {
                    v.push((DrumPadId::HatClosed, 0.55));
                }
                v
            }
            RhythmPattern::Electronic => {
                let mut v = Vec::new();
                if s % 4 == 0 {
                    v.push((DrumPadId::Kick, 0.95));
                }
                if matches!(s, 4 | 12) {
                    v.push((DrumPadId::Clap, 0.8));
                }
                if s % 4 == 2 {
                    v.push((DrumPadId::HatOpen, 0.55));
                }
                v
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArpMode {
    Off,
    Up,
    Down,
    UpDown,
    Random,
}

impl ArpMode {
    pub const ALL: &'static [ArpMode] = &[
        ArpMode::Off,
        ArpMode::Up,
        ArpMode::Down,
        ArpMode::UpDown,
        ArpMode::Random,
    ];

    pub fn name(self) -> &'static str {
        match self {
            ArpMode::Off => "כבוי",
            ArpMode::Up => "עולה",
            ArpMode::Down => "יורד",
            ArpMode::UpDown => "הלוך-חזור",
            ArpMode::Random => "אקראי",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EarQuizKind {
    Interval,
    Chord,
}

#[derive(Debug, Clone)]
pub struct EarQuizQuestion {
    pub kind: EarQuizKind,
    pub notes: Vec<u8>,
    pub options: Vec<&'static str>,
    pub correct_index: usize,
}

const INTERVAL_CHOICES: &[(&str, u8)] = &[
    ("טרצה קטנה (3)", 3),
    ("טרצה גדולה (4)", 4),
    ("קוורטה (5)", 5),
    ("קווינטה (7)", 7),
    ("אוקטבה (12)", 12),
];

const CHORD_CHOICES: &[(&str, &[u8])] = &[
    ("מז׳ור", &[0, 4, 7]),
    ("מינור", &[0, 3, 7]),
    ("מוקטן (dim)", &[0, 3, 6]),
    ("מוגדל (aug)", &[0, 4, 8]),
    ("דומיננט 7", &[0, 4, 7, 10]),
];

pub fn generate_ear_question(kind: EarQuizKind) -> EarQuizQuestion {
    let mut rng = rand::thread_rng();
    let root = rng.gen_range(55u8..67u8);
    match kind {
        EarQuizKind::Interval => {
            let idx = rng.gen_range(0..INTERVAL_CHOICES.len());
            let (_, semitones) = INTERVAL_CHOICES[idx];
            EarQuizQuestion {
                kind,
                notes: vec![root, root + semitones],
                options: INTERVAL_CHOICES.iter().map(|c| c.0).collect(),
                correct_index: idx,
            }
        }
        EarQuizKind::Chord => {
            let idx = rng.gen_range(0..CHORD_CHOICES.len());
            let (_, ivs) = CHORD_CHOICES[idx];
            EarQuizQuestion {
                kind,
                notes: ivs.iter().map(|&iv| root + iv).collect(),
                options: CHORD_CHOICES.iter().map(|c| c.0).collect(),
                correct_index: idx,
            }
        }
    }
}
