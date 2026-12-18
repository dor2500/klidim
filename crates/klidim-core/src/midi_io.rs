use crate::music::{make_song, Note, Song};
use midir::{MidiInput, MidiInputConnection};
use midly::{Format, Header, MidiMessage, Smf, Timing, TrackEvent, TrackEventKind};
use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, Sender};

#[derive(Debug, Clone)]
pub enum MidiInputEvent {
    NoteOn { midi: u8, velocity: f32 },
    NoteOff { midi: u8 },
    Sustain(bool),
    PitchBend(f32), // -2.0 .. +2.0 semitones
    ModWheel(f32),  // 0.0 .. 1.0
    Connected(String),
    Disconnected,
}

pub struct MidiListener {
    pub rx: Receiver<MidiInputEvent>,
    pub device_name: Option<String>,
    _conn: Option<MidiInputConnection<()>>,
}

impl MidiListener {
    pub fn connect_first() -> Self {
        let (tx, rx) = mpsc::channel();
        let mut device_name = None;
        let conn = Self::try_open(&tx, &mut device_name);
        Self {
            rx,
            device_name,
            _conn: conn,
        }
    }

    pub fn reconnect(&mut self) -> Option<String> {
        let (tx, rx) = mpsc::channel();
        self.rx = rx;
        let mut name = None;
        self._conn = Self::try_open(&tx, &mut name);
        self.device_name = name.clone();
        name
    }

    fn try_open(
        tx: &Sender<MidiInputEvent>,
        device_name: &mut Option<String>,
    ) -> Option<MidiInputConnection<()>> {
        let midi_in = MidiInput::new("klidim-midi-in").ok()?;
        let ports = midi_in.ports();
        let port = ports.first()?;
        let name = midi_in.port_name(port).unwrap_or_else(|_| "מקלדת MIDI".to_string());
        *device_name = Some(name.clone());
        let _ = tx.send(MidiInputEvent::Connected(name));

        let tx_cb = tx.clone();
        midi_in
            .connect(
                port,
                "klidim-port",
                move |_stamp, msg, _| {
                    if msg.is_empty() {
                        return;
                    }
                    let status = msg[0] & 0xF0;
                    match status {
                        0x90 if msg.len() >= 3 => {
                            let vel = msg[2];
                            if vel > 0 {
                                let _ = tx_cb.send(MidiInputEvent::NoteOn {
                                    midi: msg[1],
                                    velocity: vel as f32 / 127.0,
                                });
                            } else {
                                let _ = tx_cb.send(MidiInputEvent::NoteOff { midi: msg[1] });
                            }
                        }
                        0x80 if msg.len() >= 2 => {
                            let _ = tx_cb.send(MidiInputEvent::NoteOff { midi: msg[1] });
                        }
                        0xB0 if msg.len() >= 3 => {
                            if msg[1] == 64 {
                                let _ = tx_cb.send(MidiInputEvent::Sustain(msg[2] >= 64));
                            } else if msg[1] == 1 {
                                let _ = tx_cb.send(MidiInputEvent::ModWheel(msg[2] as f32 / 127.0));
                            }
                        }
                        0xE0 if msg.len() >= 3 => {
                            let raw = ((msg[2] as i32) << 7) | (msg[1] as i32);
                            let norm = (raw - 8192) as f32 / 8192.0;
                            let _ = tx_cb.send(MidiInputEvent::PitchBend(norm * 2.0));
                        }
                        _ => {}
                    }
                },
                (),
            )
            .ok()
    }
}

