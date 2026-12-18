use crate::screen_recorder::ScreenRecorder;
use crate::stage_canvas::{PianoStage, StageMessage};
use crate::theme::{DawPalette, KeyStyle, ThemeId};
use crate::widgets::{HarmonicWheel, StaffView, WheelMessage};
use iced::keyboard::{self, key::Physical, Key};
use iced::widget::{
    button, column, container, pick_list, row, scrollable, slider, text, toggler, Space,
};
use iced::{
    Alignment, Background, Border, Color, Element, Length, Subscription, Task, Theme,
};
use klidim_core::ai::{ai_reply_to_phrase, generate_ai_song, AiStyle};
use klidim_core::audio_engine::{AudioCommand, AudioEngine, AudioTelemetry, FxSettings};
use klidim_core::audio_to_midi::convert_audio_to_midi;
use klidim_core::instruments::{DrumPadId, InstrumentId, INSTRUMENTS};
use klidim_core::lessons::{load_progress, save_stars, stars_for, LESSONS};
use klidim_core::midi_io::{export_midi_bytes, parse_midi_bytes, MidiInputEvent, MidiListener};
use klidim_core::music::{
    build_chord_pads, build_keymap, detect_chord, fmt_time, key_note, make_song, note_name,
    piano_range, scale_pitch_classes, short_note_name, Note, ScaleId, Song, HE_NAMES,
};
use klidim_core::songs::BUILTIN_SONGS;
use klidim_core::theory::{
    generate_ear_question, ArpMode, EarQuizKind, EarQuizQuestion, RhythmPattern,
};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SideTab {
    Instruments,
    Effects,
    Songs,
    Teacher,
    AiStudio,
    DrumsLooper,
    Theory,
    DesignHelp,
}

impl SideTab {
    const ALL: &'static [(SideTab, &'static str)] = &[
        (SideTab::Instruments, "כלים"),
        (SideTab::Effects, "אפקטים"),
        (SideTab::Songs, "שירים"),
        (SideTab::Teacher, "מורה"),
        (SideTab::AiStudio, "AI"),
        (SideTab::DrumsLooper, "תופים"),
        (SideTab::Theory, "תיאוריה"),
        (SideTab::DesignHelp, "עיצוב"),
    ];
}

#[derive(Debug, Clone)]
pub enum Message {
    Tick,
    Stage(StageMessage),
    Wheel(WheelMessage),
    SelectTab(SideTab),
    KeyPressed { physical: Physical, key: Key, shift: bool },
    KeyReleased { key: Key },
    SelectInstrument(InstrumentId),
    ToggleLayer(bool),
    SelectLayerInstrument(InstrumentId),
    SetLayerMix(f32),
    ToggleSplit(bool),
    SelectSplitLeft(InstrumentId),
    SetSplitNote(u8),
    LoadSoundFont,
    LoadCustomSample,
    ToggleMicRecord,
    // FX
    SetMasterVol(f32),
    SetReverb(f32),
    SetDelayMix(f32),
    SetDelayMs(f32),
    SetDelayFeedback(f32),
    SetChorus(f32),
    SetPhaser(f32),
    SetDrive(f32),
    SetBrightness(f32),
    SetEqLow(f32),
    SetEqMid(f32),
    SetEqHigh(f32),
    SetPitchBend(f32),
    SetModWheel(f32),
    ResetFx,
    // Transport & Song
    PlayPause,
    StopSong,
    SeekSong(f32),
    SetSpeed(f32),
    ToggleLoop(bool),
    ToggleTeacherMode(bool),
    ToggleMuteTrack(usize),
    SelectBuiltinSong(usize),
    OpenMidiFile,
    ConvertAudioToMidi,
    ToggleMidiRecord,
    ToggleAudioRecord,
    ToggleScreenRecord,
    ExportMidi,
    ExportWav,
    LoadRecordedSong(usize),
    // Teacher & Ear Training
    StartLesson(usize),
    NewEarQuestion(EarQuizKind),
    PlayEarQuestion,
    AnswerEarQuestion(usize),
    // AI
    SelectAiStyle(AiStyle),
    SetAiBars(u8),
    GenerateAiSong,
    ToggleAiJam(bool),
    // Drums & Looper & Arp
    TriggerDrum(DrumPadId),
    SelectRhythm(RhythmPattern),
    SelectArp(ArpMode),
    ToggleMetronome(bool),
    SetBpm(f32),
    ToggleLooperRecord,
    ToggleLooperPlay,
    ClearLooper,
    // Theory
    SelectScale(ScaleId),
    SelectScaleRoot(u8),
    ToggleChordModeMinor(bool),
    PlayChordPad(Vec<u8>),
    ReleaseChordPad(Vec<u8>),
    // Global controls
    OctaveUp,
    OctaveDown,
    TransposeUp,
    TransposeDown,
    ToggleSustain(bool),
    Panic,
    ReconnectMidi,
    SelectTheme(ThemeId),
    SelectKeyStyle(KeyStyle),
}

pub struct KlidimApp {
    audio: AudioEngine,
    midi_in: MidiListener,
    telemetry: AudioTelemetry,
    theme_id: ThemeId,
    key_style: KeyStyle,
    tab: SideTab,
    // Instrument & Layer & Split
    instrument: InstrumentId,
    layer_enabled: bool,
    layer_instrument: InstrumentId,
    layer_mix: f32,
    split_enabled: bool,
    split_note: u8,
    split_left_instrument: InstrumentId,
    // FX
    fx: FxSettings,
    pitch_bend: f32,
    mod_wheel: f32,
    // Keyboard & Active Notes
    octave: i32,
    transpose: i32,
    sustain: bool,
    held_keyboard: Vec<(Key, u8)>,
    active_notes: HashSet<u8>,
    mouse_note: Option<u8>,
    // Song & Playback
    song: Option<Song>,
    playing: bool,
    song_time: f64,
    last_tick: Instant,
    speed: f32,
    loop_song: bool,
    muted_tracks: HashSet<usize>,
    triggered_song_notes: HashSet<usize>,
    // Teacher & Lessons
    teacher_mode: bool,
    active_lesson_idx: Option<usize>,
    lesson_stars: HashMap<String, u8>,
    teacher_hits: usize,
    teacher_misses: usize,
    teacher_feedback: String,
    hint_notes: HashSet<u8>,
    // MIDI Recording
    midi_recording: bool,
    rec_start: Instant,
    rec_open: HashMap<u8, (f64, f32)>,
    rec_notes: Vec<Note>,
    saved_recordings: Vec<Song>,
    // Metronome, Rhythm, Arp, Looper
    metronome_on: bool,
    bpm: f32,
    step_accum: f64,
    step_counter: usize,
    rhythm: RhythmPattern,
    arp_mode: ArpMode,
    arp_step: usize,
    arp_last_note: Option<u8>,
    looper_recording: bool,
    looper_playing: bool,
    looper_notes: Vec<Note>,
    looper_time: f64,
    looper_duration: f64,
    looper_open: HashMap<u8, (f64, f32)>,
    looper_triggered: HashSet<usize>,
    // AI Studio
    ai_style: AiStyle,
    ai_bars: u8,
    ai_jam_on: bool,
    ai_jam_phrase: Vec<u8>,
    ai_jam_idle: f64,
    // Theory & Ear Training
    scale_id: ScaleId,
    scale_root: u8,
    chord_minor: bool,
    ear_kind: EarQuizKind,
    ear_question: EarQuizQuestion,
    ear_score: usize,
    ear_total: usize,
    ear_feedback: String,
    // Status banner
    screen_recorder: Option<ScreenRecorder>,
    status_msg: String,
}

