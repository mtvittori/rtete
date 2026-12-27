//! Audio PCM a bassa latenza (16 kHz, mono, s16le, frame da 960 campioni = 60 ms)
//! per le chiamate vocali, più la suoneria (in arrivo e tono di libero in uscita).
//!
//! Usa processi separati (`pw-cat` su PipeWire, con ripiego su `parecord`/`pacat`):
//! se Rondine si chiude anche bruscamente, le pipe si rompono e il microfono
//! si spegne da solo.

use std::io::{Read, Write};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::thread::JoinHandle;

use crate::i18n::tr;
use crate::trf;
use crate::worker::which;

/// Il registro delle chiamate (`calls.log` nella cartella dati): solo eventi,
/// stati, conteggi ed errori, niente chiavi né audio. Serve a capire una
/// chiamata andata storta; oltre 1 MB si ricomincia.
pub fn call_log(msg: &str) {
    let path = crate::paths::data_dir().join("calls.log");
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > 1 << 20) {
        let _ = std::fs::remove_file(&path);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        let now = jiff::Zoned::now().strftime("%Y-%m-%d %H:%M:%S%.3f");
        let _ = writeln!(f, "{now} {msg}");
    }
}

/// Frequenza di campionamento richiesta da WhatsApp (MLOW PCM).
pub const SAMPLE_RATE: u32 = 16_000;
/// 60 ms a 16 kHz = 960 campioni = 1920 byte s16le.
pub const FRAME_SAMPLES: usize = 960;
const FRAME_BYTES: usize = FRAME_SAMPLES * 2;
/// Code corte: nel VoIP meglio scartare un frame vecchio che accumulare ritardo.
const CHANNEL_CAP: usize = 6;

/// Nomi dei dispositivi ripuliti, finché dura una chiamata.
pub const CLEAN_MIC: &str = "rondine_mic";
pub const CLEAN_SPK: &str = "rondine_spk";

/// Il filtro WebRTC di PipeWire per le chiamate: toglie dal microfono quello
/// che esce dalle casse (eco) e il rumore di fondo. Aggiunge un microfono e
/// un altoparlante virtuali sopra quelli predefiniti, e sparisce quando si
/// droppa. Chiamate insieme ne condividono uno.
pub struct EchoCancel {
    module: String,
}

impl EchoCancel {
    /// `None` se il sistema non ce l'ha: si chiama lo stesso, senza filtro.
    pub fn start() -> Option<Arc<Self>> {
        static SHARED: Mutex<Weak<EchoCancel>> = Mutex::new(Weak::new());
        let mut shared = SHARED.lock().ok()?;
        if let Some(live) = shared.upgrade() {
            return Some(live);
        }
        // uno rimasto da una Rondine chiusa a chiamata aperta
        for id in stale_modules(&pactl(&["list", "short", "modules"]).ok()?) {
            let _ = pactl(&["unload-module", id]);
        }
        let source = format!("source_name={CLEAN_MIC}");
        let sink = format!("sink_name={CLEAN_SPK}");
        let res = pactl(&[
            "load-module",
            "module-echo-cancel",
            "aec_method=webrtc",
            &source,
            &sink,
            "rate=48000",
            "channels=1",
            // niente guadagno automatico: nelle pause alzerebbe il fruscio
            r#"aec_args="webrtc.noise_suppression=true webrtc.high_pass_filter=true webrtc.gain_control=false""#,
        ]);
        match res {
            Ok(id) => {
                call_log("audio: filtro eco e rumore acceso");
                let live = Arc::new(Self { module: id.trim().to_string() });
                *shared = Arc::downgrade(&live);
                Some(live)
            }
            Err(e) => {
                call_log(&format!("audio: senza filtro eco e rumore: {e}"));
                None
            }
        }
    }
}

impl Drop for EchoCancel {
    fn drop(&mut self) {
        let _ = pactl(&["unload-module", &self.module]);
    }
}

