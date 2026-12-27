//! Chiamate vocali private su Telegram.
//!
//! La segnalazione MTProto (requestCall, acceptCall, confirmCall,
//! sendSignalingData, discardCall e gli update `updatePhoneCall*`) sta qui;
//! audio, cifratura DH e WebRTC li fa NTgCalls dentro il programma separato
//! `rondine-tgcall` (cartella `tgcall/`), a cui si parla a righe JSON.
//!
//! Flusso, chi chiama: getDhConfig → create + init_exchange (g_a_hash) →
//! requestCall → (phoneCallAccepted: g_b) exchange_keys → confirmCall →
//! (phoneCall) connect. Chi risponde: (phoneCallRequested) receivedCall →
//! all'ok getDhConfig → create + init_exchange(g_a_hash) (g_b) → acceptCall →
//! (phoneCall: g_a, fingerprint) exchange_keys → connect.

use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use grammers_client::session::types::PeerId;
use grammers_client::{tl, Client};
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin};
use tokio::sync::{mpsc, oneshot};

use super::{to_chat_id, to_peer_ref};
use crate::i18n::tr;
use crate::model::{CallEvent, ChatRef};
use crate::send::Response;

/// Il programma del motore: accanto a Rondine o nel PATH.
fn helper_path() -> Option<PathBuf> {
    let name = format!("rondine-tgcall{}", std::env::consts::EXE_SUFFIX);
    let beside = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.join(&name)));
    match beside {
        Some(e) if e.is_file() => Some(e),
        _ => crate::worker::which("rondine-tgcall").then(|| name.into()),
    }
}

/// Il processo `rondine-tgcall` di una chiamata: comandi con risposta
/// (per `id`) ed eventi spontanei verso `events`.
struct Helper {
    child: Child,
    /// microfono e altoparlante ripuliti: si spengono dopo il motore
    _clean: Option<Arc<crate::call_audio::EchoCancel>>,
    stdin: tokio::sync::Mutex<ChildStdin>,
    pending: Arc<Mutex<HashMap<u64, oneshot::Sender<Value>>>>,
    next: AtomicU64,
}

/// Lo stderr del motore Telegram finisce nel registro delle chiamate.
fn log_file() -> Stdio {
    let path = crate::paths::data_dir().join("calls.log");
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map(Stdio::from)
        .unwrap_or_else(|_| Stdio::null())
}

impl Helper {
    fn spawn(events: mpsc::UnboundedSender<Value>) -> Result<Self, String> {
        let exe = helper_path().ok_or_else(|| tr("motore delle chiamate Telegram non installato (tgcall/install.sh)").to_string())?;
        let clean = crate::call_audio::EchoCancel::start();
        let mut cmd = tokio::process::Command::new(exe);
        if clean.is_some() {
            cmd.env("RONDINE_TGCALL_MIC_TARGET", crate::call_audio::CLEAN_MIC)
                .env("RONDINE_TGCALL_SPK_TARGET", crate::call_audio::CLEAN_SPK);
        }
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(log_file())
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| format!("rondine-tgcall: {e}"))?;
        let stdin = child.stdin.take().ok_or("rondine-tgcall: stdin")?;
        let stdout = child.stdout.take().ok_or("rondine-tgcall: stdout")?;
        let pending: Arc<Mutex<HashMap<u64, oneshot::Sender<Value>>>> = Arc::default();
        let waiting = Arc::clone(&pending);
        tokio::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
                // nel registro: eventi e stati, non i dati di segnalazione
                if let Some(ev) = v.get("ev").and_then(Value::as_str) {
                    // i fotogrammi sono decine al secondo
                    let extra = v.get("state").map(|s| format!(" {s}")).unwrap_or_default();
                    if ev != "video" {
                        crate::call_audio::call_log(&format!("tg evento: {ev}{extra}"));
                    }
                } else if let Some(e) = v.get("err") {
                    crate::call_audio::call_log(&format!("tg errore: {e}"));
                }
                match v.get("id").and_then(Value::as_u64) {
                    Some(id) => {
                        if let Some(tx) = waiting.lock().ok().and_then(|mut m| m.remove(&id)) {
                            let _ = tx.send(v);
                        }
                    }
                    None => {
                        let _ = events.send(v);
                    }
                }
            }
            // il motore è uscito (o è caduto): chi aspetta riceve un errore
            if let Ok(mut m) = waiting.lock() {
                m.clear();
            }
            let _ = events.send(json!({"ev": "exit"}));
        });
        Ok(Self { child, _clean: clean, stdin: tokio::sync::Mutex::new(stdin), pending, next: AtomicU64::new(1) })
    }

    async fn call(&self, mut cmd: Value) -> Result<Value, String> {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        if let Some(op) = cmd.get("op").and_then(Value::as_str) {
            if op != "signaling" {
                crate::call_audio::call_log(&format!("tg comando: {op}"));
            }
        }
        cmd["id"] = json!(id);
        let (tx, rx) = oneshot::channel();
        self.pending.lock().map_err(|e| e.to_string())?.insert(id, tx);
        let mut line = cmd.to_string();
        line.push('\n');
        self.stdin
            .lock()
            .await
            .write_all(line.as_bytes())
            .await
            .map_err(|_| tr("motore delle chiamate chiuso").to_string())?;
        let v = tokio::time::timeout(std::time::Duration::from_secs(20), rx)
            .await
            .map_err(|_| tr("motore delle chiamate: nessuna risposta").to_string())?
            .map_err(|_| tr("motore delle chiamate chiuso").to_string())?;
        match v.get("err").and_then(Value::as_str) {
            Some(e) => Err(e.to_string()),
            None => Ok(v),
        }
    }
}

