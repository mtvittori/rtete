//! Audio e video «External»: microfono e altoparlante passano da `pw-cat`
//! (PipeWire, ruolo Communication), la webcam da ffmpeg in I420. NTgCalls
//! riceve i campioni con `send_external_frame` e restituisce quelli dell'altro
//! con `on_frames`: niente modulo audio interno di WebRTC, che su questo
//! sistema non apre i dispositivi («Unable to set playout device»).

use std::collections::HashMap;
use std::io::{Read, Write};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use ntgcalls::{AudioDescription, Codec, FrameData, MediaSource, VideoDescription, VideoRotation};

/// 48 kHz mono s16le, a pezzi da 10 ms (come vuole WebRTC).
pub const RATE: u32 = 48_000;
pub const CHUNK: usize = (RATE as usize / 100) * 2;
pub const CAM_W: u32 = 640;
pub const CAM_H: u32 = 480;
pub const CAM_FPS: u8 = 15;
/// lato massimo dei fotogrammi mandati a Rondine (base64 su una pipe)
const SEND_MAX_W: u32 = 320;

pub fn audio_ext() -> AudioDescription {
    AudioDescription {
        media_source: MediaSource::External,
        sample_rate: RATE,
        channel_count: 1,
        input: String::new(),
        keep_open: true,
        bitrate: None,
        format: None,
        max_delay_ms: None,
    }
}

pub fn video_ext() -> VideoDescription {
    VideoDescription {
        media_source: MediaSource::External,
        width: CAM_W as i16,
        height: CAM_H as i16,
        fps: CAM_FPS,
        input: String::new(),
        keep_open: true,
        format: None,
    }
}

pub fn frame_data(codec: Codec, w: u32, h: u32) -> FrameData {
    let ms = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
    FrameData {
        absolute_capture_timestamp_ms: ms,
        rotation: VideoRotation::VideoRotation0,
        width: w as u16,
        height: h as u16,
        codec,
        keyframe: false,
    }
}

fn pw_cat(record: bool) -> Command {
    let mut c = Command::new("pw-cat");
    c.args([
        if record { "--record" } else { "--playback" },
        "--raw",
        "--format",
        "s16",
        "--rate",
        "48000",
        "--channels",
        "1",
        "--latency",
        "20ms",
        "--media-role",
        "Communication",
        "-P",
        if record {
            r#"{ node.name="rondine-tg-mic" application.name="Rondine" }"#
        } else {
            r#"{ node.name="rondine-tg-spk" application.name="Rondine" }"#
        },
        "-",
    ]);
    c
}

/// Un processo che legge pezzi di misura fissa e li manda a `tx`.
fn reader(mut child: Child, size: usize, tx: tokio::sync::mpsc::UnboundedSender<Vec<u8>>, name: &str) -> Child {
    let mut out = child.stdout.take();
    let _ = std::thread::Builder::new().name(name.into()).spawn(move || {
        let Some(out) = out.as_mut() else { return };
        let mut buf = vec![0u8; size];
        while out.read_exact(&mut buf).is_ok() {
            if tx.send(buf.clone()).is_err() {
                break;
            }
        }
    });
    child
}

/// Microfono: pezzi da 10 ms verso `tx` (fino a quando il processo vive).
pub fn start_mic(tx: tokio::sync::mpsc::UnboundedSender<Vec<u8>>) -> Result<Child, String> {
    let child = pw_cat(true)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("microfono (pw-cat): {e}"))?;
    Ok(reader(child, CHUNK, tx, "tg-mic"))
}

/// Altoparlante: quello che arriva su `rx` va a PipeWire.
pub fn start_speaker() -> Result<(Child, mpsc::SyncSender<Vec<u8>>), String> {
    let mut child = pw_cat(false)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("altoparlante (pw-cat): {e}"))?;
    let mut input = child.stdin.take().ok_or("altoparlante: stdin")?;
    // coda corta: meglio perdere un pezzo che accumulare ritardo
    let (tx, rx) = mpsc::sync_channel::<Vec<u8>>(30);
    let _ = std::thread::Builder::new().name("tg-spk".into()).spawn(move || {
        while let Ok(b) = rx.recv() {
            if input.write_all(&b).is_err() {
                break;
            }
        }
    });
    Ok((child, tx))
}

