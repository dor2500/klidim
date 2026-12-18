use crate::theme::DawPalette;
use iced::mouse;
use iced::widget::canvas::{self, Canvas, Event, Geometry, Path, Stroke, Text};
use iced::{Color, Element, Length, Point, Rectangle, Renderer, Size, Theme};
use klidim_core::music::{short_note_name, Song, CIRCLE_OF_FIFTHS};
use std::collections::HashSet;
use std::f32::consts::TAU;

#[derive(Debug, Clone)]
pub enum WheelMessage {
    SelectRoot(u8),
}

pub struct HarmonicWheel<'a> {
    pub palette: DawPalette,
    pub selected_root: u8,
    pub active_notes: &'a HashSet<u8>,
}

impl<'a> HarmonicWheel<'a> {
    pub fn view(self) -> Element<'a, WheelMessage> {
        Canvas::new(self)
            .width(Length::Fill)
            .height(Length::Fixed(210.0))
            .into()
    }
}

impl<'a> canvas::Program<WheelMessage> for HarmonicWheel<'a> {
    type State = ();

    fn update(
        &self,
        _state: &mut Self::State,
        event: Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> (canvas::event::Status, Option<WheelMessage>) {
        if let Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) = event {
            if let Some(pos) = cursor.position_in(bounds) {
                let cx = bounds.width * 0.5;
                let cy = bounds.height * 0.5;
                let dx = pos.x - cx;
                let dy = pos.y - cy;
                let dist = (dx * dx + dy * dy).sqrt();
                let r = cx.min(cy) - 10.0;
                if dist >= r * 0.3 && dist <= r {
                    let mut angle = dy.atan2(dx) + std::f32::consts::FRAC_PI_2;
                    if angle < 0.0 {
                        angle += TAU;
                    }
                    let idx = ((angle / TAU) * 12.0).round() as usize % 12;
                    let (pc, _, _) = CIRCLE_OF_FIFTHS[idx];
                    return (
                        canvas::event::Status::Captured,
                        Some(WheelMessage::SelectRoot(pc)),
                    );
                }
            }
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
        let cx = bounds.width * 0.5;
        let cy = bounds.height * 0.5;
        let r = cx.min(cy) - 12.0;

        let active_pcs: HashSet<u8> = self.active_notes.iter().map(|m| m % 12).collect();

        frame.stroke(
            &Path::circle(Point::new(cx, cy), r),
            Stroke::default()
                .with_width(1.5)
                .with_color(self.palette.border),
        );
        frame.stroke(
            &Path::circle(Point::new(cx, cy), r * 0.55),
            Stroke::default()
                .with_width(1.0)
                .with_color(self.palette.border),
        );

        for (i, &(pc, en, he)) in CIRCLE_OF_FIFTHS.iter().enumerate() {
            let angle = (i as f32 / 12.0) * TAU - std::f32::consts::FRAC_PI_2;
            let px = cx + angle.cos() * (r * 0.78);
            let py = cy + angle.sin() * (r * 0.78);
            let is_sel = pc == self.selected_root;
            let is_lit = active_pcs.contains(&pc);

            let node_r = if is_sel || is_lit { 16.0 } else { 13.0 };
            let fill = if is_lit {
                self.palette.accent
            } else if is_sel {
                self.palette.accent2
            } else {
                self.palette.panel_alt
            };

            frame.fill(&Path::circle(Point::new(px, py), node_r), fill);
            frame.fill_text(Text {
                content: en.to_string(),
                position: Point::new(px, py - 5.0),
                color: if is_lit || is_sel {
                    Color::from_rgb8(10, 13, 20)
                } else {
                    self.palette.text
                },
                size: 10.0.into(),
                horizontal_alignment: iced::alignment::Horizontal::Center,
                ..Text::default()
            });
            frame.fill_text(Text {
                content: he.to_string(),
                position: Point::new(px, py + 5.0),
                color: if is_lit || is_sel {
                    Color::from_rgb8(10, 13, 20)
                } else {
                    self.palette.text_muted
                },
                size: 8.5.into(),
                horizontal_alignment: iced::alignment::Horizontal::Center,
                ..Text::default()
            });
        }

        frame.fill_text(Text {
            content: "מעגל\nהקווינטות".to_string(),
            position: Point::new(cx, cy - 8.0),
            color: self.palette.text_muted,
            size: 11.0.into(),
            horizontal_alignment: iced::alignment::Horizontal::Center,
            ..Text::default()
        });

        vec![frame.into_geometry()]
    }
}

/// Live Grand Staff (Treble + Bass) notation visualizer
pub struct StaffView<'a> {
    pub palette: DawPalette,
    pub active_notes: &'a HashSet<u8>,
    pub song: Option<&'a Song>,
    pub song_time: f64,
}