impl Drop for Helper {
    fn drop(&mut self) {
        let _ = self.child.start_kill();
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Stage {
    /// in arrivo, squilla
    Ringing,
    /// in uscita, in attesa della risposta
    Requested,
    /// chiavi scambiate, in attesa di `phoneCall` per connettersi
    Exchanging,
    /// motore collegato o in collegamento
    Connected,
}

struct Call {
    id: i64,
    access_hash: i64,
    /// id dell'altro utente (anche chiave del motore)
    user: i64,
    outgoing: bool,
    video: bool,
    stage: Stage,
    g_a_hash: Vec<u8>,
    helper: Option<Arc<Helper>>,
    started: Option<Instant>,
    /// connect già chiesto: `phoneCall` può arrivare due volte
    connecting: bool,
}

impl Call {
    fn input(&self) -> tl::enums::InputPhoneCall {
        tl::types::InputPhoneCall { id: self.id, access_hash: self.access_hash }.into()
    }
}

/// Lo stato chiamate di Telegram (una alla volta), condiviso fra il worker
/// delle richieste e lo stream degli update.
pub struct TgCalls {
    client: Client,
    out: mpsc::UnboundedSender<Response>,
    call: tokio::sync::Mutex<Option<Call>>,
}

fn proto(p: &Value) -> tl::enums::PhoneCallProtocol {
    let versions = p
        .get("versions")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect())
        .unwrap_or_default();
    tl::types::PhoneCallProtocol {
        udp_p2p: true,
        udp_reflector: true,
        min_layer: p.get("min_layer").and_then(Value::as_i64).unwrap_or(92) as i32,
        max_layer: p.get("max_layer").and_then(Value::as_i64).unwrap_or(92) as i32,
        library_versions: versions,
    }
    .into()
}

fn random_id() -> i32 {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    (t as u32 ^ std::process::id().rotate_left(16)) as i32 & 0x7fff_ffff
}

fn chat_of(user: i64) -> crate::model::ChatId {
    PeerId::user(user).map(to_chat_id).unwrap_or(crate::model::ChatId(user))
}

impl TgCalls {
    pub fn new(client: Client, out: mpsc::UnboundedSender<Response>) -> Arc<Self> {
        Arc::new(Self { client, out, call: tokio::sync::Mutex::new(None) })
    }

    fn emit(&self, ev: CallEvent) {
        let _ = self.out.send(Response::Call(ev));
    }

    /// Avvia il motore con le sue risposte agli eventi (segnalazione,
    /// stato della connessione) collegate a questa chiamata.
    fn helper(self: &Arc<Self>) -> Result<Arc<Helper>, String> {
        let (tx, mut rx) = mpsc::unbounded_channel::<Value>();
        let helper = Arc::new(Helper::spawn(tx)?);
        let me = Arc::clone(self);
        tokio::spawn(async move {
            while let Some(ev) = rx.recv().await {
                me.on_engine(ev).await;
            }
        });
        Ok(helper)
    }