fn pactl(args: &[&str]) -> Result<String, String> {
    let out = Command::new("pactl").args(args).stdin(Stdio::null()).output().map_err(|e| format!("pactl: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

/// Gli id dei nostri filtri in `pactl list short modules`.
fn stale_modules(list: &str) -> Vec<&str> {
    let ours = format!("source_name={CLEAN_MIC}");
    list.lines()
        .filter(|l| l.contains("module-echo-cancel") && l.split_whitespace().any(|w| w == ours))
        .filter_map(|l| l.split_whitespace().next())
        .collect()
}

/// Coppia microfono + altoparlante attiva per la durata di una chiamata.
/// Dropparla ferma subito entrambi i processi audio.
pub struct CallAudio {
    stop: Arc<AtomicBool>,
    mic_child: Child,
    spk_child: Child,
    mic_thread: Option<JoinHandle<()>>,
    spk_thread: Option<JoinHandle<()>>,
    /// si spegne per ultimo, dopo chi lo usa
    clean: Option<Arc<EchoCancel>>,
}

/// Estremi dei canali PCM da consegnare al motore VoIP.
pub struct CallAudioEndpoints {
    /// Il motore legge qui i frame del microfono (sempre esattamente 960 campioni).
    pub mic_rx: async_channel::Receiver<Vec<i16>>,
    /// Il motore scrive qui i frame decodificati da riprodurre sull'altoparlante.
    pub spk_tx: async_channel::Sender<Vec<i16>>,
    /// Guardia da tenere viva finché dura la chiamata.
    pub guard: CallAudio,
}

impl CallAudio {
    /// Avvia cattura microfono e riproduzione altoparlante sul sistema.
    pub fn start() -> Result<CallAudioEndpoints, String> {
        let clean = EchoCancel::start();
        let (mic_cmd, spk_cmd) = system_audio_commands(clean.is_some())?;
        let mut ends = Self::from_commands(mic_cmd, spk_cmd)?;
        ends.guard.clean = clean;
        Ok(ends)
    }

    /// Avvia l'I/O PCM con i comandi scelti (usato anche nei test locali senza rete).
    pub fn from_commands(mut mic_cmd: Command, mut spk_cmd: Command) -> Result<CallAudioEndpoints, String> {
        let mut mic_child = mic_cmd
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| trf!("microfono: {}", e))?;

        let mut spk_child = match spk_cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(c) => c,
            Err(e) => {
                let _ = mic_child.kill();
                let _ = mic_child.wait();
                return Err(trf!("altoparlante: {}", e));
            }
        };

        let (mic_tx, mic_rx) = async_channel::bounded::<Vec<i16>>(CHANNEL_CAP);
        let (spk_tx, spk_rx) = async_channel::bounded::<Vec<i16>>(CHANNEL_CAP);
        let stop = Arc::new(AtomicBool::new(false));

        let mut mic_out = mic_child.stdout.take();
        let stop_mic = Arc::clone(&stop);
        let mic_rx_drain = mic_rx.clone();
        let mic_thread = std::thread::Builder::new()
            .name("rondine-call-mic".into())
            .spawn(move || {
                let Some(ref mut out) = mic_out else { return };
                let mut raw = vec![0u8; FRAME_BYTES];
                while !stop_mic.load(Ordering::Relaxed) {
                    if out.read_exact(&mut raw).is_err() {
                        break;
                    }
                    let frame = bytes_to_i16(&raw);
                    match mic_tx.try_send(frame) {
                        Ok(()) => {}
                        Err(async_channel::TrySendError::Full(frame)) => {
                            // scarta il frame più vecchio così la latenza non cresce mai
                            let _ = mic_rx_drain.try_recv();
                            let _ = mic_tx.try_send(frame);
                        }
                        Err(async_channel::TrySendError::Closed(_)) => break,
                    }
                }
            })
            .ok();

        let mut spk_in = spk_child.stdin.take();
        let stop_spk = Arc::clone(&stop);
        let spk_thread = std::thread::Builder::new()
            .name("rondine-call-spk".into())
            .spawn(move || {
                let Some(ref mut input) = spk_in else { return };
                let mut buf = Vec::with_capacity(FRAME_BYTES);
                while !stop_spk.load(Ordering::Relaxed) {
                    let Ok(frame) = spk_rx.recv_blocking() else {
                        break;
                    };
                    if frame.is_empty() {
                        continue;
                    }
                    i16_to_bytes(&frame, &mut buf);
                    if input.write_all(&buf).is_err() {
                        break;
                    }
                    let _ = input.flush();
                }
            })
            .ok();

        Ok(CallAudioEndpoints {
            mic_rx,
            spk_tx,
            guard: Self { stop, mic_child, spk_child, mic_thread, spk_thread, clean: None },
        })
    }
}

impl Drop for CallAudio {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = self.mic_child.kill();
        let _ = self.spk_child.kill();
        let _ = self.mic_child.wait();
        let _ = self.spk_child.wait();
        if let Some(t) = self.mic_thread.take() {
            let _ = t.join();
        }
        if let Some(t) = self.spk_thread.take() {
            let _ = t.join();
        }
    }
}

