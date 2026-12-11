//! Messaggi vocali: registra dal microfono con ffmpeg in un Ogg/Opus
//! temporaneo. L'audio passa da una pipe: se Rondine si chiude, anche
//! male, la pipe si rompe e il microfono si spegne da solo.

use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Instant;

use rondine::model::ChatRef;
use rondine::{tr, trf};

use crate::net::Env;

/// Il microfono predefinito (PipeWire e PulseAudio).
const MIC: &[&str] = &["-f", "pulse", "-i", "default"];
/// I livelli: campioni al secondo e quanti ne riassume uno (un decimo).
const LEVEL_HZ: usize = 8000;
const LEVEL_STEP: usize = LEVEL_HZ / 10;
/// Durata massima di un vocale, in secondi.
const MAX_SECS: &str = "3600";

/// Una registrazione in corso. Buttarla via spegne il microfono e
/// cancella il file.
pub struct Recording {
    child: Child,
    copy: Option<JoinHandle<std::io::Result<u64>>>,
    /// il picco di ogni decimo di secondo, dal vivo
    levels: Arc<Mutex<Vec<u16>>>,
    meter: Option<JoinHandle<()>>,
    path: PathBuf,
    /// va cancellato: non è (ancora) stata consegnata
    keep: bool,
    pub started: Instant,
    pub env: Env,
    pub chat: ChatRef,
}

/// Un vocale pronto da inviare.
#[derive(Debug, Clone)]
pub struct Voice {
    pub path: PathBuf,
    pub seconds: u32,
    pub wave: Vec<u8>,
    pub env: Env,
    pub chat: ChatRef,
    pub reply_to: Option<i32>,
}

impl Recording {
    pub fn start(env: Env, chat: ChatRef) -> Result<Self, String> {
        Self::from_input(MIC, env, chat, rondine::paths::tmp_dir())
    }

    fn from_input(input: &[&str], env: Env, chat: ChatRef, dir: PathBuf) -> Result<Self, String> {
        let e = |e: std::io::Error| trf!("registrazione: {}", e);
        std::fs::create_dir_all(&dir).map_err(e)?;
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
        let path = dir.join(format!("voice-{stamp}.ogg"));
        let mut child = Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "quiet"])
            .args(["-nostats", "-t", MAX_SECS])
            .args(input)
            .args(["-ac", "1", "-ar", "48000", "-c:a", "libopus", "-b:a", "32k"])
            .args(["-application", "voip", "-f", "ogg", "pipe:1"])
            // muto com'è, stderr porta i campioni grezzi per l'onda
            .args(["-ac", "1", "-ar", &LEVEL_HZ.to_string(), "-flush_packets", "1", "-f", "s16le", "pipe:2"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|err| match err.kind() {
                std::io::ErrorKind::NotFound => tr("per i vocali serve ffmpeg").to_string(),
                _ => e(err),
            })?;
        let mut from = child.stdout.take();
        let to = path.clone();
        let copy = std::thread::spawn(move || {
            let mut file = std::fs::File::create(&to)?;
            match &mut from {
                Some(out) => std::io::copy(out, &mut file),
                None => Ok(0),
            }
        });
        let levels = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&levels);
        let mut pcm = child.stderr.take();
        let meter = std::thread::spawn(move || {
            let mut block = vec![0u8; LEVEL_STEP * 2];
            while pcm.as_mut().is_some_and(|p| p.read_exact(&mut block).is_ok()) {
                if let Ok(mut l) = seen.lock() {
                    l.push(peak(&block));
                }
            }
        });
        Ok(Self { child, copy: Some(copy), levels, meter: Some(meter), path, keep: false, started: Instant::now(), env, chat })
    }

    /// L'onda degli ultimi `n` decimi di secondo (scala fissa: il volume
    /// si vede mentre si parla).
    pub fn live_wave(&self, n: usize) -> Vec<u8> {
        let Ok(l) = self.levels.lock() else { return Vec::new() };
        let last = &l[l.len().saturating_sub(n)..];
        let mut out = vec![0; n - last.len()];
        out.extend(last.iter().map(|v| level(*v, 12_000)));
        out
    }

    /// Ferma il microfono e aspetta che il file sia scritto (blocca).
    pub fn finish(mut self, reply_to: Option<i32>) -> Result<Voice, String> {
        let seconds = self.started.elapsed().as_secs() as u32;
        if let Some(mut stdin) = self.child.stdin.take() {
            let _ = stdin.write_all(b"q");
        }
        let bytes = match self.copy.take().map(JoinHandle::join) {
            Some(Ok(Ok(n))) => n,
            _ => 0,
        };
        let _ = self.child.wait();
        if let Some(m) = self.meter.take() {
            let _ = m.join();
        }
        // solo le intestazioni: dal microfono non è arrivato niente
        if bytes < 400 {
            return Err(tr("non ho registrato niente: controlla il microfono").into());
        }
        self.keep = true;
        let wave = self.levels.lock().map_or_else(|_| Vec::new(), |l| {
            let top = l.iter().copied().max().unwrap_or(0);
            l.iter().map(|v| level(*v, top)).collect()
        });
        Ok(Voice { wave, path: self.path.clone(), seconds: seconds.max(1), env: self.env, chat: self.chat, reply_to })
    }
}

