//! Chiamate e videochiamate 1:1 su WhatsApp tramite `whatsapp-rust` (VoIP MLOW PCM).
//!
//! Tiene lo stato delle offerte in arrivo (`ringing`) e della chiamata attiva
//! o in uscita (`active`), collega i canali PCM locali (`CallAudio`) al motore
//! `whatsapp-rust` e traduce gli eventi di segnalazione e media in `CallEvent`.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};

use tokio::sync::mpsc;
use whatsapp_rust::prelude::*;
use whatsapp_rust::voip::{
    CallEvent as WaCallEvent, CallHandle, KeyframeUrgency, TimedVideoFrame, VideoFrame, VideoSource, VideoUpgradeToken,
};
use whatsapp_rust::wacore::types::call::VideoState;
use whatsapp_rust::wacore::types::call::{
    CallAction, CallEndedElsewhere, ElsewhereOutcome, IncomingCall, MissedCall,
};

use super::store::{chat_id_of, Store, STATUS_JID};
use crate::call_audio::CallAudio;
use crate::call_video::{Camera, Decoder, Shot, Slot, REMOTE_SIDE};
use crate::i18n::tr;
use crate::model::{CallEvent, ChatRef};
use crate::send::Response;

/// Riferimento debole al gestore chiamate attivo, per chiudere pulitamente
/// un'eventuale chiamata aperta quando Rondine termina.
static ACTIVE_MGR: OnceLock<Mutex<Option<Weak<WaCalls>>>> = OnceLock::new();

struct ActiveCall {
    id: String,
    handle: CallHandle,
    /// Tenuto vivo finché dura la chiamata: dropparlo spegne microfono e altoparlante.
    _audio: CallAudio,
    /// Motivo di chiusura già noto (es. rifiuto, occupato, terminato dall'altro).
    end_reason: Option<String>,
    /// webcam e decodifica del video dell'altro, se il video è acceso
    video: Option<VideoParts>,
    /// l'altro ha chiesto il video: il permesso per accettare proprio quella richiesta
    video_token: Option<VideoUpgradeToken>,
}

/// Le parti del video: dropparle spegne webcam e decodifica.
struct VideoParts {
    /// `None`: ho spento la mia webcam, l'altro si continua a vedere
    camera: Option<Camera>,
    _decoder: Decoder,
    /// la chiamata, per chiedere un fotogramma intero quando se ne perde uno
    /// (si conosce solo a chiamata partita)
    handle: Arc<OnceLock<CallHandle>>,
    bridges: [tokio::task::JoinHandle<()>; 2],
}

impl Drop for VideoParts {
    fn drop(&mut self) {
        self.bridges.iter().for_each(|b| b.abort());
    }
}

/// La mia webcam come la vuole la libreria: fotogrammi con l'ora di ripresa.
struct CamSource(async_channel::Receiver<TimedVideoFrame>);

impl VideoSource for CamSource {
    fn frames(&self) -> async_channel::Receiver<Vec<u8>> {
        // non usato: valgono quelli con l'ora
        async_channel::bounded(1).1
    }
    fn timed_frames(&self) -> Option<async_channel::Receiver<TimedVideoFrame>> {
        Some(self.0.clone())
    }
}

/// Quarti di giro in senso orario per raddrizzare un fotogramma: WhatsApp
/// conta quelli già fatti dal telefono, nello stesso verso.
fn upright(orientation: u8) -> u8 {
    (4 - (orientation & 3)) & 3
}

