//! Video delle chiamate: webcam → H.264 (Annex-B, un access unit alla volta)
//! e H.264 dell'altro → fotogrammi RGBA da disegnare, entrambi con ffmpeg in
//! processi separati (come l'audio: se Rondine cade, la webcam si spegne).
//!
//! Gli ultimi fotogrammi stanno in due posti fissi (`REMOTE` e `LOCAL`) che
//! la GUI legge quando ridisegna: niente immagini nel canale degli eventi.

use std::io::{Read, Write};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Instant;

use crate::i18n::tr;
use crate::worker::which;

/// Fotogrammi al secondo inviati: la cadenza «compatibile» di WhatsApp.
pub const FPS: u32 = 15;
/// Lato del riquadro in cui si decodifica il video dell'altro (resta il
/// rapporto d'aspetto, il resto è nero): basta per il pannello.
pub const REMOTE_SIDE: u32 = 640;
/// Lato dell'anteprima della propria webcam.
pub const LOCAL_SIDE: u32 = 200;

/// Un fotogramma pronto da disegnare.
#[derive(Clone)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub rgba: Arc<Vec<u8>>,
    /// cresce a ogni fotogramma: la GUI rifà l'immagine solo se cambia
    pub seq: u64,
}

#[derive(Clone, Copy)]
pub enum Slot {
    Remote,
    Local,
}

static REMOTE: Mutex<Option<Frame>> = Mutex::new(None);
static LOCAL: Mutex<Option<Frame>> = Mutex::new(None);
static SEQ: AtomicU64 = AtomicU64::new(1);

fn slot(s: Slot) -> &'static Mutex<Option<Frame>> {
    match s {
        Slot::Remote => &REMOTE,
        Slot::Local => &LOCAL,
    }
}

/// L'ultimo fotogramma di un posto, se c'è.
pub fn latest(s: Slot) -> Option<Frame> {
    slot(s).lock().ok()?.clone()
}

/// C'è un fotogramma in questo posto?
pub fn has(s: Slot) -> bool {
    slot(s).lock().is_ok_and(|g| g.is_some())
}

/// Gira un'immagine RGBA di `turn` quarti di giro in senso orario: i
/// telefoni mandano il video come lo vede il sensore, e a parte dicono di
/// quanto raddrizzarlo.
pub fn rotate(w: u32, h: u32, px: Vec<u8>, turn: u8) -> (u32, u32, Vec<u8>) {
    let turn = turn & 3;
    if turn == 0 || px.len() != (w * h * 4) as usize {
        return (w, h, px);
    }
    let (uw, uh) = (w as usize, h as usize);
    let (nw, nh) = if turn == 2 { (uw, uh) } else { (uh, uw) };
    let mut out = Vec::with_capacity(px.len());
    for y in 0..nh {
        for x in 0..nw {
            let (sx, sy) = match turn {
                1 => (y, uh - 1 - x),
                2 => (uw - 1 - x, uh - 1 - y),
                _ => (uw - 1 - y, x),
            };
            out.extend_from_slice(&px[(sy * uw + sx) * 4..][..4]);
        }
    }
    (nw as u32, nh as u32, out)
}

/// Mette un fotogramma I420 (YUV 4:2:0 planare) in un posto, in RGBA,
/// girato di `turn` quarti di giro in senso orario.
pub fn put_i420(s: Slot, w: u32, h: u32, data: &[u8], turn: u8) {
    let Some(rgba) = i420_to_rgba(w, h, data) else { return };
    let (w, h, rgba) = rotate(w, h, rgba, turn);
    let frame = Frame { width: w, height: h, rgba: Arc::new(rgba), seq: SEQ.fetch_add(1, Ordering::Relaxed) };
    if let Ok(mut g) = slot(s).lock() {
        *g = Some(frame);
    }
}

/// YUV 4:2:0 (BT.601, gamma ridotta) → RGBA.
pub fn i420_to_rgba(w: u32, h: u32, data: &[u8]) -> Option<Vec<u8>> {
    let (w, h) = (w as usize, h as usize);
    if w == 0 || h == 0 || w % 2 != 0 || h % 2 != 0 || data.len() < w * h * 3 / 2 {
        return None;
    }
    let (y, rest) = data.split_at(w * h);
    let (u, v) = rest.split_at(w * h / 4);
    let mut out = vec![255u8; w * h * 4];
    for r in 0..h {
        for c in 0..w {
            let yy = (y[r * w + c] as f32 - 16.0) * 1.164;
            let i = (r / 2) * (w / 2) + c / 2;
            let (uu, vv) = (u[i] as f32 - 128.0, v[i] as f32 - 128.0);
            let o = (r * w + c) * 4;
            out[o] = (yy + 1.596 * vv).clamp(0.0, 255.0) as u8;
            out[o + 1] = (yy - 0.392 * uu - 0.813 * vv).clamp(0.0, 255.0) as u8;
            out[o + 2] = (yy + 2.017 * uu).clamp(0.0, 255.0) as u8;
        }
    }
    Some(out)
}

