//! `rondine-asr LINGUA MODELLO VAD`: legge da stdin audio mono a 16 kHz
//! (f32 little endian) e scrive il testo. Tutto sul PC, senza rete.

use std::io::Read;

fn run() -> Result<String, String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [lang, model, vad] = args.as_slice() else {
        return Err("uso: rondine-asr LINGUA MODELLO VAD < audio".into());
    };
    let read = |p: &String| std::fs::read(p).map_err(|e| format!("{p}: {e}"));
    let (model, vad) = (read(model)?, read(vad)?);
    let mut raw = Vec::new();
    std::io::stdin().read_to_end(&mut raw).map_err(|e| e.to_string())?;
    let pcm: Vec<f32> = raw.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
    drop(raw);
    let mut models = tinyasr::Models::load(tinyasr::Files { asr: &model, vad: &vad })?;
    if !models.langs().contains(&lang.as_str()) {
        return Err(format!("{lang}: {}", models.langs().join(" ")));
    }
    models.set_threads(4);
    let mut text = String::new();
    for w in tinyasr::Transcription::new(&models, &pcm, &[lang], 4).flatten() {
        if !w.join && !text.is_empty() {
            text.push(' ');
        }
        text += &w.text;
    }
    Ok(text)
}

fn main() -> std::process::ExitCode {
    match run() {
        Ok(text) => {
            println!("{text}");
            std::process::ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            std::process::ExitCode::FAILURE
        }
    }
}