/// Accende webcam e decodifica e prepara i due capi per la libreria.
fn open_video() -> Result<(VideoParts, CamSource, async_channel::Sender<VideoFrame>), String> {
    let (camera, shots) = Camera::start(true)?;
    let decoder = Decoder::start(Slot::Remote, REMOTE_SIDE)?;
    let (src_tx, src_rx) = async_channel::bounded::<TimedVideoFrame>(2);
    let out = tokio::spawn(async move {
        let mut first = None;
        while let Ok(Shot { data, at }) = shots.recv().await {
            // l'orologio RTP del video: 90 kHz dalla prima ripresa
            let t0 = *first.get_or_insert(at);
            let ticks = (at.duration_since(t0).as_micros() * 90 / 1000) as u32;
            if src_tx.send(TimedVideoFrame::builder().data(data).timestamp(ticks).build()).await.is_err() {
                break;
            }
        }
    });
    let (sink_tx, sink_rx) = async_channel::bounded::<VideoFrame>(8);
    let handle: Arc<OnceLock<CallHandle>> = Arc::default();
    let (input, turn, call) = (decoder.input.clone(), Arc::clone(&decoder.turn), Arc::clone(&handle));
    let incoming = tokio::spawn(async move {
        // il decoder parte solo da un fotogramma intero; se resta indietro
        // meglio saltare e richiederne uno che accumulare ritardo
        let mut wait_key = true;
        while let Ok(f) = sink_rx.recv().await {
            turn.store(upright(f.orientation), Ordering::Relaxed);
            wait_key &= !f.keyframe;
            if !wait_key {
                wait_key = input.try_send(f.data).is_err();
            }
            if wait_key {
                if let Some(h) = call.get() {
                    h.request_peer_keyframe(KeyframeUrgency::Immediate);
                }
            }
        }
    });
    let parts = VideoParts { camera: Some(camera), _decoder: decoder, handle, bridges: [out, incoming] };
    Ok((parts, CamSource(src_rx), sink_tx))
}

struct StartingGuard<'a>(&'a AtomicBool);

impl Drop for StartingGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

/// Stato chiamate condiviso fra `live::Shared` (eventi in arrivo) e `Wa` (richieste UI).
pub struct WaCalls {
    active: Mutex<Option<ActiveCall>>,
    ringing: Mutex<HashMap<String, IncomingCall>>,
    starting: AtomicBool,
    out: mpsc::UnboundedSender<Response>,
}

impl WaCalls {
    pub fn new(out: mpsc::UnboundedSender<Response>) -> Arc<Self> {
        Arc::new(Self {
            active: Mutex::new(None),
            ringing: Mutex::new(HashMap::new()),
            starting: AtomicBool::new(false),
            out,
        })
    }

    /// Registra questa istanza per la chiusura pulita all'uscita dell'app.
    pub fn register_shutdown(self: &Arc<Self>) {
        let slot = ACTIVE_MGR.get_or_init(|| Mutex::new(None));
        if let Ok(mut g) = slot.lock() {
            *g = Some(Arc::downgrade(self));
        }
    }

    fn emit(&self, ev: CallEvent) {
        let _ = self.out.send(Response::Call(ev));
    }

    /// Avvia una chiamata 1:1 in uscita verso `jid_s`. Con `video` è una
    /// videochiamata vera (il telefono squilla come tale); senza webcam
    /// diventa una chiamata a voce, e si dice.
    pub async fn start_call(
        self: &Arc<Self>,
        client: &Arc<Client>,
        jid_s: &str,
        peer_ref: ChatRef,
        peer_name: String,
        video: bool,
    ) {
        if jid_s == STATUS_JID || jid_s.ends_with("@g.us") {
            self.emit(CallEvent::Error(tr("le chiamate di gruppo non sono ancora supportate").into()));
            return;
        }
        if self.active.lock().unwrap_or_else(|e| e.into_inner()).is_some() {
            self.emit(CallEvent::Error(tr("c'è già una chiamata in corso").into()));
            return;
        }
        if self.starting.swap(true, Ordering::AcqRel) {
            return;
        }
        let _starting = StartingGuard(&self.starting);
        let jid: Jid = match jid_s.parse() {
            Ok(j) => j,
            Err(e) => {
                self.emit(CallEvent::Error(format!("{e:?}")));
                return;
            }
        };
        let audio = match CallAudio::start() {
            Ok(a) => a,
            Err(e) => {
                self.emit(CallEvent::Error(e));
                return;
            }
        };
        let spk = audio.spk_tx.clone();
        let video = if video { self.try_video() } else { None };
        crate::call_audio::call_log(if video.is_some() { "wa: videochiamata in uscita" } else { "wa: chiamata in uscita" });
        let voip = client.voip();
        let call = voip.call(&jid).audio(audio.mic_rx, audio.spk_tx);
        let (started, parts) = match video {
            Some((parts, src, sink)) => (call.video(src, sink).start().await, Some(parts)),
            None => (call.start().await, None),
        };
        let handle = match started {
            Ok(h) => h,
            Err(e) => {
                drop(audio.guard);
                self.emit(CallEvent::Error(e.to_string()));
                return;
            }
        };
        let id = handle.call_id().to_string();
        let video_on = parts.is_some();
        if let Some(p) = &parts {
            let _ = p.handle.set(handle.clone());
        }
        {
            let mut g = self.active.lock().unwrap_or_else(|e| e.into_inner());
            *g = Some(ActiveCall {
                id: id.clone(),
                handle: handle.clone(),
                _audio: audio.guard,
                end_reason: None,
                video: parts,
                video_token: None,
            });
        }
        self.emit(CallEvent::Outgoing {
            id: id.clone(),
            peer: peer_ref.id,
            peer_ref,
            peer_name,
        });
        if video_on {
            self.emit(CallEvent::Video { id: id.clone(), on: true });
        }
        self.spawn_watcher(id, handle, spk);
    }