/// Svuota un posto (video fermato).
pub fn clear(s: Slot) {
    if let Ok(mut g) = slot(s).lock() {
        *g = None;
    }
}

/// La webcam da usare: la prima `/dev/videoN` che sa catturare.
fn camera_device() -> Option<String> {
    (0..8).map(|i| format!("/dev/video{i}")).find(|p| {
        std::path::Path::new(p).exists()
            && std::fs::read_to_string(format!("/sys/class/video4linux/{}/index", &p[5..]))
                .map(|s| s.trim() == "0")
                .unwrap_or(true)
    })
}

/// Un fotogramma compresso (access unit) con l'istante in cui è uscito
/// dalla webcam: al buio la cadenza cala, e l'altro deve saperlo.
pub struct Shot {
    pub data: Vec<u8>,
    pub at: Instant,
}

/// Webcam accesa per la durata della chiamata video. Dropparla la spegne.
pub struct Camera {
    stop: Arc<AtomicBool>,
    child: Child,
    thread: Option<JoinHandle<()>>,
    preview: Option<Decoder>,
}

impl Camera {
    /// Accende la webcam: gli access unit escono da `frames` (canale corto,
    /// i vecchi si scartano). Con `preview` si vede anche la propria immagine.
    pub fn start(preview: bool) -> Result<(Self, async_channel::Receiver<Shot>), String> {
        if !which("ffmpeg") {
            return Err(tr("per il video serve ffmpeg").into());
        }
        let dev = camera_device().ok_or_else(|| tr("nessuna webcam trovata").to_string())?;
        let mut child = Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-nostdin"])
            .args(["-f", "v4l2", "-input_format", "mjpeg", "-video_size", "640x480"])
            .args(["-framerate", &FPS.to_string(), "-i", &dev])
            .args(["-vf", &format!("fps={FPS},format=yuv420p")])
            .args(["-c:v", "libx264", "-profile:v", "baseline", "-level", "3.1"])
            .args(["-preset", "ultrafast", "-tune", "zerolatency", "-b:v", "700k", "-maxrate", "900k", "-bufsize", "300k"])
            // un fotogramma intero al secondo: se all'altro si guasta
            // l'immagine, si rimette a posto subito
            .args(["-g", &FPS.to_string(), "-keyint_min", &FPS.to_string(), "-sc_threshold", "0", "-bf", "0"])
            .args(["-x264-params", "aud=1:repeat-headers=1:sliced-threads=0"])
            .args(["-f", "h264", "pipe:1"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("ffmpeg: {e}"))?;
        let mut out = child.stdout.take().ok_or("ffmpeg: stdout")?;
        let (tx, rx) = async_channel::bounded::<Shot>(4);
        let drain = rx.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_t = Arc::clone(&stop);
        let preview = if preview { Decoder::start(Slot::Local, LOCAL_SIDE).ok() } else { None };
        let preview_tx = preview.as_ref().map(|d| d.input.clone());
        let thread = std::thread::Builder::new()
            .name("rondine-camera".into())
            .spawn(move || {
                let mut split = AuSplitter::default();
                let mut buf = vec![0u8; 64 * 1024];
                while !stop_t.load(Ordering::Relaxed) {
                    let n = match out.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => n,
                    };
                    for au in split.push(&buf[..n]) {
                        if let Some(p) = &preview_tx {
                            let _ = p.try_send(au.clone());
                        }
                        if let Err(async_channel::TrySendError::Full(au)) = tx.try_send(Shot { data: au, at: Instant::now() }) {
                            // la rete è indietro: via il più vecchio
                            let _ = drain.try_recv();
                            let _ = tx.try_send(au);
                        }
                    }
                }
            })
            .ok();
        Ok((Self { stop, child, thread, preview }, rx))
    }
}

impl Drop for Camera {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        self.preview = None;
        clear(Slot::Local);
    }
}

