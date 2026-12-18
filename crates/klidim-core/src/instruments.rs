use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum InstrumentId {
    Piano,
    Epiano,
    Organ,
    Strings,
    Harpsichord,
    MusicBox,
    Synth,
    Pad,
    Marimba,
    Bass,
    Acoustic,
    Brass,
    Flute,
    Choir,
    BellPad,
    SynthBass,
    Custom,
    SoundFont,
}

#[derive(Debug, Clone, Copy)]
pub struct InstrumentInfo {
    pub id: InstrumentId,
    pub name: &'static str,
    pub hint: &'static str,
    pub icon: &'static str,
}

pub const INSTRUMENTS: &[InstrumentInfo] = &[
    InstrumentInfo { id: InstrumentId::Piano, name: "פסנתר כנף", hint: "הקלטה של פסנתר אמיתי (Salamander)", icon: "🎹" },
    InstrumentInfo { id: InstrumentId::Epiano, name: "פסנתר חשמלי", hint: "צליל רך ופעמוני של שנות ה-70", icon: "✨" },
    InstrumentInfo { id: InstrumentId::Organ, name: "אורגן", hint: "צליל מלא שנמשך כל עוד מחזיקים", icon: "⛪" },
    InstrumentInfo { id: InstrumentId::Strings, name: "כלי קשת", hint: "תזמורת כינורות רכה", icon: "🎻" },
    InstrumentInfo { id: InstrumentId::Harpsichord, name: "צ'מבלו", hint: "הפסנתר של תקופת הבארוק", icon: "🏰" },
    InstrumentInfo { id: InstrumentId::MusicBox, name: "תיבת נגינה", hint: "פעמונים קטנים ומתוקים", icon: "🎁" },
    InstrumentInfo { id: InstrumentId::Synth, name: "סינתיסייזר", hint: "צליל אלקטרוני חי", icon: "🌊" },
    InstrumentInfo { id: InstrumentId::Pad, name: "פד חלומי", hint: "אווירה רחבה ועוטפת לשכבות", icon: "🌌" },
    InstrumentInfo { id: InstrumentId::Marimba, name: "מרימבה", hint: "הקשה חמה מעץ", icon: "🪵" },
    InstrumentInfo { id: InstrumentId::Bass, name: "בס אנלוגי", hint: "בס חם ועמוק ליד שמאל", icon: "🎸" },
    InstrumentInfo { id: InstrumentId::Acoustic, name: "גיטרה אקוסטית", hint: "פריטה חמה של מיתרי ניילון", icon: "🪕" },
    InstrumentInfo { id: InstrumentId::Brass, name: "כלי נשיפה", hint: "סקציית חצוצרות וקרנות חמה", icon: "🎺" },
    InstrumentInfo { id: InstrumentId::Flute, name: "חליל צד", hint: "צליל אוורירי ועדין עם ויברטו", icon: "🪈" },
    InstrumentInfo { id: InstrumentId::Choir, name: "מקהלה", hint: "קולות אנסמבל עשירים ומלאים", icon: "🎤" },
    InstrumentInfo { id: InstrumentId::BellPad, name: "פד פעמונים", hint: "קריסטל FM מרחף ועמוק", icon: "🔔" },
    InstrumentInfo { id: InstrumentId::SynthBass, name: "סינת' בס", hint: "בס אלקטרוני חד ומודרני", icon: "⚡" },
    InstrumentInfo { id: InstrumentId::Custom, name: "סמפלר אישי", hint: "הקלטה או קובץ אודיו משלכם", icon: "🎙️" },
    InstrumentInfo { id: InstrumentId::SoundFont, name: "SoundFont (.sf2)", hint: "כלי נגינה מקובץ SF2 חיצוני", icon: "📦" },
];

impl InstrumentId {
    pub fn info(self) -> InstrumentInfo {
        INSTRUMENTS
            .iter()
            .copied()
            .find(|i| i.id == self)
            .unwrap_or(INSTRUMENTS[0])
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DrumPadId {
    Kick,
    Snare,
    HatClosed,
    HatOpen,
    Clap,
    TomLow,
    TomMid,
    TomHigh,
    Rim,
    Crash,
    Ride,
    Cowbell,
    Shaker,
    Conga,
    Clave,
    SubDrop,
}

impl DrumPadId {
    pub const ALL: &'static [DrumPadId] = &[
        DrumPadId::Kick,
        DrumPadId::Snare,
        DrumPadId::HatClosed,
        DrumPadId::HatOpen,
        DrumPadId::Clap,
        DrumPadId::TomLow,
        DrumPadId::TomMid,
        DrumPadId::TomHigh,
        DrumPadId::Rim,
        DrumPadId::Crash,
        DrumPadId::Ride,
        DrumPadId::Cowbell,
        DrumPadId::Shaker,
        DrumPadId::Conga,
        DrumPadId::Clave,
        DrumPadId::SubDrop,
    ];

    pub fn name(self) -> &'static str {
        match self {
            DrumPadId::Kick => "בייס דראם",
            DrumPadId::Snare => "סנר",
            DrumPadId::HatClosed => "היי-הט סגור",
            DrumPadId::HatOpen => "היי-הט פתוח",
            DrumPadId::Clap => "מחיאת כף",
            DrumPadId::TomLow => "טום נמוך",
            DrumPadId::TomMid => "טום אמצעי",
            DrumPadId::TomHigh => "טום גבוה",
            DrumPadId::Rim => "רים-שוט",
            DrumPadId::Crash => "מצילה Crash",
            DrumPadId::Ride => "מצילה Ride",
            DrumPadId::Cowbell => "פעמון פרה",
            DrumPadId::Shaker => "שייקר",
            DrumPadId::Conga => "קונגה",
            DrumPadId::Clave => "קלאווה",
            DrumPadId::SubDrop => "סאב דרופ",
        }
    }

    pub fn short(self) -> &'static str {
        match self {
            DrumPadId::Kick => "KICK",
            DrumPadId::Snare => "SNARE",
            DrumPadId::HatClosed => "CHH",
            DrumPadId::HatOpen => "OHH",
            DrumPadId::Clap => "CLAP",
            DrumPadId::TomLow => "TOM L",
            DrumPadId::TomMid => "TOM M",
            DrumPadId::TomHigh => "TOM H",
            DrumPadId::Rim => "RIM",
            DrumPadId::Crash => "CRASH",
            DrumPadId::Ride => "RIDE",
            DrumPadId::Cowbell => "BELL",
            DrumPadId::Shaker => "SHKR",
            DrumPadId::Conga => "CONGA",
            DrumPadId::Clave => "CLAVE",
            DrumPadId::SubDrop => "SUB",
        }
    }
}