    /// Webcam e decodifica, o `None` (con l'avviso) se non partono: la
    /// chiamata si fa lo stesso, a voce.
    fn try_video(&self) -> Option<(VideoParts, CamSource, async_channel::Sender<VideoFrame>)> {
        open_video().map_err(|e| self.emit(CallEvent::Error(e))).ok()
    }

    /// Accetta una chiamata in arrivo ancora in squillo; con `video` anche
    /// con la mia webcam, se è una videochiamata.
    pub async fn accept_call(self: &Arc<Self>, client: &Arc<Client>, call_id: &str, video: bool) {
        if self.active.lock().unwrap_or_else(|e| e.into_inner()).is_some() {
            self.emit(CallEvent::Error(tr("c'è già una chiamata in corso").into()));
            return;
        }
        if self.starting.swap(true, Ordering::AcqRel) {
            return;
        }
        let _starting = StartingGuard(&self.starting);
        let incoming = {
            let mut r = self.ringing.lock().unwrap_or_else(|e| e.into_inner());
            r.remove(call_id)
        };
        let Some(incoming) = incoming else {
            self.emit(CallEvent::Ended {
                id: call_id.to_string(),
                reason: tr("Chiamata non più attiva").into(),
            });
            return;
        };
        let audio = match CallAudio::start() {
            Ok(a) => a,
            Err(e) => {
                let _ = client.voip().reject(&incoming).await;
                self.emit(CallEvent::Error(e));
                return;
            }
        };
        let spk = audio.spk_tx.clone();
        let offered = matches!(incoming.action, CallAction::Offer { is_video: true, .. });
        let video = if video && offered { self.try_video() } else { None };
        crate::call_audio::call_log(if video.is_some() { "wa: videochiamata accettata" } else { "wa: chiamata accettata" });
        let voip = client.voip();
        let call = voip.accept(&incoming).audio(audio.mic_rx, audio.spk_tx);
        let (started, parts) = match video {
            Some((parts, src, sink)) => (call.video(src, sink).start().await, Some(parts)),
            None => (call.start().await, None),
        };
        let handle = match started {
            Ok(h) => h,
            Err(e) => {
                drop(audio.guard);
                self.emit(CallEvent::Error(e.to_string()));
                return;
            }
        };
        let id = handle.call_id().to_string();
        let video_on = parts.is_some();
        if let Some(p) = &parts {
            let _ = p.handle.set(handle.clone());
        }
        {
            let mut g = self.active.lock().unwrap_or_else(|e| e.into_inner());
            *g = Some(ActiveCall {
                id: id.clone(),
                handle: handle.clone(),
                _audio: audio.guard,
                end_reason: None,
                video: parts,
                video_token: None,
            });
        }
        self.emit(CallEvent::Active { id: id.clone() });
        if video_on {
            self.emit(CallEvent::Video { id: id.clone(), on: true });
        }
        self.spawn_watcher(id, handle, spk);
    }