/// `clean`: passa dai dispositivi di `EchoCancel`.
fn system_audio_commands(clean: bool) -> Result<(Command, Command), String> {
    if which("pw-cat") {
        let mut mic = Command::new("pw-cat");
        let mut spk = Command::new("pw-cat");
        if clean {
            mic.args(["--target", CLEAN_MIC]);
            spk.args(["--target", CLEAN_SPK]);
        }
        mic.args([
            "--record",
            "--raw",
            "--format",
            "s16",
            "--rate",
            "16000",
            "--channels",
            "1",
            "--latency",
            "20ms",
            "--media-role",
            "Communication",
            "-P",
            r#"{ node.name="rondine-call-mic" application.name="Rondine" }"#,
            "-",
        ]);
        spk.args([
            "--playback",
            "--raw",
            "--format",
            "s16",
            "--rate",
            "16000",
            "--channels",
            "1",
            "--latency",
            "20ms",
            "--media-role",
            "Communication",
            "-P",
            r#"{ node.name="rondine-call-spk" application.name="Rondine" }"#,
            "-",
        ]);
        return Ok((mic, spk));
    }
    if which("parecord") && which("pacat") {
        let mut mic = Command::new("parecord");
        let mut spk = Command::new("pacat");
        if clean {
            mic.arg(format!("--device={CLEAN_MIC}"));
            spk.arg(format!("--device={CLEAN_SPK}"));
        }
        mic.args([
            "--raw",
            "--format=s16le",
            "--rate=16000",
            "--channels=1",
            "--latency-msec=20",
            "--process-time-msec=20",
            "--client-name=Rondine",
        ]);
        spk.args([
            "--playback",
            "--raw",
            "--format=s16le",
            "--rate=16000",
            "--channels=1",
            "--latency-msec=20",
            "--process-time-msec=20",
            "--client-name=Rondine",
        ]);
        return Ok((mic, spk));
    }
    Err(tr("per le chiamate serve PipeWire (pw-cat) o PulseAudio (parecord/pacat)").into())
}

pub fn bytes_to_i16(raw: &[u8]) -> Vec<i16> {
    raw.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect()
}

pub fn i16_to_bytes(samples: &[i16], out: &mut Vec<u8>) {
    out.clear();
    out.reserve(samples.len() * 2);
    for &s in samples {
        out.extend_from_slice(&s.to_le_bytes());
    }
}

// ---------------- Suoneria e tono di libero ----------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RingKind {
    /// Squillo di chiamata in arrivo (doppio trillo morbido).
    Incoming,
    /// Tono di libero mentre l'altro telefono squilla.
    Outgoing,
}

/// Suoneria sintetizzata in PCM 16 kHz: si ferma subito quando viene droppata.
pub struct Ringtone {
    kind: RingKind,
    stop: Arc<AtomicBool>,
    child: Child,
    thread: Option<JoinHandle<()>>,
}

impl Ringtone {
    pub fn kind(&self) -> RingKind {
        self.kind
    }