impl KlidimApp {
    pub fn new() -> (Self, Task<Message>) {
        let samples_dir = find_samples_dir();
        let audio = AudioEngine::new(samples_dir);
        let midi_in = MidiListener::connect_first();
        let lesson_stars = load_progress();
        let ear_question = generate_ear_question(EarQuizKind::Interval);

        let app = Self {
            audio,
            midi_in,
            telemetry: AudioTelemetry::default(),
            theme_id: ThemeId::DawStudio,
            key_style: KeyStyle::Ivory,
            tab: SideTab::Instruments,
            instrument: InstrumentId::Piano,
            layer_enabled: false,
            layer_instrument: InstrumentId::Pad,
            layer_mix: 0.45,
            split_enabled: false,
            split_note: 60,
            split_left_instrument: InstrumentId::Bass,
            fx: FxSettings::default(),
            pitch_bend: 0.0,
            mod_wheel: 0.0,
            octave: 0,
            transpose: 0,
            sustain: false,
            held_keyboard: Vec::new(),
            active_notes: HashSet::new(),
            mouse_note: None,
            song: Some((BUILTIN_SONGS[0].make)()),
            playing: false,
            song_time: 0.0,
            last_tick: Instant::now(),
            speed: 1.0,
            loop_song: false,
            muted_tracks: HashSet::new(),
            triggered_song_notes: HashSet::new(),
            teacher_mode: false,
            active_lesson_idx: None,
            lesson_stars,
            teacher_hits: 0,
            teacher_misses: 0,
            teacher_feedback: "בחרו שיעור או שיר ולחצו Play לתרגול מודרך".to_string(),
            hint_notes: HashSet::new(),
            midi_recording: false,
            rec_start: Instant::now(),
            rec_open: HashMap::new(),
            rec_notes: Vec::new(),
            saved_recordings: Vec::new(),
            metronome_on: false,
            bpm: 110.0,
            step_accum: 0.0,
            step_counter: 0,
            rhythm: RhythmPattern::None,
            arp_mode: ArpMode::Off,
            arp_step: 0,
            arp_last_note: None,
            looper_recording: false,
            looper_playing: false,
            looper_notes: Vec::new(),
            looper_time: 0.0,
            looper_duration: 8.0,
            looper_open: HashMap::new(),
            looper_triggered: HashSet::new(),
            ai_style: AiStyle::Classical,
            ai_bars: 4,
            ai_jam_on: false,
            ai_jam_phrase: Vec::new(),
            ai_jam_idle: 0.0,
            scale_id: ScaleId::None,
            scale_root: 0,
            chord_minor: false,
            ear_kind: EarQuizKind::Interval,
            ear_question,
            ear_score: 0,
            ear_total: 0,
            ear_feedback: "האזינו למרווח או לאקורד ובחרו את התשובה הנכונה".to_string(),
            screen_recorder: None,
            status_msg: "ברוכים הבאים ל-Klidim Studio 2.0 (100% Rust)".to_string(),
        };

        (app, Task::none())
    }

    pub fn title(&self) -> String {
        "קלידים · Klidim Studio 2.0 (Rust)".to_string()
    }

    pub fn theme(&self) -> Theme {
        Theme::Dark
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let tick = iced::time::every(Duration::from_millis(16)).map(|_| Message::Tick);
        let keys = keyboard::on_key_press(|key, mods| {
            let _ = key;
            let _ = mods;
            None::<Message>
        });
        let _ = keys;

        let kb = iced::event::listen_with(|event, _status, _id| match event {
            iced::Event::Keyboard(keyboard::Event::KeyPressed {
                physical_key,
                key,
                modifiers,
                ..
            }) => Some(Message::KeyPressed {
                physical: physical_key,
                key,
                shift: modifiers.shift(),
            }),
            iced::Event::Keyboard(keyboard::Event::KeyReleased { key, .. }) => {
                Some(Message::KeyReleased { key })
            }
            _ => None,
        });

        Subscription::batch([tick, kb])
    }

    fn note_on_user(&mut self, midi: u8, velocity: f32) {
        self.active_notes.insert(midi);
        let layer = if self.layer_enabled {
            Some(self.layer_instrument)
        } else {
            None
        };
        self.audio.send(AudioCommand::NoteOn {
            midi,
            velocity,
            instrument: self.instrument,
            layer_instrument: layer,
            layer_mix: self.layer_mix,
            split_enabled: self.split_enabled,
            split_note: self.split_note,
            split_left_instrument: self.split_left_instrument,
        });

        if self.midi_recording {
            let t = self.rec_start.elapsed().as_secs_f64();
            self.rec_open.insert(midi, (t, velocity));
        }

        if self.looper_recording {
            self.looper_open.insert(midi, (self.looper_time, velocity));
        }

        if self.ai_jam_on {
            self.ai_jam_phrase.push(midi);
            self.ai_jam_idle = 0.0;
        }

        // Teacher mode verification
        if self.teacher_mode && self.playing {
            if self.hint_notes.contains(&midi) {
                self.hint_notes.remove(&midi);
                self.teacher_hits += 1;
                self.teacher_feedback = format!("מצוין! ניגנתם {} ✨", note_name(midi));
            } else if !self.hint_notes.is_empty() {
                self.teacher_misses += 1;
                let expected: Vec<String> = self.hint_notes.iter().map(|&m| note_name(m)).collect();
                self.teacher_feedback = format!(
                    "ניגנתם {}, צריך: {}",
                    note_name(midi),
                    expected.join(" + ")
                );
            }
        }
    }

    fn note_off_user(&mut self, midi: u8) {
        self.active_notes.remove(&midi);
        self.audio.send(AudioCommand::NoteOff { midi });

        if self.midi_recording {
            if let Some((start, vel)) = self.rec_open.remove(&midi) {
                let dur = (self.rec_start.elapsed().as_secs_f64() - start).max(0.06);
                self.rec_notes.push(Note {
                    midi,
                    time: start,
                    duration: dur,
                    velocity: vel,
                    track: if midi < 60 { 1 } else { 0 },
                });
            }
        }

        if self.looper_recording {
            if let Some((start, vel)) = self.looper_open.remove(&midi) {
                let dur = (self.looper_time - start).max(0.06);
                self.looper_notes.push(Note {
                    midi,
                    time: start,
                    duration: dur,
                    velocity: vel,
                    track: 0,
                });
            }
        }
    }

