#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod screen_recorder;

use klidim_core::audio_engine::{AudioCommand, AudioEngine, FxSettings};
use klidim_core::instruments::{DrumPadId, InstrumentId};
use rust_embed::RustEmbed;
use screen_recorder::ScreenRecorder;
use serde::Deserialize;
use std::borrow::Cow;
use std::sync::{Arc, Mutex};
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::window::WindowBuilder;
use wry::http::{header::CONTENT_TYPE, Response};
use wry::WebViewBuilder;

#[derive(RustEmbed)]
#[folder = "../../src/renderer/dist"]
struct Assets;

#[derive(Debug, Clone)]
enum UserEvent {
    Js(String),
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum IpcCmd {
    NoteOn {
        midi: u8,
        velocity: f32,
    },
    NoteOff {
        midi: u8,
    },
    SetSustain {
        on: bool,
    },
    SetInstrument {
        id: String,
    },
    SetLayer {
        id: String,
        mix: f32,
    },
    SetSplit {
        enabled: bool,
        note: u8,
        left: String,
    },
    SetFx {
        reverb: f32,
        delay: f32,
        #[serde(rename = "delayTime")]
        delay_time: f32,
        brightness: f32,
        #[serde(rename = "eqLow")]
        eq_low: f32,
        #[serde(rename = "eqMid")]
        eq_mid: f32,
        #[serde(rename = "eqHigh")]
        eq_high: f32,
    },
    SetProFx {
        #[serde(rename = "masterVol")]
        master_vol: f32,
        drive: f32,
        chorus: f32,
        phaser: f32,
        #[serde(rename = "pitchBend")]
        pitch_bend: f32,
        #[serde(rename = "modWheel")]
        mod_wheel: f32,
    },
    TriggerDrum {
        pad: String,
    },
    LoadSf2,
    ToggleWavRecord,
    ExportWav,
    ToggleScreenRecord,
}

struct BackendState {
    audio: AudioEngine,
    instrument: InstrumentId,
    layer: Option<InstrumentId>,
    layer_mix: f32,
    split_enabled: bool,
    split_note: u8,
    split_left: InstrumentId,
    fx: FxSettings,
    wav_recording: bool,
    screen_recorder: Option<ScreenRecorder>,
}

fn parse_inst(id: &str) -> InstrumentId {
    match id {
        "piano" => InstrumentId::Piano,
        "epiano" => InstrumentId::Epiano,
        "organ" => InstrumentId::Organ,
        "strings" => InstrumentId::Strings,
        "harpsichord" => InstrumentId::Harpsichord,
        "musicbox" => InstrumentId::MusicBox,
        "synth" => InstrumentId::Synth,
        "pad" => InstrumentId::Pad,
        "marimba" => InstrumentId::Marimba,
        "bass" => InstrumentId::Bass,
        "acoustic" => InstrumentId::Acoustic,
        "brass" => InstrumentId::Brass,
        "flute" => InstrumentId::Flute,
        "choir" => InstrumentId::Choir,
        "custom" => InstrumentId::Custom,
        "soundfont" => InstrumentId::SoundFont,
        _ => InstrumentId::Piano,
    }
}

fn parse_drum(pad: &str) -> DrumPadId {
    match pad {
        "Kick" => DrumPadId::Kick,
        "Snare" => DrumPadId::Snare,
        "HatClosed" => DrumPadId::HatClosed,
        "HatOpen" => DrumPadId::HatOpen,
        "Clap" => DrumPadId::Clap,
        "TomLow" => DrumPadId::TomLow,
        "TomMid" => DrumPadId::TomMid,
        "TomHigh" => DrumPadId::TomHigh,
        "Rim" => DrumPadId::Rim,
        "Crash" => DrumPadId::Crash,
        "Ride" => DrumPadId::Ride,
        "Cowbell" => DrumPadId::Cowbell,
        "Shaker" => DrumPadId::Shaker,
        "Conga" => DrumPadId::Conga,
        "Clave" => DrumPadId::Clave,
        "SubDrop" => DrumPadId::SubDrop,
        _ => DrumPadId::Kick,
    }
}

const WIN_TITLE: &str = "קלידים · Klidim Studio 2.0";

fn main() -> wry::Result<()> {
    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    let window = WindowBuilder::new()
        .with_title(WIN_TITLE)
        .with_inner_size(tao::dpi::LogicalSize::new(1440.0, 920.0))
        .with_min_inner_size(tao::dpi::LogicalSize::new(1024.0, 660.0))
        .build(&event_loop)
        .unwrap();

    let state = Arc::new(Mutex::new(BackendState {
        audio: AudioEngine::new(None),
        instrument: InstrumentId::Piano,
        layer: None,
        layer_mix: 0.55,
        split_enabled: false,
        split_note: 60,
        split_left: InstrumentId::Bass,
        fx: FxSettings::default(),
        wav_recording: false,
        screen_recorder: None,
    }));

    let state_ipc = Arc::clone(&state);
    let proxy_ipc = proxy.clone();

    let webview = WebViewBuilder::new()
        .with_custom_protocol("klidim".into(), |_id, request| {
            let path = request.uri().path().trim_start_matches('/');
            let path = if path.is_empty() { "index.html" } else { path };
            match Assets::get(path) {
                Some(content) => {
                    let mime = mime_guess::from_path(path).first_or_octet_stream();
                    Response::builder()
                        .header(CONTENT_TYPE, mime.as_ref())
                        .body(Cow::Owned(content.data.into_owned()))
                        .unwrap()
                }
                None => Response::builder()
                    .status(404)
                    .body(Cow::Borrowed(&b"Not Found"[..]))
                    .unwrap(),
            }
        })
        .with_initialization_script("window.__KLIDIM_RUST__ = true;")
        .with_ipc_handler(move |req| {
            let body = req.body();
            let Ok(cmd) = serde_json::from_str::<IpcCmd>(body) else {
                return;
            };
            let mut st = match state_ipc.lock() {
                Ok(g) => g,
                Err(_) => return,
            };
            match cmd {
                IpcCmd::NoteOn { midi, velocity } => {
                    st.audio.send(AudioCommand::NoteOn {
                        midi,
                        velocity,
                        instrument: st.instrument,
                        layer_instrument: st.layer,
                        layer_mix: st.layer_mix,
                        split_enabled: st.split_enabled,
                        split_note: st.split_note,
                        split_left_instrument: st.split_left,
                    });
                }
                IpcCmd::NoteOff { midi } => {
                    st.audio.send(AudioCommand::NoteOff { midi });
                }
                IpcCmd::SetSustain { on } => {
                    st.audio.send(AudioCommand::SetSustain(on));
                }
                IpcCmd::SetInstrument { id } => {
                    st.instrument = parse_inst(&id);
                }
                IpcCmd::SetLayer { id, mix } => {
                    st.layer = if id == "none" { None } else { Some(parse_inst(&id)) };
                    st.layer_mix = mix;
                }
                IpcCmd::SetSplit {
                    enabled,
                    note,
                    left,
                } => {
                    st.split_enabled = enabled;
                    st.split_note = note;
                    st.split_left = parse_inst(&left);
                }
                IpcCmd::SetFx {
                    reverb,
                    delay,
                    delay_time,
                    brightness,
                    eq_low,
                    eq_mid,
                    eq_high,
                } => {
                    st.fx.reverb = reverb;
                    st.fx.delay_mix = delay;
                    st.fx.delay_ms = (delay_time * 1000.0).clamp(80.0, 700.0);
                    st.fx.brightness = brightness;
                    st.fx.eq_low_db = eq_low;
                    st.fx.eq_mid_db = eq_mid;
                    st.fx.eq_high_db = eq_high;
                    st.audio.send(AudioCommand::UpdateFx(st.fx.clone()));
                }
                IpcCmd::SetProFx {
                    master_vol,
                    drive,
                    chorus,
                    phaser,
                    pitch_bend,
                    mod_wheel,
                } => {
                    st.fx.master_vol = master_vol;
                    st.fx.drive = drive;
                    st.fx.chorus = chorus;
                    st.fx.phaser = phaser;
                    st.audio.send(AudioCommand::UpdateFx(st.fx.clone()));
                    st.audio.send(AudioCommand::SetPitchBend(pitch_bend));
                    st.audio.send(AudioCommand::SetModWheel(mod_wheel));
                }
                IpcCmd::TriggerDrum { pad } => {
                    st.audio.send(AudioCommand::TriggerDrum {
                        pad: parse_drum(&pad),
                        velocity: 0.92,
                    });
                }
                IpcCmd::LoadSf2 => {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("SoundFont", &["sf2"])
                        .pick_file()
                    {
                        match st.audio.load_soundfont_file(&path) {
                            Ok(()) => {
                                st.instrument = InstrumentId::SoundFont;
                                let name = path
                                    .file_name()
                                    .and_then(|s| s.to_str())
                                    .unwrap_or("SoundFont.sf2");
                                let _ = proxy_ipc.send_event(UserEvent::Js(format!(
                                    "window.__onRustEvent({{\"type\":\"sf2_loaded\",\"name\":{}}});window.__onRustEvent({{\"type\":\"toast\",\"msg\":\"נטען SoundFont: {}\"}});",
                                    serde_json::to_string(name).unwrap_or_default(),
                                    name
                                )));
                            }
                            Err(e) => {
                                let _ = proxy_ipc.send_event(UserEvent::Js(format!(
                                    "window.__onRustEvent({{\"type\":\"toast\",\"msg\":{}}});",
                                    serde_json::to_string(&e).unwrap_or_default()
                                )));
                            }
                        }
                    }
                }
                IpcCmd::ToggleWavRecord => {
                    if st.wav_recording {
                        st.audio.stop_audio_record();
                        st.wav_recording = false;
                        let _ = proxy_ipc.send_event(UserEvent::Js(
                            "window.__onRustEvent({\"type\":\"wav_rec\",\"active\":false});window.__onRustEvent({\"type\":\"toast\",\"msg\":\"הקלטת האודיו הופסקה — לחץ ייצוא WAV\"});".to_string()
                        ));
                    } else {
                        st.audio.start_audio_record();
                        st.wav_recording = true;
                        let _ = proxy_ipc.send_event(UserEvent::Js(
                            "window.__onRustEvent({\"type\":\"wav_rec\",\"active\":true});".to_string()
                        ));
                    }
                }
                IpcCmd::ExportWav => {
                    if let Some(path) = rfd::FileDialog::new()
                        .set_file_name("klidim-mix.wav")
                        .add_filter("WAV Audio", &["wav"])
                        .save_file()
                    {
                        let msg = match st.audio.export_wav(&path) {
                            Ok(_) => "קובץ WAV נשמר בהצלחה!".to_string(),
                            Err(e) => e,
                        };
                        let _ = proxy_ipc.send_event(UserEvent::Js(format!(
                            "window.__onRustEvent({{\"type\":\"toast\",\"msg\":{}}});",
                            serde_json::to_string(&msg).unwrap_or_default()
                        )));
                    }
                }
                IpcCmd::ToggleScreenRecord => {
                    if let Some(rec) = st.screen_recorder.take() {
                        st.audio.stop_audio_record();
                        st.wav_recording = false;
                        let _ = proxy_ipc.send_event(UserEvent::Js(
                            "window.__onRustEvent({\"type\":\"screen_rec\",\"active\":false});"
                                .to_string(),
                        ));
                        if let Some(out_path) = rfd::FileDialog::new()
                            .set_file_name("klidim-recording.mp4")
                            .add_filter("MP4 Video", &["mp4"])
                            .save_file()
                        {
                            let tmp_wav = std::env::temp_dir().join("klidim_rec_audio.wav");
                            let has_wav = st.audio.export_wav(&tmp_wav).is_ok();
                            let wav_opt = if has_wav {
                                Some(tmp_wav.as_path())
                            } else {
                                None
                            };
                            let msg = match rec.stop_and_save(&out_path, wav_opt) {
                                Ok(n) => format!("הקלטת המסך נשמרה בהצלחה ({n} פריימים)!"),
                                Err(e) => e,
                            };
                            if has_wav {
                                let _ = std::fs::remove_file(&tmp_wav);
                            }
                            let _ = proxy_ipc.send_event(UserEvent::Js(format!(
                                "window.__onRustEvent({{\"type\":\"toast\",\"msg\":{}}});",
                                serde_json::to_string(&msg).unwrap_or_default()
                            )));
                        } else {
                            let _ = rec.stop_and_save(
                                &std::env::temp_dir().join("klidim_discard.mp4"),
                                None,
                            );
                        }
                    } else {
                        match ScreenRecorder::start(WIN_TITLE) {
                            Ok(rec) => {
                                st.screen_recorder = Some(rec);
                                st.audio.start_audio_record();
                                st.wav_recording = true;
                                let _ = proxy_ipc.send_event(UserEvent::Js(
                                    "window.__onRustEvent({\"type\":\"screen_rec\",\"active\":true});window.__onRustEvent({\"type\":\"toast\",\"msg\":\"🎬 מקליט מסך + אודיו של התוכנה...\"});".to_string()
                                ));
                            }
                            Err(e) => {
                                let _ = proxy_ipc.send_event(UserEvent::Js(format!(
                                    "window.__onRustEvent({{\"type\":\"toast\",\"msg\":{}}});",
                                    serde_json::to_string(&e).unwrap_or_default()
                                )));
                            }
                        }
                    }
                }
            }
        })
        .with_url("klidim://localhost/index.html")
        .build(&window)?;

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => *control_flow = ControlFlow::Exit,
            Event::UserEvent(UserEvent::Js(script)) => {
                let _ = webview.evaluate_script(&script);
            }
            _ => {}
        }
    });
}