    /// Rifiuta una chiamata in arrivo.
    pub async fn reject_call(&self, client: &Arc<Client>, call_id: &str) {
        let incoming = {
            let mut r = self.ringing.lock().unwrap_or_else(|e| e.into_inner());
            r.remove(call_id)
        };
        if let Some(incoming) = incoming {
            let _ = client.voip().reject(&incoming).await;
        }
        self.emit(CallEvent::Ended {
            id: call_id.to_string(),
            reason: tr("Chiamata rifiutata").into(),
        });
    }

    /// Chiude la chiamata attiva o in uscita, inviando `<terminate>` al peer.
    pub async fn hangup(&self) {
        let active = {
            let mut g = self.active.lock().unwrap_or_else(|e| e.into_inner());
            g.take()
        };
        let Some(call) = active else { return };
        let id = call.id;
        let handle = call.handle;
        // spegne subito microfono, altoparlante e webcam prima della rete
        drop(call._audio);
        drop(call.video);
        let _ = handle.terminate().await;
        self.emit(CallEvent::Ended {
            id,
            reason: tr("Chiamata terminata").into(),
        });
    }

    /// Accende o spegne il video: la propria webcam e quello dell'altro.
    /// Se l'altro l'ha chiesto, accenderlo vuol dire accettare la richiesta.
    pub async fn set_video(&self, on: bool) {
        let (id, handle, token, has) = {
            let g = self.active.lock().unwrap_or_else(|e| e.into_inner());
            let Some(c) = g.as_ref() else { return };
            (c.id.clone(), c.handle.clone(), c.video_token.clone(), c.video.as_ref().is_some_and(|v| v.camera.is_some()))
        };
        if !on {
            if has {
                // si spegne solo la mia webcam: l'altro si continua a vedere
                let cam = self
                    .active
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .as_mut()
                    .and_then(|c| c.video.as_mut()?.camera.take());
                drop(cam);
                let _ = handle.stop_video().await;
            }
            self.emit(CallEvent::Video { id, on: false });
            return;
        }
        if has {
            return;
        }
        // quel che resta del video di prima (la decodifica) si rifà da capo
        let old = self.active.lock().unwrap_or_else(|e| e.into_inner()).as_mut().and_then(|c| c.video.take());
        drop(old);
        let Some((parts, src, sink)) = self.try_video() else { return };
        let _ = parts.handle.set(handle.clone());
        // l'altro ha già il video acceso: basta riaggiungere il mio, senza
        // richiederglielo
        let peer_on = handle.video_states().is_some_and(|(_, peer)| matches!(peer, VideoState::Enabled | VideoState::Paused));
        let res = match token {
            Some(t) => handle.accept_video(t, src, sink).await,
            None if peer_on => handle.resume_video(src, sink).await,
            None => handle.start_video(src, sink).await,
        };
        match res {
            Ok(()) => {
                if let Some(c) = self.active.lock().unwrap_or_else(|e| e.into_inner()).as_mut().filter(|c| c.id == id) {
                    c.video_token = None;
                    c.video = Some(parts);
                }
                self.emit(CallEvent::Video { id, on: true });
            }
            Err(e) => self.emit(CallEvent::Error(e.to_string())),
        }
    }

    /// Silenzia o riattiva il microfono della chiamata attiva.
    pub async fn set_muted(&self, muted: bool) {
        let call = {
            let g = self.active.lock().unwrap_or_else(|e| e.into_inner());
            g.as_ref().map(|c| (c.id.clone(), c.handle.clone()))
        };
        let Some((id, handle)) = call else { return };
        match handle.set_muted(muted).await {
            Ok(()) => self.emit(CallEvent::Muted { id, muted }),
            Err(e) => self.emit(CallEvent::Error(e.to_string())),
        }
    }