    async fn dh_config(&self) -> Result<(i32, Vec<u8>, Vec<u8>), String> {
        match self
            .client
            .invoke(&tl::functions::messages::GetDhConfig { version: 0, random_length: 256 })
            .await
            .map_err(|e| e.to_string())?
        {
            tl::enums::messages::DhConfig::Config(c) => Ok((c.g, c.p, c.random)),
            tl::enums::messages::DhConfig::NotModified(_) => Err("dhConfig non disponibile".into()),
        }
    }

    /// Prepara il motore per `user`: crea la chiamata e restituisce il
    /// risultato di init_exchange (g_a_hash per chi chiama, g_b per chi
    /// risponde) e il protocollo da annunciare.
    async fn prepare(&self, helper: &Helper, user: i64, g_a_hash: Option<&[u8]>) -> Result<(Vec<u8>, Value), String> {
        let (g, p, random) = self.dh_config().await?;
        let protocol = helper.call(json!({"op": "protocol"})).await?;
        helper.call(json!({"op": "create", "user": user})).await?;
        let mut cmd = json!({"op": "init_exchange", "user": user, "g": g, "p": B64.encode(p), "random": B64.encode(random)});
        if let Some(h) = g_a_hash {
            cmd["g_a_hash"] = json!(B64.encode(h));
        }
        let r = helper.call(cmd).await?;
        let data = r.get("data").and_then(Value::as_str).and_then(|s| B64.decode(s).ok()).ok_or("init_exchange vuoto")?;
        Ok((data, protocol))
    }

    pub async fn start_call(self: &Arc<Self>, peer_ref: ChatRef, peer_name: String, video: bool) {
        let pr = to_peer_ref(peer_ref);
        let Some(user) = pr.id.bare_id().filter(|_| matches!(pr.id.kind(), grammers_client::session::types::PeerKind::User)) else {
            self.emit(CallEvent::Error(tr("si può chiamare solo una persona").into()));
            return;
        };
        if self.call.lock().await.is_some() {
            self.emit(CallEvent::Error(tr("c'è già una chiamata in corso").into()));
            return;
        }
        if let Err(e) = self.start_inner(pr, user, peer_ref, peer_name, video).await {
            *self.call.lock().await = None;
            self.emit(CallEvent::Error(e));
        }
    }

    async fn start_inner(
        self: &Arc<Self>,
        pr: grammers_client::session::types::PeerRef,
        user: i64,
        peer_ref: ChatRef,
        peer_name: String,
        video: bool,
    ) -> Result<(), String> {
        // gli eventi del motore valgono per la chiamata in corso, qualunque
        // sia: prima di requestCall non ne manda
        let helper = self.helper()?;
        let (g_a_hash, protocol) = self.prepare(&helper, user, None).await?;
        let r = self
            .client
            .invoke(&tl::functions::phone::RequestCall {
                video,
                user_id: tl::enums::InputUser::from(pr),
                random_id: random_id(),
                g_a_hash: g_a_hash.clone(),
                protocol: proto(&protocol),
            })
            .await
            .map_err(|e| e.to_string())?;
        let tl::enums::phone::PhoneCall::Call(r) = r;
        let (id, access_hash) = match r.phone_call {
            tl::enums::PhoneCall::Waiting(w) => (w.id, w.access_hash),
            tl::enums::PhoneCall::Requested(w) => (w.id, w.access_hash),
            tl::enums::PhoneCall::Accepted(w) => (w.id, w.access_hash),
            tl::enums::PhoneCall::Call(w) => (w.id, w.access_hash),
            tl::enums::PhoneCall::Discarded(_) | tl::enums::PhoneCall::Empty(_) => {
                return Err(tr("chiamata rifiutata dal server").into())
            }
        };
        *self.call.lock().await = Some(Call {
            id,
            access_hash,
            user,
            outgoing: true,
            video,
            stage: Stage::Requested,
            g_a_hash: Vec::new(),
            helper: Some(helper),
            started: None,
            connecting: false,
        });
        self.emit(CallEvent::Outgoing { id: id.to_string(), peer: peer_ref.id, peer_ref, peer_name });
        Ok(())
    }

