//! rondine-tgcall: il motore audio delle chiamate private Telegram (NTgCalls).
//!
//! Rondine fa la segnalazione MTProto (requestCall, acceptCall, confirmCall…)
//! e qui arrivano solo i pezzi che servono al motore. Protocollo: una riga
//! JSON per comando su stdin, `{"id":N,"op":"…",…}`; la risposta porta lo
//! stesso `id` con `"ok":true` (più i dati) o `"err":"…"`. Gli eventi del
//! motore escono senza `id`: `{"ev":"signaling",…}`, `{"ev":"state",…}`.
//! I byte viaggiano in base64. Con stdin chiuso le chiamate si chiudono e il
//! programma esce: se Rondine muore, il microfono si spegne.
//!
//! `rondine-tgcall --devices` elenca microfoni e altoparlanti visti.

mod io;
mod video;

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use ntgcalls::{
    Codec, ConnectionState, DhConfig, MediaDescription, NTgCalls, RTCServer,
    StreamDevice, StreamMode,
};
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::mpsc;



#[tokio::main(flavor = "current_thread")]
async fn main() {
    // NTgCalls non è `Sync` e i suoi future tengono `&self`: tutto su un
    // thread solo (il lavoro vero la libreria lo fa in spawn_blocking)
    tokio::task::LocalSet::new().run_until(serve()).await;
}

/// I messaggi di NTgCalls/WebRTC su stderr (Rondine li mette nel registro
/// delle chiamate): avvisi ed errori, più le informazioni di NTgCalls.
struct StderrLog;

impl log::Log for StderrLog {
    fn enabled(&self, m: &log::Metadata) -> bool {
        m.level() <= log::Level::Warn || (m.target() == "ntgcalls" && m.level() <= log::Level::Info)
    }
    fn log(&self, r: &log::Record) {
        if self.enabled(r.metadata()) {
            eprintln!("tgcall [{}] {}: {}", r.level(), r.target(), r.args());
        }
    }
    fn flush(&self) {}
}

static LOGGER: StderrLog = StderrLog;