    fn play_synth_note(&mut self, midi: u8, velocity: f32) {
        let layer = if self.layer_enabled {
            Some(self.layer_instrument)
        } else {
            None
        };
        self.audio.send(AudioCommand::NoteOn {
            midi,
            velocity,
            instrument: self.instrument,
            layer_instrument: layer,
            layer_mix: self.layer_mix,
            split_enabled: self.split_enabled,
            split_note: self.split_note,
            split_left_instrument: self.split_left_instrument,
        });
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Tick => {
                let now = Instant::now();
                let dt = (now - self.last_tick).as_secs_f64().min(0.1);
                self.last_tick = now;

                if let Ok(t) = self.audio.telemetry.lock() {
                    self.telemetry = t.clone();
                }

                // Poll hardware MIDI events
                let mut midi_events = Vec::new();
                while let Ok(ev) = self.midi_in.rx.try_recv() {
                    midi_events.push(ev);
                }
                for ev in midi_events {
                    match ev {
                        MidiInputEvent::NoteOn { midi, velocity } => {
                            self.note_on_user(midi, velocity);
                        }
                        MidiInputEvent::NoteOff { midi } => {
                            self.note_off_user(midi);
                        }
                        MidiInputEvent::Sustain(on) => {
                            self.sustain = on;
                            self.audio.send(AudioCommand::SetSustain(on));
                        }
                        MidiInputEvent::PitchBend(pb) => {
                            self.pitch_bend = pb;
                            self.audio.send(AudioCommand::SetPitchBend(pb));
                        }
                        MidiInputEvent::ModWheel(mw) => {
                            self.mod_wheel = mw;
                            self.audio.send(AudioCommand::SetModWheel(mw));
                        }
                        MidiInputEvent::Connected(name) => {
                            self.status_msg = format!("חובר בקר MIDI: {name}");
                        }
                        MidiInputEvent::Disconnected => {
                            self.status_msg = "בקר MIDI נותק".to_string();
                        }
                    }
                }

                // Song playback & Teacher wait-for-note
                if self.playing {
                    if let Some(song) = self.song.clone() {
                        let waiting_on_teacher = self.teacher_mode && !self.hint_notes.is_empty();
                        if !waiting_on_teacher {
                            self.song_time += dt * self.speed as f64;
                        }

                        let student_tracks: HashSet<usize> = if let Some(l_idx) = self.active_lesson_idx {
                            LESSONS[l_idx].play_tracks.iter().copied().collect()
                        } else {
                            [0usize].into_iter().collect()
                        };

                        for (idx, n) in song.notes.iter().enumerate() {
                            if self.muted_tracks.contains(&n.track) {
                                continue;
                            }
                            if !self.triggered_song_notes.contains(&idx) && n.time <= self.song_time {
                                self.triggered_song_notes.insert(idx);
                                if self.teacher_mode && student_tracks.contains(&n.track) {
                                    self.hint_notes.insert(n.midi);
                                } else {
                                    self.play_synth_note(n.midi, n.velocity);
                                }
                            }
                            // Release note after duration
                            if self.triggered_song_notes.contains(&idx)
                                && n.time + n.duration <= self.song_time
                                && n.time + n.duration + dt * self.speed as f64 * 1.5 > self.song_time
                            {
                                if !(self.teacher_mode && student_tracks.contains(&n.track)) {
                                    self.audio.send(AudioCommand::NoteOff { midi: n.midi });
                                }
                            }
                        }

                        if self.song_time >= song.duration + 0.5 && self.hint_notes.is_empty() {
                            if self.teacher_mode {
                                let total = (self.teacher_hits + self.teacher_misses).max(1) as f32;
                                let acc = (self.teacher_hits as f32 / total) * 100.0;
                                let stars = stars_for(acc);
                                if let Some(l_idx) = self.active_lesson_idx {
                                    let lid = LESSONS[l_idx].id;
                                    self.lesson_stars = save_stars(lid, stars);
                                }
                                self.teacher_feedback = format!(
                                    "כל הכבוד! דיוק: {:.0}% · {} כוכבים ⭐",
                                    acc, stars
                                );
                            }
                            if self.loop_song {
                                self.song_time = 0.0;
                                self.triggered_song_notes.clear();
                                self.hint_notes.clear();
                            } else {
                                self.playing = false;
                                self.audio.send(AudioCommand::Panic);
                            }
                        }
                    }
                }

                // Step sequencer (Metronome + Rhythm + Arpeggiator)
                let sixteenth_dur = 60.0 / (self.bpm as f64 * 4.0);
                if self.metronome_on || self.rhythm != RhythmPattern::None || self.arp_mode != ArpMode::Off {
                    self.step_accum += dt;
                    while self.step_accum >= sixteenth_dur {
                        self.step_accum -= sixteenth_dur;
                        if self.metronome_on && self.step_counter % 4 == 0 {
                            self.audio.send(AudioCommand::MetronomeClick {
                                accent: self.step_counter % 16 == 0,
                            });
                        }
                        if self.rhythm != RhythmPattern::None {
                            for (pad, vel) in self.rhythm.hits_for_step(self.step_counter) {
                                self.audio.send(AudioCommand::TriggerDrum { pad, velocity: vel });
                            }
                        }
                        if self.arp_mode != ArpMode::Off && !self.active_notes.is_empty() {
                            if let Some(prev) = self.arp_last_note.take() {
                                self.audio.send(AudioCommand::NoteOff { midi: prev });
                            }
                            let mut held: Vec<u8> = self.active_notes.iter().copied().collect();
                            held.sort_unstable();
                            let next = match self.arp_mode {
                                ArpMode::Up => held[self.arp_step % held.len()],
                                ArpMode::Down => held[held.len() - 1 - (self.arp_step % held.len())],
                                ArpMode::UpDown => {
                                    let len = held.len();
                                    if len == 1 {
                                        held[0]
                                    } else {
                                        let cycle = (len - 1) * 2;
                                        let pos = self.arp_step % cycle;
                                        if pos < len {
                                            held[pos]
                                        } else {
                                            held[cycle - pos]
                                        }
                                    }
                                }
                                ArpMode::Random => held[self.step_counter * 7 % held.len()],
                                ArpMode::Off => held[0],
                            };
                            self.arp_step += 1;
                            self.arp_last_note = Some(next);
                            self.play_synth_note(next, 0.72);
                        }
                        self.step_counter = self.step_counter.wrapping_add(1);
                    }
                }

                // Multi-track Looper
                if self.looper_recording || self.looper_playing {
                    self.looper_time += dt;
                    if self.looper_time >= self.looper_duration {
                        self.looper_time -= self.looper_duration;
                        self.looper_triggered.clear();
                    }
                    if self.looper_playing {
                        let notes_snapshot = self.looper_notes.clone();
                        for (i, n) in notes_snapshot.iter().enumerate() {
                            if !self.looper_triggered.contains(&i) && n.time <= self.looper_time {
                                self.looper_triggered.insert(i);
                                self.play_synth_note(n.midi, n.velocity);
                            }
                        }
                    }
                }

                // Turn-based AI Jamming
                if self.ai_jam_on && !self.ai_jam_phrase.is_empty() && self.active_notes.is_empty() {
                    self.ai_jam_idle += dt;
                    if self.ai_jam_idle > 0.75 {
                        let phrase = std::mem::take(&mut self.ai_jam_phrase);
                        let reply = ai_reply_to_phrase(&phrase, self.ai_style);
                        let song = make_song("תגובת AI", reply, None);
                        self.song = Some(song);
                        self.song_time = 0.0;
                        self.triggered_song_notes.clear();
                        self.playing = true;
                        self.status_msg = "🤖 ה-AI עונה לאלתור שלך!".to_string();
                    }
                }
            }
            Message::Stage(StageMessage::MouseNoteOn(m)) => {
                if let Some(prev) = self.mouse_note.replace(m) {
                    if prev != m {
                        self.note_off_user(prev);
                    }
                }
                self.note_on_user(m, 0.82);
            }
            Message::Stage(StageMessage::MouseNoteOff(m)) => {
                self.mouse_note = None;
                self.note_off_user(m);
            }
            Message::Wheel(WheelMessage::SelectRoot(pc)) => {
                self.scale_root = pc;
                let pads = build_chord_pads(pc, self.chord_minor);
                if let Some(first) = pads.first() {
                    for &m in &first.notes {
                        self.play_synth_note(m, 0.7);
                    }
                }
            }
            Message::SelectTab(t) => self.tab = t,
            Message::KeyPressed { physical, key, shift } => {
                if let Some(action) = handle_special_key(physical) {
                    match action {
                        SpecialKey::Space => {
                            self.sustain = true;
                            self.audio.send(AudioCommand::SetSustain(true));
                        }
                        SpecialKey::OctDown => self.octave = (self.octave - 1).max(-2),
                        SpecialKey::OctUp => self.octave = (self.octave + 1).min(2),
                        SpecialKey::TransUp => self.transpose = (self.transpose + 1).min(12),
                        SpecialKey::TransDown => self.transpose = (self.transpose - 1).max(-12),
                        SpecialKey::Panic => {
                            self.active_notes.clear();
                            self.held_keyboard.clear();
                            self.audio.send(AudioCommand::Panic);
                        }
                    }
                } else if !self.held_keyboard.iter().any(|(k, _)| k == &key) {
                    if let Some(code) = physical_to_code(physical) {
                        let km = build_keymap(self.octave, self.transpose);
                        if let Some(&base) = km.get(code) {
                            let midi = key_note(base, shift);
                            self.held_keyboard.push((key, midi));
                            self.note_on_user(midi, 0.82);
                        }
                    }
                }
            }
            Message::KeyReleased { key } => {
                if key == Key::Named(keyboard::key::Named::Space) {
                    self.sustain = false;
                    self.audio.send(AudioCommand::SetSustain(false));
                } else if let Some(pos) = self.held_keyboard.iter().position(|(k, _)| k == &key) {
                    let (_, midi) = self.held_keyboard.remove(pos);
                    self.note_off_user(midi);
                }
            }
            Message::SelectInstrument(id) => self.instrument = id,
            Message::ToggleLayer(on) => self.layer_enabled = on,
            Message::SelectLayerInstrument(id) => self.layer_instrument = id,
            Message::SetLayerMix(v) => self.layer_mix = v,
            Message::ToggleSplit(on) => self.split_enabled = on,
            Message::SelectSplitLeft(id) => self.split_left_instrument = id,
            Message::SetSplitNote(n) => self.split_note = n,
            Message::LoadSoundFont => {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("SoundFont", &["sf2"])
                    .pick_file()
                {
                    match self.audio.load_soundfont_file(&path) {
                        Ok(()) => {
                            self.instrument = InstrumentId::SoundFont;
                            self.status_msg = "קובץ SoundFont נטען בהצלחה!".to_string();
                        }
                        Err(e) => self.status_msg = e,
                    }
                }
            }
            Message::LoadCustomSample => {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("Audio", &["mp3", "wav", "ogg", "flac", "m4a"])
                    .pick_file()
                {
                    match self.audio.load_custom_audio_file(&path) {
                        Ok(()) => {
                            self.instrument = InstrumentId::Custom;
                            self.status_msg = "דגימה אישית נטענה בהצלחה!".to_string();
                        }
                        Err(e) => self.status_msg = e,
                    }
                }
            }
            Message::ToggleMicRecord => {
                if self.telemetry.mic_recording {
                    match self.audio.stop_mic_record() {
                        Ok(()) => {
                            self.instrument = InstrumentId::Custom;
                            self.status_msg = "הקלטת המיקרופון נשמרה לסמפלר!".to_string();
                        }
                        Err(e) => self.status_msg = e,
                    }
                } else {
                    match self.audio.start_mic_record() {
                        Ok(()) => self.status_msg = "מקליט מיקרופון... לחץ שוב לעצירה".to_string(),
                        Err(e) => self.status_msg = e,
                    }
                }
            }
            // FX
            Message::SetMasterVol(v) => {
                self.fx.master_vol = v;
                self.audio.send(AudioCommand::UpdateFx(self.fx.clone()));
            }
            Message::SetReverb(v) => {
                self.fx.reverb = v;
                self.audio.send(AudioCommand::UpdateFx(self.fx.clone()));
            }
            Message::SetDelayMix(v) => {
                self.fx.delay_mix = v;
                self.audio.send(AudioCommand::UpdateFx(self.fx.clone()));
            }
            Message::SetDelayMs(v) => {
                self.fx.delay_ms = v;
                self.audio.send(AudioCommand::UpdateFx(self.fx.clone()));
            }
            Message::SetDelayFeedback(v) => {
                self.fx.delay_feedback = v;
                self.audio.send(AudioCommand::UpdateFx(self.fx.clone()));
            }
            Message::SetChorus(v) => {
                self.fx.chorus = v;
                self.audio.send(AudioCommand::UpdateFx(self.fx.clone()));
            }
            Message::SetPhaser(v) => {
                self.fx.phaser = v;
                self.audio.send(AudioCommand::UpdateFx(self.fx.clone()));
            }
            Message::SetDrive(v) => {
                self.fx.drive = v;
                self.audio.send(AudioCommand::UpdateFx(self.fx.clone()));
            }
            Message::SetBrightness(v) => {
                self.fx.brightness = v;
                self.audio.send(AudioCommand::UpdateFx(self.fx.clone()));
            }
            Message::SetEqLow(v) => {
                self.fx.eq_low_db = v;
                self.audio.send(AudioCommand::UpdateFx(self.fx.clone()));
            }
            Message::SetEqMid(v) => {
                self.fx.eq_mid_db = v;
                self.audio.send(AudioCommand::UpdateFx(self.fx.clone()));
            }
            Message::SetEqHigh(v) => {
                self.fx.eq_high_db = v;
                self.audio.send(AudioCommand::UpdateFx(self.fx.clone()));
            }
            Message::SetPitchBend(v) => {
                self.pitch_bend = v;
                self.audio.send(AudioCommand::SetPitchBend(v));
            }
            Message::SetModWheel(v) => {
                self.mod_wheel = v;
                self.audio.send(AudioCommand::SetModWheel(v));
            }
            Message::ResetFx => {
                self.fx = FxSettings::default();
                self.pitch_bend = 0.0;
                self.mod_wheel = 0.0;
                self.audio.send(AudioCommand::UpdateFx(self.fx.clone()));
                self.audio.send(AudioCommand::SetPitchBend(0.0));
                self.audio.send(AudioCommand::SetModWheel(0.0));
            }
            // Transport & Song
            Message::PlayPause => {
                if self.song.is_some() {
                    self.playing = !self.playing;
                    if !self.playing {
                        self.audio.send(AudioCommand::Panic);
                    }
                }
            }
            Message::StopSong => {
                self.playing = false;
                self.song_time = 0.0;
                self.triggered_song_notes.clear();
                self.hint_notes.clear();
                self.audio.send(AudioCommand::Panic);
            }
            Message::SeekSong(t) => {
                self.song_time = t as f64;
                self.triggered_song_notes.clear();
                if let Some(s) = &self.song {
                    for (i, n) in s.notes.iter().enumerate() {
                        if n.time < self.song_time {
                            self.triggered_song_notes.insert(i);
                        }
                    }
                }
                self.hint_notes.clear();
                self.audio.send(AudioCommand::Panic);
            }
            Message::SetSpeed(s) => self.speed = s,
            Message::ToggleLoop(on) => self.loop_song = on,
            Message::ToggleTeacherMode(on) => {
                self.teacher_mode = on;
                self.hint_notes.clear();
                self.teacher_hits = 0;
                self.teacher_misses = 0;
            }
            Message::ToggleMuteTrack(t) => {
                if self.muted_tracks.contains(&t) {
                    self.muted_tracks.remove(&t);
                } else {
                    self.muted_tracks.insert(t);
                }
            }
            Message::SelectBuiltinSong(idx) => {
                if let Some(bs) = BUILTIN_SONGS.get(idx) {
                    self.song = Some((bs.make)());
                    self.song_time = 0.0;
                    self.playing = false;
                    self.active_lesson_idx = None;
                    self.triggered_song_notes.clear();
                    self.hint_notes.clear();
                    self.status_msg = format!("נטען שיר: {}", bs.title);
                }
            }
            Message::OpenMidiFile => {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("MIDI", &["mid", "midi"])
                    .pick_file()
                {
                    if let Ok(bytes) = std::fs::read(&path) {
                        let name = path
                            .file_stem()
                            .and_then(|s| s.to_str())
                            .unwrap_or("MIDI");
                        match parse_midi_bytes(&bytes, name) {
                            Ok(s) => {
                                self.song = Some(s);
                                self.song_time = 0.0;
                                self.playing = false;
                                self.triggered_song_notes.clear();
                                self.status_msg = format!("נטען קובץ MIDI: {name}");
                            }
                            Err(e) => self.status_msg = e,
                        }
                    }
                }
            }
            Message::ConvertAudioToMidi => {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("Audio", &["mp3", "wav", "ogg", "flac", "m4a"])
                    .pick_file()
                {
                    match convert_audio_to_midi(&path) {
                        Ok(s) => {
                            let n = s.notes.len();
                            self.song = Some(s);
                            self.song_time = 0.0;
                            self.playing = false;
                            self.triggered_song_notes.clear();
                            self.status_msg = format!("הומר בהצלחה! זוהו {n} תווים");
                        }
                        Err(e) => self.status_msg = e,
                    }
                }
            }
            Message::ToggleMidiRecord => {
                if self.midi_recording {
                    self.midi_recording = false;
                    if !self.rec_notes.is_empty() {
                        let s = make_song(
                            format!("הקלטה #{}", self.saved_recordings.len() + 1),
                            std::mem::take(&mut self.rec_notes),
                            None,
                        );
                        self.song = Some(s.clone());
                        self.saved_recordings.push(s);
                        self.status_msg = "ההקלטה נשמרה לרשימת השירים!".to_string();
                    }
                } else {
                    self.rec_notes.clear();
                    self.rec_open.clear();
                    self.rec_start = Instant::now();
                    self.midi_recording = true;
                    self.status_msg = "מקליט תווים (MIDI)...".to_string();
                }
            }
            Message::ToggleAudioRecord => {
                if self.telemetry.audio_recording {
                    self.audio.stop_audio_record();
                    self.status_msg = "הקלטת האודיו הופסקה — לחץ ייצוא WAV לשמירה".to_string();
                } else {
                    self.audio.start_audio_record();
                    self.status_msg = "מקליט אודיו ישיר (WAV)...".to_string();
                }
            }
            Message::ToggleScreenRecord => {
                if let Some(rec) = self.screen_recorder.take() {
                    self.audio.stop_audio_record();
                    if let Some(out_path) = rfd::FileDialog::new()
                        .set_file_name("klidim-recording.mp4")
                        .add_filter("MP4 Video", &["mp4"])
                        .save_file()
                    {
                        let tmp_wav = std::env::temp_dir().join("klidim_rec_audio.wav");
                        let has_wav = self.audio.export_wav(&tmp_wav).is_ok();
                        let wav_opt = if has_wav { Some(tmp_wav.as_path()) } else { None };
                        match rec.stop_and_save(&out_path, wav_opt) {
                            Ok(n) => {
                                self.status_msg = format!("הקלטת המסך נשמרה ({n} פריימים)!");
                            }
                            Err(e) => self.status_msg = e,
                        }
                        if has_wav {
                            let _ = std::fs::remove_file(&tmp_wav);
                        }
                    } else {
                        let _ = rec.stop_and_save(&std::env::temp_dir().join("klidim_discard.mp4"), None);
                        self.status_msg = "הקלטת המסך בוטלה".to_string();
                    }
                } else {
                    match ScreenRecorder::start(&self.title()) {
                        Ok(rec) => {
                            self.screen_recorder = Some(rec);
                            self.audio.start_audio_record();
                            self.status_msg = "🎬 מקליט מסך + אודיו של התוכנה... לחץ שוב לעצירה".to_string();
                        }
                        Err(e) => self.status_msg = e,
                    }
                }
            }
            Message::ExportMidi => {
                if let Some(song) = &self.song {
                    if let Some(path) = rfd::FileDialog::new()
                        .set_file_name("klidim-song.mid")
                        .add_filter("MIDI", &["mid"])
                        .save_file()
                    {
                        match export_midi_bytes(song).and_then(|b| {
                            std::fs::write(&path, b).map_err(|e| format!("שגיאת שמירה: {e}"))
                        }) {
                            Ok(()) => self.status_msg = "קובץ MIDI נשמר בהצלחה!".to_string(),
                            Err(e) => self.status_msg = e,
                        }
                    }
                }
            }
            Message::ExportWav => {
                if let Some(path) = rfd::FileDialog::new()
                    .set_file_name("klidim-mix.wav")
                    .add_filter("WAV Audio", &["wav"])
                    .save_file()
                {
                    match self.audio.export_wav(&path) {
                        Ok(frames) => {
                            self.status_msg = format!("קובץ WAV נשמר בהצלחה ({frames} דגימות)!");
                        }
                        Err(e) => self.status_msg = e,
                    }
                }
            }
            Message::LoadRecordedSong(idx) => {
                if let Some(s) = self.saved_recordings.get(idx).cloned() {
                    self.song = Some(s);
                    self.song_time = 0.0;
                    self.triggered_song_notes.clear();
                    self.playing = true;
                }
            }
            // Teacher & Ear Training
            Message::StartLesson(idx) => {
                if let Some(l) = LESSONS.get(idx) {
                    self.active_lesson_idx = Some(idx);
                    self.song = Some((l.make)());
                    self.song_time = 0.0;
                    self.triggered_song_notes.clear();
                    self.hint_notes.clear();
                    self.teacher_mode = true;
                    self.teacher_hits = 0;
                    self.teacher_misses = 0;
                    self.teacher_feedback = l.intro.to_string();
                    self.playing = true;
                }
            }
            Message::NewEarQuestion(kind) => {
                self.ear_kind = kind;
                self.ear_question = generate_ear_question(kind);
                self.ear_feedback = "האזינו ובחרו תשובה:".to_string();
                let notes = self.ear_question.notes.clone();
                for m in notes {
                    self.play_synth_note(m, 0.78);
                }
            }
            Message::PlayEarQuestion => {
                let notes = self.ear_question.notes.clone();
                for m in notes {
                    self.play_synth_note(m, 0.78);
                }
            }
            Message::AnswerEarQuestion(idx) => {
                self.ear_total += 1;
                if idx == self.ear_question.correct_index {
                    self.ear_score += 1;
                    self.ear_feedback = format!("נכון מאוד! ({}/{})", self.ear_score, self.ear_total);
                } else {
                    let ans = self.ear_question.options[self.ear_question.correct_index];
                    self.ear_feedback = format!("לא מדויק — התשובה: {ans}");
                }
                self.ear_question = generate_ear_question(self.ear_kind);
            }
            // AI
            Message::SelectAiStyle(st) => self.ai_style = st,
            Message::SetAiBars(b) => self.ai_bars = b,
            Message::GenerateAiSong => {
                let s = generate_ai_song(self.ai_style, self.scale_root, self.ai_bars as usize);
                self.song = Some(s);
                self.song_time = 0.0;
                self.triggered_song_notes.clear();
                self.playing = true;
                self.status_msg = format!("🤖 נוצרה יצירת AI בסגנון {}!", self.ai_style.name());
            }
            Message::ToggleAiJam(on) => {
                self.ai_jam_on = on;
                self.ai_jam_phrase.clear();
            }
            // Drums & Looper & Arp
            Message::TriggerDrum(pad) => {
                self.audio.send(AudioCommand::TriggerDrum { pad, velocity: 0.9 });
            }
            Message::SelectRhythm(r) => self.rhythm = r,
            Message::SelectArp(a) => {
                self.arp_mode = a;
                if a == ArpMode::Off {
                    if let Some(prev) = self.arp_last_note.take() {
                        self.audio.send(AudioCommand::NoteOff { midi: prev });
                    }
                }
            }
            Message::ToggleMetronome(on) => self.metronome_on = on,
            Message::SetBpm(b) => {
                self.bpm = b;
                self.looper_duration = (60.0 / b as f64) * 16.0; // 4 bars of 4/4
            }
            Message::ToggleLooperRecord => {
                self.looper_recording = !self.looper_recording;
                if self.looper_recording {
                    self.looper_playing = true;
                }
            }
            Message::ToggleLooperPlay => {
                self.looper_playing = !self.looper_playing;
            }
            Message::ClearLooper => {
                self.looper_notes.clear();
                self.looper_open.clear();
                self.looper_triggered.clear();
                self.looper_recording = false;
                self.looper_playing = false;
            }
            // Theory
            Message::SelectScale(s) => self.scale_id = s,
            Message::SelectScaleRoot(r) => self.scale_root = r,
            Message::ToggleChordModeMinor(m) => self.chord_minor = m,
            Message::PlayChordPad(notes) => {
                for m in notes {
                    self.note_on_user(m, 0.78);
                }
            }
            Message::ReleaseChordPad(notes) => {
                for m in notes {
                    self.note_off_user(m);
                }
            }
            // Global
            Message::OctaveUp => self.octave = (self.octave + 1).min(2),
            Message::OctaveDown => self.octave = (self.octave - 1).max(-2),
            Message::TransposeUp => self.transpose = (self.transpose + 1).min(12),
            Message::TransposeDown => self.transpose = (self.transpose - 1).max(-12),
            Message::ToggleSustain(on) => {
                self.sustain = on;
                self.audio.send(AudioCommand::SetSustain(on));
            }
            Message::Panic => {
                self.active_notes.clear();
                self.held_keyboard.clear();
                self.audio.send(AudioCommand::Panic);
            }
            Message::ReconnectMidi => {
                if let Some(name) = self.midi_in.reconnect() {
                    self.status_msg = format!("חובר בקר MIDI: {name}");
                } else {
                    self.status_msg = "לא נמצאה מקלדת MIDI מחוברת".to_string();
                }
            }
            Message::SelectTheme(t) => self.theme_id = t,
            Message::SelectKeyStyle(k) => self.key_style = k,
        }
        Task::none()
    }

    pub fn view(&self) -> Element<'_, Message> {
        let pal = self.theme_id.palette();
        let km = build_keymap(self.octave, self.transpose);
        let mut extra: Vec<u8> = km.values().copied().collect();
        if let Some(s) = &self.song {
            for n in &s.notes {
                extra.push(n.midi);
            }
        }
        let (lo, hi) = piano_range(&extra);
        let scale_pcs = scale_pitch_classes(self.scale_root, self.scale_id);
        let held_vec: Vec<u8> = self.active_notes.iter().copied().collect();
        let chord = detect_chord(&held_vec);

        // 1. Top Transport & DAW Header
        let top_bar = self.view_top_bar(pal, chord.as_ref().map(|c| (c.label.as_str(), c.symbol.as_str())));

        // 2. Left/Right Docked Sidebar
        let sidebar = self.view_sidebar(pal);

        // 3. Center Stage (Waterfall + 88-Key Piano + Optional Seek Bar)
        let stage = PianoStage {
            palette: pal,
            key_style: self.key_style,
            lo,
            hi,
            active_notes: &self.active_notes,
            hint_notes: &self.hint_notes,
            scale_pcs,
            keymap: km,
            song: self.song.as_ref(),
            song_time: self.song_time,
            spectrum: &self.telemetry.spectrum,
            split_enabled: self.split_enabled,
            split_note: self.split_note,
            muted_tracks: &self.muted_tracks,
        }
        .view()
        .map(Message::Stage);

        let song_bar = if let Some(s) = &self.song {
            let dur = s.duration.max(1.0) as f32;
            row![
                text(&s.name).size(13).color(pal.text),
                Space::with_width(10),
                text(fmt_time(self.song_time)).size(12).color(pal.accent),
                slider(0.0..=dur, self.song_time as f32, Message::SeekSong).width(Length::Fill),
                text(fmt_time(s.duration)).size(12).color(pal.text_muted),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .padding([6, 12])
        } else {
            row![text("נגינה חופשית").size(13).color(pal.text_muted)].padding([6, 12])
        };

        let center_col = column![
            container(song_bar)
                .style(move |_| panel_style(pal, true))
                .width(Length::Fill),
            container(stage)
                .width(Length::Fill)
                .height(Length::Fill),
        ]
        .spacing(4)
        .width(Length::Fill)
        .height(Length::Fill);

        let body = row![
            container(sidebar)
                .width(Length::Fixed(370.0))
                .height(Length::Fill)
                .style(move |_| panel_style(pal, false)),
            center_col,
        ]
        .spacing(6)
        .height(Length::Fill);

        // Status Footer
        let footer = container(
            row![
                text(&self.status_msg).size(12).color(pal.text_muted),
                Space::with_width(Length::Fill),
                text(if self.telemetry.samples_loaded {
                    "🎹 Salamander Grand: טעון"
                } else {
                    "🎹 סינתזה פעילה"
                })
                .size(11)
                .color(pal.led_green),
                Space::with_width(12),
                text(format!(
                    "MIDI: {}",
                    self.midi_in.device_name.as_deref().unwrap_or("לא מחובר")
                ))
                .size(11)
                .color(if self.midi_in.device_name.is_some() {
                    pal.accent
                } else {
                    pal.text_muted
                }),
            ]
            .align_y(Alignment::Center),
        )
        .padding([4, 12])
        .style(move |_| panel_style(pal, true));

        container(column![top_bar, body, footer].spacing(6).padding(8))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_| container::Style {
                background: Some(Background::Color(pal.bg)),
                text_color: Some(pal.text),
                ..Default::default()
            })
            .into()
    }

    fn view_top_bar(&self, pal: DawPalette, chord: Option<(&str, &str)>) -> Element<'_, Message> {
        let chord_txt = if let Some((he, sym)) = chord {
            format!("{he}  ({sym})")
        } else if let Some(&m) = self.active_notes.iter().next() {
            note_name(m)
        } else {
            "—".to_string()
        };

        let bar = row![
            column![
                text("קלידים · KLIDIM STUDIO").size(16).color(pal.accent),
                text("100% Pure Rust DAW").size(10).color(pal.accent2),
            ],
            Space::with_width(10),
            daw_btn(
                if self.playing { "⏸ השהה" } else { "▶ נגן" },
                Message::PlayPause,
                pal,
                self.playing
            ),
            daw_btn("⏹ עצור", Message::StopSong, pal, false),
            daw_btn(
                if self.midi_recording { "⏺ עוצר MIDI" } else { "⏺ הקלט MIDI" },
                Message::ToggleMidiRecord,
                pal,
                self.midi_recording
            ),
            daw_btn(
                if self.telemetry.audio_recording { "🎙 עוצר WAV" } else { "🎙 הקלט WAV" },
                Message::ToggleAudioRecord,
                pal,
                self.telemetry.audio_recording
            ),
            daw_btn(
                if self.screen_recorder.is_some() { "⏹ עצור וידאו" } else { "🎬 הקלט מסך" },
                Message::ToggleScreenRecord,
                pal,
                self.screen_recorder.is_some()
            ),
            daw_btn("💾 ייצוא MIDI", Message::ExportMidi, pal, false),
            daw_btn("💿 ייצוא WAV", Message::ExportWav, pal, false),
            Space::with_width(Length::Fill),
            // Live Chord LED box
            container(
                column![
                    text("אקורד / צליל חי").size(10).color(pal.text_muted),
                    text(chord_txt).size(14).color(pal.accent),
                ]
                .align_x(Alignment::Center),
            )
            .padding([4, 12])
            .style(move |_| panel_style(pal, true)),
            // Octave & Transpose
            daw_btn("Oct-", Message::OctaveDown, pal, false),
            text(format!("אוקטבה {}", self.octave)).size(12).color(pal.text),
            daw_btn("Oct+", Message::OctaveUp, pal, false),
            daw_btn("Tr-", Message::TransposeDown, pal, false),
            text(format!("טרנספ׳ {}", self.transpose)).size(12).color(pal.text),
            daw_btn("Tr+", Message::TransposeUp, pal, false),
            daw_btn(
                if self.sustain { "Sustain ON" } else { "Sustain" },
                Message::ToggleSustain(!self.sustain),
                pal,
                self.sustain
            ),
            daw_btn("🔇 השתקה", Message::Panic, pal, false),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        container(bar)
            .padding([8, 12])
            .width(Length::Fill)
            .style(move |_| panel_style(pal, false))
            .into()
    }

    fn view_sidebar(&self, pal: DawPalette) -> Element<'_, Message> {
        let mut tab_row1 = row![].spacing(4);
        let mut tab_row2 = row![].spacing(4);
        for (i, &(t, lbl)) in SideTab::ALL.iter().enumerate() {
            let b = daw_btn(lbl, Message::SelectTab(t), pal, self.tab == t);
            if i < 4 {
                tab_row1 = tab_row1.push(b);
            } else {
                tab_row2 = tab_row2.push(b);
            }
        }

        let content: Element<'_, Message> = match self.tab {
            SideTab::Instruments => self.view_tab_instruments(pal),
            SideTab::Effects => self.view_tab_effects(pal),
            SideTab::Songs => self.view_tab_songs(pal),
            SideTab::Teacher => self.view_tab_teacher(pal),
            SideTab::AiStudio => self.view_tab_ai(pal),
            SideTab::DrumsLooper => self.view_tab_drums_looper(pal),
            SideTab::Theory => self.view_tab_theory(pal),
            SideTab::DesignHelp => self.view_tab_design(pal),
        };

        column![
            column![tab_row1, tab_row2].spacing(4).padding(8),
            scrollable(container(content).padding([4, 10])).height(Length::Fill),
        ]
        .into()
    }

    fn view_tab_instruments(&self, pal: DawPalette) -> Element<'_, Message> {
        let mut col = column![text("כלי נגינה (18 כלים)").size(14).color(pal.accent)].spacing(8);

        for chunk in INSTRUMENTS.chunks(2) {
            let mut r = row![].spacing(6);
            for inst in chunk {
                let active = self.instrument == inst.id;
                let label = format!("{} {}", inst.icon, inst.name);
                r = r.push(
                    button(text(label).size(12))
                        .on_press(Message::SelectInstrument(inst.id))
                        .width(Length::Fill)
                        .padding([7, 8])
                        .style(move |_, _| btn_style(pal, active)),
                );
            }
            col = col.push(r);
        }

        col = col.push(Space::with_height(8));
        col = col.push(text("שכבת צליל שנייה (Dual Layer)").size(13).color(pal.accent2));
        col = col.push(
            toggler(self.layer_enabled)
                .label("הפעל שכבה שנייה")
                .on_toggle(Message::ToggleLayer),
        );
        if self.layer_enabled {
            let names: Vec<&'static str> = INSTRUMENTS.iter().map(|i| i.name).collect();
            let cur = self.layer_instrument.info().name;
            col = col.push(pick_list(names, Some(cur), |picked| {
                let id = INSTRUMENTS
                    .iter()
                    .find(|i| i.name == picked)
                    .map(|i| i.id)
                    .unwrap_or(InstrumentId::Pad);
                Message::SelectLayerInstrument(id)
            }));
            col = col.push(slider_row("עוצמת שכבה", self.layer_mix, 0.1..=1.0, 0.05, Message::SetLayerMix, pal));
        }

        col = col.push(Space::with_height(8));
        col = col.push(text("פיצול מקלדת (Split Keyboard)").size(13).color(pal.led_amber));
        col = col.push(
            toggler(self.split_enabled)
                .label("פצל מקלדת (שמאל / ימין)")
                .on_toggle(Message::ToggleSplit),
        );
        if self.split_enabled {
            let names: Vec<&'static str> = INSTRUMENTS.iter().map(|i| i.name).collect();
            let cur = self.split_left_instrument.info().name;
            col = col.push(pick_list(names, Some(cur), |picked| {
                let id = INSTRUMENTS
                    .iter()
                    .find(|i| i.name == picked)
                    .map(|i| i.id)
                    .unwrap_or(InstrumentId::Bass);
                Message::SelectSplitLeft(id)
            }));
            col = col.push(slider_row(
                &format!("נקודת פיצול ({})", note_name(self.split_note)),
                self.split_note as f32,
                36.0..=84.0,
                1.0,
                |v| Message::SetSplitNote(v as u8),
                pal,
            ));
        }

        col = col.push(Space::with_height(8));
        col = col.push(text("סמפלר אישי ו-SoundFont").size(13).color(pal.accent));
        col = col.push(
            row![
                daw_btn("📦 טען SF2", Message::LoadSoundFont, pal, false),
                daw_btn("📂 טען אודיו", Message::LoadCustomSample, pal, false),
                daw_btn(
                    if self.telemetry.mic_recording { "⏹ עצור מיק׳" } else { "🎙 הקלט מיק׳" },
                    Message::ToggleMicRecord,
                    pal,
                    self.telemetry.mic_recording
                ),
            ]
            .spacing(6),
        );

        col.into()
    }

    fn view_tab_effects(&self, pal: DawPalette) -> Element<'_, Message> {
        column![
            row![
                text("מיקסר ואפקטים (Pro FX Rack)").size(14).color(pal.accent),
                Space::with_width(Length::Fill),
                daw_btn("איפוס", Message::ResetFx, pal, false),
            ],
            slider_row("עוצמה ראשית", self.fx.master_vol, 0.0..=3.0, 0.05, Message::SetMasterVol, pal),
            slider_row("בהירות (Lowpass)", self.fx.brightness, 0.05..=1.0, 0.02, Message::SetBrightness, pal),
            slider_row("הד (Reverb)", self.fx.reverb, 0.0..=1.0, 0.02, Message::SetReverb, pal),
            slider_row("אקו (Delay Mix)", self.fx.delay_mix, 0.0..=1.0, 0.02, Message::SetDelayMix, pal),
            slider_row("זמן אקו (ms)", self.fx.delay_ms, 80.0..=650.0, 10.0, Message::SetDelayMs, pal),
            slider_row("חזרות אקו", self.fx.delay_feedback, 0.0..=0.78, 0.02, Message::SetDelayFeedback, pal),
            slider_row("קורוס (Chorus)", self.fx.chorus, 0.0..=1.0, 0.02, Message::SetChorus, pal),
            slider_row("פייזר (Phaser)", self.fx.phaser, 0.0..=1.0, 0.02, Message::SetPhaser, pal),
            slider_row("חום / דיסטורשן", self.fx.drive, 0.0..=1.0, 0.02, Message::SetDrive, pal),
            text("אקולייזר 3-Band EQ").size(13).color(pal.accent2),
            slider_row("בס (Low dB)", self.fx.eq_low_db, -12.0..=12.0, 0.5, Message::SetEqLow, pal),
            slider_row("אמצע (Mid dB)", self.fx.eq_mid_db, -12.0..=12.0, 0.5, Message::SetEqMid, pal),
            slider_row("גבוהים (High dB)", self.fx.eq_high_db, -12.0..=12.0, 0.5, Message::SetEqHigh, pal),
            text("שליטה חיה (Wheels)").size(13).color(pal.led_amber),
            slider_row("Pitch Bend", self.pitch_bend, -2.0..=2.0, 0.05, Message::SetPitchBend, pal),
            slider_row("Mod Wheel (Vibrato)", self.mod_wheel, 0.0..=1.0, 0.02, Message::SetModWheel, pal),
        ]
        .spacing(8)
        .into()
    }

    fn view_tab_songs(&self, pal: DawPalette) -> Element<'_, Message> {
        let mut col = column![
            text("ספריית שירים וקבצי MIDI").size(14).color(pal.accent),
            row![
                daw_btn("📂 פתח MIDI", Message::OpenMidiFile, pal, false),
                daw_btn("🎧 המר MP3/אודיו ל-MIDI", Message::ConvertAudioToMidi, pal, false),
            ]
            .spacing(6),
            row![
                text("מהירות:").size(12).color(pal.text_muted),
                daw_btn("50%", Message::SetSpeed(0.5), pal, (self.speed - 0.5).abs() < 0.05),
                daw_btn("75%", Message::SetSpeed(0.75), pal, (self.speed - 0.75).abs() < 0.05),
                daw_btn("100%", Message::SetSpeed(1.0), pal, (self.speed - 1.0).abs() < 0.05),
                daw_btn("125%", Message::SetSpeed(1.25), pal, (self.speed - 1.25).abs() < 0.05),
            ]
            .spacing(4)
            .align_y(Alignment::Center),
            row![
                toggler(self.loop_song).label("חזרה (Loop)").on_toggle(Message::ToggleLoop),
                toggler(self.teacher_mode).label("מצב מורה").on_toggle(Message::ToggleTeacherMode),
            ]
            .spacing(12),
        ]
        .spacing(8);

        if let Some(s) = &self.song {
            let mut tr = row![text("ערוצים:").size(12).color(pal.text_muted)].spacing(6);
            for (i, t) in s.tracks.iter().enumerate() {
                let muted = self.muted_tracks.contains(&i);
                tr = tr.push(daw_btn(
                    &format!("{} ({})", t.name, if muted { "מושתק" } else { "פעיל" }),
                    Message::ToggleMuteTrack(i),
                    pal,
                    !muted,
                ));
            }
            col = col.push(tr);
        }

        col = col.push(text("שירים מובנים:").size(13).color(pal.accent2));
        for (i, bs) in BUILTIN_SONGS.iter().enumerate() {
            let active = self
                .song
                .as_ref()
                .map(|s| s.name == bs.title)
                .unwrap_or(false);
            col = col.push(
                button(text(bs.title).size(13))
                    .on_press(Message::SelectBuiltinSong(i))
                    .width(Length::Fill)
                    .padding([7, 10])
                    .style(move |_, _| btn_style(pal, active)),
            );
        }

        if !self.saved_recordings.is_empty() {
            col = col.push(text("הקלטות שלי:").size(13).color(pal.led_green));
            for (i, r) in self.saved_recordings.iter().enumerate() {
                col = col.push(daw_btn(&r.name, Message::LoadRecordedSong(i), pal, false));
            }
        }

        col.into()
    }

    fn view_tab_teacher(&self, pal: DawPalette) -> Element<'_, Message> {
        let mut col = column![
            text("מורה אישי ואימון שמיעה").size(14).color(pal.accent),
            container(text(&self.teacher_feedback).size(12).color(pal.text))
                .padding(8)
                .width(Length::Fill)
                .style(move |_| panel_style(pal, true)),
            text("תצוגת חמשה חיה (Grand Staff)").size(12).color(pal.text_muted),
            StaffView {
                palette: pal,
                active_notes: &self.active_notes,
                song: self.song.as_ref(),
                song_time: self.song_time,
            }
            .view(),
            text("שיעורים שלב אחרי שלב:").size(13).color(pal.accent2),
        ]
        .spacing(8);

        for (i, l) in LESSONS.iter().enumerate() {
            let stars = self.lesson_stars.get(l.id).copied().unwrap_or(0);
            let star_str = "⭐".repeat(stars as usize);
            let active = self.active_lesson_idx == Some(i);
            col = col.push(
                button(
                    row![
                        text(l.title).size(12),
                        Space::with_width(Length::Fill),
                        text(star_str).size(12),
                    ]
                    .align_y(Alignment::Center),
                )
                .on_press(Message::StartLesson(i))
                .width(Length::Fill)
                .padding([7, 10])
                .style(move |_, _| btn_style(pal, active)),
            );
        }

        col = col.push(Space::with_height(8));
        col = col.push(text("אימון שמיעה (Ear Training)").size(13).color(pal.led_amber));
        col = col.push(
            row![
                daw_btn("שאלת מרווח", Message::NewEarQuestion(EarQuizKind::Interval), pal, self.ear_kind == EarQuizKind::Interval),
                daw_btn("שאלת אקורד", Message::NewEarQuestion(EarQuizKind::Chord), pal, self.ear_kind == EarQuizKind::Chord),
                daw_btn("🔊 השמע שוב", Message::PlayEarQuestion, pal, false),
            ]
            .spacing(6),
        );
        col = col.push(text(&self.ear_feedback).size(12).color(pal.text));
        for (i, opt) in self.ear_question.options.iter().enumerate() {
            col = col.push(daw_btn(opt, Message::AnswerEarQuestion(i), pal, false));
        }

        col.into()
    }

    fn view_tab_ai(&self, pal: DawPalette) -> Element<'_, Message> {
        let mut col = column![
            text("סטודיו AI (מלחין + אלתור)").size(14).color(pal.accent),
            text("בחר סגנון הלחנה:").size(12).color(pal.text_muted),
        ]
        .spacing(8);

        for &st in AiStyle::ALL {
            col = col.push(daw_btn(
                st.name(),
                Message::SelectAiStyle(st),
                pal,
                self.ai_style == st,
            ));
        }

        col = col.push(slider_row(
            &format!("מספר תיבות ({})", self.ai_bars),
            self.ai_bars as f32,
            2.0..=16.0,
            2.0,
            |v| Message::SetAiBars(v as u8),
            pal,
        ));
        col = col.push(daw_btn("✨ הלחן יצירה חדשה", Message::GenerateAiSong, pal, true));
        col = col.push(Space::with_height(8));
        col = col.push(
            toggler(self.ai_jam_on)
                .label("תור ה-AI (אלתור משותף)")
                .on_toggle(Message::ToggleAiJam),
        );
        col = col.push(
            text("נגנו משפט מוזיקלי ועצרו לחצי שנייה — ה-AI יענה לכם בסגנון שבחרתם!")
                .size(11)
                .color(pal.text_muted),
        );

        col.into()
    }

    fn view_tab_drums_looper(&self, pal: DawPalette) -> Element<'_, Message> {
        let mut col = column![
            text("מכונת תופים, מקצבים ולופר").size(14).color(pal.accent),
            row![
                toggler(self.metronome_on)
                    .label("מטרונום")
                    .on_toggle(Message::ToggleMetronome),
                text(format!("BPM: {:.0}", self.bpm)).size(12).color(pal.accent),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
            slider(50.0..=200.0_f32, self.bpm, Message::SetBpm).step(1.0_f32),
            text("פאד תופים חי (16 Pads):").size(13).color(pal.accent2),
        ]
        .spacing(8);

        for chunk in DrumPadId::ALL.chunks(4) {
            let mut r = row![].spacing(6);
            for &pad in chunk {
                r = r.push(
                    button(text(pad.short()).size(11))
                        .on_press(Message::TriggerDrum(pad))
                        .width(Length::Fill)
                        .padding([10, 4])
                        .style(move |_, _| btn_style(pal, false)),
                );
            }
            col = col.push(r);
        }

        col = col.push(text("מקצב ליווי אוטומטי:").size(13).color(pal.accent));
        let mut rhy_row = row![].spacing(4);
        for (i, &r) in RhythmPattern::ALL.iter().enumerate() {
            rhy_row = rhy_row.push(daw_btn(r.name(), Message::SelectRhythm(r), pal, self.rhythm == r));
            if i == 3 {
                col = col.push(rhy_row);
                rhy_row = row![].spacing(4);
            }
        }
        col = col.push(rhy_row);

        col = col.push(text("ארפג׳יאטור (Arpeggiator):").size(13).color(pal.led_amber));
        let mut arp_row = row![].spacing(4);
        for &a in ArpMode::ALL {
            arp_row = arp_row.push(daw_btn(a.name(), Message::SelectArp(a), pal, self.arp_mode == a));
        }
        col = col.push(arp_row);

        col = col.push(Space::with_height(6));
        col = col.push(text("לופר 4 תיבות (Multi-track Looper):").size(13).color(pal.led_green));
        col = col.push(
            row![
                daw_btn(
                    if self.looper_recording { "⏹ עצור הקלטה" } else { "⏺ הקלט לופ" },
                    Message::ToggleLooperRecord,
                    pal,
                    self.looper_recording
                ),
                daw_btn(
                    if self.looper_playing { "⏸ השהה לופ" } else { "▶ נגן לופ" },
                    Message::ToggleLooperPlay,
                    pal,
                    self.looper_playing
                ),
                daw_btn("🗑 נקה", Message::ClearLooper, pal, false),
            ]
            .spacing(6),
        );
        col = col.push(
            text(format!("תווים בלופ: {}", self.looper_notes.len()))
                .size(11)
                .color(pal.text_muted),
        );

        col.into()
    }

    fn view_tab_theory(&self, pal: DawPalette) -> Element<'_, Message> {
        let mut col = column![
            text("תיאוריה, סולמות ומעגל הקווינטות").size(14).color(pal.accent),
            HarmonicWheel {
                palette: pal,
                selected_root: self.scale_root,
                active_notes: &self.active_notes,
            }
            .view()
            .map(Message::Wheel),
            text("הדגשת סולם על הקלידים:").size(13).color(pal.accent2),
        ]
        .spacing(8);

        let scale_names: Vec<&'static str> = ScaleId::ALL.iter().map(|s| s.name()).collect();
        col = col.push(pick_list(scale_names, Some(self.scale_id.name()), |picked| {
            let s = ScaleId::ALL
                .iter()
                .copied()
                .find(|x| x.name() == picked)
                .unwrap_or(ScaleId::None);
            Message::SelectScale(s)
        }));

        let root_names: Vec<&'static str> = HE_NAMES.to_vec();
        col = col.push(pick_list(
            root_names,
            Some(HE_NAMES[self.scale_root as usize]),
            |picked| {
                let idx = HE_NAMES.iter().position(|&n| n == picked).unwrap_or(0) as u8;
                Message::SelectScaleRoot(idx)
            },
        ));

        col = col.push(Space::with_height(6));
        col = col.push(
            row![
                text("פאד אקורדים דיאטוניים:").size(13).color(pal.led_amber),
                Space::with_width(Length::Fill),
                toggler(self.chord_minor)
                    .label("מינור")
                    .on_toggle(Message::ToggleChordModeMinor),
            ]
            .align_y(Alignment::Center),
        );

        let pads = build_chord_pads(self.scale_root, self.chord_minor);
        for pad in pads {
            let notes_on = pad.notes.clone();
            col = col.push(
                button(
                    row![
                        text(pad.label).size(12),
                        Space::with_width(Length::Fill),
                        text(pad.symbol).size(12).color(pal.accent),
                    ]
                    .align_y(Alignment::Center),
                )
                .on_press(Message::PlayChordPad(notes_on))
                .width(Length::Fill)
                .padding([7, 10])
                .style(move |_, _| btn_style(pal, false)),
            );
        }

        col.into()
    }

    fn view_tab_design(&self, pal: DawPalette) -> Element<'_, Message> {
        let mut col = column![
            text("ערכות נושא ועיצוב DAW").size(14).color(pal.accent),
        ]
        .spacing(8);

        for &t in ThemeId::ALL {
            col = col.push(daw_btn(t.name(), Message::SelectTheme(t), pal, self.theme_id == t));
        }

        col = col.push(text("סגנון קלידים:").size(13).color(pal.accent2));
        for &k in KeyStyle::ALL {
            col = col.push(daw_btn(k.name(), Message::SelectKeyStyle(k), pal, self.key_style == k));
        }

        col = col.push(Space::with_height(8));
        col = col.push(daw_btn("🔌 חפש בקר MIDI מחדש", Message::ReconnectMidi, pal, false));

        col = col.push(Space::with_height(8));
        col = col.push(text("קיצורי מקלדת:").size(13).color(pal.led_amber));
        col = col.push(
            text("• שורות Z / A / Q / 1 הן 4 אוקטבות משמאל לימין\n• Shift + מקש = קליד שחור (דיאז)\n• רווח (Space) = דוושת Sustain\n• חצים שמאל/ימין = הזזת אוקטבה\n• חצים למעלה/למטה = טרנספוזיציה\n• Esc = השתקת כל הצלילים")
                .size(12)
                .color(pal.text_muted),
        );

        col.into()
    }
}

