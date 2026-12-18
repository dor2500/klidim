use crate::theme::{DawPalette, KeyStyle};
use iced::mouse;
use iced::widget::canvas::{self, Canvas, Event, Geometry, Path, Stroke, Text};
use iced::{Color, Element, Length, Point, Rectangle, Renderer, Size, Theme};
use klidim_core::music::{
    code_label, piano_layout, short_note_name, KeyRect, Song, KEY_ROWS,
};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone)]
pub enum StageMessage {
    MouseNoteOn(u8),
    MouseNoteOff(u8),
}

pub struct StageState {
    pub dragging_note: Option<u8>,
}

impl Default for StageState {
    fn default() -> Self {
        Self {
            dragging_note: None,
        }
    }
}

pub struct PianoStage<'a> {
    pub palette: DawPalette,
    pub key_style: KeyStyle,
    pub lo: u8,
    pub hi: u8,
    pub active_notes: &'a HashSet<u8>,
    pub hint_notes: &'a HashSet<u8>,
    pub scale_pcs: HashSet<u8>,
    pub keymap: HashMap<&'static str, u8>,
    pub song: Option<&'a Song>,
    pub song_time: f64,
    pub spectrum: &'a [f32; 32],
    pub split_enabled: bool,
    pub split_note: u8,
    pub muted_tracks: &'a HashSet<usize>,
}

impl<'a> PianoStage<'a> {
    pub fn view(self) -> Element<'a, StageMessage> {
        Canvas::new(self)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    fn hit_test(&self, bounds: Size, pos: Point) -> Option<u8> {
        let piano_top = bounds.height * 0.58;
        if pos.y < piano_top {
            return None;
        }
        let (keys, whites) = piano_layout(self.lo, self.hi);
        if whites == 0 {
            return None;
        }
        let kw = bounds.width / whites as f32;
        let piano_h = bounds.height - piano_top;
        let black_h = piano_h * 0.62;

        // Check black keys first (on top)
        if pos.y <= piano_top + black_h {
            for k in keys.iter().filter(|k| k.black) {
                let x = k.x * kw;
                let w = k.w * kw;
                if pos.x >= x && pos.x <= x + w {
                    return Some(k.midi);
                }
            }
        }
        // Then white keys
        for k in keys.iter().filter(|k| !k.black) {
            let x = k.x * kw;
            let w = k.w * kw;
            if pos.x >= x && pos.x <= x + w {
                return Some(k.midi);
            }
        }
        None
    }
}

impl<'a> canvas::Program<StageMessage> for PianoStage<'a> {
    type State = StageState;

    fn update(
        &self,
        state: &mut Self::State,
        event: Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> (canvas::event::Status, Option<StageMessage>) {
        let Some(pos) = cursor.position_in(bounds) else {
            if let Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) = event {
                if let Some(prev) = state.dragging_note.take() {
                    return (
                        canvas::event::Status::Captured,
                        Some(StageMessage::MouseNoteOff(prev)),
                    );
                }
            }
            return (canvas::event::Status::Ignored, None);
        };

        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if let Some(midi) = self.hit_test(bounds.size(), pos) {
                    state.dragging_note = Some(midi);
                    return (
                        canvas::event::Status::Captured,
                        Some(StageMessage::MouseNoteOn(midi)),
                    );
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                if let Some(prev) = state.dragging_note {
                    if let Some(midi) = self.hit_test(bounds.size(), pos) {
                        if midi != prev {
                            state.dragging_note = Some(midi);
                            return (
                                canvas::event::Status::Captured,
                                Some(StageMessage::MouseNoteOn(midi)),
                            );
                        }
                    }
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if let Some(prev) = state.dragging_note.take() {
                    return (
                        canvas::event::Status::Captured,
                        Some(StageMessage::MouseNoteOff(prev)),
                    );
                }
            }
            _ => {}
        }

        (canvas::event::Status::Ignored, None)
    }

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let w = bounds.width;
        let h = bounds.height;
        let piano_top = h * 0.58;
        let piano_h = h - piano_top;

        // 1. Waterfall / Stage background
        frame.fill_rectangle(
            Point::ORIGIN,
            Size::new(w, piano_top),
            Color::from_rgba(
                self.palette.bg.r * 0.85,
                self.palette.bg.g * 0.85,
                self.palette.bg.b * 0.95,
                1.0,
            ),
        );