async fn serve() {
    if log::set_logger(&LOGGER).is_ok() {
        log::set_max_level(log::LevelFilter::Info);
        ntgcalls::init_logging();
    }
    // su Linux alcuni dispositivi di sistema passano dal ciclo GLib
    if let Err(e) = NTgCalls::enable_glib_loop(true) {
        eprintln!("tgcall: glib loop: {e}");
    }
    if std::env::args().nth(1).as_deref() == Some("--devices") {
        match NTgCalls::get_media_devices() {
            Ok(d) => {
                println!("scelti: mic {} | spk {}", device(true), device(false));
                for m in d.microphone {
                    println!("mic\t{}\t{}", m.name, m.metadata);
                }
                for s in d.speaker {
                    println!("spk\t{}\t{}", s.name, s.metadata);
                }
            }
            Err(e) => eprintln!("{e}"),
        }
        return;
    }

    let (out_tx, mut out_rx) = mpsc::unbounded_channel::<Value>();
    // un solo scrittore su stdout: le righe non si mescolano
    let writer = tokio::spawn(async move {
        let mut stdout = tokio::io::stdout();
        while let Some(v) = out_rx.recv().await {
            let mut line = v.to_string();
            line.push('\n');
            if stdout.write_all(line.as_bytes()).await.is_err() || stdout.flush().await.is_err() {
                break;
            }
        }
    });

    let mut engine = NTgCalls::new();
    {
        let tx = out_tx.clone();
        engine.on_signaling_data(move |user, data| {
            let _ = tx.send(json!({"ev": "signaling", "user": user, "data": B64.encode(data)}));
        });
        let tx = out_tx.clone();
        engine.on_connection_change(move |user, info| {
            let state = match info.state {
                ConnectionState::Connecting => "connecting",
                ConnectionState::Connected => "connected",
                ConnectionState::Failed => "failed",
                ConnectionState::Timeout => "timeout",
                ConnectionState::Closed => "closed",
                #[allow(unreachable_patterns)]
                _ => "unknown",
            };
            let _ = tx.send(json!({"ev": "state", "user": user, "state": state}));
        });
    }
    // audio e video dell'altro (dal thread del motore)
    let sinks: io::Shared = Arc::default();
    {
        let sinks = Arc::clone(&sinks);
        let tx = out_tx.clone();
        engine.on_frames(move |user, mode, device, frames| {
            if !sinks.any_logged.swap(true, Ordering::Relaxed) {
                let f = frames.first();
                eprintln!(
                    "tgcall: on_frames {mode:?} {device:?}, {} fotogrammi, {} byte, {:?}",
                    frames.len(),
                    f.map_or(0, |f| f.data.len()),
                    f.map(|f| f.frame_data.codec)
                );
            }
            if !matches!(mode, StreamMode::Playback) {
                return;
            }
            match device {
                StreamDevice::Microphone | StreamDevice::Speaker => {
                    let n = sinks.audio_in.fetch_add(frames.len() as u64, Ordering::Relaxed);
                    if n == 0 {
                        if let Some(f) = frames.first() {
                            eprintln!("tgcall: primo audio ricevuto, {} byte, codec {:?}", f.data.len(), f.frame_data.codec);
                        }
                    }
                    if let Some(spk) = sinks.speakers.lock().ok().and_then(|m| m.get(&user).cloned()) {
                        for f in frames {
                            let _ = spk.try_send(f.data);
                        }
                    }
                }
                StreamDevice::Camera => {
                    // arrivano codificati (H264/H265/VP8/VP9/AV1): li
                    // decodifica ffmpeg, a Rondine al più ~15 al secondo
                    if let Some(f) = frames.first() {
                        if !sinks.audio_logged.swap(true, Ordering::Relaxed) {
                            eprintln!(
                                "tgcall: primo video ricevuto {}x{} codec {:?}, {} byte",
                                f.frame_data.width, f.frame_data.height, f.frame_data.codec, f.data.len()
                            );
                        }
                    }
                    let Ok(mut m) = sinks.videos.lock() else { return };
                    let dec = m.entry(user).or_insert_with(|| {
                        let tx = tx.clone();
                        let turn = Arc::clone(&sinks.turn);
                        video::RemoteDec::start(Duration::from_millis(60), move |(w, h, px)| {
                            if let Some((nw, nh, px)) = io::shrink_i420(&px, w, h, io::REMOTE_MAX_W) {
                                let _ = tx.send(json!({"ev": "video", "user": user, "slot": "remote", "w": nw, "h": nh, "turn": turn.load(Ordering::Relaxed), "i420": B64.encode(px)}));
                            }
                        })
                    });
                    for f in frames {
                        sinks.turn.store(io::quarter_turns(f.frame_data.rotation), Ordering::Relaxed);
                        dec.push(f.frame_data.codec, f.data);
                    }
                }
                _ => {}
            }
        });
    }
    let engine = Rc::new(engine);
    let ctx = Rc::new(Ctx { sinks, calls: RefCell::default(), out: out_tx.clone() });

    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    let mut users: Vec<i64> = Vec::new();
    while let Ok(Some(line)) = lines.next_line().await {
        let Ok(cmd) = serde_json::from_str::<Value>(&line) else { continue };
        let id = cmd.get("id").cloned().unwrap_or(Value::Null);
        if let Some(u) = cmd.get("user").and_then(Value::as_i64) {
            if !users.contains(&u) {
                users.push(u);
            }
        }
        let engine = Rc::clone(&engine);
        let ctx = Rc::clone(&ctx);
        let tx = out_tx.clone();
        // i comandi lenti (connect) non fermano la lettura dei successivi
        tokio::task::spawn_local(async move {
            let reply = match run(&engine, &ctx, &cmd).await {
                Ok(mut v) => {
                    v["ok"] = Value::Bool(true);
                    v
                }
                Err(e) => json!({"err": e}),
            };
            let mut reply = reply;
            reply["id"] = id;
            let _ = tx.send(reply);
        });
    }
    // stdin chiuso: Rondine è uscita o ha chiuso la chiamata
    for u in users {
        let _ = engine.stop(u).await;
    }
    ctx.calls.borrow_mut().clear();
    // le callback del motore tengono vivo il canale: si dà un attimo allo
    // scrittore per le ultime righe e si esce
    drop(out_tx);
    let _ = tokio::time::timeout(std::time::Duration::from_millis(300), writer).await;
    std::process::exit(0);
}

fn bytes(cmd: &Value, key: &str) -> Result<Vec<u8>, String> {
    let s = cmd.get(key).and_then(Value::as_str).ok_or_else(|| format!("manca {key}"))?;
    B64.decode(s).map_err(|e| format!("{key}: {e}"))
}

fn user(cmd: &Value) -> Result<i64, String> {
    cmd.get("user").and_then(Value::as_i64).ok_or_else(|| "manca user".to_string())
}

