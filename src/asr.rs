//! Trascrizione dei vocali sul PC, con il programma `rondine-asr` (cartella
//! `asr/`): lo stesso motore di Telegram, senza rete né Premium.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::i18n::{self, tr};

pub struct Asr {
    exe: PathBuf,
    model: PathBuf,
    vad: PathBuf,
}

/// Il programma (accanto a Rondine o nel PATH) e i suoi modelli.
pub fn find() -> Result<Asr, String> {
    let name = format!("rondine-asr{}", std::env::consts::EXE_SUFFIX);
    let beside = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.join(&name)));
    let exe = match beside {
        Some(e) if e.is_file() => Some(e),
        _ => crate::worker::which("rondine-asr").then(|| name.into()),
    };
    let dir = crate::paths::data_dir().join("asr");
    let (model, vad) = (dir.join("model.tzf"), dir.join("vad.onnx"));
    match exe {
        Some(exe) if model.is_file() && vad.is_file() => Ok(Asr { exe, model, vad }),
        _ => Err(tr("non installata (asr/install.sh)").into()),
    }
}

impl Asr {
    /// Il testo di un file audio, nella lingua dell'interfaccia: con una
    /// sola lingua il motore sbaglia meno che a indovinarla.
    pub fn run(&self, audio: &Path) -> Result<String, String> {
        let lang = match i18n::lang() {
            i18n::Lang::It => "it",
            i18n::Lang::En => "en",
        };
        let mut ffmpeg = Command::new("ffmpeg")
            .args(["-nostdin", "-loglevel", "quiet", "-i"])
            .arg(audio)
            .args(["-t", "3600", "-vn", "-ac", "1", "-ar", "16000", "-f", "f32le", "pipe:1"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("ffmpeg: {e}"))?;
        let pcm = ffmpeg.stdout.take().map_or_else(Stdio::null, Stdio::from);
        let done = Command::new(&self.exe).arg(lang).args([&self.model, &self.vad]).stdin(pcm).output();
        if done.is_err() {
            let _ = ffmpeg.kill();
        }
        let decoded = ffmpeg.wait().is_ok_and(|s| s.success());
        let done = done.map_err(|e| format!("rondine-asr: {e}"))?;
        if !done.status.success() {
            return Err(String::from_utf8_lossy(&done.stderr).trim().to_string());
        }
        if !decoded {
            return Err(tr("audio illeggibile").into());
        }
        Ok(String::from_utf8_lossy(&done.stdout).trim().to_string())
    }
}
