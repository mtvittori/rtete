//! Video compresso: NTgCalls 4.0.0-beta07 vuole fotogrammi già codificati
//! (H264 in uscita) e consegna quelli dell'altro ancora codificati (H264,
//! H265, VP8, VP9 o AV1). Codifica e decodifica le fa ffmpeg, come la
//! webcam.

use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use ntgcalls::Codec;

use crate::io::{CAM_FPS, CAM_H, CAM_W};

/// Un fotogramma codificato pronto per il motore.
pub struct Encoded {
    pub data: Vec<u8>,
    pub keyframe: bool,
}

/// Webcam I420 → H264 (Annex B), un fotogramma per volta.
pub struct H264Enc {
    child: Child,
    input: Option<mpsc::SyncSender<Vec<u8>>>,
}

impl H264Enc {
    pub fn start(out: tokio::sync::mpsc::UnboundedSender<Encoded>) -> Result<Self, String> {
        let size = format!("{CAM_W}x{CAM_H}");
        let fps = CAM_FPS.to_string();
        let mut child = Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "yuv420p"])
            .args(["-s", &size, "-r", &fps, "-i", "-"])
            .args(["-c:v", "libx264", "-preset", "ultrafast", "-tune", "zerolatency", "-profile:v", "baseline"])
            .args(["-g", "30", "-bf", "0", "-b:v", "700k", "-maxrate", "900k", "-bufsize", "300k"])
            // AUD all'inizio di ogni fotogramma (per dividerli) e SPS/PPS
            // davanti a ogni fotogramma chiave
            .args(["-x264-params", "aud=1:repeat-headers=1", "-f", "h264", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("codifica video (ffmpeg): {e}"))?;
        let mut stdin = child.stdin.take().ok_or("codifica video: stdin")?;
        let mut stdout = child.stdout.take().ok_or("codifica video: stdout")?;
        // coda di due: se ffmpeg resta indietro si salta un fotogramma
        let (tx, rx) = mpsc::sync_channel::<Vec<u8>>(2);
        let _ = std::thread::Builder::new().name("tg-venc-in".into()).spawn(move || {
            while let Ok(f) = rx.recv() {
                if stdin.write_all(&f).is_err() {
                    break;
                }
            }
        });
        let _ = std::thread::Builder::new().name("tg-venc-out".into()).spawn(move || {
            let mut buf = Vec::new();
            let mut chunk = vec![0u8; 64 * 1024];
            while let Ok(n) = stdout.read(&mut chunk) {
                if n == 0 {
                    break;
                }
                buf.extend_from_slice(&chunk[..n]);
                for data in split_on_aud(&mut buf) {
                    let keyframe = has_idr(&data);
                    if out.send(Encoded { data, keyframe }).is_err() {
                        return;
                    }
                }
            }
        });
        Ok(H264Enc { child, input: Some(tx) })
    }

    /// Un fotogramma I420 640x480; se l'encoder è indietro si scarta.
    pub fn push(&self, frame: Vec<u8>) {
        if let Some(tx) = &self.input {
            let _ = tx.try_send(frame);
        }
    }
}