/// Il dispositivo predefinito di PipeWire/PulseAudio (`pactl`), cercato fra
/// quelli che NTgCalls elenca: l'input è il suo `metadata`. Se manca, il
/// primo che non sia il «monitor» di un'uscita; vuoto se non c'è niente.
fn device(mics: bool) -> String {
    let Ok(d) = NTgCalls::get_media_devices() else { return String::new() };
    let list = if mics { d.microphone } else { d.speaker };
    let default = std::process::Command::new("pactl")
        .arg(if mics { "get-default-source" } else { "get-default-sink" })
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| !s.is_empty());
    let wanted = default.and_then(|id| {
        let quoted = format!("\"{id}\"");
        list.iter().find(|x| x.metadata.contains(&quoted))
    });
    wanted
        .or_else(|| list.iter().find(|x| !x.metadata.contains(".monitor")))
        .or_else(|| list.first())
        .map(|x| x.metadata.clone())
        .unwrap_or_default()
}


/// Lo stato condiviso fra i comandi: processi audio/video per chiamata.
struct Ctx {
    sinks: io::Shared,
    calls: RefCell<HashMap<i64, io::CallIo>>,
    out: mpsc::UnboundedSender<Value>,
}

/// Microfono (pw-cat) → motore, finché il processo vive.
fn pump_mic(engine: &Rc<NTgCalls>, user: i64) -> Result<std::process::Child, String> {
    let (tx, mut rx) = mpsc::unbounded_channel::<Vec<u8>>();
    let child = io::start_mic(tx)?;
    let engine = Rc::clone(engine);
    tokio::task::spawn_local(async move {
        let (mut sent, mut failed) = (0u64, 0u64);
        // il motore (4.0.0-beta07) vuole pacchetti Opus già fatti: il PCM
        // grezzo lo interpreta male e dall'altra parte arriva rumore
        let mut enc = match io::OpusMic::new() {
            Ok(x) => x,
            Err(e) => {
                eprintln!("tgcall: encoder Opus: {e}");
                return;
            }
        };
        while let Some(pcm) = rx.recv().await {
            let Some(chunk) = enc.push(&pcm) else { continue };
            match engine.send_external_frame(user, StreamDevice::Microphone, &chunk, &io::frame_data(Codec::Opus, 0, 0)).await {
                Ok(()) => sent += 1,
                Err(e) => {
                    failed += 1;
                    if failed == 1 || failed % 500 == 0 {
                        eprintln!("tgcall: microfono → motore: {e} ({failed} errori)");
                    }
                }
            }
            if sent == 1 {
                eprintln!("tgcall: microfono partito");
            }
        }
        eprintln!("tgcall: microfono fermo, {sent} pezzi mandati, {failed} errori");
    });
    Ok(child)
}

/// Webcam (ffmpeg I420) → motore; un fotogramma su tre anche a Rondine,
/// come anteprima.
fn pump_camera(engine: &Rc<NTgCalls>, ctx: &Rc<Ctx>, user: i64) -> Result<std::process::Child, String> {
    let (tx, mut rx) = mpsc::unbounded_channel::<Vec<u8>>();
    let child = io::start_camera(tx)?;
    // il motore vuole H264 già codificato: l'I420 lo scambia per H264 e
    // dall'altra parte non arriva niente
    let (enc_tx, mut enc_rx) = mpsc::unbounded_channel::<video::Encoded>();
    let enc = video::H264Enc::start(enc_tx)?;
    let sender = Rc::clone(engine);
    tokio::task::spawn_local(async move {
        let (mut sent, mut failed) = (0u64, 0u64);
        while let Some(f) = enc_rx.recv().await {
            let mut fd = io::frame_data(Codec::H264, io::CAM_W, io::CAM_H);
            fd.keyframe = f.keyframe;
            match sender.send_external_frame(user, StreamDevice::Camera, &f.data, &fd).await {
                Ok(()) => sent += 1,
                Err(e) => {
                    failed += 1;
                    if failed == 1 {
                        eprintln!("tgcall: video → motore: {e}");
                    }
                }
            }
        }
        eprintln!("tgcall: video codificato fermo, {sent} fotogrammi mandati, {failed} errori");
    });
    let out = ctx.out.clone();
    tokio::task::spawn_local(async move {
        let mut n = 0u64;
        while let Some(frame) = rx.recv().await {
            // in coda solo l'ultimo: se ffmpeg rallenta non si accumula
            let mut frame = frame;
            while let Ok(newer) = rx.try_recv() {
                frame = newer;
            }
            if n % 3 == 0 {
                if let Some((w, h, px)) = io::shrink_i420(&frame, io::CAM_W, io::CAM_H, io::LOCAL_MAX_W) {
                    let _ = out.send(json!({"ev": "video", "user": user, "slot": "local", "w": w, "h": h, "i420": B64.encode(px)}));
                }
            }
            enc.push(frame);
            n += 1;
        }
        drop(enc);
        eprintln!("tgcall: webcam ferma, {n} fotogrammi");
    });
    Ok(child)
}