    pub async fn accept_call(self: &Arc<Self>, call_id: &str) {
        if let Err(e) = self.accept_inner(call_id).await {
            self.emit(CallEvent::Error(e));
            self.discard(tl::enums::PhoneCallDiscardReason::Disconnect).await;
        }
    }

    async fn accept_inner(self: &Arc<Self>, call_id: &str) -> Result<(), String> {
        let (user, g_a_hash, input) = {
            let g = self.call.lock().await;
            let c = g.as_ref().filter(|c| c.id.to_string() == call_id && c.stage == Stage::Ringing);
            let Some(c) = c else {
                self.emit(CallEvent::Ended { id: call_id.into(), reason: tr("Chiamata non più attiva").into() });
                return Ok(());
            };
            (c.user, c.g_a_hash.clone(), c.input())
        };
        let helper = self.helper()?;
        let (g_b, protocol) = self.prepare(&helper, user, Some(&g_a_hash)).await?;
        if let Some(c) = self.call.lock().await.as_mut() {
            c.helper = Some(Arc::clone(&helper));
            c.stage = Stage::Exchanging;
        }
        let r = self
            .client
            .invoke(&tl::functions::phone::AcceptCall { peer: input, g_b, protocol: proto(&protocol) })
            .await
            .map_err(|e| e.to_string())?;
        let tl::enums::phone::PhoneCall::Call(r) = r;
        // di solito torna phoneCallWaiting; se è già phoneCall, si va avanti
        self.on_phone_call(r.phone_call).await;
        Ok(())
    }

    pub async fn reject_call(self: &Arc<Self>, call_id: &str) {
        let ok = self.call.lock().await.as_ref().is_some_and(|c| c.id.to_string() == call_id);
        if ok {
            self.discard(tl::enums::PhoneCallDiscardReason::Busy).await;
        }
        self.emit(CallEvent::Ended { id: call_id.into(), reason: tr("Chiamata rifiutata").into() });
    }

    pub async fn hangup(self: &Arc<Self>) {
        let Some((id, stage, outgoing)) = self.call.lock().await.as_ref().map(|c| (c.id, c.stage, c.outgoing)) else {
            return;
        };
        let reason = match stage {
            Stage::Requested if outgoing => tl::enums::PhoneCallDiscardReason::Missed,
            Stage::Ringing => tl::enums::PhoneCallDiscardReason::Busy,
            _ => tl::enums::PhoneCallDiscardReason::Hangup,
        };
        self.discard(reason).await;
        self.emit(CallEvent::Ended { id: id.to_string(), reason: tr("Chiamata terminata").into() });
    }

    /// Accende o spegne la mia webcam nella chiamata in corso.
    pub async fn set_video(self: &Arc<Self>, on: bool) {
        let (id, user, helper) = {
            let g = self.call.lock().await;
            let Some(c) = g.as_ref() else { return };
            (c.id, c.user, c.helper.clone())
        };
        let Some(h) = helper else { return };
        match h.call(json!({"op": "video", "user": user, "on": on})).await {
            Ok(_) => {
                if !on {
                    crate::call_video::clear(crate::call_video::Slot::Local);
                }
                self.emit(CallEvent::Video { id: id.to_string(), on });
            }
            Err(e) => self.emit(CallEvent::Error(e)),
        }
    }

    pub async fn set_muted(self: &Arc<Self>, muted: bool) {
        let (id, user, helper) = {
            let g = self.call.lock().await;
            let Some(c) = g.as_ref() else { return };
            (c.id, c.user, c.helper.clone())
        };
        if let Some(h) = helper {
            if h.call(json!({"op": "mute", "user": user, "on": muted})).await.is_ok() {
                self.emit(CallEvent::Muted { id: id.to_string(), muted });
            }
        }
    }

    /// Chiude lato server e spegne il motore.
    async fn discard(&self, reason: tl::enums::PhoneCallDiscardReason) {
        let Some(c) = self.call.lock().await.take() else { return };
        crate::call_video::clear(crate::call_video::Slot::Local);
        crate::call_video::clear(crate::call_video::Slot::Remote);
        let duration = c.started.map_or(0, |t| t.elapsed().as_secs() as i32);
        let _ = self
            .client
            .invoke(&tl::functions::phone::DiscardCall {
                video: c.video,
                peer: c.input(),
                duration,
                reason,
                connection_id: 0,
            })
            .await;
        if let Some(h) = &c.helper {
            let _ = h.call(json!({"op": "stop", "user": c.user})).await;
        }
    }