    /// Gestisce un `Event::IncomingCall` dal bus eventi di `whatsapp-rust`.
    pub fn on_incoming_event(&self, call: &IncomingCall, store: &Store) {
        match &call.action {
            CallAction::Offer { call_id, is_video, .. } => {
                if call.offline || call.group.is_some() {
                    return;
                }
                let (peer, peer_name) = resolve_caller(store, &call.from, call.notify.as_deref());
                let peer_ref = ChatRef { id: peer, auth: 0 };
                {
                    let mut r = self.ringing.lock().unwrap_or_else(|e| e.into_inner());
                    r.insert(call_id.clone(), call.clone());
                }
                self.emit(CallEvent::Incoming {
                    id: call_id.clone(),
                    peer,
                    peer_ref,
                    peer_name,
                    video: *is_video,
                });
            }
            CallAction::PreAccept { call_id, .. } => {
                let matches = self
                    .active
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .as_ref()
                    .is_some_and(|c| c.id == *call_id);
                if matches {
                    self.emit(CallEvent::Ringing { id: call_id.clone() });
                }
            }
            CallAction::Accept { call_id, .. } => {
                let matches = self
                    .active
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .as_ref()
                    .is_some_and(|c| c.id == *call_id);
                if matches {
                    self.emit(CallEvent::Active { id: call_id.clone() });
                }
            }
            CallAction::Reject { call_id, reason, .. } => {
                let msg = if reason.as_deref() == Some("busy") {
                    tr("Occupato")
                } else {
                    tr("Chiamata rifiutata")
                };
                if let Some(c) = self.active.lock().unwrap_or_else(|e| e.into_inner()).as_mut().filter(|c| c.id == *call_id) {
                    c.end_reason = Some(msg.into());
                }
            }
            CallAction::Terminate { call_id, reason, .. } => {
                let msg = terminate_reason(reason.as_deref());
                if let Some(c) = self.active.lock().unwrap_or_else(|e| e.into_inner()).as_mut().filter(|c| c.id == *call_id) {
                    c.end_reason = Some(msg.into());
                }
                if self.ringing.lock().unwrap_or_else(|e| e.into_inner()).remove(call_id).is_some() {
                    self.emit(CallEvent::Ended { id: call_id.clone(), reason: msg.into() });
                }
            }
            _ => {}
        }
    }