async fn run(engine: &Rc<NTgCalls>, ctx: &Rc<Ctx>, cmd: &Value) -> Result<Value, String> {
    let op = cmd.get("op").and_then(Value::as_str).unwrap_or("");
    let e = |e: ntgcalls::Error| e.to_string();
    match op {
        "ping" => Ok(json!({"version": ntgcalls::version()})),
        "protocol" => {
            let p = NTgCalls::get_protocol().map_err(e)?;
            Ok(json!({
                "min_layer": p.min_layer,
                "max_layer": p.max_layer,
                "udp_p2p": p.udp_p2p,
                "udp_reflector": p.udp_reflector,
                "versions": p.library_versions,
            }))
        }
        "create" => {
            let u = user(cmd)?;
            engine.create_p2p_call(u).await.map_err(e)?;
            // microfono e altoparlante li gestiamo noi (pw-cat), come la webcam
            // per le prove: RONDINE_TGCALL_MIC_SRC=file:/percorso (s16le 48 kHz mono)
            let mic_src = std::env::var("RONDINE_TGCALL_MIC_SRC").ok();
            let mic_desc = match mic_src.as_deref() {
                Some(x) if x.starts_with("file:") => {
                    ntgcalls::AudioDescription { media_source: ntgcalls::MediaSource::File, input: x[5..].into(), ..io::audio_ext() }
                }
                Some(x) if x.starts_with("shell:") => {
                    ntgcalls::AudioDescription { media_source: ntgcalls::MediaSource::Shell, input: x[6..].into(), ..io::audio_ext() }
                }
                _ => io::audio_ext(),
            };
            let mic = MediaDescription { microphone: Some(mic_desc), speaker: None, camera: None, screen: None };
            engine.set_stream_sources(u, StreamMode::Capture, &mic).await.map_err(e)?;
            // per le prove: RONDINE_TGCALL_SPK_SRC=file:/percorso | shell:comando | device
            let speaker = match std::env::var("RONDINE_TGCALL_SPK_SRC").ok().as_deref() {
                Some(x) if x.starts_with("file:") => {
                    ntgcalls::AudioDescription { media_source: ntgcalls::MediaSource::File, input: x[5..].into(), ..io::audio_ext() }
                }
                Some(x) if x.starts_with("shell:") => {
                    ntgcalls::AudioDescription { media_source: ntgcalls::MediaSource::Shell, input: x[6..].into(), ..io::audio_ext() }
                }
                Some("device") => ntgcalls::AudioDescription {
                    media_source: ntgcalls::MediaSource::Device,
                    input: device(false),
                    ..io::audio_ext()
                },
                _ => io::audio_ext(),
            };
            eprintln!("tgcall: altoparlante {:?} {}", speaker.media_source, speaker.input);
            // nelle chiamate private l'audio dell'altro arriva sul posto
            // «microfono» della riproduzione (add_track(Playback, Microphone)
            // in p2p_call.cpp), non su quello «altoparlante»
            let spk = MediaDescription {
                microphone: Some(speaker),
                speaker: None,
                camera: Some(io::video_ext()),
                screen: None,
            };
            engine.set_stream_sources(u, StreamMode::Playback, &spk).await.map_err(e)?;
            let mut callio = io::CallIo::default();
            let (spk_child, spk_tx) = io::start_speaker()?;
            callio.spk = Some(spk_child);
            if let Ok(mut m) = ctx.sinks.speakers.lock() {
                m.insert(u, spk_tx);
            }
            if mic_src.is_none() {
                callio.mic = Some(pump_mic(engine, u)?);
            }
            ctx.calls.borrow_mut().insert(u, callio);
            eprintln!("tgcall: audio esterno pronto (pw-cat, 48 kHz mono)");
            Ok(json!({}))
        }
        "video" => {
            let u = user(cmd)?;
            let on = cmd.get("on").and_then(Value::as_bool).unwrap_or(true);
            let camera = on.then(io::video_ext);
            let desc = MediaDescription { microphone: Some(io::audio_ext()), speaker: None, camera, screen: None };
            if !on {
                if let Some(c) = ctx.calls.borrow_mut().get_mut(&u) {
                    c.stop_camera();
                }
            }
            engine.set_stream_sources(u, StreamMode::Capture, &desc).await.map_err(e)?;
            if on {
                let child = pump_camera(engine, ctx, u)?;
                if let Some(c) = ctx.calls.borrow_mut().get_mut(&u) {
                    c.stop_camera();
                    c.cam = Some(child);
                }
            }
            Ok(json!({}))
        }
        "init_exchange" => {
            let u = user(cmd)?;
            let dh = DhConfig {
                g: cmd.get("g").and_then(Value::as_i64).ok_or("manca g")? as i32,
                p: bytes(cmd, "p")?,
                random: bytes(cmd, "random")?,
            };
            let hash = cmd.get("g_a_hash").and_then(Value::as_str).map(|s| B64.decode(s)).transpose().map_err(|e| e.to_string())?;
            let data = engine.init_exchange(u, &dh, hash.as_deref()).await.map_err(e)?;
            Ok(json!({"data": B64.encode(data)}))
        }
        "exchange_keys" => {
            let u = user(cmd)?;
            let g = bytes(cmd, "g_a_or_b")?;
            let fp = cmd.get("fingerprint").and_then(Value::as_i64).unwrap_or(0);
            let auth = engine.exchange_keys(u, &g, fp).await.map_err(e)?;
            Ok(json!({"g_a_or_b": B64.encode(auth.g_a_or_b), "fingerprint": auth.key_fingerprint}))
        }
        "connect" => {
            let u = user(cmd)?;
            let servers: Vec<RTCServer> = cmd
                .get("servers")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(server).collect())
                .unwrap_or_default();
            let versions: Vec<String> = cmd
                .get("versions")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect())
                .unwrap_or_default();
            let p2p = cmd.get("p2p").and_then(Value::as_bool).unwrap_or(false);
            let custom = cmd.get("custom").and_then(Value::as_str);
            engine.connect_p2p(u, &servers, &versions, p2p, custom).await.map_err(e)?;
            Ok(json!({}))
        }
        "signaling" => {
            let u = user(cmd)?;
            engine.send_signaling_data(u, &bytes(cmd, "data")?).await.map_err(e)?;
            Ok(json!({}))
        }
        "mute" => {
            let u = user(cmd)?;
            let on = cmd.get("on").and_then(Value::as_bool).unwrap_or(true);
            if on {
                engine.mute(u).await.map_err(e)?;
            } else {
                engine.unmute(u).await.map_err(e)?;
            }
            Ok(json!({}))
        }
        "emojis" => {
            let u = user(cmd)?;
            Ok(json!({"text": engine.get_emojis_fingerprint(u).await.map_err(e)?}))
        }
        "stop" => {
            let u = user(cmd)?;
            if let Ok(mut m) = ctx.sinks.speakers.lock() {
                m.remove(&u);
            }
            if let Ok(mut m) = ctx.sinks.videos.lock() {
                m.remove(&u);
            }
            ctx.calls.borrow_mut().remove(&u);
            let heard = ctx.sinks.audio_in.swap(0, Ordering::Relaxed);
            eprintln!("tgcall: fine chiamata, {heard} pezzi di audio ricevuti");
            engine.stop(u).await.map_err(e)?;
            Ok(json!({}))
        }
        other => Err(format!("comando sconosciuto: {other}")),
    }
}

fn server(v: &Value) -> Option<RTCServer> {
    let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    // i campi che un tipo di server non ha restano vuoti, non «""»
    let some = |k: &str| Some(s(k)).filter(|x| !x.is_empty());
    let b = |k: &str| v.get(k).and_then(Value::as_bool).unwrap_or(false);
    Some(RTCServer {
        id: v.get("id")?.as_i64()? as u64,
        ipv4: s("ipv4"),
        ipv6: s("ipv6"),
        port: v.get("port")?.as_u64()? as u16,
        username: some("username"),
        password: some("password"),
        turn: b("turn"),
        stun: b("stun"),
        tcp: b("tcp"),
        peer_tag: v.get("peer_tag").and_then(Value::as_str).and_then(|t| B64.decode(t).ok()).filter(|t| !t.is_empty()),
    })
}