        let (keys, whites) = piano_layout(self.lo, self.hi);
        if whites == 0 {
            return vec![frame.into_geometry()];
        }
        let kw = w / whites as f32;
        let mut key_map_x: HashMap<u8, &KeyRect> = HashMap::new();
        for k in &keys {
            key_map_x.insert(k.midi, k);
        }

        // Subtle octave grid lines in waterfall
        for k in &keys {
            if !k.black && k.midi % 12 == 0 {
                let x = k.x * kw;
                frame.stroke(
                    &Path::line(Point::new(x, 0.0), Point::new(x, piano_top)),
                    Stroke::default()
                        .with_width(1.0)
                        .with_color(Color::from_rgba(1.0, 1.0, 1.0, 0.05)),
                );
            }
        }

        // 2. Live FFT Spectrum Analyzer at top of waterfall
        let bar_w = w / 32.0;
        for (i, &mag) in self.spectrum.iter().enumerate() {
            let bh = mag * (piano_top * 0.28);
            if bh > 1.0 {
                let x = i as f32 * bar_w;
                let c = if i % 2 == 0 {
                    Color::from_rgba(self.palette.accent.r, self.palette.accent.g, self.palette.accent.b, 0.24)
                } else {
                    Color::from_rgba(self.palette.accent2.r, self.palette.accent2.g, self.palette.accent2.b, 0.22)
                };
                frame.fill_rectangle(Point::new(x + 2.0, 6.0), Size::new(bar_w - 4.0, bh), c);
            }
        }

        // 3. Falling Notes Waterfall
        if let Some(song) = self.song {
            let lookahead = 3.0_f64; // seconds visible
            let px_per_sec = piano_top as f64 / lookahead;
            for n in &song.notes {
                if self.muted_tracks.contains(&n.track) {
                    continue;
                }
                let dt_start = n.time - self.song_time;
                let dt_end = (n.time + n.duration) - self.song_time;
                if dt_end < -0.1 || dt_start > lookahead {
                    continue;
                }
                if let Some(kr) = key_map_x.get(&n.midi) {
                    let y_bottom = piano_top as f64 - dt_start * px_per_sec;
                    let y_top = piano_top as f64 - dt_end * px_per_sec;
                    let rect_y = y_top.max(0.0) as f32;
                    let rect_h = (y_bottom.min(piano_top as f64) - rect_y as f64).max(6.0) as f32;
                    let rx = kr.x * kw + 1.5;
                    let rw = (kr.w * kw - 3.0).max(4.0);

                    let base_col = match n.track {
                        0 => self.palette.accent,
                        1 => self.palette.accent2,
                        _ => self.palette.led_amber,
                    };
                    let col = if kr.black {
                        Color::from_rgb(base_col.r * 0.78, base_col.g * 0.78, base_col.b * 0.78)
                    } else {
                        base_col
                    };
                    frame.fill_rectangle(Point::new(rx, rect_y), Size::new(rw, rect_h), col);
                    if rect_h > 15.0 && rw > 14.0 {
                        frame.fill_text(Text {
                            content: short_note_name(n.midi).to_string(),
                            position: Point::new(rx + rw * 0.5, rect_y + rect_h - 11.0),
                            color: Color::from_rgb8(10, 13, 20),
                            size: 10.0.into(),
                            horizontal_alignment: iced::alignment::Horizontal::Center,
                            ..Text::default()
                        });
                    }
                }
            }
        }

        // Split divider line if Split Mode is enabled
        if self.split_enabled {
            if let Some(kr) = key_map_x.get(&self.split_note) {
                let sx = kr.x * kw;
                frame.stroke(
                    &Path::line(Point::new(sx, 0.0), Point::new(sx, h)),
                    Stroke::default()
                        .with_width(2.0)
                        .with_color(self.palette.led_amber),
                );
                frame.fill_text(Text {
                    content: "SPLIT".to_string(),
                    position: Point::new(sx + 4.0, 10.0),
                    color: self.palette.led_amber,
                    size: 11.0.into(),
                    ..Text::default()
                });
            }
        }

        // Glowing bridge line between waterfall and keys
        frame.fill_rectangle(
            Point::new(0.0, piano_top - 2.0),
            Size::new(w, 3.0),
            self.palette.accent,
        );