    /// Gestisce `Event::MissedCall` (offline o chiamante che ha riattaccato prima della risposta).
    pub fn on_missed(&self, missed: &MissedCall, store: &Store) {
        let was_ringing = self
            .ringing
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&missed.call_id)
            .is_some();
        let (peer, peer_name) = resolve_caller(store, &missed.from, None);
        self.emit(CallEvent::Missed {
            id: missed.call_id.clone(),
            peer,
            peer_name,
            was_ringing,
        });
    }

    /// Gestisce `Event::CallEndedElsewhere` (risposta o rifiuto da un altro dispositivo).
    pub fn on_ended_elsewhere(&self, ended: &CallEndedElsewhere) {
        self.ringing.lock().unwrap_or_else(|e| e.into_inner()).remove(&ended.call_id);
        self.emit(CallEvent::EndedElsewhere {
            id: ended.call_id.clone(),
            accepted: ended.outcome == ElsewhereOutcome::Accepted,
        });
    }

    /// Connessione WebSocket caduta: svuota eventuali offerte in arrivo ancora in squillo.
    pub fn on_disconnected(&self) {
        let dropped: Vec<String> = {
            let mut r = self.ringing.lock().unwrap_or_else(|e| e.into_inner());
            r.drain().map(|(id, _)| id).collect()
        };
        for id in dropped {
            self.emit(CallEvent::Ended {
                id,
                reason: tr("Connessione interrotta").into(),
            });
        }
    }

    /// Segue gli eventi del `CallHandle` finché la chiamata non si chiude,
    /// garantendo che `CallAudio` venga sempre rilasciato.
    fn spawn_watcher(self: &Arc<Self>, id: String, handle: CallHandle, spk: async_channel::Sender<Vec<i16>>) {
        let mgr = Arc::clone(self);
        tokio::spawn(async move {
            let mut events = handle.take_events();
            // contatori della chiamata: gli ultimi vanno nel registro
            let mut every = tokio::time::interval(std::time::Duration::from_secs(5));
            let mut stats = String::new();
            let mut diag_reason: Option<String> = None;
            // l'audio che l'altro manda in Opus standard (le app ufficiali lo
            // fanno spesso): il motore PCM non lo decodifica, lo facciamo noi
            let mut opus = whatsapp_rust::voip::audio::WaOpusDecoder::new().ok();
            let (mut foreign_ok, mut foreign_err) = (0u64, 0u64);
            loop {
                tokio::select! {
                    _ = handle.wait_ended() => break,
                    _ = every.tick() => stats = format!("{:?}", handle.media_stats()),
                    ev = async { events.as_mut().expect("controllato").recv().await }, if events.is_some() => {
                        let Ok(ev) = ev else {
                            // niente più eventi: si aspetta solo la fine
                            events = None;
                            continue;
                        };
                        // audio e rapporti RTCP arrivano di continuo
                        if !matches!(ev, WaCallEvent::ForeignAudio(_) | WaCallEvent::RtcpReceived { .. }) {
                            crate::call_audio::call_log(&format!("wa: {}", short_event(&ev)));
                        }
                        match ev {
                            WaCallEvent::ForeignAudio(data) => {
                                let pcm = opus.as_mut().and_then(|d| decode_foreign(d, &data));
                                match pcm {
                                    Some(p) if !p.is_empty() => {
                                        foreign_ok += 1;
                                        let _ = spk.try_send(p);
                                    }
                                    _ => foreign_err += 1,
                                }
                                if (foreign_ok + foreign_err) % 500 == 1 {
                                    crate::call_audio::call_log(&format!("wa: audio Opus decodificato {foreign_ok}, errori {foreign_err}"));
                                }
                            }
                            WaCallEvent::RelayAllocateFailed(_) => {
                                diag_reason = Some(tr("Connessione audio rifiutata").into());
                            }
                            WaCallEvent::RelayAllocateTimedOut | WaCallEvent::RelayReconnectTimedOut => {
                                diag_reason = Some(tr("Connessione audio scaduta").into());
                            }
                            WaCallEvent::AudioFormatMismatch { .. } => {
                                diag_reason = Some(tr("Formato audio non compatibile").into());
                            }
                            WaCallEvent::PeerVideoStateChanged { state, upgrade_token, .. } => {
                                mgr.on_video_state(&id, state, upgrade_token);
                            }
                            _ => {}
                        }
                    }
                }
            }
            crate::call_audio::call_log(&format!(
                "wa: fine chiamata, audio Opus decodificato {foreign_ok}, errori {foreign_err}"
            ));
            crate::call_audio::call_log(&format!("wa: contatori {stats}"));
            // Se hangup() l'ha già rimossa, non mandiamo un secondo Ended
            let removed = {
                let mut g = mgr.active.lock().unwrap_or_else(|e| e.into_inner());
                if g.as_ref().is_some_and(|c| c.id == id) {
                    g.take()
                } else {
                    None
                }
            };
            if let Some(call) = removed {
                drop(call._audio);
                drop(call.video);
                let reason = call
                    .end_reason
                    .or(diag_reason)
                    .unwrap_or_else(|| tr("Chiamata terminata").into());
                mgr.emit(CallEvent::Ended { id, reason });
            }
        });
    }
}

impl WaCalls {
    /// L'altro chiede il video, lo accetta o lo spegne.
    fn on_video_state(&self, id: &str, state: VideoState, token: Option<VideoUpgradeToken>) {
        match state {
            VideoState::UpgradeRequest | VideoState::UpgradeRequestV2 => {
                let asked = {
                    let mut g = self.active.lock().unwrap_or_else(|e| e.into_inner());
                    match g.as_mut().filter(|c| c.id == id && c.video.as_ref().is_none_or(|v| v.camera.is_none())) {
                        Some(c) if token.is_some() => {
                            c.video_token = token;
                            true
                        }
                        _ => false,
                    }
                };
                if asked {
                    self.emit(CallEvent::VideoRequest { id: id.to_string() });
                }
            }
            VideoState::UpgradeCancel | VideoState::UpgradeCancelByTimeout => {
                if let Some(c) = self.active.lock().unwrap_or_else(|e| e.into_inner()).as_mut().filter(|c| c.id == id) {
                    c.video_token = None;
                }
                self.emit(CallEvent::Video { id: id.to_string(), on: false });
            }
            VideoState::UpgradeReject | VideoState::UpgradeRejectByTimeout => {
                self.emit(CallEvent::Error(tr("l'altro non ha accettato il video").into()));
            }
            VideoState::Stopped | VideoState::Disabled => {
                // l'altro ha spento la sua webcam: niente più immagini sue
                crate::call_video::clear(Slot::Remote);
            }
            _ => {}
        }
    }
}