pub fn parse_midi_bytes(bytes: &[u8], name: &str) -> Result<Song, String> {
    let smf = Smf::parse(bytes).map_err(|e| format!("שגיאה בפענוח קובץ MIDI: {e}"))?;
    let ppq = match smf.header.timing {
        Timing::Metrical(tpb) => tpb.as_int() as f64,
        Timing::Timecode(fps, sub) => (fps.as_f32() * sub as f32) as f64,
    };

    // Collect tempo changes across all tracks (default 120 BPM = 500_000 us/quarter)
    let mut tempos: Vec<(u64, f64)> = vec![(0, 500_000.0)];
    for track in &smf.tracks {
        let mut tick = 0u64;
        for ev in track {
            tick += ev.delta.as_int() as u64;
            if let TrackEventKind::Meta(midly::MetaMessage::Tempo(us)) = ev.kind {
                tempos.push((tick, us.as_int() as f64));
            }
        }
    }
    tempos.sort_by_key(|t| t.0);

    let tick_to_sec = |target_tick: u64| -> f64 {
        let mut sec = 0.0;
        let mut prev_tick = 0u64;
        let mut cur_us = 500_000.0;
        for &(t, us) in &tempos {
            if t >= target_tick {
                break;
            }
            if t > prev_tick {
                sec += ((t - prev_tick) as f64 / ppq) * (cur_us / 1_000_000.0);
                prev_tick = t;
            }
            cur_us = us;
        }
        if target_tick > prev_tick {
            sec += ((target_tick - prev_tick) as f64 / ppq) * (cur_us / 1_000_000.0);
        }
        sec
    };

    let mut notes = Vec::new();
    for (t_idx, track) in smf.tracks.iter().enumerate() {
        let mut tick = 0u64;
        let mut active: HashMap<u8, (f64, f32)> = HashMap::new();
        for ev in track {
            tick += ev.delta.as_int() as u64;
            if let TrackEventKind::Midi { message, .. } = ev.kind {
                match message {
                    MidiMessage::NoteOn { key, vel } => {
                        let m = key.as_int();
                        let v = vel.as_int();
                        let sec = tick_to_sec(tick);
                        if v > 0 {
                            active.insert(m, (sec, v as f32 / 127.0));
                        } else if let Some((start, vel_f)) = active.remove(&m) {
                            let dur = (sec - start).max(0.05);
                            notes.push(Note {
                                midi: m,
                                time: start,
                                duration: dur,
                                velocity: vel_f,
                                track: t_idx.min(3),
                            });
                        }
                    }
                    MidiMessage::NoteOff { key, .. } => {
                        let m = key.as_int();
                        let sec = tick_to_sec(tick);
                        if let Some((start, vel_f)) = active.remove(&m) {
                            let dur = (sec - start).max(0.05);
                            notes.push(Note {
                                midi: m,
                                time: start,
                                duration: dur,
                                velocity: vel_f,
                                track: t_idx.min(3),
                            });
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    if notes.is_empty() {
        return Err("לא נמצאו תווים בקובץ MIDI".to_string());
    }
    Ok(make_song(name, notes, None))
}

pub fn export_midi_bytes(song: &Song) -> Result<Vec<u8>, String> {
    let ppq = 480u16;
    let us_per_quarter = 500_000u32; // 120 BPM
    let sec_to_tick = |sec: f64| -> u64 { ((sec * 1_000_000.0 / us_per_quarter as f64) * ppq as f64).round() as u64 };

    let mut events: Vec<(u64, u8, u8, u8)> = Vec::new(); // (tick, kind 1=on 0=off, midi, vel)
    for n in &song.notes {
        let t_on = sec_to_tick(n.time);
        let t_off = sec_to_tick(n.time + n.duration).max(t_on + 24);
        let vel = (n.velocity * 127.0).clamp(1.0, 127.0) as u8;
        events.push((t_on, 1, n.midi, vel));
        events.push((t_off, 0, n.midi, 0));
    }
    events.sort_by_key(|e| (e.0, e.1));

    let mut track = Vec::new();
    track.push(TrackEvent {
        delta: 0.into(),
        kind: TrackEventKind::Meta(midly::MetaMessage::Tempo(us_per_quarter.into())),
    });

    let mut last_tick = 0u64;
    for (tick, kind, midi, vel) in events {
        let delta = (tick.saturating_sub(last_tick)) as u32;
        last_tick = tick;
        let msg = if kind == 1 {
            MidiMessage::NoteOn {
                key: midi.into(),
                vel: vel.into(),
            }
        } else {
            MidiMessage::NoteOff {
                key: midi.into(),
                vel: 0.into(),
            }
        };
        track.push(TrackEvent {
            delta: delta.into(),
            kind: TrackEventKind::Midi {
                channel: 0.into(),
                message: msg,
            },
        });
    }
    track.push(TrackEvent {
        delta: 0.into(),
        kind: TrackEventKind::Meta(midly::MetaMessage::EndOfTrack),
    });

    let smf = Smf {
        header: Header {
            format: Format::SingleTrack,
            timing: Timing::Metrical(ppq.into()),
        },
        tracks: vec![track],
    };

    let mut out = Vec::new();
    smf.write(&mut out)
        .map_err(|e| format!("שגיאה בייצוא MIDI: {e}"))?;
    Ok(out)
}