    /// `updatePhoneCall` e `updatePhoneCallSignalingData`; altro no.
    pub fn is_call_update(u: &tl::enums::Update) -> bool {
        matches!(u, tl::enums::Update::PhoneCall(_) | tl::enums::Update::PhoneCallSignalingData(_))
    }

    pub async fn on_update(self: &Arc<Self>, u: tl::enums::Update) {
        match u {
            tl::enums::Update::PhoneCall(u) => self.on_phone_call(u.phone_call).await,
            tl::enums::Update::PhoneCallSignalingData(u) => {
                let (user, helper) = {
                    let g = self.call.lock().await;
                    let Some(c) = g.as_ref().filter(|c| c.id == u.phone_call_id) else { return };
                    (c.user, c.helper.clone())
                };
                if let Some(h) = helper {
                    let _ = h.call(json!({"op": "signaling", "user": user, "data": B64.encode(&u.data)})).await;
                }
            }
            _ => {}
        }
    }

    async fn on_phone_call(self: &Arc<Self>, pc: tl::enums::PhoneCall) {
        use tl::enums::PhoneCall as P;
        match pc {
            P::Requested(r) => {
                let mut g = self.call.lock().await;
                if g.is_some() {
                    // già al telefono: occupato
                    drop(g);
                    let _ = self
                        .client
                        .invoke(&tl::functions::phone::DiscardCall {
                            video: r.video,
                            peer: tl::types::InputPhoneCall { id: r.id, access_hash: r.access_hash }.into(),
                            duration: 0,
                            reason: tl::enums::PhoneCallDiscardReason::Busy,
                            connection_id: 0,
                        })
                        .await;
                    return;
                }
                let call = Call {
                    id: r.id,
                    access_hash: r.access_hash,
                    user: r.admin_id,
                    outgoing: false,
                    video: r.video,
                    stage: Stage::Ringing,
                    g_a_hash: r.g_a_hash,
                    helper: None,
                    started: None,
                    connecting: false,
                };
                let input = call.input();
                *g = Some(call);
                drop(g);
                let _ = self.client.invoke(&tl::functions::phone::ReceivedCall { peer: input }).await;
                let peer = chat_of(r.admin_id);
                self.emit(CallEvent::Incoming {
                    id: r.id.to_string(),
                    peer,
                    peer_ref: ChatRef { id: peer, auth: 0 },
                    peer_name: String::new(),
                    video: r.video,
                });
            }
            P::Waiting(w) => {
                // l'altro telefono squilla (receive_date) o aspettiamo la conferma
                let ringing = self
                    .call
                    .lock()
                    .await
                    .as_ref()
                    .is_some_and(|c| c.id == w.id && c.outgoing && c.stage == Stage::Requested);
                if ringing && w.receive_date.is_some() {
                    self.emit(CallEvent::Ringing { id: w.id.to_string() });
                }
            }
            P::Accepted(a) => {
                // chi chiama: l'altro ha risposto con g_b
                let (user, helper, input) = {
                    let mut g = self.call.lock().await;
                    let Some(c) = g.as_mut().filter(|c| c.id == a.id && c.outgoing && c.stage == Stage::Requested) else {
                        return;
                    };
                    c.stage = Stage::Exchanging;
                    (c.user, c.helper.clone(), c.input())
                };
                let Some(h) = helper else { return };
                let res = async {
                    let k = h
                        .call(json!({"op": "exchange_keys", "user": user, "g_a_or_b": B64.encode(&a.g_b), "fingerprint": 0}))
                        .await?;
                    let g_a = k.get("g_a_or_b").and_then(Value::as_str).and_then(|s| B64.decode(s).ok()).ok_or("g_a")?;
                    let fp = k.get("fingerprint").and_then(Value::as_i64).ok_or("fingerprint")?;
                    let protocol = h.call(json!({"op": "protocol"})).await?;
                    let r = self
                        .client
                        .invoke(&tl::functions::phone::ConfirmCall {
                            peer: input,
                            g_a,
                            key_fingerprint: fp,
                            protocol: proto(&protocol),
                        })
                        .await
                        .map_err(|e| e.to_string())?;
                    Ok::<_, String>(r)
                }
                .await;
                match res {
                    Ok(tl::enums::phone::PhoneCall::Call(r)) => Box::pin(self.on_phone_call(r.phone_call)).await,
                    Err(e) => {
                        self.emit(CallEvent::Error(e));
                        self.discard(tl::enums::PhoneCallDiscardReason::Disconnect).await;
                    }
                }
            }
            P::Call(c) => self.on_active(c).await,
            P::Discarded(d) => {
                let Some(c) = self.call.lock().await.take().filter(|c| c.id == d.id) else { return };
                if let Some(h) = &c.helper {
                    let _ = h.call(json!({"op": "stop", "user": c.user})).await;
                }
                let id = d.id.to_string();
                let reason = match d.reason {
                    Some(tl::enums::PhoneCallDiscardReason::Busy) => tr("Occupato"),
                    Some(tl::enums::PhoneCallDiscardReason::Missed) if c.stage == Stage::Ringing => {
                        // squillava e l'altro ha riattaccato
                        self.emit(CallEvent::Missed { id, peer: chat_of(c.user), peer_name: String::new(), was_ringing: true });
                        return;
                    }
                    Some(tl::enums::PhoneCallDiscardReason::Missed) => tr("Nessuna risposta"),
                    Some(tl::enums::PhoneCallDiscardReason::Disconnect) => tr("Connessione interrotta"),
                    _ if c.stage == Stage::Ringing => tr("Chiamata gestita altrove"),
                    _ => tr("Chiamata terminata"),
                };
                self.emit(CallEvent::Ended { id, reason: reason.into() });
            }
            P::Empty(_) => {}
        }
    }