/// Divide un flusso Annex-B in access unit al delimitatore (NAL 9, chiesto
/// a x264 con `aud=1`); il delimitatore stesso non si manda.
#[derive(Default)]
pub struct AuSplitter {
    buf: Vec<u8>,
}

/// Posizioni (inizio dello start code, inizio del NAL) degli start code.
fn start_codes(b: &[u8]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i + 3 <= b.len() {
        if b[i] == 0 && b[i + 1] == 0 && b[i + 2] == 1 {
            let begin = if i > 0 && b[i - 1] == 0 { i - 1 } else { i };
            out.push((begin, i + 3));
            i += 3;
        } else {
            i += 1;
        }
    }
    out
}

impl AuSplitter {
    pub fn push(&mut self, data: &[u8]) -> Vec<Vec<u8>> {
        self.buf.extend_from_slice(data);
        let codes = start_codes(&self.buf);
        // i delimitatori completi (si vede il byte del tipo)
        let auds: Vec<usize> = codes
            .iter()
            .filter(|(_, nal)| self.buf.get(*nal).is_some_and(|b| b & 0x1f == 9))
            .map(|(begin, _)| *begin)
            .collect();
        let mut out = Vec::new();
        // un AU è completo fra un delimitatore e il successivo
        for w in auds.windows(2) {
            let au = strip_aud(&self.buf[w[0]..w[1]]);
            if !au.is_empty() {
                out.push(au);
            }
        }
        if let Some(&last) = auds.last() {
            self.buf.drain(..last);
        }
        out
    }
}

/// Toglie il NAL delimitatore in testa all'AU.
fn strip_aud(au: &[u8]) -> Vec<u8> {
    let codes = start_codes(au);
    match codes.get(1) {
        Some(&(begin, _)) if au.get(codes[0].1).is_some_and(|b| b & 0x1f == 9) => au[begin..].to_vec(),
        _ => au.to_vec(),
    }
}

/// Decodifica H.264 in fotogrammi RGBA quadrati di lato `side`, messi nel
/// posto `slot`. Dropparlo ferma il processo.
pub struct Decoder {
    pub input: async_channel::Sender<Vec<u8>>,
    stop: Arc<AtomicBool>,
    child: Child,
    threads: Vec<JoinHandle<()>>,
    slot: Slot,
    /// quarti di giro in senso orario per raddrizzare i fotogrammi
    pub turn: Arc<AtomicU8>,
}

impl Decoder {
    pub fn start(slot_: Slot, side: u32) -> Result<Self, String> {
        let vf = format!(
            "scale={side}:{side}:force_original_aspect_ratio=decrease,pad={side}:{side}:(ow-iw)/2:(oh-ih)/2,format=rgba"
        );
        let mut child = Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "quiet", "-nostdin"])
            .args(["-fflags", "nobuffer", "-flags", "low_delay", "-probesize", "32", "-analyzeduration", "0"])
            .args(["-threads", "1", "-f", "h264", "-i", "pipe:0"])
            .args(["-vf", &vf, "-f", "rawvideo", "pipe:1"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("ffmpeg: {e}"))?;
        let mut stdin = child.stdin.take().ok_or("ffmpeg: stdin")?;
        let mut stdout = child.stdout.take().ok_or("ffmpeg: stdout")?;
        let (tx, rx) = async_channel::bounded::<Vec<u8>>(8);
        let stop = Arc::new(AtomicBool::new(false));
        let mut threads = Vec::new();
        let s1 = Arc::clone(&stop);
        threads.extend(
            std::thread::Builder::new()
                .name("rondine-video-in".into())
                .spawn(move || {
                    while !s1.load(Ordering::Relaxed) {
                        let Ok(au) = rx.recv_blocking() else { break };
                        if stdin.write_all(&au).is_err() || stdin.flush().is_err() {
                            break;
                        }
                    }
                })
                .ok(),
        );
        let s2 = Arc::clone(&stop);
        let turn = Arc::new(AtomicU8::new(0));
        let turn_t = Arc::clone(&turn);
        threads.extend(
            std::thread::Builder::new()
                .name("rondine-video-out".into())
                .spawn(move || {
                    let size = (side * side * 4) as usize;
                    let mut px = vec![0u8; size];
                    while !s2.load(Ordering::Relaxed) {
                        if stdout.read_exact(&mut px).is_err() {
                            break;
                        }
                        let frame = Frame {
                            width: side,
                            height: side,
                            rgba: Arc::new(rotate(side, side, px.clone(), turn_t.load(Ordering::Relaxed)).2),
                            seq: SEQ.fetch_add(1, Ordering::Relaxed),
                        };
                        if let Ok(mut g) = slot(slot_).lock() {
                            *g = Some(frame);
                        }
                    }
                })
                .ok(),
        );
        Ok(Self { input: tx, stop, child, threads, slot: slot_, turn })
    }
}