/// La webcam: la prima /dev/videoN che cattura.
fn camera_device() -> Option<String> {
    (0..8).map(|i| format!("/dev/video{i}")).find(|p| {
        std::path::Path::new(p).exists()
            && std::fs::read_to_string(format!("/sys/class/video4linux/{}/index", &p[5..]))
                .map(|s| s.trim() == "0")
                .unwrap_or(true)
    })
}

/// Webcam in I420 640x480 a 15 fps verso `tx`, un fotogramma per volta.
pub fn start_camera(tx: tokio::sync::mpsc::UnboundedSender<Vec<u8>>) -> Result<Child, String> {
    let dev = camera_device().ok_or("nessuna webcam")?;
    let size = format!("{CAM_W}x{CAM_H}");
    let fps = CAM_FPS.to_string();
    let child = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-f", "v4l2", "-input_format", "mjpeg", "-video_size", &size])
        .args(["-framerate", &fps, "-i", &dev])
        .args(["-vf", &format!("scale={CAM_W}:{CAM_H},fps={fps}"), "-f", "rawvideo", "-pix_fmt", "yuv420p", "-"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("webcam (ffmpeg): {e}"))?;
    Ok(reader(child, (CAM_W * CAM_H * 3 / 2) as usize, tx, "tg-cam"))
}

/// I420 rimpicciolito (salti di pixel) a non più di `SEND_MAX_W` di lato.
pub fn shrink_i420(data: &[u8], w: u32, h: u32) -> Option<(u32, u32, Vec<u8>)> {
    if w == 0 || h == 0 || data.len() < (w * h * 3 / 2) as usize {
        return None;
    }
    let step = w.div_ceil(SEND_MAX_W).max(1);
    // misure pari, per il piano dei colori
    let nw = (w / step) & !1;
    let nh = (h / step) & !1;
    if nw == 0 || nh == 0 {
        return None;
    }
    let (y, rest) = data.split_at((w * h) as usize);
    let (u, v) = rest.split_at((w * h / 4) as usize);
    let mut out = Vec::with_capacity((nw * nh * 3 / 2) as usize);
    for r in 0..nh {
        for c in 0..nw {
            out.push(y[((r * step) * w + c * step) as usize]);
        }
    }
    for plane in [u, v] {
        for r in 0..nh / 2 {
            for c in 0..nw / 2 {
                out.push(plane[((r * step) * (w / 2) + c * step) as usize]);
            }
        }
    }
    Some((nw, nh, out))
}

/// Quello che serve dentro `on_frames` (altro thread): altoparlanti per
/// utente e la cadenza dei fotogrammi da mandare a Rondine.
#[derive(Default)]
pub struct Sinks {
    pub speakers: Mutex<HashMap<i64, mpsc::SyncSender<Vec<u8>>>>,
    pub last_video: Mutex<Option<Instant>>,
    pub audio_in: AtomicU64,
    pub audio_logged: AtomicBool,
}

/// I processi di una chiamata: si fermano con `stop`.
#[derive(Default)]
pub struct CallIo {
    pub mic: Option<Child>,
    pub spk: Option<Child>,
    pub cam: Option<Child>,
}

fn kill(c: &mut Option<Child>) {
    if let Some(mut c) = c.take() {
        let _ = c.kill();
        let _ = c.wait();
    }
}

impl CallIo {
    pub fn stop_camera(&mut self) {
        kill(&mut self.cam);
    }
    pub fn stop(&mut self) {
        kill(&mut self.mic);
        kill(&mut self.spk);
        kill(&mut self.cam);
    }
}

impl Drop for CallIo {
    fn drop(&mut self) {
        self.stop();
    }
}

pub type Shared = Arc<Sinks>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rimpicciolisce_i420() {
        let (w, h) = (640u32, 480u32);
        let mut data = vec![10u8; (w * h) as usize];
        data.extend(vec![128u8; (w * h / 2) as usize]);
        let (nw, nh, out) = shrink_i420(&data, w, h).unwrap();
        assert_eq!((nw, nh), (320, 240));
        assert_eq!(out.len(), (nw * nh * 3 / 2) as usize);
        assert_eq!(out[0], 10);
        assert_eq!(*out.last().unwrap(), 128);
    }
}