        // Reverse keymap for labels (midi -> key label)
        let mut midi_to_label: HashMap<u8, &str> = HashMap::new();
        for row in KEY_ROWS {
            for &code in row.codes {
                if let Some(&m) = self.keymap.get(code) {
                    midi_to_label.entry(m).or_insert_with(|| code_label(code));
                }
            }
        }

        // 4. White Keys
        for k in keys.iter().filter(|k| !k.black) {
            let x = k.x * kw;
            let kw_px = k.w * kw;
            let is_active = self.active_notes.contains(&k.midi);
            let is_hint = self.hint_notes.contains(&k.midi);
            let in_scale = self.scale_pcs.contains(&(k.midi % 12));

            let fill = if is_active {
                self.palette.accent
            } else if is_hint {
                self.palette.led_amber
            } else {
                match self.key_style {
                    KeyStyle::Ivory => Color::from_rgb8(244, 244, 248),
                    KeyStyle::Neon => Color::from_rgb8(22, 27, 42),
                    KeyStyle::VintageWood => Color::from_rgb8(245, 232, 206),
                }
            };

            frame.fill_rectangle(
                Point::new(x + 0.5, piano_top),
                Size::new(kw_px - 1.0, piano_h - 1.0),
                fill,
            );
            frame.stroke(
                &Path::rectangle(
                    Point::new(x + 0.5, piano_top),
                    Size::new(kw_px - 1.0, piano_h - 1.0),
                ),
                Stroke::default()
                    .with_width(1.0)
                    .with_color(Color::from_rgba(0.0, 0.0, 0.0, 0.45)),
            );

            // Scale dot
            if in_scale && !is_active {
                frame.fill(
                    &Path::circle(Point::new(x + kw_px * 0.5, h - 34.0), 3.5),
                    self.palette.accent2,
                );
            }

            // Key label
            if let Some(lbl) = midi_to_label.get(&k.midi) {
                let tc = if is_active || self.key_style != KeyStyle::Neon {
                    Color::from_rgb8(30, 41, 59)
                } else {
                    self.palette.text_muted
                };
                frame.fill_text(Text {
                    content: (*lbl).to_string(),
                    position: Point::new(x + kw_px * 0.5, h - 22.0),
                    color: tc,
                    size: 10.0.into(),
                    horizontal_alignment: iced::alignment::Horizontal::Center,
                    ..Text::default()
                });
            }

            // C note marker
            if k.midi % 12 == 0 {
                let oct = (k.midi as i32 / 12) - 1;
                frame.fill_text(Text {
                    content: format!("C{oct}"),
                    position: Point::new(x + kw_px * 0.5, h - 10.0),
                    color: self.palette.accent2,
                    size: 9.0.into(),
                    horizontal_alignment: iced::alignment::Horizontal::Center,
                    ..Text::default()
                });
            }
        }

        // 5. Black Keys
        let black_h = piano_h * 0.62;
        for k in keys.iter().filter(|k| k.black) {
            let x = k.x * kw;
            let bw = k.w * kw;
            let is_active = self.active_notes.contains(&k.midi);
            let is_hint = self.hint_notes.contains(&k.midi);
            let in_scale = self.scale_pcs.contains(&(k.midi % 12));

            let fill = if is_active {
                self.palette.accent2
            } else if is_hint {
                self.palette.led_amber
            } else {
                match self.key_style {
                    KeyStyle::Ivory => Color::from_rgb8(20, 24, 34),
                    KeyStyle::Neon => Color::from_rgb8(10, 12, 22),
                    KeyStyle::VintageWood => Color::from_rgb8(46, 30, 20),
                }
            };

            frame.fill_rectangle(Point::new(x, piano_top), Size::new(bw, black_h), fill);
            frame.stroke(
                &Path::rectangle(Point::new(x, piano_top), Size::new(bw, black_h)),
                Stroke::default()
                    .with_width(1.0)
                    .with_color(if self.key_style == KeyStyle::Neon {
                        self.palette.accent
                    } else {
                        Color::from_rgba(1.0, 1.0, 1.0, 0.14)
                    }),
            );

            if in_scale && !is_active {
                frame.fill(
                    &Path::circle(Point::new(x + bw * 0.5, piano_top + black_h - 10.0), 3.0),
                    self.palette.accent,
                );
            }
        }

        vec![frame.into_geometry()]
    }
}