fn slider_row<'a>(
    label: &str,
    val: f32,
    range: std::ops::RangeInclusive<f32>,
    step: f32,
    on_change: impl Fn(f32) -> Message + 'a,
    pal: DawPalette,
) -> Element<'a, Message> {
    column![
        row![
            text(label.to_string()).size(12).color(pal.text),
            Space::with_width(Length::Fill),
            text(format!("{:.2}", val)).size(11).color(pal.accent),
        ],
        slider(range, val, on_change).step(step),
    ]
    .spacing(2)
    .into()
}

fn daw_btn<'a>(
    label: &str,
    msg: Message,
    pal: DawPalette,
    active: bool,
) -> Element<'a, Message> {
    button(text(label.to_string()).size(12))
        .on_press(msg)
        .padding([6, 10])
        .style(move |_, _| btn_style(pal, active))
        .into()
}

fn btn_style(pal: DawPalette, active: bool) -> button::Style {
    button::Style {
        background: Some(Background::Color(if active {
            pal.accent
        } else {
            pal.panel_alt
        })),
        text_color: if active {
            Color::from_rgb8(10, 13, 20)
        } else {
            pal.text
        },
        border: Border {
            color: if active { pal.accent } else { pal.border },
            width: 1.0,
            radius: 6.0.into(),
        },
        ..Default::default()
    }
}

