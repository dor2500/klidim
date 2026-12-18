use iced::Color;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeId {
    DawStudio,
    Aurora,
    ConcertHall,
    CyberNeon,
    NightEmerald,
    Minimalist,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyStyle {
    Ivory,
    Neon,
    VintageWood,
}

impl KeyStyle {
    pub const ALL: &'static [KeyStyle] = &[KeyStyle::Ivory, KeyStyle::Neon, KeyStyle::VintageWood];

    pub fn name(self) -> &'static str {
        match self {
            KeyStyle::Ivory => "שנהב קלאסי",
            KeyStyle::Neon => "ניאון LED",
            KeyStyle::VintageWood => "עץ וינטג׳",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct DawPalette {
    pub bg: Color,
    pub panel: Color,
    pub panel_alt: Color,
    pub border: Color,
    pub accent: Color,
    pub accent2: Color,
    pub led_green: Color,
    pub led_amber: Color,
    pub led_red: Color,
    pub text: Color,
    pub text_muted: Color,
}

impl ThemeId {
    pub const ALL: &'static [ThemeId] = &[
        ThemeId::DawStudio,
        ThemeId::Aurora,
        ThemeId::ConcertHall,
        ThemeId::CyberNeon,
        ThemeId::NightEmerald,
        ThemeId::Minimalist,
    ];

    pub fn name(self) -> &'static str {
        match self {
            ThemeId::DawStudio => "DAW Studio (ברירת מחדל)",
            ThemeId::Aurora => "אורורה זכוכית",
            ThemeId::ConcertHall => "אולם קונצרטים",
            ThemeId::CyberNeon => "סייבר ניאון",
            ThemeId::NightEmerald => "אמרלד לילה",
            ThemeId::Minimalist => "מינימליסטי נקי",
        }
    }

    pub fn palette(self) -> DawPalette {
        match self {
            ThemeId::DawStudio => DawPalette {
                bg: Color::from_rgb8(10, 13, 20),
                panel: Color::from_rgb8(18, 23, 34),
                panel_alt: Color::from_rgb8(26, 33, 48),
                border: Color::from_rgba8(148, 163, 184, 0.16),
                accent: Color::from_rgb8(34, 211, 238),   // Cyan
                accent2: Color::from_rgb8(139, 92, 246),  // Violet
                led_green: Color::from_rgb8(16, 185, 129),
                led_amber: Color::from_rgb8(245, 158, 11),
                led_red: Color::from_rgb8(239, 68, 68),
                text: Color::from_rgb8(241, 245, 249),
                text_muted: Color::from_rgb8(148, 163, 184),
            },
            ThemeId::Aurora => DawPalette {
                bg: Color::from_rgb8(11, 16, 32),
                panel: Color::from_rgb8(19, 27, 50),
                panel_alt: Color::from_rgb8(28, 39, 70),
                border: Color::from_rgba8(45, 212, 191, 0.2),
                accent: Color::from_rgb8(45, 212, 191),
                accent2: Color::from_rgb8(244, 114, 182),
                led_green: Color::from_rgb8(52, 211, 153),
                led_amber: Color::from_rgb8(251, 191, 36),
                led_red: Color::from_rgb8(244, 63, 94),
                text: Color::from_rgb8(240, 249, 255),
                text_muted: Color::from_rgb8(148, 163, 184),
            },
            ThemeId::ConcertHall => DawPalette {
                bg: Color::from_rgb8(18, 12, 9),
                panel: Color::from_rgb8(30, 20, 15),
                panel_alt: Color::from_rgb8(44, 29, 21),
                border: Color::from_rgba8(234, 179, 8, 0.22),
                accent: Color::from_rgb8(234, 179, 8),
                accent2: Color::from_rgb8(217, 119, 6),
                led_green: Color::from_rgb8(34, 197, 94),
                led_amber: Color::from_rgb8(245, 158, 11),
                led_red: Color::from_rgb8(220, 38, 38),
                text: Color::from_rgb8(254, 243, 199),
                text_muted: Color::from_rgb8(180, 155, 125),
            },
            ThemeId::CyberNeon => DawPalette {
                bg: Color::from_rgb8(9, 5, 20),
                panel: Color::from_rgb8(18, 10, 38),
                panel_alt: Color::from_rgb8(29, 16, 58),
                border: Color::from_rgba8(236, 72, 153, 0.28),
                accent: Color::from_rgb8(236, 72, 153),
                accent2: Color::from_rgb8(6, 182, 212),
                led_green: Color::from_rgb8(52, 211, 153),
                led_amber: Color::from_rgb8(250, 204, 21),
                led_red: Color::from_rgb8(244, 63, 94),
                text: Color::from_rgb8(250, 245, 255),
                text_muted: Color::from_rgb8(192, 132, 252),
            },
            ThemeId::NightEmerald => DawPalette {
                bg: Color::from_rgb8(7, 19, 14),
                panel: Color::from_rgb8(12, 31, 23),
                panel_alt: Color::from_rgb8(19, 46, 35),
                border: Color::from_rgba8(52, 211, 153, 0.22),
                accent: Color::from_rgb8(52, 211, 153),
                accent2: Color::from_rgb8(56, 189, 248),
                led_green: Color::from_rgb8(16, 185, 129),
                led_amber: Color::from_rgb8(251, 191, 36),
                led_red: Color::from_rgb8(239, 68, 68),
                text: Color::from_rgb8(236, 253, 245),
                text_muted: Color::from_rgb8(110, 231, 183),
            },
            ThemeId::Minimalist => DawPalette {
                bg: Color::from_rgb8(17, 24, 39),
                panel: Color::from_rgb8(24, 33, 52),
                panel_alt: Color::from_rgb8(31, 41, 64),
                border: Color::from_rgba8(229, 231, 235, 0.14),
                accent: Color::from_rgb8(59, 130, 246),
                accent2: Color::from_rgb8(168, 85, 247),
                led_green: Color::from_rgb8(34, 197, 94),
                led_amber: Color::from_rgb8(245, 158, 11),
                led_red: Color::from_rgb8(239, 68, 68),
                text: Color::from_rgb8(249, 250, 251),
                text_muted: Color::from_rgb8(156, 163, 175),
            },
        }
    }
}
