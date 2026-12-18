use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits,
    ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, SRCCOPY,
};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, GetForegroundWindow, GetWindowRect};

pub struct ScreenRecorder {
    running: Arc<AtomicBool>,
    frames: Arc<Mutex<Vec<Vec<u8>>>>,
    size: Arc<Mutex<(u32, u32)>>,
    fps: Arc<Mutex<f32>>,
    worker: Option<JoinHandle<()>>,
}

impl ScreenRecorder {
    pub fn start(window_title: &str) -> Result<Self, String> {
        let running = Arc::new(AtomicBool::new(true));
        let frames = Arc::new(Mutex::new(Vec::new()));
        let size = Arc::new(Mutex::new((0u32, 0u32)));
        let fps = Arc::new(Mutex::new(20.0_f32));

        let title_wide: Vec<u16> = window_title
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();

        let r_flag = Arc::clone(&running);
        let frames_c = Arc::clone(&frames);
        let size_c = Arc::clone(&size);
        let fps_c = Arc::clone(&fps);

        let worker = std::thread::spawn(move || {
            let mut hwnd: HWND = unsafe { FindWindowW(None, PCWSTR(title_wide.as_ptr())) };
            if hwnd.0 == 0 {
                hwnd = unsafe { GetForegroundWindow() };
            }
            if hwnd.0 == 0 {
                r_flag.store(false, Ordering::SeqCst);
                return;
            }

            let mut rect = RECT::default();
            unsafe {
                let _ = GetWindowRect(hwnd, &mut rect);
            }
            // Ensure even dimensions for H.264 / yuv420p
            let w = ((rect.right - rect.left).max(64) as u32) & !1;
            let h = ((rect.bottom - rect.top).max(64) as u32) & !1;
            if let Ok(mut s) = size_c.lock() {
                *s = (w, h);
            }

            let start_t = Instant::now();
            let frame_interval = Duration::from_millis(50); // 20 FPS

            while r_flag.load(Ordering::SeqCst) {
                let loop_start = Instant::now();
                unsafe {
                    let _ = GetWindowRect(hwnd, &mut rect);
                }
                if let Some(bgra) = capture_rect_bgra(rect.left, rect.top, w, h) {
                    if let Ok(mut f) = frames_c.lock() {
                        // Cap memory at ~1800 frames (90 seconds @ 20fps)
                        if f.len() < 1800 {
                            f.push(bgra);
                        }
                    }
                }
                let elapsed = loop_start.elapsed();
                if elapsed < frame_interval {
                    std::thread::sleep(frame_interval - elapsed);
                }
            }

            let total_secs = start_t.elapsed().as_secs_f32().max(0.1);
            if let Ok(f) = frames_c.lock() {
                if let Ok(mut out_fps) = fps_c.lock() {
                    *out_fps = (f.len() as f32 / total_secs).clamp(5.0, 30.0);
                }
            }
        });

        Ok(Self {
            running,
            frames,
            size,
            fps,
            worker: Some(worker),
        })
    }

    pub fn stop_and_save(
        mut self,
        out_path: &Path,
        audio_wav_path: Option<&Path>,
    ) -> Result<usize, String> {
        self.running.store(false, Ordering::SeqCst);
        if let Some(w) = self.worker.take() {
            let _ = w.join();
        }
        let frames = self
            .frames
            .lock()
            .map_err(|_| "שגיאה בגישה לפריימים".to_string())?;
        let (w, h) = *self
            .size
            .lock()
            .map_err(|_| "שגיאה בגודל חלון".to_string())?;
        let fps = *self.fps.lock().map_err(|_| "שגיאת FPS".to_string())?;

        if frames.is_empty() || w == 0 || h == 0 {
            return Err("לא נקלטו פריימים מהמסך".to_string());
        }

        let mut cmd = Command::new("ffmpeg");
        cmd.arg("-y")
            .arg("-f")
            .arg("rawvideo")
            .arg("-pixel_format")
            .arg("bgra")
            .arg("-video_size")
            .arg(format!("{w}x{h}"))
            .arg("-framerate")
            .arg(format!("{fps:.2}"))
            .arg("-i")
            .arg("pipe:0");

        if let Some(wav) = audio_wav_path {
            cmd.arg("-i").arg(wav).arg("-c:a").arg("aac").arg("-b:a").arg("192k");
        }

        cmd.arg("-c:v")
            .arg("libx264")
            .arg("-pix_fmt")
            .arg("yuv420p")
            .arg("-preset")
            .arg("veryfast")
            .arg("-shortest")
            .arg(out_path)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("שגיאה בהפעלת ffmpeg לשמירת הווידאו: {e}"))?;

        if let Some(mut stdin) = child.stdin.take() {
            for frame in frames.iter() {
                if stdin.write_all(frame).is_err() {
                    break;
                }
            }
        }

        let output = child
            .wait_with_output()
            .map_err(|e| format!("שגיאה בקידוד הווידאו: {e}"))?;

        if !output.status.success() {
            let err = String::from_utf8_lossy(&output.stderr);
            return Err(format!("ffmpeg נכשל: {err}"));
        }

        Ok(frames.len())
    }
}

fn capture_rect_bgra(x: i32, y: i32, w: u32, h: u32) -> Option<Vec<u8>> {
    unsafe {
        let screen_dc = GetDC(HWND(0));
        if screen_dc.0 == 0 {
            return None;
        }
        let mem_dc = CreateCompatibleDC(screen_dc);
        let bmp = CreateCompatibleBitmap(screen_dc, w as i32, h as i32);
        let old = SelectObject(mem_dc, bmp);

        let ok = BitBlt(mem_dc, 0, 0, w as i32, h as i32, screen_dc, x, y, SRCCOPY).is_ok();
        let mut pixels = vec![0u8; (w * h * 4) as usize];

        if ok {
            let mut bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w as i32,
                    biHeight: -(h as i32), // top-down
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            GetDIBits(
                mem_dc,
                bmp,
                0,
                h,
                Some(pixels.as_mut_ptr() as *mut _),
                &mut bmi,
                DIB_RGB_COLORS,
            );
        }

        SelectObject(mem_dc, old);
        let _ = DeleteObject(bmp);
        let _ = DeleteDC(mem_dc);
        ReleaseDC(HWND(0), screen_dc);

        if ok {
            Some(pixels)
        } else {
            None
        }
    }
}