fn panel_style(pal: DawPalette, alt: bool) -> container::Style {
    container::Style {
        background: Some(Background::Color(if alt { pal.panel_alt } else { pal.panel })),
        border: Border {
            color: pal.border,
            width: 1.0,
            radius: 8.0.into(),
        },
        ..Default::default()
    }
}

fn find_samples_dir() -> Option<PathBuf> {
    let candidates = [
        PathBuf::from("assets/samples"),
        PathBuf::from("src/renderer/public/samples"),
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/samples"),
    ];
    candidates.into_iter().find(|p| p.exists())
}

enum SpecialKey {
    Space,
    OctDown,
    OctUp,
    TransUp,
    TransDown,
    Panic,
}

fn handle_special_key(p: Physical) -> Option<SpecialKey> {
    let Physical::Code(code) = p else {
        return None;
    };
    use keyboard::key::Code;
    match code {
        Code::Space => Some(SpecialKey::Space),
        Code::ArrowLeft => Some(SpecialKey::OctDown),
        Code::ArrowRight => Some(SpecialKey::OctUp),
        Code::ArrowUp => Some(SpecialKey::TransUp),
        Code::ArrowDown => Some(SpecialKey::TransDown),
        Code::Escape => Some(SpecialKey::Panic),
        _ => None,
    }
}