    /// `phoneCall`: chiavi definitive e server; si collega il motore.
    async fn on_active(self: &Arc<Self>, pc: tl::types::PhoneCall) {
        let (user, outgoing, helper) = {
            let mut g = self.call.lock().await;
            let Some(c) = g.as_mut().filter(|c| c.id == pc.id && !c.connecting) else { return };
            c.connecting = true;
            c.stage = Stage::Connected;
            c.access_hash = pc.access_hash;
            (c.user, c.outgoing, c.helper.clone())
        };
        let Some(h) = helper else { return };
        let res = async {
            if !outgoing {
                h.call(json!({
                    "op": "exchange_keys",
                    "user": user,
                    "g_a_or_b": B64.encode(&pc.g_a_or_b),
                    "fingerprint": pc.key_fingerprint,
                }))
                .await?;
            }
            let servers: Vec<Value> = pc.connections.iter().map(server).collect();
            let tl::enums::PhoneCallProtocol::Protocol(p) = &pc.protocol;
            let custom = pc.custom_parameters.as_ref().map(|d| {
                let tl::enums::DataJson::Json(d) = d;
                d.data.clone()
            });
            let mut cmd = json!({
                "op": "connect",
                "user": user,
                "servers": servers,
                "versions": p.library_versions,
                "p2p": pc.p2p_allowed,
            });
            if let Some(c) = custom {
                cmd["custom"] = json!(c);
            }
            h.call(cmd).await
        }
        .await;
        if let Err(e) = res {
            self.emit(CallEvent::Error(e));
            self.discard(tl::enums::PhoneCallDiscardReason::Disconnect).await;
        }
    }

