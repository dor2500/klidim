use crate::audio_engine::decode_audio_file_mono;
use crate::music::{make_song, Note, Song, PIANO_MAX, PIANO_MIN};
use rustfft::{num_complex::Complex, FftPlanner};
use std::f32::consts::TAU;
use std::path::Path;

/// Converts an MP3/WAV/OGG/M4A audio file into a playable MIDI Song using FFT pitch detection.
pub fn convert_audio_to_midi(path: &Path) -> Result<Song, String> {
    let decoded = decode_audio_file_mono(path)?;
    let sr = decoded.sample_rate as f32;
    let samples = &decoded.samples;
    if samples.len() < 4096 {
        return Err("קובץ האודיו קצר מדי לניתוח".to_string());
    }

    let win_size = 4096usize;
    let hop_size = 1024usize;
    let hop_sec = hop_size as f64 / sr as f64;

    let mut planner = FftPlanner::<f32>::new();
    let fft = planner.plan_fft_forward(win_size);
    let hann: Vec<f32> = (0..win_size)
        .map(|i| 0.5 * (1.0 - ((TAU * i as f32) / (win_size - 1) as f32).cos()))
        .collect();

    let mut active_midi: Option<(u8, f64, f32)> = None;
    let mut notes = Vec::new();

    let mut pos = 0usize;
    while pos + win_size <= samples.len() {
        let slice = &samples[pos..pos + win_size];
        let rms = (slice.iter().map(|s| s * s).sum::<f32>() / win_size as f32).sqrt();
        let t = pos as f64 / sr as f64;

        let detected = if rms > 0.018 {
            let mut buf: Vec<Complex<f32>> = slice
                .iter()
                .zip(hann.iter())
                .map(|(&s, &w)| Complex::new(s * w, 0.0))
                .collect();
            fft.process(&mut buf);

            let min_bin = ((55.0 * win_size as f32) / sr).max(1.0) as usize;
            let max_bin = ((2200.0 * win_size as f32) / sr).min((win_size / 2 - 1) as f32) as usize;

            let mut best_bin = 0usize;
            let mut best_score = 0.0_f32;
            for b in min_bin..=max_bin {
                // Harmonic product sum (fundamental + 2nd + 3rd harmonic)
                let h1 = buf[b].norm();
                let h2 = if b * 2 < win_size / 2 { buf[b * 2].norm() } else { 0.0 };
                let h3 = if b * 3 < win_size / 2 { buf[b * 3].norm() } else { 0.0 };
                let score = h1 + 0.5 * h2 + 0.25 * h3;
                if score > best_score {
                    best_score = score;
                    best_bin = b;
                }
            }

            if best_score > 6.0 && best_bin > 0 {
                let freq = best_bin as f32 * sr / win_size as f32;
                let midi_f = 69.0 + 12.0 * (freq / 440.0).log2();
                let midi = midi_f.round() as i32;
                if midi >= PIANO_MIN as i32 && midi <= PIANO_MAX as i32 {
                    Some((midi as u8, (rms * 3.5).clamp(0.35, 0.95)))
                } else {
                    None
                }
            } else {
                None
            }
        } else {
            None
        };

        match (active_midi, detected) {
            (Some((cur_m, start_t, vel)), Some((new_m, new_vel))) if cur_m == new_m => {
                // Continue same note, keep max velocity
                active_midi = Some((cur_m, start_t, vel.max(new_vel)));
            }
            (Some((cur_m, start_t, vel)), next) => {
                let dur = t - start_t;
                if dur >= hop_sec * 1.5 {
                    notes.push(Note {
                        midi: cur_m,
                        time: start_t,
                        duration: dur,
                        velocity: vel,
                        track: if cur_m < 60 { 1 } else { 0 },
                    });
                }
                active_midi = next.map(|(m, v)| (m, t, v));
            }
            (None, Some((new_m, new_vel))) => {
                active_midi = Some((new_m, t, new_vel));
            }
            (None, None) => {}
        }

        pos += hop_size;
    }

    if let Some((cur_m, start_t, vel)) = active_midi {
        let end_t = samples.len() as f64 / sr as f64;
        if end_t - start_t >= 0.08 {
            notes.push(Note {
                midi: cur_m,
                time: start_t,
                duration: end_t - start_t,
                velocity: vel,
                track: if cur_m < 60 { 1 } else { 0 },
            });
        }
    }

    if notes.is_empty() {
        return Err("לא זוהו תווים ברורים בקובץ האודיו".to_string());
    }

    let name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("המרת אודיו")
        .to_string();

    Ok(make_song(format!("{name} (המרה)"), notes, None))
}