impl Drop for H264Enc {
    fn drop(&mut self) {
        self.input = None;
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Posizioni dei codici d'inizio di un'AUD (NAL tipo 9).
fn aud_positions(b: &[u8]) -> Vec<usize> {
    let mut out = Vec::new();
    let mut i = 0;
    while i + 3 < b.len() {
        if b[i] == 0 && b[i + 1] == 0 && b[i + 2] == 1 && b[i + 3] & 0x1f == 9 {
            // il codice da 4 byte comincia uno prima
            out.push(if i > 0 && b[i - 1] == 0 { i - 1 } else { i });
            i += 4;
        } else {
            i += 1;
        }
    }
    out
}

/// Toglie da `buf` i fotogrammi completi (da un'AUD alla successiva).
pub fn split_on_aud(buf: &mut Vec<u8>) -> Vec<Vec<u8>> {
    let pos = aud_positions(buf);
    if pos.len() < 2 {
        return Vec::new();
    }
    let frames = pos.windows(2).map(|w| buf[w[0]..w[1]].to_vec()).collect();
    buf.drain(..pos[pos.len() - 1]);
    frames
}

/// C'è una fetta IDR (NAL tipo 5)?
pub fn has_idr(b: &[u8]) -> bool {
    b.windows(4).any(|w| w[0] == 0 && w[1] == 0 && w[2] == 1 && w[3] & 0x1f == 5)
}

/// Video dell'altro: fotogrammi codificati → I420.
pub struct RemoteDec {
    tx: mpsc::SyncSender<(Codec, Vec<u8>)>,
}

/// Fotogramma decodificato: larghezza, altezza, I420.
pub type Decoded = (u32, u32, Vec<u8>);
type OnFrame = std::sync::Arc<dyn Fn(Decoded) + Send + Sync>;

impl RemoteDec {
    /// `on_frame` riceve al più un fotogramma ogni `every`.
    pub fn start(every: Duration, on_frame: impl Fn(Decoded) + Send + Sync + 'static) -> Self {
        let (tx, rx) = mpsc::sync_channel::<(Codec, Vec<u8>)>(60);
        let on_frame: OnFrame = std::sync::Arc::new(on_frame);
        let _ = std::thread::Builder::new().name("tg-vdec".into()).spawn(move || {
            let mut cur: Option<(Codec, Child, ChildStdin, u64)> = None;
            let mut warned = false;
            while let Ok((codec, data)) = rx.recv() {
                if cur.as_ref().is_some_and(|c| c.0 != codec) {
                    if let Some((_, mut child, ..)) = cur.take() {
                        let _ = child.kill();
                        let _ = child.wait();
                    }
                }
                if cur.is_none() {
                    match spawn_decoder(codec, every, std::sync::Arc::clone(&on_frame)) {
                        Ok((child, mut stdin)) => {
                            eprintln!("tgcall: decodifica video {codec:?}");
                            if is_ivf(codec) && stdin.write_all(&ivf_header(codec)).is_err() {
                                continue;
                            }
                            cur = Some((codec, child, stdin, 0));
                        }
                        Err(e) => {
                            if !warned {
                                eprintln!("tgcall: {e}");
                                warned = true;
                            }
                            continue;
                        }
                    }
                }
                let Some((_, _, stdin, pts)) = cur.as_mut() else { continue };
                let ok = if is_ivf(codec) {
                    let mut h = Vec::with_capacity(12);
                    h.extend_from_slice(&(data.len() as u32).to_le_bytes());
                    h.extend_from_slice(&pts.to_le_bytes());
                    *pts += 1;
                    stdin.write_all(&h).and_then(|_| stdin.write_all(&data)).is_ok()
                } else {
                    stdin.write_all(&data).is_ok()
                };
                if !ok {
                    // ffmpeg è uscito: si riparte al prossimo fotogramma
                    if let Some((_, mut child, ..)) = cur.take() {
                        let _ = child.kill();
                        let _ = child.wait();
                    }
                }
            }
            if let Some((_, mut child, stdin, _)) = cur.take() {
                drop(stdin);
                let _ = child.kill();
                let _ = child.wait();
            }
        });
        RemoteDec { tx }
    }

    pub fn push(&self, codec: Codec, data: Vec<u8>) {
        let _ = self.tx.try_send((codec, data));
    }
}

fn is_ivf(c: Codec) -> bool {
    matches!(c, Codec::Vp8 | Codec::Vp9 | Codec::Av1)
}

/// Intestazione IVF: le misure vere le legge il decoder dal flusso.
fn ivf_header(c: Codec) -> Vec<u8> {
    let fourcc: &[u8; 4] = match c {
        Codec::Vp8 => b"VP80",
        Codec::Vp9 => b"VP90",
        _ => b"AV01",
    };
    let mut h = Vec::with_capacity(32);
    h.extend_from_slice(b"DKIF");
    h.extend_from_slice(&0u16.to_le_bytes());
    h.extend_from_slice(&32u16.to_le_bytes());
    h.extend_from_slice(fourcc);
    h.extend_from_slice(&(CAM_W as u16).to_le_bytes());
    h.extend_from_slice(&(CAM_H as u16).to_le_bytes());
    h.extend_from_slice(&(CAM_FPS as u32).to_le_bytes());
    h.extend_from_slice(&1u32.to_le_bytes());
    h.extend_from_slice(&0u32.to_le_bytes());
    h.extend_from_slice(&0u32.to_le_bytes());
    h
}

fn spawn_decoder(codec: Codec, every: Duration, on_frame: OnFrame) -> Result<(Child, ChildStdin), String> {
    let fmt = match codec {
        Codec::H264 => "h264",
        Codec::H265 => "hevc",
        Codec::Vp8 | Codec::Vp9 | Codec::Av1 => "ivf",
        other => return Err(format!("video in arrivo in {other:?}: non so decodificarlo")),
    };
    let mut child = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-fflags", "nobuffer", "-flags", "low_delay"])
        .args(["-probesize", "32", "-analyzeduration", "0", "-f", fmt, "-i", "-"])
        // misure fisse per tutta la chiamata: se l'altro gira il telefono
        // l'immagine si adatta dentro il riquadro
        .args(["-vf", "scale=320:320:force_original_aspect_ratio=decrease,pad=ceil(iw/2)*2:ceil(ih/2)*2"])
        .args(["-fps_mode", "passthrough", "-pix_fmt", "yuv420p", "-f", "yuv4mpegpipe", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("decodifica video (ffmpeg): {e}"))?;
    let stdin = child.stdin.take().ok_or("decodifica video: stdin")?;
    let stdout = child.stdout.take().ok_or("decodifica video: stdout")?;
    let _ = std::thread::Builder::new().name("tg-vdec-out".into()).spawn(move || {
        let mut r = BufReader::new(stdout);
        let Some((w, h)) = y4m_header(&mut r) else { return };
        let size = (w * h * 3 / 2) as usize;
        let mut line = Vec::new();
        let mut frame = vec![0u8; size];
        let mut last: Option<Instant> = None;
        loop {
            line.clear();
            // «FRAME…\n» davanti a ogni fotogramma
            if r.read_until(b'\n', &mut line).ok().is_none_or(|n| n == 0) {
                break;
            }
            if r.read_exact(&mut frame).is_err() {
                break;
            }
            if last.is_some_and(|t| t.elapsed() < every) {
                continue;
            }
            last = Some(Instant::now());
            on_frame((w, h, frame.clone()));
        }
    });
    Ok((child, stdin))
}

/// «YUV4MPEG2 W480 H360 …» → (480, 360).
fn y4m_header(r: &mut impl BufRead) -> Option<(u32, u32)> {
    let mut line = String::new();
    r.read_line(&mut line).ok()?;
    parse_y4m(&line)
}

fn parse_y4m(line: &str) -> Option<(u32, u32)> {
    let mut it = line.split_whitespace();
    if it.next()? != "YUV4MPEG2" {
        return None;
    }
    let (mut w, mut h) = (None, None);
    for t in it {
        if let Some(v) = t.strip_prefix('W') {
            w = v.parse().ok();
        } else if let Some(v) = t.strip_prefix('H') {
            h = v.parse().ok();
        }
    }
    Some((w?, h?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn divide_sulle_aud() {
        let aud = [0, 0, 0, 1, 9, 0xf0];
        let idr = [0, 0, 1, 0x65, 1, 2, 3];
        let p = [0, 0, 1, 0x41, 4, 5];
        let mut buf = Vec::new();
        buf.extend_from_slice(&aud);
        buf.extend_from_slice(&idr);
        buf.extend_from_slice(&aud);
        buf.extend_from_slice(&p);
        buf.extend_from_slice(&aud);
        let f = split_on_aud(&mut buf);
        assert_eq!(f.len(), 2);
        assert!(has_idr(&f[0]));
        assert!(!has_idr(&f[1]));
        // resta l'ultima AUD, inizio del prossimo fotogramma
        assert_eq!(buf, aud);
    }

    #[test]
    fn legge_y4m() {
        assert_eq!(parse_y4m("YUV4MPEG2 W480 H360 F15:1 Ip A1:1 C420jpeg\n"), Some((480, 360)));
        assert_eq!(parse_y4m("altro"), None);
    }

    #[test]
    fn ivf_da_32_byte() {
        let h = ivf_header(Codec::Vp8);
        assert_eq!(h.len(), 32);
        assert_eq!(&h[8..12], b"VP80");
    }
}