/// Chiude un'eventuale chiamata WhatsApp attiva (usata all'uscita da Rondine).
pub async fn hangup_active() {
    let mgr = ACTIVE_MGR.get().and_then(|m| m.lock().ok()).and_then(|g| g.as_ref()?.upgrade());
    if let Some(mgr) = mgr {
        mgr.hangup().await;
    }
}

fn resolve_caller(store: &Store, from: &Jid, notify: Option<&str>) -> (crate::model::ChatId, String) {
    let bare = from.to_non_ad_string();
    let canon = store.canon(&bare);
    let peer = chat_id_of(&canon);
    let display = store.display_name(&canon);
    let name = if (display.starts_with('+') || display.ends_with("@lid") || display == canon)
        && notify.is_some_and(|n| !n.trim().is_empty())
    {
        notify.unwrap().trim().to_string()
    } else {
        display
    };
    (peer, name)
}

fn terminate_reason(reason: Option<&str>) -> &'static str {
    match reason {
        Some("busy") => tr("Occupato"),
        Some("timeout") => tr("Nessuna risposta"),
        Some("rejected") => tr("Chiamata rifiutata"),
        _ => tr("Chiamata terminata"),
    }
}

/// Il nome dell'evento (e poco altro) per il registro: niente dati audio.
fn short_event(ev: &WaCallEvent) -> String {
    let full = format!("{ev:?}");
    let mut s: String = full.chars().take(160).collect();
    if full.len() > s.len() {
        s.push('…');
    }
    s
}

/// Audio Opus dell'altro in PCM: prima come «escape» dentro MLOW (le app
/// ufficiali), poi come Opus semplice.
fn decode_foreign(dec: &mut whatsapp_rust::voip::audio::WaOpusDecoder, data: &[u8]) -> Option<Vec<i16>> {
    dec.decode_mlow_escape(data)
        .map(|p| p.to_vec())
        .ok()
        .or_else(|| dec.decode(data).map(|p| p.to_vec()).ok())
}

#[cfg(test)]
mod opus_tests {
    use super::decode_foreign;
    use whatsapp_rust::voip::audio::{WaOpusDecoder, WaOpusEncoder};

    fn tone() -> Vec<i16> {
        (0..960).map(|i| ((i as f32 * 0.12).sin() * 8000.0) as i16).collect()
    }

    #[test]
    fn opus_dentro_mlow_diventa_audio() {
        let mut enc = WaOpusEncoder::new_mlow_escape().unwrap();
        let mut dec = WaOpusDecoder::new().unwrap();
        // qualche frame: il primo può essere silenzio (DTX) mentre l'encoder parte
        let mut loud = 0;
        for _ in 0..5 {
            let pkt = enc.encode(&tone()).unwrap();
            let pcm = decode_foreign(&mut dec, &pkt).expect("decodifica");
            assert_eq!(pcm.len(), 960);
            if pcm.iter().any(|&s| s.unsigned_abs() > 1000) {
                loud += 1;
            }
        }
        assert!(loud >= 3, "l'audio decodificato deve sentirsi");
    }

    #[test]
    fn telefono_girato_si_raddrizza() {
        // 1 = girato di un quarto in senso orario: servono gli altri tre
        assert_eq!([0, 1, 2, 3, 5].map(super::upright), [0, 3, 2, 1, 3]);
    }
}