    pub fn start(kind: RingKind) -> Option<Self> {
        let mut cmd = if which("pw-cat") {
            let mut c = Command::new("pw-cat");
            c.args([
                "--playback",
                "--raw",
                "--format",
                "s16",
                "--rate",
                "16000",
                "--channels",
                "1",
                "--latency",
                "40ms",
                "--media-role",
                "Notification",
                "-P",
                r#"{ node.name="rondine-ringtone" application.name="Rondine" }"#,
                "-",
            ]);
            c
        } else if which("pacat") {
            let mut c = Command::new("pacat");
            c.args([
                "--playback",
                "--raw",
                "--format=s16le",
                "--rate=16000",
                "--channels=1",
                "--latency-msec=40",
                "--client-name=Rondine",
            ]);
            c
        } else {
            return None;
        };

        let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().ok()?;
        let mut stdin = child.stdin.take()?;
        let stop = Arc::new(AtomicBool::new(false));
        let stop_t = Arc::clone(&stop);

        let thread = std::thread::Builder::new()
            .name("rondine-ringtone".into())
            .spawn(move || {
                let cycle = ring_cycle_pcm(kind);
                // scriviamo a fette da 40 ms (1280 byte) così lo stop è quasi immediato
                let chunk_bytes = (SAMPLE_RATE as usize / 25) * 2;
                let mut offset = 0usize;
                while !stop_t.load(Ordering::Relaxed) {
                    let end = (offset + chunk_bytes).min(cycle.len());
                    if stdin.write_all(&cycle[offset..end]).is_err() {
                        break;
                    }
                    offset = if end >= cycle.len() { 0 } else { end };
                }
            })
            .ok();

        Some(Self { kind, stop, child, thread })
    }
}