    /// Eventi del motore: segnalazione da girare all'altro, stato della rete.
    async fn on_engine(self: &Arc<Self>, ev: Value) {
        let kind = ev.get("ev").and_then(Value::as_str).unwrap_or("");
        let (id, input, user, helper) = {
            let g = self.call.lock().await;
            let Some(c) = g.as_ref() else { return };
            (c.id, c.input(), c.user, c.helper.clone())
        };
        match kind {
            "signaling" => {
                let Some(data) = ev.get("data").and_then(Value::as_str).and_then(|s| B64.decode(s).ok()) else { return };
                let _ = self.client.invoke(&tl::functions::phone::SendSignalingData { peer: input, data }).await;
            }
            "state" => match ev.get("state").and_then(Value::as_str).unwrap_or("") {
                "connected" => {
                    let first = {
                        let mut g = self.call.lock().await;
                        g.as_mut().filter(|c| c.id == id).is_some_and(|c| c.started.replace(Instant::now()).is_none())
                    };
                    if first {
                        self.emit(CallEvent::Active { id: id.to_string() });
                        if let Some(h) = helper {
                            if let Ok(r) = h.call(json!({"op": "emojis", "user": user})).await {
                                if let Some(t) = r.get("text").and_then(Value::as_str).filter(|t| !t.is_empty()) {
                                    self.emit(CallEvent::Emojis { id: id.to_string(), text: t.to_string() });
                                }
                            }
                        }
                    }
                }
                "failed" | "timeout" => {
                    self.discard(tl::enums::PhoneCallDiscardReason::Disconnect).await;
                    self.emit(CallEvent::Ended { id: id.to_string(), reason: tr("Connessione audio scaduta").into() });
                }
                "closed" => {
                    self.discard(tl::enums::PhoneCallDiscardReason::Hangup).await;
                    self.emit(CallEvent::Ended { id: id.to_string(), reason: tr("Chiamata terminata").into() });
                }
                _ => {}
            },
            // fotogrammi (I420 rimpicciolito): dell'altro o della mia anteprima
            "video" => {
                let slot = match ev.get("slot").and_then(Value::as_str) {
                    Some("local") => crate::call_video::Slot::Local,
                    _ => crate::call_video::Slot::Remote,
                };
                let w = ev.get("w").and_then(Value::as_u64).unwrap_or(0) as u32;
                let h = ev.get("h").and_then(Value::as_u64).unwrap_or(0) as u32;
                // quarti di giro per raddrizzarlo (telefono in verticale)
                let turn = ev.get("turn").and_then(Value::as_u64).unwrap_or(0) as u8;
                if let Some(px) = ev.get("i420").and_then(Value::as_str).and_then(|s| B64.decode(s).ok()) {
                    // la conversione non blocca la lettura degli eventi
                    let _ = tokio::task::spawn_blocking(move || crate::call_video::put_i420(slot, w, h, &px, turn)).await;
                }
            }
            "exit" => {
                let live = self.call.lock().await.as_ref().is_some_and(|c| c.id == id && c.helper.is_some());
                if live {
                    self.discard(tl::enums::PhoneCallDiscardReason::Disconnect).await;
                    self.emit(CallEvent::Ended { id: id.to_string(), reason: tr("motore delle chiamate chiuso").into() });
                }
            }
            _ => {}
        }
    }
}

/// Un server della chiamata nel formato del motore.
fn server(c: &tl::enums::PhoneConnection) -> Value {
    match c {
        tl::enums::PhoneConnection::Connection(c) => json!({
            "id": c.id, "ipv4": c.ip, "ipv6": c.ipv6, "port": c.port,
            "tcp": c.tcp, "peer_tag": B64.encode(&c.peer_tag),
        }),
        tl::enums::PhoneConnection::Webrtc(c) => json!({
            "id": c.id, "ipv4": c.ip, "ipv6": c.ipv6, "port": c.port,
            "username": c.username, "password": c.password, "turn": c.turn, "stun": c.stun,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn server_webrtc_e_reflector() {
        let w = server(&tl::types::PhoneConnectionWebrtc {
            turn: true,
            stun: false,
            id: 7,
            ip: "1.2.3.4".into(),
            ipv6: String::new(),
            port: 3478,
            username: "u".into(),
            password: "p".into(),
        }
        .into());
        assert_eq!(w["turn"], json!(true));
        assert_eq!(w["port"], json!(3478));
        let r = server(&tl::types::PhoneConnection {
            tcp: false,
            id: 9,
            ip: "5.6.7.8".into(),
            ipv6: "::1".into(),
            port: 532,
            peer_tag: vec![1, 2, 3],
        }
        .into());
        assert_eq!(r["peer_tag"], json!(B64.encode([1, 2, 3])));
        assert!(r.get("turn").is_none());
    }

    #[test]
    fn protocollo_dal_motore() {
        let p = proto(&json!({"min_layer": 92, "max_layer": 92, "versions": ["8.0.0", "9.0.0"]}));
        let tl::enums::PhoneCallProtocol::Protocol(p) = p;
        assert_eq!(p.max_layer, 92);
        assert_eq!(p.library_versions, ["8.0.0", "9.0.0"]);
        assert!(p.udp_p2p && p.udp_reflector);
    }
}