/// Il campione più forte di un blocco s16le.
fn peak(block: &[u8]) -> u16 {
    block.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]).unsigned_abs()).max().unwrap_or(0)
}

/// Un picco come livello dell'onda, con `top` che vale il massimo. Un
/// volume sotto il rumore di fondo resta a zero.
fn level(v: u16, top: u16) -> u8 {
    let top = u32::from(top.max(200));
    (u32::from(v).min(top) * u32::from(rondine::model::WAVE_MAX) / top) as u8
}

impl Drop for Recording {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(copy) = self.copy.take() {
            let _ = copy.join();
        }
        if let Some(m) = self.meter.take() {
            let _ = m.join();
        }
        if !self.keep {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un tono finto al posto del microfono.
    const TONE: &[&str] = &["-re", "-f", "lavfi", "-i", "sine=frequency=440"];

    fn dir(tag: &str) -> PathBuf {
        std::env::temp_dir().join(format!("rondine-rec-{tag}-{}", std::process::id()))
    }

    fn rec(tag: &str, input: &[&str]) -> Recording {
        Recording::from_input(input, Env::Telegram, ChatRef::default(), dir(tag)).unwrap()
    }

    #[test]
    fn registra_ferma_e_lascia_un_opus() {
        if !rondine::worker::which("ffmpeg") {
            return;
        }
        let r = rec("ok", TONE);
        std::thread::sleep(std::time::Duration::from_millis(2200));
        // l'onda si vede già mentre registra, e in fondo c'è il tono
        let live = r.live_wave(30);
        assert!(live.len() == 30 && live[29] > 0, "{live:?}");
        let v = r.finish(Some(7)).unwrap();
        let data = std::fs::read(&v.path).unwrap();
        assert!(data.starts_with(b"OggS") && data.windows(8).any(|w| w == b"OpusHead"));
        assert_eq!((v.seconds, v.reply_to), (2, Some(7)));
        assert!(v.wave.len() > 10 && v.wave.iter().all(|l| *l > 20), "{:?}", v.wave);
        // come la spacchetterebbe Telegram
        let sent = rondine::model::wave_resample(&v.wave, 100);
        let back = rondine::model::wave_unpack(&rondine::model::wave_pack(&sent));
        assert_eq!(sent, back[..100]);
        let _ = std::fs::remove_dir_all(dir("ok"));
    }

    #[test]
    fn annullata_o_vuota_non_lascia_file() {
        if !rondine::worker::which("ffmpeg") {
            return;
        }
        let r = rec("no", TONE);
        std::thread::sleep(std::time::Duration::from_millis(400));
        let path = r.path.clone();
        drop(r);
        assert!(!path.exists());
        // ingresso che non esiste: nessun suono, errore e niente file
        let r = rec("no", &["-f", "lavfi", "-i", "nonesiste"]);
        let path = r.path.clone();
        std::thread::sleep(std::time::Duration::from_millis(400));
        assert!(r.finish(None).is_err());
        assert!(!path.exists());
        let _ = std::fs::remove_dir_all(dir("no"));
    }
}