impl Drop for Ringtone {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Genera un intero ciclo di suoneria in PCM s16le 16 kHz mono.
pub fn ring_cycle_pcm(kind: RingKind) -> Vec<u8> {
    let sr = SAMPLE_RATE as f32;
    let total_samples = match kind {
        RingKind::Incoming => (SAMPLE_RATE as usize * 27) / 10, // 2,7 s
        RingKind::Outgoing => SAMPLE_RATE as usize * 4,         // 4,0 s
    };
    let mut samples = vec![0i16; total_samples];
    match kind {
        RingKind::Incoming => {
            // due impulsi morbidi da 350 ms (Do5 + Mi5) separati da 150 ms
            add_burst(&mut samples, sr, 0.0, 0.35, &[523.25, 659.25], 2800.0);
            add_burst(&mut samples, sr, 0.50, 0.35, &[523.25, 659.25], 2800.0);
        }
        RingKind::Outgoing => {
            // classico tono di libero europeo: 425 Hz per 1 s, pausa 3 s
            add_burst(&mut samples, sr, 0.0, 1.0, &[425.0], 2600.0);
        }
    }
    let mut out = Vec::with_capacity(samples.len() * 2);
    i16_to_bytes(&samples, &mut out);
    out
}

fn add_burst(buf: &mut [i16], sr: f32, start_s: f32, dur_s: f32, freqs: &[f32], amp: f32) {
    let start = (start_s * sr) as usize;
    let len = (dur_s * sr) as usize;
    let fade = (0.015 * sr) as usize;
    for i in 0..len {
        let idx = start + i;
        if idx >= buf.len() {
            break;
        }
        let env = if i < fade {
            i as f32 / fade as f32
        } else if i + fade > len {
            (len - i) as f32 / fade as f32
        } else {
            1.0
        };
        let t = i as f32 / sr;
        let sum: f32 = freqs.iter().map(|&f| (2.0 * std::f32::consts::PI * f * t).sin()).sum();
        let val = (buf[idx] as f32 + sum * amp * env).clamp(i16::MIN as f32, i16::MAX as f32);
        buf[idx] = val as i16;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Con PipeWire: il filtro c'è, è uno solo, e sparisce alla fine.
    #[test]
    #[ignore = "vuole PipeWire"]
    fn filtro_vero_si_accende_e_si_spegne() {
        let ours = || stale_modules(&pactl(&["list", "short", "modules"]).unwrap()).len();
        let a = EchoCancel::start().unwrap();
        let b = EchoCancel::start().unwrap();
        assert_eq!(ours(), 1);
        drop(a);
        assert_eq!(ours(), 1);
        // il microfono arriva davvero da lì
        let ends = CallAudio::start().unwrap();
        for _ in 0..10 {
            assert_eq!(ends.mic_rx.recv_blocking().unwrap().len(), FRAME_SAMPLES);
        }
        let used = pactl(&["list", "source-outputs"]).unwrap();
        assert!(used.contains("rondine-call-mic"));
        drop(ends);
        drop(b);
        assert_eq!(ours(), 0);
    }

    #[test]
    fn si_tolgono_solo_i_filtri_nostri() {
        let list = "7\tmodule-echo-cancel\taec_method=webrtc source_name=rondine_mic sink_name=rondine_spk\t\n\
                    8\tmodule-echo-cancel\tsource_name=altro_mic\t\n9\tmodule-null-sink\tsink_name=rondine_mic\n";
        assert_eq!(stale_modules(list), ["7"]);
    }

    #[test]
    fn conversione_pcm_roundtrip() {
        let src: Vec<i16> = (0..FRAME_SAMPLES).map(|i| ((i as i32 * 37) - 15000) as i16).collect();
        let mut raw = Vec::new();
        i16_to_bytes(&src, &mut raw);
        assert_eq!(raw.len(), FRAME_BYTES);
        assert_eq!(bytes_to_i16(&raw), src);
    }

    #[test]
    fn suoneria_ha_tono_e_silenzio() {
        for kind in [RingKind::Incoming, RingKind::Outgoing] {
            let raw = ring_cycle_pcm(kind);
            let samples = bytes_to_i16(&raw);
            let peak_start = samples[..4000].iter().map(|s| s.unsigned_abs()).max().unwrap_or(0);
            let peak_end = samples[samples.len() - 4000..].iter().map(|s| s.unsigned_abs()).max().unwrap_or(0);
            assert!(peak_start > 1000, "inizio silenzioso per {kind:?}");
            assert_eq!(peak_end, 0, "coda non silenziosa per {kind:?}");
        }
    }

    /// Loopback audio locale senza rete: sorgente sintetica → canale → uscita su file temporaneo.
    #[test]
    fn loopback_locale_frame_da_960_campioni() {
        if !which("ffmpeg") {
            return;
        }
        let tmp = std::env::temp_dir().join(format!("rondine-call-loopback-{}.pcm", std::process::id()));
        let mut mic = Command::new("ffmpeg");
        mic.args([
            "-hide_banner",
            "-loglevel",
            "quiet",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:sample_rate=16000:duration=0.35",
            "-ac",
            "1",
            "-ar",
            "16000",
            "-f",
            "s16le",
            "pipe:1",
        ]);
        let mut spk = Command::new("sh");
        spk.args(["-c", &format!("cat > '{}'", tmp.display())]);

        let endpoints = CallAudio::from_commands(mic, spk).expect("avvio audio di test");
        let mut received = 0usize;
        while let Ok(frame) = endpoints.mic_rx.recv_blocking() {
            assert_eq!(frame.len(), FRAME_SAMPLES);
            assert!(frame.iter().any(|&s| s.unsigned_abs() > 1000));
            endpoints.spk_tx.send_blocking(frame).unwrap();
            received += 1;
            if received >= 4 {
                break;
            }
        }
        assert_eq!(received, 4);
        // chiudiamo il sender prima del drop così `cat` svuota e termina pulito
        drop(endpoints.spk_tx);
        std::thread::sleep(std::time::Duration::from_millis(80));
        drop(endpoints.guard);

        let written = std::fs::read(&tmp).unwrap_or_default();
        let _ = std::fs::remove_file(&tmp);
        assert!(written.len() >= FRAME_BYTES * 4, "scritti solo {} byte", written.len());
    }
}
