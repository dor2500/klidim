use crate::instruments::{DrumPadId, InstrumentId};
use crate::music::midi_to_freq;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use rustfft::{num_complex::Complex, FftPlanner};
use rustysynth::{SoundFont, Synthesizer, SynthesizerSettings};
use std::collections::HashMap;
use std::f32::consts::TAU;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::DecoderOptions;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

#[derive(Debug, Clone)]
pub struct FxSettings {
    pub master_vol: f32,
    pub reverb: f32,
    pub delay_mix: f32,
    pub delay_ms: f32,
    pub delay_feedback: f32,
    pub chorus: f32,
    pub phaser: f32,
    pub drive: f32,
    pub brightness: f32,
    pub eq_low_db: f32,
    pub eq_mid_db: f32,
    pub eq_high_db: f32,
}

impl Default for FxSettings {
    fn default() -> Self {
        Self {
            master_vol: 1.25,
            reverb: 0.24,
            delay_mix: 0.0,
            delay_ms: 280.0,
            delay_feedback: 0.35,
            chorus: 0.12,
            phaser: 0.0,
            drive: 0.0,
            brightness: 0.88,
            eq_low_db: 0.0,
            eq_mid_db: 0.0,
            eq_high_db: 0.0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct AudioTelemetry {
    pub spectrum: [f32; 32],
    pub peak_l: f32,
    pub peak_r: f32,
    pub samples_loaded: bool,
    pub sf2_name: Option<String>,
    pub custom_sample_name: Option<String>,
    pub mic_recording: bool,
    pub audio_recording: bool,
    pub recorded_audio_secs: f32,
}

impl Default for AudioTelemetry {
    fn default() -> Self {
        Self {
            spectrum: [0.0; 32],
            peak_l: 0.0,
            peak_r: 0.0,
            samples_loaded: false,
            sf2_name: None,
            custom_sample_name: None,
            mic_recording: false,
            audio_recording: false,
            recorded_audio_secs: 0.0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct SampleData {
    pub root_midi: u8,
    pub sample_rate: u32,
    pub samples: Vec<f32>, // mono normalized
}

pub enum AudioCommand {
    NoteOn {
        midi: u8,
        velocity: f32,
        instrument: InstrumentId,
        layer_instrument: Option<InstrumentId>,
        layer_mix: f32,
        split_enabled: bool,
        split_note: u8,
        split_left_instrument: InstrumentId,
    },
    NoteOff {
        midi: u8,
    },
    SetSustain(bool),
    SetPitchBend(f32), // -2.0 .. +2.0 semitones
    SetModWheel(f32),  // 0.0 .. 1.0
    Panic,
    UpdateFx(FxSettings),
    TriggerDrum {
        pad: DrumPadId,
        velocity: f32,
    },
    MetronomeClick {
        accent: bool,
    },
    LoadedPianoSamples(Vec<SampleData>),
    LoadedCustomSample {
        name: String,
        sample: SampleData,
    },
    LoadedSoundFont {
        name: String,
        sf2_bytes: Vec<u8>,
    },
    SetAudioRecord(bool),
}

pub struct AudioEngine {
    tx: Sender<AudioCommand>,
    pub telemetry: Arc<Mutex<AudioTelemetry>>,
    pub recorded_pcm: Arc<Mutex<Vec<f32>>>, // interleaved stereo
    pub sample_rate: u32,
    _out_stream: Option<cpal::Stream>,
    mic_stream: Arc<Mutex<Option<cpal::Stream>>>,
    mic_buf: Arc<Mutex<Vec<f32>>>,
    mic_rate: Arc<Mutex<u32>>,
}

impl AudioEngine {
    pub fn new(samples_dir: Option<PathBuf>) -> Self {
        let (tx, rx) = mpsc::channel::<AudioCommand>();
        let telemetry = Arc::new(Mutex::new(AudioTelemetry::default()));
        let recorded_pcm = Arc::new(Mutex::new(Vec::<f32>::new()));

        let host = cpal::default_host();
        let mut sample_rate = 44100u32;
        let out_stream = if let Some(device) = host.default_output_device() {
            if let Ok(config) = device.default_output_config() {
                sample_rate = config.sample_rate().0;
                let channels = config.channels() as usize;
                let tel = Arc::clone(&telemetry);
                let rec = Arc::clone(&recorded_pcm);
                let mut state = EngineState::new(sample_rate as f32, rx, tel, rec);

                let stream_config: cpal::StreamConfig = config.into();
                match device.build_output_stream(
                    &stream_config,
                    move |data: &mut [f32], _| {
                        state.process_block(data, channels);
                    },
                    |err| {
                        eprintln!("Audio stream error: {err}");
                    },
                    None,
                ) {
                    Ok(s) => {
                        let _ = s.play();
                        Some(s)
                    }
                    Err(e) => {
                        eprintln!("Failed to build audio stream: {e}");
                        None
                    }
                }
            } else {
                None
            }
        } else {
            None
        };

        // Load Salamander piano samples in background (disk dir or embedded fallback)
        let tx_samples = tx.clone();
        let tel_samples = Arc::clone(&telemetry);
        std::thread::spawn(move || {
            let mut loaded = samples_dir
                .as_deref()
                .map(load_salamander_samples)
                .unwrap_or_default();
            if loaded.is_empty() {
                loaded = load_embedded_salamander_samples();
            }
            if !loaded.is_empty() {
                let _ = tx_samples.send(AudioCommand::LoadedPianoSamples(loaded));
                if let Ok(mut t) = tel_samples.lock() {
                    t.samples_loaded = true;
                }
            }
        });

        Self {
            tx,
            telemetry,
            recorded_pcm,
            sample_rate,
            _out_stream: out_stream,
            mic_stream: Arc::new(Mutex::new(None)),
            mic_buf: Arc::new(Mutex::new(Vec::new())),
            mic_rate: Arc::new(Mutex::new(44100)),
        }
    }

    pub fn send(&self, cmd: AudioCommand) {
        let _ = self.tx.send(cmd);
    }

    pub fn load_custom_audio_file(&self, path: &Path) -> Result<(), String> {
        let decoded = decode_audio_file_mono(path)?;
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("דגימה")
            .to_string();
        if let Ok(mut t) = self.telemetry.lock() {
            t.custom_sample_name = Some(name.clone());
        }
        self.send(AudioCommand::LoadedCustomSample {
            name,
            sample: SampleData {
                root_midi: 60,
                sample_rate: decoded.sample_rate,
                samples: decoded.samples,
            },
        });
        Ok(())
    }

    pub fn load_soundfont_file(&self, path: &Path) -> Result<(), String> {
        let bytes = std::fs::read(path).map_err(|e| format!("שגיאה בקריאת SoundFont: {e}"))?;
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("SoundFont.sf2")
            .to_string();
        // Validate SF2 before sending
        let mut cursor = std::io::Cursor::new(&bytes);
        SoundFont::new(&mut cursor).map_err(|e| format!("קובץ SF2 לא תקין: {e:?}"))?;
        if let Ok(mut t) = self.telemetry.lock() {
            t.sf2_name = Some(name.clone());
        }
        self.send(AudioCommand::LoadedSoundFont {
            name,
            sf2_bytes: bytes,
        });
        Ok(())
    }

    pub fn start_mic_record(&self) -> Result<(), String> {
        let host = cpal::default_host();
        let device = host
            .default_input_device()
            .ok_or_else(|| "לא נמצא מיקרופון מחובר".to_string())?;
        let config = device
            .default_input_config()
            .map_err(|e| format!("שגיאת הגדרת מיקרופון: {e}"))?;
        let sr = config.sample_rate().0;
        let ch = config.channels() as usize;
        if let Ok(mut r) = self.mic_rate.lock() {
            *r = sr;
        }
        if let Ok(mut b) = self.mic_buf.lock() {
            b.clear();
        }
        let buf_clone = Arc::clone(&self.mic_buf);
        let stream_cfg: cpal::StreamConfig = config.into();
        let stream = device
            .build_input_stream(
                &stream_cfg,
                move |data: &[f32], _| {
                    if let Ok(mut b) = buf_clone.lock() {
                        for frame in data.chunks(ch) {
                            let mono = frame.iter().sum::<f32>() / ch as f32;
                            b.push(mono);
                        }
                    }
                },
                |e| eprintln!("Mic error: {e}"),
                None,
            )
            .map_err(|e| format!("נכשל בהפעלת המיקרופון: {e}"))?;
        stream
            .play()
            .map_err(|e| format!("נכשל בהקלטת מיקרופון: {e}"))?;
        if let Ok(mut guard) = self.mic_stream.lock() {
            *guard = Some(stream);
        }
        if let Ok(mut t) = self.telemetry.lock() {
            t.mic_recording = true;
        }
        Ok(())
    }

    pub fn stop_mic_record(&self) -> Result<(), String> {
        if let Ok(mut guard) = self.mic_stream.lock() {
            *guard = None;
        }
        if let Ok(mut t) = self.telemetry.lock() {
            t.mic_recording = false;
        }
        let mut raw = if let Ok(b) = self.mic_buf.lock() {
            b.clone()
        } else {
            Vec::new()
        };
        if raw.len() < 1000 {
            return Err("ההקלטה קצרה מדי".to_string());
        }
        // Trim leading silence and normalize
        let threshold = 0.015;
        let start = raw.iter().position(|s| s.abs() > threshold).unwrap_or(0);
        raw = raw[start..].to_vec();
        let peak = raw.iter().map(|s| s.abs()).fold(0.0_f32, f32::max);
        if peak > 0.001 {
            let gain = 0.9 / peak;
            for s in &mut raw {
                *s *= gain;
            }
        }
        let sr = self.mic_rate.lock().map(|r| *r).unwrap_or(44100);
        let name = "הקלטת מיקרופון".to_string();
        if let Ok(mut t) = self.telemetry.lock() {
            t.custom_sample_name = Some(name.clone());
        }
        self.send(AudioCommand::LoadedCustomSample {
            name,
            sample: SampleData {
                root_midi: 60,
                sample_rate: sr,
                samples: raw,
            },
        });
        Ok(())
    }

    pub fn start_audio_record(&self) {
        if let Ok(mut pcm) = self.recorded_pcm.lock() {
            pcm.clear();
        }
        self.send(AudioCommand::SetAudioRecord(true));
    }

    pub fn stop_audio_record(&self) {
        self.send(AudioCommand::SetAudioRecord(false));
    }

    pub fn export_wav(&self, path: &Path) -> Result<usize, String> {
        let pcm = self
            .recorded_pcm
            .lock()
            .map_err(|_| "שגיאה בגישה להקלטה".to_string())?
            .clone();
        if pcm.is_empty() {
            return Err("אין אודיו מוקלט לשמירה".to_string());
        }
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: self.sample_rate,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut writer =
            hound::WavWriter::create(path, spec).map_err(|e| format!("שגיאה ביצירת WAV: {e}"))?;
        for &s in &pcm {
            let clamped = (s * 32767.0).clamp(-32767.0, 32767.0) as i16;
            writer
                .write_sample(clamped)
                .map_err(|e| format!("שגיאת כתיבה: {e}"))?;
        }
        writer
            .finalize()
            .map_err(|e| format!("שגיאה בסגירת WAV: {e}"))?;
        Ok(pcm.len() / 2)
    }
}

struct Voice {
    active: bool,
    midi: u8,
    velocity: f32,
    instrument: InstrumentId,
    held: bool,
    sustained: bool,
    phase: f32,
    phase2: f32,
    phase3: f32,
    mod_phase: f32,
    env: f32,
    env_stage: EnvStage,
    time_in_stage: f32,
    sample_pos: f64,
    sample_idx: usize,
    sample_ratio: f64,
    lp_state: f32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum EnvStage {
    Attack,
    Decay,
    Sustain,
    Release,
}

impl Default for Voice {
    fn default() -> Self {
        Self {
            active: false,
            midi: 60,
            velocity: 0.8,
            instrument: InstrumentId::Piano,
            held: false,
            sustained: false,
            phase: 0.0,
            phase2: 0.0,
            phase3: 0.0,
            mod_phase: 0.0,
            env: 0.0,
            env_stage: EnvStage::Attack,
            time_in_stage: 0.0,
            sample_pos: 0.0,
            sample_idx: 0,
            sample_ratio: 1.0,
            lp_state: 0.0,
        }
    }
}

struct DrumVoice {
    active: bool,
    pad: DrumPadId,
    velocity: f32,
    time: f32,
    phase: f32,
    rng_state: u32,
}

impl Default for DrumVoice {
    fn default() -> Self {
        Self {
            active: false,
            pad: DrumPadId::Kick,
            velocity: 1.0,
            time: 0.0,
            phase: 0.0,
            rng_state: 1234567,
        }
    }
}

struct CombFilter {
    buf: Vec<f32>,
    idx: usize,
    filter_store: f32,
}

impl CombFilter {
    fn new(size: usize) -> Self {
        Self {
            buf: vec![0.0; size.max(1)],
            idx: 0,
            filter_store: 0.0,
        }
    }
    fn process(&mut self, input: f32, feedback: f32, damp: f32) -> f32 {
        let out = self.buf[self.idx];
        self.filter_store = out * (1.0 - damp) + self.filter_store * damp;
        self.buf[self.idx] = input + self.filter_store * feedback;
        self.idx = (self.idx + 1) % self.buf.len();
        out
    }
}

struct AllpassFilter {
    buf: Vec<f32>,
    idx: usize,
}

impl AllpassFilter {
    fn new(size: usize) -> Self {
        Self {
            buf: vec![0.0; size.max(1)],
            idx: 0,
        }
    }
    fn process(&mut self, input: f32) -> f32 {
        let bufout = self.buf[self.idx];
        let out = -input + bufout;
        self.buf[self.idx] = input + bufout * 0.5;
        self.idx = (self.idx + 1) % self.buf.len();
        out
    }
}

struct EngineState {
    sr: f32,
    rx: Receiver<AudioCommand>,
    telemetry: Arc<Mutex<AudioTelemetry>>,
    recorded_pcm: Arc<Mutex<Vec<f32>>>,
    audio_recording: bool,
    voices: Vec<Voice>,
    drums: Vec<DrumVoice>,
    sustain: bool,
    pitch_bend: f32,
    mod_wheel: f32,
    fx: FxSettings,
    piano_samples: Vec<SampleData>,
    custom_sample: Option<SampleData>,
    sf2_synth: Option<Synthesizer>,
    // FX buffers
    delay_l: Vec<f32>,
    delay_r: Vec<f32>,
    delay_idx: usize,
    chorus_l: Vec<f32>,
    chorus_r: Vec<f32>,
    chorus_idx: usize,
    chorus_lfo: f32,
    phaser_lfo: f32,
    phaser_ap_l: [f32; 4],
    phaser_ap_r: [f32; 4],
    combs_l: Vec<CombFilter>,
    combs_r: Vec<CombFilter>,
    allpass_l: Vec<AllpassFilter>,
    allpass_r: Vec<AllpassFilter>,
    // EQ / Brightness states
    eq_low_l: f32,
    eq_low_r: f32,
    eq_high_l: f32,
    eq_high_r: f32,
    bright_l: f32,
    bright_r: f32,
    // FFT spectrum analysis
    fft_buf: Vec<f32>,
    fft_planner: FftPlanner<f32>,
    tel_counter: usize,
    peak_l: f32,
    peak_r: f32,
    // Metronome click state
    click_env: f32,
    click_phase: f32,
    click_freq: f32,
}

impl EngineState {
    fn new(
        sr: f32,
        rx: Receiver<AudioCommand>,
        telemetry: Arc<Mutex<AudioTelemetry>>,
        recorded_pcm: Arc<Mutex<Vec<f32>>>,
    ) -> Self {
        let scale = sr / 44100.0;
        let combs_l = [1116, 1188, 1277, 1356]
            .iter()
            .map(|&s| CombFilter::new((s as f32 * scale) as usize))
            .collect();
        let combs_r = [1139, 1211, 1300, 1379]
            .iter()
            .map(|&s| CombFilter::new((s as f32 * scale) as usize))
            .collect();
        let allpass_l = [556, 441]
            .iter()
            .map(|&s| AllpassFilter::new((s as f32 * scale) as usize))
            .collect();
        let allpass_r = [579, 464]
            .iter()
            .map(|&s| AllpassFilter::new((s as f32 * scale) as usize))
            .collect();

        Self {
            sr,
            rx,
            telemetry,
            recorded_pcm,
            audio_recording: false,
            voices: (0..64).map(|_| Voice::default()).collect(),
            drums: (0..16).map(|_| DrumVoice::default()).collect(),
            sustain: false,
            pitch_bend: 0.0,
            mod_wheel: 0.0,
            fx: FxSettings::default(),
            piano_samples: Vec::new(),
            custom_sample: None,
            sf2_synth: None,
            delay_l: vec![0.0; (sr * 1.2) as usize],
            delay_r: vec![0.0; (sr * 1.2) as usize],
            delay_idx: 0,
            chorus_l: vec![0.0; (sr * 0.06) as usize],
            chorus_r: vec![0.0; (sr * 0.06) as usize],
            chorus_idx: 0,
            chorus_lfo: 0.0,
            phaser_lfo: 0.0,
            phaser_ap_l: [0.0; 4],
            phaser_ap_r: [0.0; 4],
            combs_l,
            combs_r,
            allpass_l,
            allpass_r,
            eq_low_l: 0.0,
            eq_low_r: 0.0,
            eq_high_l: 0.0,
            eq_high_r: 0.0,
            bright_l: 0.0,
            bright_r: 0.0,
            fft_buf: Vec::with_capacity(512),
            fft_planner: FftPlanner::new(),
            tel_counter: 0,
            peak_l: 0.0,
            peak_r: 0.0,
            click_env: 0.0,
            click_phase: 0.0,
            click_freq: 1200.0,
        }
    }

    fn spawn_voice(&mut self, midi: u8, velocity: f32, instrument: InstrumentId) {
        if instrument == InstrumentId::SoundFont {
            if let Some(synth) = &mut self.sf2_synth {
                synth.note_on(0, midi as i32, (velocity * 127.0).clamp(1.0, 127.0) as i32);
                return;
            }
        }

        // Find free or oldest voice
        let idx = self
            .voices
            .iter()
            .position(|v| !v.active)
            .unwrap_or_else(|| {
                self.voices
                    .iter()
                    .enumerate()
                    .min_by(|(_, a), (_, b)| a.env.partial_cmp(&b.env).unwrap_or(std::cmp::Ordering::Equal))
                    .map(|(i, _)| i)
                    .unwrap_or(0)
            });

        let mut sample_idx = 0;
        let mut sample_ratio = 1.0;

        if instrument == InstrumentId::Piano && !self.piano_samples.is_empty() {
            let mut best_i = 0;
            let mut best_dist = i32::MAX;
            for (i, s) in self.piano_samples.iter().enumerate() {
                let d = (s.root_midi as i32 - midi as i32).abs();
                if d < best_dist {
                    best_dist = d;
                    best_i = i;
                }
            }
            sample_idx = best_i;
            let s = &self.piano_samples[best_i];
            let semitones = midi as f64 - s.root_midi as f64;
            sample_ratio = 2.0_f64.powf(semitones / 12.0) * (s.sample_rate as f64 / self.sr as f64);
        } else if instrument == InstrumentId::Custom {
            if let Some(s) = &self.custom_sample {
                let semitones = midi as f64 - s.root_midi as f64;
                sample_ratio = 2.0_f64.powf(semitones / 12.0) * (s.sample_rate as f64 / self.sr as f64);
            }
        }

        self.voices[idx] = Voice {
            active: true,
            midi,
            velocity: velocity.clamp(0.05, 1.0),
            instrument,
            held: true,
            sustained: false,
            phase: 0.0,
            phase2: 0.0,
            phase3: 0.0,
            mod_phase: 0.0,
            env: 0.0,
            env_stage: EnvStage::Attack,
            time_in_stage: 0.0,
            sample_pos: 0.0,
            sample_idx,
            sample_ratio,
            lp_state: 0.0,
        };
    }

    fn handle_commands(&mut self) {
        while let Ok(cmd) = self.rx.try_recv() {
            match cmd {
                AudioCommand::NoteOn {
                    midi,
                    velocity,
                    instrument,
                    layer_instrument,
                    layer_mix,
                    split_enabled,
                    split_note,
                    split_left_instrument,
                } => {
                    let chosen = if split_enabled && midi < split_note {
                        split_left_instrument
                    } else {
                        instrument
                    };
                    self.spawn_voice(midi, velocity, chosen);
                    if !split_enabled || midi >= split_note {
                        if let Some(layer) = layer_instrument {
                            if layer != chosen {
                                self.spawn_voice(midi, velocity * layer_mix.clamp(0.1, 1.0), layer);
                            }
                        }
                    }
                }
                AudioCommand::NoteOff { midi } => {
                    if let Some(synth) = &mut self.sf2_synth {
                        synth.note_off(0, midi as i32);
                    }
                    for v in &mut self.voices {
                        if v.active && v.midi == midi && v.held {
                            v.held = false;
                            if self.sustain {
                                v.sustained = true;
                            } else {
                                v.env_stage = EnvStage::Release;
                                v.time_in_stage = 0.0;
                            }
                        }
                    }
                }
                AudioCommand::SetSustain(on) => {
                    self.sustain = on;
                    if !on {
                        for v in &mut self.voices {
                            if v.active && !v.held && v.sustained {
                                v.sustained = false;
                                v.env_stage = EnvStage::Release;
                                v.time_in_stage = 0.0;
                            }
                        }
                    }
                }
                AudioCommand::SetPitchBend(pb) => self.pitch_bend = pb.clamp(-2.0, 2.0),
                AudioCommand::SetModWheel(mw) => self.mod_wheel = mw.clamp(0.0, 1.0),
                AudioCommand::Panic => {
                    for v in &mut self.voices {
                        v.active = false;
                    }
                    if let Some(synth) = &mut self.sf2_synth {
                        synth.note_off_all(true);
                    }
                }
                AudioCommand::UpdateFx(fx) => self.fx = fx,
                AudioCommand::TriggerDrum { pad, velocity } => {
                    let idx = self
                        .drums
                        .iter()
                        .position(|d| !d.active)
                        .unwrap_or(0);
                    self.drums[idx] = DrumVoice {
                        active: true,
                        pad,
                        velocity: velocity.clamp(0.1, 1.0),
                        time: 0.0,
                        phase: 0.0,
                        rng_state: 0x9E37_79B9 ^ (idx as u32),
                    };
                }
                AudioCommand::MetronomeClick { accent } => {
                    self.click_env = if accent { 0.85 } else { 0.55 };
                    self.click_phase = 0.0;
                    self.click_freq = if accent { 1600.0 } else { 1050.0 };
                }
                AudioCommand::LoadedPianoSamples(s) => {
                    self.piano_samples = s;
                }
                AudioCommand::LoadedCustomSample { sample, .. } => {
                    self.custom_sample = Some(sample);
                }
                AudioCommand::LoadedSoundFont { sf2_bytes, .. } => {
                    let mut cursor = std::io::Cursor::new(sf2_bytes);
                    if let Ok(sf) = SoundFont::new(&mut cursor) {
                        let settings = SynthesizerSettings::new(self.sr as i32);
                        if let Ok(synth) = Synthesizer::new(&Arc::new(sf), &settings) {
                            self.sf2_synth = Some(synth);
                        }
                    }
                }
                AudioCommand::SetAudioRecord(on) => {
                    self.audio_recording = on;
                    if let Ok(mut t) = self.telemetry.lock() {
                        t.audio_recording = on;
                    }
                }
            }
        }
    }

    fn process_block(&mut self, output: &mut [f32], channels: usize) {
        self.handle_commands();
        let frames = output.len() / channels;
        let dt = 1.0 / self.sr;

        // Render SoundFont if active
        let mut sf_l = vec![0.0_f32; frames];
        let mut sf_r = vec![0.0_f32; frames];
        if let Some(synth) = &mut self.sf2_synth {
            synth.render(&mut sf_l, &mut sf_r);
        }

        let pb_ratio = 2.0_f32.powf(self.pitch_bend / 12.0);
        let mod_vib = self.mod_wheel * 0.015;

        let mut rec_batch = if self.audio_recording {
            Vec::with_capacity(frames * 2)
        } else {
            Vec::new()
        };

        for f in 0..frames {
            let mut sum_l = sf_l[f] * 0.7;
            let mut sum_r = sf_r[f] * 0.7;

            // Render polyphonic voices
            for v in &mut self.voices {
                if !v.active {
                    continue;
                }
                let is_sampled = (v.instrument == InstrumentId::Piano && !self.piano_samples.is_empty())
                    || (v.instrument == InstrumentId::Custom && self.custom_sample.is_some());
                let (attack, decay, sustain_lvl, release) = if is_sampled {
                    (0.001, 0.05, 1.0, 0.45)
                } else {
                    voice_adsr(v.instrument)
                };
                v.time_in_stage += dt;

                match v.env_stage {
                    EnvStage::Attack => {
                        v.env = if attack <= 0.0005 {
                            1.0
                        } else {
                            (v.time_in_stage / attack).min(1.0)
                        };
                        if v.time_in_stage >= attack {
                            v.env_stage = EnvStage::Decay;
                            v.time_in_stage = 0.0;
                        }
                    }
                    EnvStage::Decay => {
                        let t = (v.time_in_stage / decay.max(0.001)).min(1.0);
                        v.env = 1.0 + (sustain_lvl - 1.0) * t;
                        if v.time_in_stage >= decay {
                            v.env_stage = EnvStage::Sustain;
                            v.time_in_stage = 0.0;
                        }
                    }
                    EnvStage::Sustain => {
                        v.env = sustain_lvl;
                        if sustain_lvl <= 0.001 {
                            v.active = false;
                            continue;
                        }
                    }
                    EnvStage::Release => {
                        let t = (v.time_in_stage / release.max(0.005)).min(1.0);
                        v.env *= 1.0 - (dt / release.max(0.005)).min(0.99);
                        if t >= 1.0 || v.env < 0.0005 {
                            v.active = false;
                            continue;
                        }
                    }
                }

                let mut sample = 0.0_f32;
                let base_freq = midi_to_freq(v.midi) * pb_ratio;
                let vib = if mod_vib > 0.0001 || v.instrument == InstrumentId::Flute {
                    let depth = mod_vib + if v.instrument == InstrumentId::Flute { 0.005 } else { 0.0 };
                    1.0 + depth * (v.mod_phase * TAU).sin()
                } else {
                    1.0
                };
                v.mod_phase = (v.mod_phase + 5.2 * dt) % 1.0;
                let freq = base_freq * vib;

                if v.instrument == InstrumentId::Piano && !self.piano_samples.is_empty() {
                    let sd = &self.piano_samples[v.sample_idx];
                    let pos = v.sample_pos;
                    let idx = pos as usize;
                    if idx + 1 < sd.samples.len() {
                        let frac = (pos - idx as f64) as f32;
                        sample = sd.samples[idx] * (1.0 - frac) + sd.samples[idx + 1] * frac;
                        v.sample_pos += v.sample_ratio * pb_ratio as f64;
                    } else {
                        v.active = false;
                        continue;
                    }
                } else if v.instrument == InstrumentId::Custom {
                    if let Some(sd) = &self.custom_sample {
                        let pos = v.sample_pos;
                        let idx = pos as usize;
                        if idx + 1 < sd.samples.len() {
                            let frac = (pos - idx as f64) as f32;
                            sample = sd.samples[idx] * (1.0 - frac) + sd.samples[idx + 1] * frac;
                            v.sample_pos += v.sample_ratio * pb_ratio as f64;
                        } else {
                            v.active = false;
                            continue;
                        }
                    }
                } else {
                    sample = synth_sample(v, freq, dt, self.sr);
                }

                let gain = if is_sampled { 0.88 } else { 0.58 };
                let amp = sample * v.env * v.velocity * gain;
                // Gentle stereo pan based on piano key position
                let pan = ((v.midi as f32 - 60.0) / 48.0).clamp(-0.45, 0.45);
                sum_l += amp * (0.707 - pan * 0.35);
                sum_r += amp * (0.707 + pan * 0.35);
            }

            // Render Drum Pads
            for d in &mut self.drums {
                if !d.active {
                    continue;
                }
                let s = synth_drum(d, dt);
                sum_l += s * d.velocity * 0.55;
                sum_r += s * d.velocity * 0.55;
            }

            // Metronome click
            if self.click_env > 0.001 {
                let c = (self.click_phase * TAU).sin() * self.click_env * 0.35;
                self.click_phase = (self.click_phase + self.click_freq * dt) % 1.0;
                self.click_env *= (-dt * 45.0).exp();
                sum_l += c;
                sum_r += c;
            }

            // --- Pro FX Rack ---
            // 1. Drive / Saturation
            if self.fx.drive > 0.01 {
                let g = 1.0 + self.fx.drive * 6.0;
                sum_l = (sum_l * g).tanh() / g.sqrt();
                sum_r = (sum_r * g).tanh() / g.sqrt();
            }

            // 2. 3-Band EQ (simple shelving approximation)
            let low_alpha = 0.03;
            self.eq_low_l += low_alpha * (sum_l - self.eq_low_l);
            self.eq_low_r += low_alpha * (sum_r - self.eq_low_r);
            let high_alpha = 0.28;
            self.eq_high_l += high_alpha * (sum_l - self.eq_high_l);
            self.eq_high_r += high_alpha * (sum_r - self.eq_high_r);
            let hi_l = sum_l - self.eq_high_l;
            let hi_r = sum_r - self.eq_high_r;
            let mid_l = sum_l - self.eq_low_l - hi_l;
            let mid_r = sum_r - self.eq_low_r - hi_r;

            let g_low = 10.0_f32.powf(self.fx.eq_low_db / 20.0);
            let g_mid = 10.0_f32.powf(self.fx.eq_mid_db / 20.0);
            let g_high = 10.0_f32.powf(self.fx.eq_high_db / 20.0);
            sum_l = self.eq_low_l * g_low + mid_l * g_mid + hi_l * g_high;
            sum_r = self.eq_low_r * g_low + mid_r * g_mid + hi_r * g_high;

            // 3. Brightness lowpass
            let b_cut = 0.05 + self.fx.brightness.clamp(0.0, 1.0) * 0.94;
            self.bright_l += b_cut * (sum_l - self.bright_l);
            self.bright_r += b_cut * (sum_r - self.bright_r);
            sum_l = self.bright_l;
            sum_r = self.bright_r;

            // 4. Chorus
            if self.fx.chorus > 0.01 {
                self.chorus_lfo = (self.chorus_lfo + 1.2 * dt) % 1.0;
                let mod_s = ((self.chorus_lfo * TAU).sin() * 0.5 + 0.5) * 0.012 * self.sr;
                let d1 = (0.008 * self.sr + mod_s) as usize;
                let len = self.chorus_l.len();
                let r_idx = (self.chorus_idx + len - d1.min(len - 1)) % len;
                let cl = self.chorus_l[r_idx];
                let cr = self.chorus_r[(r_idx + 17) % len];
                self.chorus_l[self.chorus_idx] = sum_l;
                self.chorus_r[self.chorus_idx] = sum_r;
                self.chorus_idx = (self.chorus_idx + 1) % len;
                sum_l = sum_l * (1.0 - self.fx.chorus * 0.4) + cl * self.fx.chorus * 0.5;
                sum_r = sum_r * (1.0 - self.fx.chorus * 0.4) + cr * self.fx.chorus * 0.5;
            }

            // 5. Phaser
            if self.fx.phaser > 0.01 {
                self.phaser_lfo = (self.phaser_lfo + 0.65 * dt) % 1.0;
                let coeff = 0.25 + ((self.phaser_lfo * TAU).sin() * 0.5 + 0.5) * 0.6;
                let mut pl = sum_l;
                let mut pr = sum_r;
                for st in 0..4 {
                    let y_l = -coeff * pl + self.phaser_ap_l[st];
                    self.phaser_ap_l[st] = pl + coeff * y_l;
                    pl = y_l;
                    let y_r = -coeff * pr + self.phaser_ap_r[st];
                    self.phaser_ap_r[st] = pr + coeff * y_r;
                    pr = y_r;
                }
                sum_l += pl * self.fx.phaser * 0.55;
                sum_r += pr * self.fx.phaser * 0.55;
            }

            // 6. Stereo Delay
            if self.fx.delay_mix > 0.01 {
                let d_samples = ((self.fx.delay_ms / 1000.0) * self.sr) as usize;
                let len = self.delay_l.len();
                let r_idx = (self.delay_idx + len - d_samples.min(len - 1)) % len;
                let dl = self.delay_l[r_idx];
                let dr = self.delay_r[r_idx];
                self.delay_l[self.delay_idx] = sum_l + dr * self.fx.delay_feedback;
                self.delay_r[self.delay_idx] = sum_r + dl * self.fx.delay_feedback;
                self.delay_idx = (self.delay_idx + 1) % len;
                sum_l += dl * self.fx.delay_mix * 0.6;
                sum_r += dr * self.fx.delay_mix * 0.6;
            }

            // 7. Reverb
            if self.fx.reverb > 0.01 {
                let rev_in = (sum_l + sum_r) * 0.25;
                let mut rl = 0.0;
                let mut rr = 0.0;
                for c in &mut self.combs_l {
                    rl += c.process(rev_in, 0.82, 0.25);
                }
                for c in &mut self.combs_r {
                    rr += c.process(rev_in, 0.82, 0.25);
                }
                for ap in &mut self.allpass_l {
                    rl = ap.process(rl);
                }
                for ap in &mut self.allpass_r {
                    rr = ap.process(rr);
                }
                sum_l += rl * self.fx.reverb * 0.32;
                sum_r += rr * self.fx.reverb * 0.32;
            }

            // Master volume & soft limiter
            let out_l = (sum_l * self.fx.master_vol).tanh();
            let out_r = (sum_r * self.fx.master_vol).tanh();

            self.peak_l = self.peak_l.max(out_l.abs());
            self.peak_r = self.peak_r.max(out_r.abs());

            if self.fft_buf.len() < 512 {
                self.fft_buf.push((out_l + out_r) * 0.5);
            }

            if self.audio_recording {
                rec_batch.push(out_l);
                rec_batch.push(out_r);
            }

            let base = f * channels;
            if channels >= 2 {
                output[base] = out_l;
                output[base + 1] = out_r;
                for c in 2..channels {
                    output[base + c] = (out_l + out_r) * 0.5;
                }
            } else if channels == 1 {
                output[base] = (out_l + out_r) * 0.5;
            }
        }

        if !rec_batch.is_empty() {
            if let Ok(mut pcm) = self.recorded_pcm.lock() {
                pcm.extend_from_slice(&rec_batch);
                let secs = pcm.len() as f32 / (2.0 * self.sr);
                if let Ok(mut t) = self.telemetry.lock() {
                    t.recorded_audio_secs = secs;
                }
            }
        }

        self.tel_counter += frames;
        if self.tel_counter >= 1024 && self.fft_buf.len() == 512 {
            self.tel_counter = 0;
            let mut spectrum = [0.0_f32; 32];
            let fft = self.fft_planner.plan_fft_forward(512);
            let mut complex: Vec<Complex<f32>> = self
                .fft_buf
                .iter()
                .enumerate()
                .map(|(i, &s)| {
                    let win = 0.5 * (1.0 - ((TAU * i as f32) / 511.0).cos());
                    Complex::new(s * win, 0.0)
                })
                .collect();
            fft.process(&mut complex);
            for b in 0..32 {
                let lo = 1 + b * 4;
                let hi = (lo + 4).min(256);
                let mut mag = 0.0_f32;
                for c in &complex[lo..hi] {
                    mag += c.norm();
                }
                spectrum[b] = (mag / (hi - lo) as f32 / 12.0).clamp(0.0, 1.0);
            }
            self.fft_buf.clear();
            if let Ok(mut t) = self.telemetry.lock() {
                t.spectrum = spectrum;
                t.peak_l = self.peak_l;
                t.peak_r = self.peak_r;
            }
            self.peak_l *= 0.6;
            self.peak_r *= 0.6;
        }
    }
}

fn voice_adsr(inst: InstrumentId) -> (f32, f32, f32, f32) {
    match inst {
        InstrumentId::Piano => (0.002, 1.8, 0.22, 0.45),
        InstrumentId::Epiano => (0.003, 1.5, 0.2, 0.9),
        InstrumentId::Organ => (0.008, 0.05, 0.95, 0.09),
        InstrumentId::Strings => (0.28, 0.3, 0.85, 1.2),
        InstrumentId::Harpsichord => (0.001, 1.1, 0.01, 0.3),
        InstrumentId::MusicBox => (0.001, 1.6, 0.01, 1.2),
        InstrumentId::Synth => (0.01, 0.3, 0.5, 0.45),
        InstrumentId::Pad => (0.45, 0.5, 0.88, 1.8),
        InstrumentId::Marimba => (0.001, 0.42, 0.01, 0.3),
        InstrumentId::Bass => (0.01, 0.35, 0.55, 0.25),
        InstrumentId::Acoustic => (0.002, 1.3, 0.08, 0.45),
        InstrumentId::Brass => (0.07, 0.25, 0.72, 0.32),
        InstrumentId::Flute => (0.09, 0.15, 0.85, 0.35),
        InstrumentId::Choir => (0.35, 0.4, 0.88, 1.4),
        InstrumentId::BellPad => (0.01, 1.8, 0.4, 1.5),
        InstrumentId::SynthBass => (0.005, 0.28, 0.45, 0.2),
        InstrumentId::Custom | InstrumentId::SoundFont => (0.004, 0.2, 0.95, 0.35),
    }
}

fn synth_sample(v: &mut Voice, freq: f32, dt: f32, _sr: f32) -> f32 {
    v.phase = (v.phase + freq * dt) % 1.0;
    v.phase2 = (v.phase2 + freq * 1.006 * dt) % 1.0;
    v.phase3 = (v.phase3 + freq * 0.994 * dt) % 1.0;

    let sin1 = (v.phase * TAU).sin();
    let saw1 = v.phase * 2.0 - 1.0;
    let saw2 = v.phase2 * 2.0 - 1.0;
    let saw3 = v.phase3 * 2.0 - 1.0;
    let sq1 = if v.phase < 0.5 { 1.0 } else { -1.0 };
    let tri1 = 1.0 - 4.0 * (v.phase - 0.5).abs();

    match v.instrument {
        InstrumentId::Piano => {
            // Fallback synthesized piano if samples haven't finished loading
            let m = (v.phase * 2.0 * TAU).sin() * 0.35;
            (v.phase * TAU + m).sin() * 0.7 + (v.phase * 3.0 * TAU).sin() * 0.15
        }
        InstrumentId::Epiano => {
            let mod_idx = 2.6 * (-v.time_in_stage * 2.5).exp();
            let mod_sig = (v.phase * 3.01 * TAU).sin() * mod_idx;
            (v.phase * TAU + mod_sig).sin()
        }
        InstrumentId::Organ => {
            0.5 * sin1
                + 0.35 * (v.phase * 2.0 * TAU).sin()
                + 0.25 * (v.phase * 3.0 * TAU).sin()
                + 0.18 * (v.phase * 4.0 * TAU).sin()
                + 0.1 * (v.phase * 6.0 * TAU).sin()
        }
        InstrumentId::Strings | InstrumentId::Pad | InstrumentId::Choir => {
            let raw = (saw1 + saw2 + saw3) * 0.33;
            v.lp_state += 0.12 * (raw - v.lp_state);
            v.lp_state
        }
        InstrumentId::Harpsichord => {
            let raw = saw1 * 0.7 + (v.phase * 2.0 * TAU).sin() * 0.3;
            v.lp_state += 0.35 * (raw - v.lp_state);
            v.lp_state
        }
        InstrumentId::MusicBox => {
            let mod_sig = (v.phase * 7.02 * TAU).sin() * 1.4 * (-v.time_in_stage * 4.0).exp();
            (v.phase * TAU + mod_sig).sin()
        }
        InstrumentId::Synth => {
            let sq2 = if v.phase2 < 0.5 { 1.0 } else { -1.0 };
            let raw = (sq1 + sq2) * 0.4;
            v.lp_state += 0.25 * (raw - v.lp_state);
            v.lp_state
        }
        InstrumentId::Marimba => {
            let mod_sig = (v.phase * 4.0 * TAU).sin() * 1.1 * (-v.time_in_stage * 10.0).exp();
            (v.phase * TAU + mod_sig).sin()
        }
        InstrumentId::Bass => {
            let raw = saw1 * 0.7 + sin1 * 0.5;
            v.lp_state += 0.08 * (raw - v.lp_state);
            v.lp_state
        }
        InstrumentId::SynthBass => {
            let raw = saw1 * 0.55 + sq1 * 0.45;
            v.lp_state += 0.16 * (raw - v.lp_state);
            v.lp_state
        }
        InstrumentId::Acoustic => {
            let mod_sig = (v.phase * 2.0 * TAU).sin() * 1.8 * (-v.time_in_stage * 4.5).exp();
            tri1 * 0.5 + (v.phase * TAU + mod_sig).sin() * 0.5
        }
        InstrumentId::Brass => {
            let raw = saw1 * 0.8 + saw2 * 0.3;
            v.lp_state += 0.22 * (raw - v.lp_state);
            v.lp_state
        }
        InstrumentId::Flute => sin1 * 0.85 + (v.phase * 2.0 * TAU).sin() * 0.12,
        InstrumentId::BellPad => {
            let mod_sig = (v.phase * 5.0 * TAU).sin() * 1.8 * (-v.time_in_stage * 1.2).exp();
            (v.phase * TAU + mod_sig).sin() * 0.6 + (saw2 * 0.2)
        }
        InstrumentId::Custom | InstrumentId::SoundFont => sin1,
    }
}

fn next_noise(state: &mut u32) -> f32 {
    *state = state.wrapping_mul(1664525).wrapping_add(1013904223);
    ((*state >> 16) as f32 / 32768.0) - 1.0
}

fn synth_drum(d: &mut DrumVoice, dt: f32) -> f32 {
    d.time += dt;
    let noise = next_noise(&mut d.rng_state);
    match d.pad {
        DrumPadId::Kick => {
            if d.time > 0.35 {
                d.active = false;
                return 0.0;
            }
            let freq = 48.0 + 130.0 * (-d.time * 28.0).exp();
            d.phase = (d.phase + freq * dt) % 1.0;
            (d.phase * TAU).sin() * (-d.time * 11.0).exp()
        }
        DrumPadId::SubDrop => {
            if d.time > 0.65 {
                d.active = false;
                return 0.0;
            }
            let freq = 38.0 + 70.0 * (-d.time * 5.0).exp();
            d.phase = (d.phase + freq * dt) % 1.0;
            (d.phase * TAU).sin() * (-d.time * 4.5).exp()
        }
        DrumPadId::Snare => {
            if d.time > 0.22 {
                d.active = false;
                return 0.0;
            }
            d.phase = (d.phase + 185.0 * dt) % 1.0;
            let body = (d.phase * TAU).sin() * (-d.time * 22.0).exp() * 0.5;
            let snap = noise * (-d.time * 18.0).exp() * 0.6;
            body + snap
        }
        DrumPadId::HatClosed => {
            if d.time > 0.07 {
                d.active = false;
                return 0.0;
            }
            noise * (-d.time * 65.0).exp() * 0.5
        }
        DrumPadId::HatOpen => {
            if d.time > 0.35 {
                d.active = false;
                return 0.0;
            }
            noise * (-d.time * 11.0).exp() * 0.45
        }
        DrumPadId::Clap => {
            if d.time > 0.24 {
                d.active = false;
                return 0.0;
            }
            let burst = if d.time < 0.035 {
                ((d.time * 900.0).sin().abs()).max(0.2)
            } else {
                1.0
            };
            noise * burst * (-d.time * 16.0).exp() * 0.65
        }
        DrumPadId::TomLow | DrumPadId::TomMid | DrumPadId::TomHigh => {
            if d.time > 0.32 {
                d.active = false;
                return 0.0;
            }
            let base = match d.pad {
                DrumPadId::TomLow => 85.0,
                DrumPadId::TomMid => 130.0,
                _ => 195.0,
            };
            let freq = base + base * 0.7 * (-d.time * 18.0).exp();
            d.phase = (d.phase + freq * dt) % 1.0;
            (d.phase * TAU).sin() * (-d.time * 10.0).exp() * 0.8
        }
        DrumPadId::Rim | DrumPadId::Clave => {
            if d.time > 0.08 {
                d.active = false;
                return 0.0;
            }
            let f = if d.pad == DrumPadId::Rim { 820.0 } else { 2100.0 };
            d.phase = (d.phase + f * dt) % 1.0;
            (d.phase * TAU).sin() * (-d.time * 55.0).exp() * 0.6
        }
        DrumPadId::Crash | DrumPadId::Ride => {
            let dur = if d.pad == DrumPadId::Crash { 0.8 } else { 0.45 };
            if d.time > dur {
                d.active = false;
                return 0.0;
            }
            noise * (-d.time * (3.5 / dur)).exp() * 0.4
        }
        DrumPadId::Cowbell => {
            if d.time > 0.2 {
                d.active = false;
                return 0.0;
            }
            d.phase = (d.phase + 540.0 * dt) % 1.0;
            let sq1 = if d.phase < 0.5 { 1.0 } else { -1.0 };
            let sq2 = if ((d.phase * 1.48) % 1.0) < 0.5 { 1.0 } else { -1.0 };
            (sq1 + sq2) * 0.25 * (-d.time * 18.0).exp()
        }
        DrumPadId::Shaker => {
            if d.time > 0.11 {
                d.active = false;
                return 0.0;
            }
            noise * (d.time * 40.0).min(1.0) * (-d.time * 28.0).exp() * 0.4
        }
        DrumPadId::Conga => {
            if d.time > 0.28 {
                d.active = false;
                return 0.0;
            }
            let freq = 220.0 + 110.0 * (-d.time * 25.0).exp();
            d.phase = (d.phase + freq * dt) % 1.0;
            (d.phase * TAU).sin() * (-d.time * 12.0).exp() * 0.7
        }
    }
}

pub fn decode_audio_file_mono(path: &Path) -> Result<SampleData, String> {
    let file = File::open(path).map_err(|e| format!("לא ניתן לפתוח קובץ: {e}"))?;
    let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("mp3");
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    decode_audio_mss_mono(mss, ext)
}

pub fn decode_audio_bytes_mono(bytes: &'static [u8], ext: &str) -> Result<SampleData, String> {
    let cursor = std::io::Cursor::new(bytes);
    let mss = MediaSourceStream::new(Box::new(cursor), Default::default());
    decode_audio_mss_mono(mss, ext)
}

fn decode_audio_mss_mono(mss: MediaSourceStream, ext: &str) -> Result<SampleData, String> {
    let mut hint = Hint::new();
    hint.with_extension(ext);
    let probed = symphonia::default::get_probe()
        .format(&hint, mss, &FormatOptions::default(), &MetadataOptions::default())
        .map_err(|e| format!("פורמט אודיו לא נתמך: {e}"))?;
    let mut format = probed.format;
    let track = format
        .default_track()
        .ok_or_else(|| "לא נמצא ערוץ אודיו בקובץ".to_string())?;
    let track_id = track.id;
    let sample_rate = track.codec_params.sample_rate.unwrap_or(44100);
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|e| format!("שגיאת מפענח אודיו: {e}"))?;

    let mut samples = Vec::new();
    let mut sample_buf: Option<SampleBuffer<f32>> = None;

    while let Ok(packet) = format.next_packet() {
        if packet.track_id() != track_id {
            continue;
        }
        if let Ok(decoded) = decoder.decode(&packet) {
            let spec = *decoded.spec();
            let ch = spec.channels.count().max(1);
            if sample_buf.is_none() {
                sample_buf = Some(SampleBuffer::<f32>::new(decoded.capacity() as u64, spec));
            }
            if let Some(buf) = &mut sample_buf {
                buf.copy_interleaved_ref(decoded);
                for frame in buf.samples().chunks(ch) {
                    let mono = frame.iter().sum::<f32>() / ch as f32;
                    samples.push(mono);
                }
            }
        }
    }

    if samples.is_empty() {
        return Err("קובץ האודיו ריק".to_string());
    }

    Ok(SampleData {
        root_midi: 60,
        sample_rate,
        samples,
    })
}

fn parse_salamander_name(name: &str) -> Option<u8> {
    let stem = name.strip_suffix(".mp3")?;
    let (pitch, oct_str) = if let Some(rest) = stem.strip_prefix("Ds") {
        (3u8, rest)
    } else if let Some(rest) = stem.strip_prefix("Fs") {
        (6u8, rest)
    } else if let Some(rest) = stem.strip_prefix('A') {
        (9u8, rest)
    } else if let Some(rest) = stem.strip_prefix('C') {
        (0u8, rest)
    } else {
        return None;
    };
    let oct: i32 = oct_str.parse().ok()?;
    Some(((oct + 1) * 12 + pitch as i32) as u8)
}

fn load_salamander_samples(dir: &Path) -> Vec<SampleData> {
    let mut out = Vec::new();
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return out,
    };
    let map: HashMap<String, PathBuf> = entries
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            let n = p.file_name()?.to_str()?.to_string();
            Some((n, p))
        })
        .collect();

    for (name, path) in map {
        if let Some(midi) = parse_salamander_name(&name) {
            if let Ok(mut sd) = decode_audio_file_mono(&path) {
                sd.root_midi = midi;
                // Normalize sample peak so every Salamander note has strong, consistent volume
                let peak = sd.samples.iter().map(|s| s.abs()).fold(0.0_f32, f32::max);
                if peak > 0.001 {
                    let norm = 0.92 / peak;
                    for s in &mut sd.samples {
                        *s *= norm;
                    }
                }
                out.push(sd);
            }
        }
    }
    out.sort_by_key(|s| s.root_midi);
    out
}

fn load_embedded_salamander_samples() -> Vec<SampleData> {
    const EMBEDDED: &[(&str, &[u8])] = &[
        ("A0.mp3", include_bytes!("../../../assets/samples/A0.mp3")),
        ("A1.mp3", include_bytes!("../../../assets/samples/A1.mp3")),
        ("A2.mp3", include_bytes!("../../../assets/samples/A2.mp3")),
        ("A3.mp3", include_bytes!("../../../assets/samples/A3.mp3")),
        ("A4.mp3", include_bytes!("../../../assets/samples/A4.mp3")),
        ("A5.mp3", include_bytes!("../../../assets/samples/A5.mp3")),
        ("A6.mp3", include_bytes!("../../../assets/samples/A6.mp3")),
        ("A7.mp3", include_bytes!("../../../assets/samples/A7.mp3")),
        ("C1.mp3", include_bytes!("../../../assets/samples/C1.mp3")),
        ("C2.mp3", include_bytes!("../../../assets/samples/C2.mp3")),
        ("C3.mp3", include_bytes!("../../../assets/samples/C3.mp3")),
        ("C4.mp3", include_bytes!("../../../assets/samples/C4.mp3")),
        ("C5.mp3", include_bytes!("../../../assets/samples/C5.mp3")),
        ("C6.mp3", include_bytes!("../../../assets/samples/C6.mp3")),
        ("C7.mp3", include_bytes!("../../../assets/samples/C7.mp3")),
        ("C8.mp3", include_bytes!("../../../assets/samples/C8.mp3")),
        ("Ds1.mp3", include_bytes!("../../../assets/samples/Ds1.mp3")),
        ("Ds2.mp3", include_bytes!("../../../assets/samples/Ds2.mp3")),
        ("Ds3.mp3", include_bytes!("../../../assets/samples/Ds3.mp3")),
        ("Ds4.mp3", include_bytes!("../../../assets/samples/Ds4.mp3")),
        ("Ds5.mp3", include_bytes!("../../../assets/samples/Ds5.mp3")),
        ("Ds6.mp3", include_bytes!("../../../assets/samples/Ds6.mp3")),
        ("Ds7.mp3", include_bytes!("../../../assets/samples/Ds7.mp3")),
        ("Fs1.mp3", include_bytes!("../../../assets/samples/Fs1.mp3")),
        ("Fs2.mp3", include_bytes!("../../../assets/samples/Fs2.mp3")),
        ("Fs3.mp3", include_bytes!("../../../assets/samples/Fs3.mp3")),
        ("Fs4.mp3", include_bytes!("../../../assets/samples/Fs4.mp3")),
        ("Fs5.mp3", include_bytes!("../../../assets/samples/Fs5.mp3")),
        ("Fs6.mp3", include_bytes!("../../../assets/samples/Fs6.mp3")),
        ("Fs7.mp3", include_bytes!("../../../assets/samples/Fs7.mp3")),
    ];
    let mut out = Vec::with_capacity(EMBEDDED.len());
    for &(name, bytes) in EMBEDDED {
        if let Some(midi) = parse_salamander_name(name) {
            if let Ok(mut sd) = decode_audio_bytes_mono(bytes, "mp3") {
                sd.root_midi = midi;
                let peak = sd.samples.iter().map(|s| s.abs()).fold(0.0_f32, f32::max);
                if peak > 0.001 {
                    let norm = 0.92 / peak;
                    for s in &mut sd.samples {
                        *s *= norm;
                    }
                }
                out.push(sd);
            }
        }
    }
    out.sort_by_key(|s| s.root_midi);
    out
}