impl Drop for Decoder {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.input.close();
        let _ = self.child.kill();
        let _ = self.child.wait();
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
        clear(self.slot);
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn i420_grigio_e_rosso() {
        // 2x2: Y=235 (bianco), U=V=128 → bianco; poi un rosso puro (Y=81, U=90, V=240)
        let white = i420_to_rgba(2, 2, &[235, 235, 235, 235, 128, 128]).unwrap();
        assert!(white.chunks(4).all(|p| p[0] > 250 && p[1] > 250 && p[2] > 250 && p[3] == 255));
        let red = i420_to_rgba(2, 2, &[81, 81, 81, 81, 90, 240]).unwrap();
        assert!(red[0] > 240 && red[1] < 20 && red[2] < 20, "{:?}", &red[..4]);
        assert!(i420_to_rgba(3, 2, &[0; 9]).is_none(), "misure dispari");
    }

    use super::*;

    #[test]
    fn raddrizza_i_fotogrammi() {
        // 2x1: rosso, blu
        let (r, b) = ([255, 0, 0, 255], [0, 0, 255, 255]);
        let px = [r, b].concat();
        // un quarto in senso orario: il rosso (a sinistra) va in alto
        assert_eq!(rotate(2, 1, px.clone(), 1), (1, 2, [r, b].concat()));
        assert_eq!(rotate(2, 1, px.clone(), 2), (2, 1, [b, r].concat()));
        assert_eq!(rotate(2, 1, px.clone(), 3), (1, 2, [b, r].concat()));
        // quattro quarti e si torna com'era
        let mut all = (2, 1, px.clone());
        for _ in 0..4 {
            all = rotate(all.0, all.1, all.2, 1);
        }
        assert_eq!(all, (2, 1, px));
    }

    #[test]
    fn divide_gli_access_unit_al_delimitatore() {
        let aud = [0, 0, 0, 1, 9, 0xf0];
        let sps = [0, 0, 0, 1, 0x67, 1, 2];
        let idr = [0, 0, 1, 0x65, 7, 7, 7];
        let p = [0, 0, 0, 1, 0x41, 5];
        let stream: Vec<u8> = [&aud[..], &sps, &idr, &aud, &p, &aud].concat();
        let mut s = AuSplitter::default();
        // a pezzi, come arriva da una pipe
        let mut aus = Vec::new();
        for chunk in stream.chunks(5) {
            aus.extend(s.push(chunk));
        }
        assert_eq!(aus.len(), 2);
        assert_eq!(aus[0], [&sps[..], &idr].concat());
        assert_eq!(aus[1], p.to_vec());
    }

    /// Codifica un video di prova come farebbe la webcam e lo ridecodifica:
    /// gli AU tagliati qui devono essere H.264 valido.
    #[test]
    fn codifica_e_decodifica_in_locale() {
        if !which("ffmpeg") {
            return;
        }
        let out = Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "quiet", "-f", "lavfi", "-i", "testsrc=size=320x240:rate=15:duration=1"])
            .args(["-c:v", "libx264", "-profile:v", "baseline", "-preset", "ultrafast", "-bf", "0"])
            .args(["-x264-params", "aud=1:repeat-headers=1", "-f", "h264", "pipe:1"])
            .output();
        let Ok(out) = out else { return };
        if out.stdout.is_empty() {
            return; // ffmpeg senza libx264
        }
        let mut s = AuSplitter::default();
        let aus = s.push(&out.stdout);
        assert!(aus.len() >= 13, "solo {} AU", aus.len());
        let dec = Decoder::start(Slot::Remote, 64).unwrap();
        for au in aus {
            dec.input.send_blocking(au).unwrap();
        }
        let mut got = None;
        for _ in 0..100 {
            got = latest(Slot::Remote);
            if got.is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let f = got.expect("nessun fotogramma decodificato");
        assert_eq!((f.width, f.height, f.rgba.len()), (64, 64, 64 * 64 * 4));
        drop(dec);
        assert!(latest(Slot::Remote).is_none());
    }
}