impl<'a> StaffView<'a> {
    pub fn view<M: 'a>(self) -> Element<'a, M> {
        Canvas::new(self)
            .width(Length::Fill)
            .height(Length::Fixed(140.0))
            .into()
    }
}

impl<'a, M> canvas::Program<M> for StaffView<'a> {
    type State = ();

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

        frame.fill_rectangle(Point::ORIGIN, bounds.size(), self.palette.panel_alt);

        // Draw 5 treble lines and 5 bass lines
        let treble_top = 24.0_f32;
        let bass_top = 84.0_f32;
        let gap = 8.0_f32;

        for i in 0..5 {
            let yt = treble_top + i as f32 * gap;
            let yb = bass_top + i as f32 * gap;
            frame.stroke(
                &Path::line(Point::new(14.0, yt), Point::new(w - 14.0, yt)),
                Stroke::default().with_width(1.0).with_color(self.palette.border),
            );
            frame.stroke(
                &Path::line(Point::new(14.0, yb), Point::new(w - 14.0, yb)),
                Stroke::default().with_width(1.0).with_color(self.palette.border),
            );
        }

        // Draw active notes on staff
        let mut x_cur = 50.0_f32;
        let mut sorted: Vec<u8> = self.active_notes.iter().copied().collect();
        sorted.sort_unstable();
        for m in sorted {
            let y = if m >= 60 {
                // C4 = 60 sits just below treble_top + 4*gap
                let steps = (m as f32 - 64.0) * 0.58;
                (treble_top + 4.0 * gap) - steps * (gap * 0.5)
            } else {
                let steps = (m as f32 - 48.0) * 0.58;
                (bass_top + 2.0 * gap) - steps * (gap * 0.5)
            };
            let y = y.clamp(10.0, h - 10.0);
            frame.fill(&Path::circle(Point::new(x_cur, y), 5.0), self.palette.accent);
            frame.fill_text(Text {
                content: short_note_name(m).to_string(),
                position: Point::new(x_cur, y - 14.0),
                color: self.palette.text,
                size: 9.0.into(),
                horizontal_alignment: iced::alignment::Horizontal::Center,
                ..Text::default()
            });
            x_cur += 24.0;
        }

        // Draw upcoming song notes as small preview dots on the right
        if let Some(song) = self.song {
            for n in &song.notes {
                let dt = n.time - self.song_time;
                if dt >= 0.0 && dt <= 3.0 {
                    let nx = 90.0 + (dt as f32 / 3.0) * (w - 115.0);
                    let ny = if n.midi >= 60 {
                        (treble_top + 4.0 * gap) - (n.midi as f32 - 64.0) * 0.58 * (gap * 0.5)
                    } else {
                        (bass_top + 2.0 * gap) - (n.midi as f32 - 48.0) * 0.58 * (gap * 0.5)
                    }
                    .clamp(10.0, h - 10.0);
                    frame.fill(
                        &Path::circle(Point::new(nx, ny), 3.2),
                        Color::from_rgba(
                            self.palette.accent2.r,
                            self.palette.accent2.g,
                            self.palette.accent2.b,
                            0.75,
                        ),
                    );
                }
            }
        }

        vec![frame.into_geometry()]
    }
}
