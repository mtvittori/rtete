//! Audio e video «External»: microfono e altoparlante passano da `pw-cat`
//! (PipeWire, ruolo Communication), la webcam da ffmpeg in I420. NTgCalls
//! riceve i campioni con `send_external_frame` e restituisce quelli dell'altro
//! con `on_frames`: niente modulo audio interno di WebRTC, che su questo
//! sistema non apre i dispositivi («Unable to set playout device»).

use std::collections::HashMap;
use std::io::{Read, Write};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use ntgcalls::{AudioDescription, Codec, FrameData, MediaSource, VideoDescription, VideoRotation};

/// 48 kHz mono s16le, a pezzi da 10 ms (come vuole WebRTC).
pub const RATE: u32 = 48_000;
pub const CHUNK: usize = (RATE as usize / 100) * 2;
pub const CAM_W: u32 = 640;
pub const CAM_H: u32 = 480;
pub const CAM_FPS: u8 = 15;
/// larghezza massima dei fotogrammi mandati a Rondine (base64 su una pipe):
/// quelli dell'altro e la mia anteprima
pub const REMOTE_MAX_W: u32 = 640;
pub const LOCAL_MAX_W: u32 = 320;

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
        decoder: None,
        encoder: None,
        hdr: None,
        adaptive_fps: None,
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

pub fn quarter_turns(r: VideoRotation) -> u8 {
    match r {
        VideoRotation::VideoRotation0 => 0,
        VideoRotation::VideoRotation90 => 1,
        VideoRotation::VideoRotation180 => 2,
        VideoRotation::VideoRotation270 => 3,
    }
}

fn pw_cat(record: bool) -> Command {
    // per le prove: un comando al posto di microfono/altoparlante (s16le
    // 48 kHz mono su stdout o da stdin)
    let var = if record { "RONDINE_TGCALL_MIC" } else { "RONDINE_TGCALL_SPK" };
    if let Ok(cmd) = std::env::var(var) {
        let mut c = Command::new("sh");
        c.args(["-c", &cmd]);
        return c;
    }
    let mut c = Command::new("pw-cat");
    // Rondine ci passa i dispositivi senza eco e rumore, se ci sono
    let var = if record { "RONDINE_TGCALL_MIC_TARGET" } else { "RONDINE_TGCALL_SPK_TARGET" };
    if let Ok(target) = std::env::var(var) {
        c.args(["--target", &target]);
    }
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

/// Microfono → pacchetti Opus da 20 ms (48 kHz mono, voce).
pub struct OpusMic {
    enc: opus::Encoder,
    buf: Vec<i16>,
    out: Vec<u8>,
}

impl OpusMic {
    pub const FRAME: usize = (RATE / 50) as usize;

    pub fn new() -> Result<Self, opus::Error> {
        let mut enc = opus::Encoder::new(RATE, opus::Channels::Mono, opus::Application::Voip)?;
        enc.set_bitrate(opus::Bitrate::Bits(32_000))?;
        enc.set_inband_fec(true)?;
        enc.set_packet_loss_perc(5)?;
        Ok(OpusMic { enc, buf: Vec::with_capacity(Self::FRAME * 2), out: vec![0; 1500] })
    }

    /// Accoda PCM s16le; quando c'è un pacchetto pronto lo restituisce.
    pub fn push(&mut self, pcm: &[u8]) -> Option<Vec<u8>> {
        self.buf.extend(pcm.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])));
        if self.buf.len() < Self::FRAME {
            return None;
        }
        let n = self.enc.encode(&self.buf[..Self::FRAME], &mut self.out).ok();
        self.buf.drain(..Self::FRAME);
        n.map(|n| self.out[..n].to_vec())
    }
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
        // il motore consegna l'audio dell'altro come pacchetti Opus, non PCM
        let mut dec = match opus::Decoder::new(RATE, opus::Channels::Mono) {
            Ok(d) => d,
            Err(e) => {
                eprintln!("tgcall: decoder Opus: {e}");
                return;
            }
        };
        let mut pcm = vec![0i16; 5760];
        let mut errors = 0u32;
        while let Ok(pkt) = rx.recv() {
            let n = match dec.decode(&pkt, &mut pcm, false) {
                Ok(n) => n,
                Err(e) => {
                    errors += 1;
                    if errors == 1 || errors % 500 == 0 {
                        eprintln!("tgcall: pacchetto Opus non valido ({} byte): {e} ({errors} errori)", pkt.len());
                    }
                    continue;
                }
            };
            let bytes: Vec<u8> = pcm[..n].iter().flat_map(|v| v.to_le_bytes()).collect();
            if input.write_all(&bytes).is_err() {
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
    // per le prove: un comando che scrive I420 640x480 su stdout
    if let Ok(cmd) = std::env::var("RONDINE_TGCALL_CAM") {
        let child = Command::new("sh")
            .args(["-c", &cmd])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("webcam finta: {e}"))?;
        return Ok(reader(child, (CAM_W * CAM_H * 3 / 2) as usize, tx, "tg-cam"));
    }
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

/// I420 rimpicciolito (salti di pixel) a non più di `max` di larghezza.
pub fn shrink_i420(data: &[u8], w: u32, h: u32, max: u32) -> Option<(u32, u32, Vec<u8>)> {
    if w == 0 || h == 0 || data.len() < (w * h * 3 / 2) as usize {
        return None;
    }
    let step = w.div_ceil(max).max(1);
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
    /// decodifica del video dell'altro, per utente
    pub videos: Mutex<HashMap<i64, crate::video::RemoteDec>>,
    pub audio_in: AtomicU64,
    pub audio_logged: AtomicBool,
    pub any_logged: AtomicBool,
    /// quarti di giro (senso orario) per raddrizzare il video dell'altro
    pub turn: Arc<AtomicU8>,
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
    fn opus_andata_e_ritorno() {
        let mut mic = OpusMic::new().unwrap();
        let mut dec = opus::Decoder::new(RATE, opus::Channels::Mono).unwrap();
        let mut pcm_out = vec![0i16; 5760];
        let mut tot = 0;
        for i in 0..50 {
            // 10 ms di tono a 440 Hz
            let chunk: Vec<u8> = (0..480)
                .flat_map(|k| {
                    let t = (i * 480 + k) as f32 / RATE as f32;
                    (((t * 440.0 * std::f32::consts::TAU).sin() * 8000.0) as i16).to_le_bytes()
                })
                .collect();
            if let Some(p) = mic.push(&chunk) {
                tot += dec.decode(&p, &mut pcm_out, false).unwrap();
            }
        }
        // 50 pezzi da 10 ms = 25 pacchetti da 20 ms = 0,5 s
        assert_eq!(tot, 24_000);
    }

    #[test]
    fn rimpicciolisce_i420() {
        let (w, h) = (640u32, 480u32);
        let mut data = vec![10u8; (w * h) as usize];
        data.extend(vec![128u8; (w * h / 2) as usize]);
        let (nw, nh, out) = shrink_i420(&data, w, h, LOCAL_MAX_W).unwrap();
        assert_eq!((nw, nh), (320, 240));
        assert_eq!(out.len(), (nw * nh * 3 / 2) as usize);
        assert_eq!(out[0], 10);
        assert_eq!(*out.last().unwrap(), 128);
    }
}