fn physical_to_code(p: Physical) -> Option<&'static str> {
    let Physical::Code(code) = p else {
        return None;
    };
    use keyboard::key::Code;
    Some(match code {
        Code::Digit1 => "Digit1",
        Code::Digit2 => "Digit2",
        Code::Digit3 => "Digit3",
        Code::Digit4 => "Digit4",
        Code::Digit5 => "Digit5",
        Code::Digit6 => "Digit6",
        Code::Digit7 => "Digit7",
        Code::Digit8 => "Digit8",
        Code::Digit9 => "Digit9",
        Code::Digit0 => "Digit0",
        Code::Minus => "Minus",
        Code::Equal => "Equal",
        Code::KeyQ => "KeyQ",
        Code::KeyW => "KeyW",
        Code::KeyE => "KeyE",
        Code::KeyR => "KeyR",
        Code::KeyT => "KeyT",
        Code::KeyY => "KeyY",
        Code::KeyU => "KeyU",
        Code::KeyI => "KeyI",
        Code::KeyO => "KeyO",
        Code::KeyP => "KeyP",
        Code::BracketLeft => "BracketLeft",
        Code::BracketRight => "BracketRight",
        Code::KeyA => "KeyA",
        Code::KeyS => "KeyS",
        Code::KeyD => "KeyD",
        Code::KeyF => "KeyF",
        Code::KeyG => "KeyG",
        Code::KeyH => "KeyH",
        Code::KeyJ => "KeyJ",
        Code::KeyK => "KeyK",
        Code::KeyL => "KeyL",
        Code::Semicolon => "Semicolon",
        Code::Quote => "Quote",
        Code::KeyZ => "KeyZ",
        Code::KeyX => "KeyX",
        Code::KeyC => "KeyC",
        Code::KeyV => "KeyV",
        Code::KeyB => "KeyB",
        Code::KeyN => "KeyN",
        Code::KeyM => "KeyM",
        Code::Comma => "Comma",
        Code::Period => "Period",
        Code::Slash => "Slash",
        _ => return None,
    })
}
