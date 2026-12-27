//! Stato applicativo: `App` e i suoi metodi di aggiornamento.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use tokio::sync::mpsc;

use crate::model::{self, ChatId, MediaRef};
use crate::send::Request;

/// Messaggi tenuti in RAM per la chat aperta (guardia memoria).
pub const MAX_HISTORY: usize = 60;
/// righe tenute in memoria per chat (lo scorrimento all'indietro si ferma qui)
/// messaggi per pagina nello scorrimento all'indietro
pub const OLDER_PAGE: usize = 60;
pub const RING_CAP: usize = 500;
/// elementi per scheda nei contenuti condivisi di una chat
pub const SHARED_PAGE: usize = 60;
/// Colonne della griglia sticker nel pannello.
pub const STICKER_COLS: usize = 4;

/// Dopo `prev` fallimenti, il prossimo tentativo tra 1, 2, 4… fino a 60s:
/// backoff esponenziale unico per conversioni e richieste di rete.
pub fn pinned_first(contacts: &mut [model::DialogInfo]) {
    contacts.sort_by_key(|d| !d.pinned);
}

pub fn backoff_secs(prev: u32) -> Duration {
    let secs = 1u64 << prev.min(6); // u64: nessun overflow
    Duration::from_secs(secs.min(60))
}

/// Registra un fallimento (`failed` per gli asset chiave stringa,
/// `docs_failed` per i set) e fissa il prossimo tentativo col backoff
/// esponenziale di `backoff_secs`: 1s, 2s, 4s… fino a 60s.
fn bump_backoff<K: Eq + std::hash::Hash>(map: &mut HashMap<K, (Instant, u32)>, key: K) {
    let prev = map.remove(&key).map(|(_, n)| n).unwrap_or(0);
    map.insert(key, (Instant::now() + backoff_secs(prev), prev + 1));
}

/// Scala il mio voto dall'emoji indicata (true = il mio voto c'era);
/// l'item sparisce se il conteggio resta a zero.
fn retract(row: &mut model::HistoryRow, mine_on: impl Fn(&model::ReactionItem) -> bool) -> bool {
    match row.reactions.iter().position(mine_on) {
        // l'item passa solo se resta a zero (prima il retain toglieva
        // l'intera voce anche se altri hanno messo la stessa reazione)
        Some(i) => {
            let entry = &mut row.reactions[i];
            entry.count = entry.count.saturating_sub(1);
            entry.mine = false;
            if entry.count <= 0 {
                row.reactions.remove(i);
            }
            true
        }
        None => false,
    }
}

/// Cosa scaricare da solo: la GUI lo sceglie nelle impostazioni, la TUI
/// usa i valori predefiniti (tutto).
#[derive(Clone, Copy, Debug)]
pub struct MediaPrefs {
    /// anteprime delle foto e delle GIF in chat
    pub photos: bool,
    /// miniature dei video
    pub video_thumbs: bool,
    /// foto profilo nella lista chat
    pub avatars: bool,
}

impl Default for MediaPrefs {
    fn default() -> Self {
        Self { photos: true, video_thumbs: true, avatars: true }
    }
}

impl MediaPrefs {
    /// l'anteprima di questa riga parte da sola?
    pub fn auto(&self, kind: &model::RowKind) -> bool {
        match kind {
            // pesano poche decine di kB, anche quelli animati
            model::RowKind::Sticker { .. } => true,
            model::RowKind::Photo { .. } => self.photos,
            model::RowKind::Video { gif: true, .. } => self.photos,
            model::RowKind::Video { .. } => self.video_thumbs,
            _ => false,
        }
    }
}

/// quante foto chiedere per l'elenco dei membri di un gruppo
const MEMBER_PHOTOS: usize = 40;

/// il media di cui si fa l'anteprima (sticker, foto, video)
pub fn preview_media(kind: &model::RowKind) -> Option<&MediaRef> {
    match kind {
        model::RowKind::Sticker { media, .. }
        | model::RowKind::Photo { media, .. }
        | model::RowKind::Video { media, .. } => Some(media),
        _ => None,
    }
}

/// La trascrizione di un vocale.
#[derive(Clone, Debug)]
pub enum AsrState {
    /// chiesta, in arrivo
    Busy,
    Shown(String),
    /// nascosta dall'utente: si rimostra senza rifarla
    Hidden(String),
}

/// La traduzione di un messaggio.
#[derive(Clone, Debug)]
pub enum TrState {
    /// chiesta, in arrivo
    Busy,
    Shown(crate::translate::Translated),
    /// nascosta dall'utente: si rimostra senza richiederla
    Hidden(crate::translate::Translated),
    /// era già nella lingua di destinazione
    Same,
}

/// messaggi recenti tradotti aprendo una chat a traduzione automatica
pub const AUTO_TRANSLATE_LAST: usize = 20;

/// Un messaggio lasciato a metà cambiando chat (solo in memoria).
#[derive(Default)]
pub struct Draft {
    pub text: String,
    pub replying: Option<i32>,
    pub photo: Option<String>,
    pub file: Option<PathBuf>,
}

#[derive(Default)]
pub struct App {
    /// messaggi a metà delle chat non aperte
    pub drafts: HashMap<ChatId, Draft>,
    pub contacts: Vec<model::DialogInfo>,
    pub contact_cursor: usize,
    pub open: Option<ChatId>,
    pub histories: HashMap<ChatId, VecDeque<model::HistoryRow>>,
    pub compose: String,
    pub status: String,
    /// true: pannello sticker visibile.
    pub show_sticker: bool,
    /// false: lista set, true: dentro un set.
    pub set_level: bool,
    /// cursore nella lista dei set.
    pub set_cursor: usize,
    /// cursore nella griglia del set aperto.
    pub sticker_cursor: usize,
    /// None: lista in caricamento, Some: set installati.
    pub sets: Option<Vec<model::StickerSetInfo>>,
    /// set_id -> sticker del set (scaricati on-demand).
    pub set_docs: HashMap<i64, Vec<MediaRef>>,
    /// set il cui download è in pausa di backoff: set_id → (riprova da, n).
    pub docs_failed: HashMap<i64, (Instant, u32)>,
    /// id del set aperto.
    pub open_set: Option<i64>,
    /// media_key -> png convertito.
    pub previews: HashMap<String, PathBuf>,
    /// conversioni in volo.
    pub pending: HashSet<String>,
    /// asset falliti: chiave → (prossimo tentativo, quante volte). Il
    /// backoff evita il loop infinito download/converti di
    /// refresh_preview_queue su un asset irrimediabile.
    pub failed: HashMap<String, (Instant, u32)>,
    /// il nome dell'utente connesso (etichette "Nome │ testo").
    pub me: String,
    /// messaggio selezionato con ↑/↓ nella chat (id); None = vista "live".
    pub msg_cursor: Option<i32>,
    /// id del messaggio che Ctrl-D ha scelto da cancellare (conferma Invio).
    pub del_id: Option<i32>,
    /// id del messaggio che stiamo modificando (Ctrl-E).
    pub editing: Option<i32>,
    /// id del messaggio a cui il prossimo invio risponde (Ctrl-R).
    pub replying: Option<i32>,
    /// eliminazione armata da Ctrl-D: il prossimo Invio la conferma.
    pub del_arm: bool,
    /// ricerca nella chat aperta (Ctrl-F).
    pub show_search: bool,
    pub search_q: String,
    pub search_cursor: usize,
    /// None: ricerca ancora da lanciare; Some: risultati già ricevuti.
    pub search_results: Option<Vec<model::SearchHit>>,
    /// righe (y schermo, id messaggio) dell'ultimo frame: click → selezione.
    pub mouse_map: Vec<(u16, i32)>,
    /// link a schermo: (riga, x inizio, x fine, url) per il click → browser.
    pub link_map: Vec<(u16, u16, u16, String)>,
    /// foto dagli appunti pronta da inviare (percorso del file in tmp).
    pub pending_photo: Option<String>,
    /// file dell'utente pronto da inviare (selettore, appunti, trascinato):
    /// a differenza della foto degli appunti non si cancella mai.
    pub pending_file: Option<std::path::PathBuf>,
    /// invio con upload in corso: nome mostrato finché non torna `Sent`.
    pub uploading: Option<String>,
    /// collegamento col servizio (la testata mostra «Connessione…»)
    pub net: crate::send::Net,
    /// pannello reazioni veloci aperto sul messaggio selezionato.
    pub react_open: bool,
    /// indice nella lista model::quick_reactions.
    pub react_idx: usize,
    /// reazioni com'erano prima del mio tocco, finché il server non risponde
    pub react_undo: HashMap<(ChatId, i32), Vec<model::ReactionItem>>,
    /// ultimo mark_as_read mandato: soglia anti-tempesta sui burst di
    /// messaggi nuovi nella chat aperta.
    pub read_mark: Option<Instant>,
    /// lettura saltata dalla soglia: va mandata appena scade, sennò quei
    /// messaggi restano non letti sul server e il contatore torna
    pub read_mark_pending: bool,
    /// ambiente nascosto dietro l'altro o finestra non a fuoco (GUI): la
    /// chat aperta non si vede, quindi i nuovi arrivati restano da leggere
    pub away: bool,
    /// chat aperta che si sta rileggendo da sola (finestra di nuovo davanti,
    /// rete tornata): se non c'è niente di nuovo non si tocca nulla
    pub refreshing: HashSet<ChatId>,
    /// chat con una richiesta di messaggi più vecchi in volo
    pub older_busy: HashSet<ChatId>,
    /// chat senza altro da caricare (inizio raggiunto o RING_CAP)
    pub older_done: HashSet<ChatId>,
    /// ↑ è arrivato alla riga più vecchia: il ciclo chiede la pagina prima
    pub want_older: bool,
    /// messaggi citati fuori dalla cronologia caricata, per chat e id:
    /// `None` = eliminato. Solo per la riga di citazione delle risposte.
    pub quoted: HashMap<ChatId, HashMap<i32, Option<model::HistoryRow>>>,
    /// foto profilo in cache: photo_id → file
    pub avatars: HashMap<i64, PathBuf>,
    /// avvio in corso (GUI): solo le foto profilo già su disco, quelle nuove
    /// si scaricano a finestra pronta
    pub avatars_hold: bool,
    /// foto chieste (in volo o fallite: non si richiedono a ogni giro)
    pub avatar_asked: HashSet<i64>,
    /// chi sta scrivendo, per chat: (fino a quando, «Nome sta scrivendo»)
    pub typing: HashMap<ChatId, (Instant, String)>,
    /// chat da aprire appena è nella lista (link risolto), col messaggio
    pub link_open: Option<(ChatId, Option<i32>)>,
    /// invito in attesa di conferma: (hash, titolo, membri)
    pub invite: Option<(String, String, i32)>,
    /// chat con una richiesta `Quoted` in volo
    pub quoted_busy: HashSet<ChatId>,
    /// chat la cui ultima richiesta `Quoted` è fallita: prossimo tentativo
    pub quoted_failed: HashMap<ChatId, (Instant, u32)>,
    /// schede delle chat (bio, membri, bloccato), chieste aprendo le info
    pub peer_info: HashMap<ChatId, model::PeerInfo>,
    /// membri dei gruppi di cui si è aperta la scheda
    pub members: HashMap<ChatId, model::Members>,
    /// la rubrica, per iniziare una chat nuova (`None`: in arrivo)
    pub people: Option<Vec<model::DialogInfo>>,
    /// l'ultima ricerca di persone sul servizio: cosa e chi
    pub found: Option<(String, Vec<model::DialogInfo>)>,
    /// commenti aperti: canale, id del post, esito (None = in arrivo)
    pub comments: Option<(ChatId, i32, Option<Result<model::Comments, String>>)>,
    /// contenuti condivisi per chat e tipo (media, file, link…)
    pub shared: HashMap<(ChatId, model::SharedTab), Vec<model::SharedItem>>,
    /// schede condivise già chieste (in corso o arrivate)
    pub shared_asked: HashSet<(ChatId, model::SharedTab)>,
    pub media_prefs: MediaPrefs,
    /// il mio profilo e i dispositivi collegati (impostazioni)
    pub profile: Option<model::MyProfile>,
    pub sessions: Option<Vec<model::Session>>,
    /// servizio di traduzione e chat tradotte da sole
    pub translate: crate::translate::Config,
    pub translations: HashMap<(ChatId, i32), TrState>,
    /// vocali trascritti
    pub transcripts: HashMap<(ChatId, i32), AsrState>,
    /// messaggi da tradurre: (chat, id, automatica)
    pub tr_queue: Vec<(ChatId, i32, bool)>,
    /// esito della traduzione di prova nelle impostazioni
    pub tr_test: Option<Result<String, String>>,
    /// messaggi importanti (stella), salvati sul PC
    pub starred: Vec<crate::starred::Star>,
    /// chiamata vocale in corso, in arrivo o appena terminata
    pub call: Option<model::CallInfo>,
    /// privacy dell'account WhatsApp (letta aprendo la pagina)
    pub privacy: Option<model::WaPrivacy>,
    /// il mio profilo è già stato chiesto (alla prima lista chat)
    pub profile_asked: bool,
    /// quante volte l'ho chiesto (incompleto: niente foto, non connesso)
    pub profile_tries: u8,
    /// impostazioni dell'account Telegram (lette aprendo la pagina)
    pub tg_settings: Option<model::TgSettings>,
    /// cartelle delle chat di Telegram, come filtri della lista
    pub folders: Vec<model::Folder>,
    /// notifiche predefinite di Telegram per tipo di chat
    pub notify_defaults: Option<model::NotifyDefaults>,
    /// chat fuori lista che hanno scritto (di solito i gruppi dei commenti
    /// dei canali) e quando per loro si è riletta la lista
    pub outsiders: HashMap<ChatId, std::time::Instant>,
    /// gruppi e canali aperti da un link, forse senza esserne membri: in
    /// lista finché si guardano, ma non notificano
    pub guests: HashSet<ChatId>,
    pub quit: bool,
}

impl App {
    pub fn current_chat(&self) -> Option<&model::DialogInfo> {
        self.open
            .as_ref()
            .and_then(|pid| self.contacts.iter().find(|c| model::same_peer(c.peer_id, *pid)))
    }

    /// Toglie il banner della chiamata conclusa dopo 4 secondi.
    pub fn prune_ended_call(&mut self) -> bool {
        if self.call.as_ref().is_some_and(|c| {
            c.ended_at.is_some_and(|t| t.elapsed() >= Duration::from_secs(4))
        }) {
            self.call = None;
            return true;
        }
        false
    }

    /// Limite di Telegram in caratteri: 4096 il testo, 1024 la didascalia
    /// di una foto.
    pub fn compose_cap(&self) -> usize {
        if self.pending_photo.is_some() || self.pending_file.is_some() {
            1024
        } else {
            4096
        }
    }

    pub fn open_history(&self) -> Option<&VecDeque<model::HistoryRow>> {
        let chat = self.current_chat()?;
        self.histories.get(&chat.peer_id)
    }

    /// Guardia comune dei comandi sulla chat aperta (Ctrl-E/D/O/P/Y): azzera
    /// lo status, esige nessun pannello aperto (ricerca/sticker), una chat
    /// aperta e la sua cronologia caricata; altrimenti imposta la ragione
    /// dello status e ritorna `None`.
    pub fn chat_ready_ring(&mut self) -> Option<&VecDeque<model::HistoryRow>> {
        self.status.clear();
        if self.show_search || self.show_sticker {
            return None;
        }
        let Some(chat) = self.current_chat() else {
            self.status = crate::tr("apri prima una chat").into();
            return None;
        };
        match self.histories.get(&chat.peer_id) {
            Some(ring) => Some(ring),
            None => {
                self.status = crate::tr("cronologia non ancora caricata").into();
                None
            }
        }
    }

    /// La riga scelta da un comando: quella sotto il cursore di selezione
    /// (se soddisfa `pred`), altrimenti l'ultima di `ring` che la soddisfa.
    pub fn picked_row(
        ring: &VecDeque<model::HistoryRow>,
        cursor: Option<i32>,
        pred: impl Fn(&model::HistoryRow) -> bool,
    ) -> Option<&model::HistoryRow> {
        cursor
            .and_then(|cid| ring.iter().rev().find(|r| r.id == cid && pred(r)))
            .or_else(|| ring.iter().rev().find(|r| pred(r)))
    }

    /// Disarma l'eliminazione in attesa di conferma (qualunque tasto che
    /// non sia Invio la disarma, come in Telegram).
    pub fn disarm_delete(&mut self) {
        self.del_arm = false;
        self.del_id = None;
    }

    /// Scarta la foto degli appunti in attesa invio e rimuove il suo file
    /// temporaneo (usa `take`: la foto non è più inviabile).
    pub fn discard_pending_photo(&mut self) {
        if let Some(p) = self.pending_photo.take() {
            let _ = std::fs::remove_file(p);
        }
        self.pending_file = None;
    }

    /// Si lascia la chat: quello che si stava scrivendo diventa la sua bozza.
    /// Una modifica a metà no: il testo è di un messaggio già inviato.
    pub fn stash_draft(&mut self, peer: ChatId) {
        let text = std::mem::take(&mut self.compose);
        let draft = Draft {
            text: if self.editing.take().is_some() { String::new() } else { text },
            replying: self.replying.take(),
            photo: self.pending_photo.take(),
            file: self.pending_file.take(),
        };
        let empty = draft.text.trim().is_empty() && draft.replying.is_none() && draft.photo.is_none() && draft.file.is_none();
        if empty {
            self.drafts.remove(&peer);
        } else {
            self.drafts.insert(peer, draft);
        }
    }

    /// Si apre la chat: la sua bozza torna nel campo di scrittura.
    pub fn restore_draft(&mut self, peer: ChatId) {
        let d = self.drafts.remove(&peer).unwrap_or_default();
        self.compose = d.text;
        self.replying = d.replying;
        self.pending_photo = d.photo;
        self.pending_file = d.file;
    }

    /// La finestra torna davanti: la chat aperta ora si vede, quindi è letta.
    pub fn read_open(&mut self, req: &mpsc::UnboundedSender<Request>) {
        let Some(open) = self.current_chat().map(|c| c.peer_id) else { return };
        if let Some(d) = self.contacts.iter_mut().find(|d| d.peer_id == open && d.unread > 0) {
            d.unread = 0;
            let _ = req.send(Request::MarkRead(d.peer_ref));
        }
    }

    /// Chiede le foto profilo che mancano (una volta per foto).
    pub fn request_avatars(&mut self, req: &mpsc::UnboundedSender<Request>) {
        if !self.media_prefs.avatars {
            return;
        }
        let mut want: Vec<(i64, model::ChatRef)> =
            self.contacts.iter().filter_map(|d| Some((d.photo_id?, d.peer_ref))).collect();
        // nel gruppo aperto: chi ha scritto, e i primi membri della scheda
        want.extend(self.open_history().into_iter().flatten().filter_map(|r| r.face).map(|f| (f.photo_id, f.peer)));
        if let Some(m) = self.open.and_then(|o| self.members.get(&o)) {
            want.extend(m.list.iter().take(MEMBER_PHOTOS).filter_map(|m| Some((m.dialog.photo_id?, m.dialog.peer_ref))));
        }
        for (id, peer_ref) in want {
            if self.avatars.contains_key(&id) || self.avatar_asked.contains(&id) {
                continue;
            }
            let path = crate::paths::avatar_path(id);
            if path.exists() {
                self.avatars.insert(id, path);
            } else if !self.avatars_hold {
                self.avatar_asked.insert(id);
                let _ = req.send(Request::Avatar { peer_ref, photo_id: id });
            }
        }
    }

    /// «sta scrivendo» della chat, se non è scaduto.
    pub fn typing_in(&self, peer: ChatId) -> Option<&str> {
        self.typing
            .get(&peer)
            .filter(|(until, _)| Instant::now() < *until)
            .map(|(_, what)| what.as_str())
    }

    /// Aggiorna l'anteprima della chat nella lista (messaggio nuovo o inviato).
    pub fn set_last(&mut self, peer_id: ChatId, row: &model::HistoryRow) {
        if let Some(d) = self.contacts.iter_mut().find(|d| model::same_peer(d.peer_id, peer_id)) {
            d.last = Some(model::LastMsg::from_row(row));
        }
    }

    pub fn push_row(&mut self, peer_id: ChatId, row: model::HistoryRow) {
        self.push_each(peer_id, std::iter::once(row));
    }

    /// L'ultima pagina della cronologia, appena letta (dalla più vecchia):
    /// prende il posto delle righe che copre, così entrano nel punto giusto
    /// i messaggi persi, le modifiche e le eliminazioni. Le righe più vecchie
    /// restano se la pagina ci si attacca; sennò in mezzo c'è un buco e si
    /// riparte dalla pagina. Ritorna true se c'era un messaggio in arrivo nuovo.
    pub fn merge_page(&mut self, peer_id: ChatId, rows: Vec<model::HistoryRow>) -> bool {
        let Some(newest) = rows.iter().map(|r| r.date).max() else {
            return false;
        };
        let ids: HashSet<i32> = rows.iter().map(|r| r.id).collect();
        let ring = self.histories.entry(peer_id).or_default();
        let had: HashSet<i32> = ring.iter().map(|r| r.id).collect();
        let news = rows.iter().any(|r| !r.outgoing && !had.contains(&r.id));
        let old = std::mem::take(ring);
        let joint = old.iter().position(|r| ids.contains(&r.id));
        if joint.is_none() && !old.is_empty() {
            self.older_done.remove(&peer_id);
        }
        let mut tail = Vec::new();
        for (i, r) in old.into_iter().enumerate() {
            if ids.contains(&r.id) {
                continue;
            }
            if joint.is_some_and(|j| i < j) {
                ring.push_back(r);
            } else if r.date > newest {
                // arrivata dal vivo mentre la pagina era in viaggio
                tail.push(r);
            }
        }
        ring.extend(rows);
        ring.extend(tail);
        while ring.len() > RING_CAP {
            ring.pop_front();
        }
        news
    }

    /// Rilegge la chat aperta senza che si veda (vedi `refreshing`).
    pub fn refresh_open(&mut self, req: &mpsc::UnboundedSender<Request>) {
        let Some((peer_ref, peer)) = self.current_chat().map(|c| (c.peer_ref, c.peer_id)) else {
            return;
        };
        self.refreshing.insert(peer);
        let _ = req.send(Request::Hist { peer_ref, peer });
    }

    /// Inserisce niente, una (o tante) righe in fondo alla cronologia una
    /// volta sola: dedup (uno stesso messaggio arriva sia dalla conferma
    /// dell'invio sia dalle notifiche live di Telegram, anche dai nostri
    /// stessi invii) e tetto RING_CAP.
    fn push_each<I>(&mut self, peer_id: ChatId, rows: I)
    where
        I: IntoIterator<Item = model::HistoryRow>,
    {
        let ring = self.histories.entry(peer_id).or_default();
        for row in rows {
            if ring.iter().any(|r| r.id == row.id) {
                continue;
            }
            ring.push_back(row);
            while ring.len() > RING_CAP {
                ring.pop_front();
            }
        }
    }

    /// Porta la chat in cima alla lista come fa Telegram a ogni messaggio,
    /// ma sotto le chat fissate (preferiti); se è nuova la inserisce
    /// (`fresh`). Il cursore resta sulla stessa chat.
    pub fn bump_chat(&mut self, peer_id: ChatId, fresh: Option<model::DialogInfo>) {
        let sel = self.contacts.get(self.contact_cursor).map(|c| c.peer_id);
        let pinned_len = self.contacts.iter().take_while(|c| c.pinned).count();
        match self.contacts.iter().position(|c| model::same_peer(c.peer_id, peer_id)) {
            Some(i) if self.contacts[i].pinned => return,
            Some(i) if i == pinned_len => return,
            Some(i) => {
                let c = self.contacts.remove(i);
                self.contacts.insert(pinned_len, c);
            }
            None => match fresh {
                Some(d) => self.contacts.insert(pinned_len, d),
                None => return,
            },
        }
        if let Some(i) =
            sel.and_then(|s| self.contacts.iter().position(|c| model::same_peer(c.peer_id, s)))
        {
            self.contact_cursor = i;
        }
    }

    /// Messaggi più vecchi caricati con lo scorrimento all'indietro (oldest
    /// first): vanno in testa al ring, senza superare RING_CAP. Ritorna
    /// quante righe sono entrate davvero.
    pub fn prepend_rows(&mut self, peer_id: ChatId, rows: Vec<model::HistoryRow>) -> usize {
        let ring = self.histories.entry(peer_id).or_default();
        let room = RING_CAP.saturating_sub(ring.len());
        let fresh: Vec<model::HistoryRow> = rows
            .into_iter()
            .filter(|r| !ring.iter().any(|x| x.id == r.id))
            .collect();
        let skip = fresh.len().saturating_sub(room);
        let n = fresh.len() - skip;
        for row in fresh.into_iter().skip(skip).rev() {
            ring.push_front(row);
        }
        n
    }

    /// Sostituisce (o inserisce in coda) una riga stessa-id: usato per gli
    /// edit e per il feedback locali.
    pub fn replace_row(&mut self, peer_id: ChatId, row: model::HistoryRow) {
        let ring = self.histories.entry(peer_id).or_default();
        if let Some(old) = ring.iter_mut().find(|r| r.id == row.id) {
            let mut row = row;
            // la riga locale di un edit non porta orario né contesto
            if row.date == 0 {
                row.date = old.date;
                row.reply_to = old.reply_to;
                row.reply_quote = old.reply_quote.take();
                row.fwd = old.fwd.take();
                row.reactions = std::mem::take(&mut old.reactions);
            }
            *old = row;
        } else {
            ring.push_back(row);
            while ring.len() > RING_CAP {
                ring.pop_front();
            }
        }
    }

    /// Sostituisce (o applica) le reazioni di un messaggio: update server
    /// o toggle locale ottimistico.
    pub fn apply_reactions(&mut self, peer_id: ChatId, msg_id: i32, items: Vec<model::ReactionItem>) {
        let Some(ring) = self.histories.get_mut(&peer_id) else {
            return;
        };
        if let Some(row) = ring.iter_mut().find(|r| r.id == msg_id) {
            row.reactions = items;
        }
        // il server ha detto la sua: non si torna più indietro
        self.react_undo.remove(&(peer_id, msg_id));
    }

    /// Risposta a una mia reazione: se è stata rifiutata, le reazioni del
    /// messaggio tornano com'erano.
    pub fn settle_reaction(&mut self, peer: ChatId, msg: i32, ok: bool) {
        let before = self.react_undo.remove(&(peer, msg));
        if let Some(items) = before.filter(|_| !ok) {
            self.apply_reactions(peer, msg, items);
        }
    }

    /// Toggle locale immediato di una reazione sull'ultimo cursore (il
    /// server conferma poi con l'update vero e proprio).
    pub fn optimistic_react(&mut self, emoticon: &str) {
        let Some(chat) = self.current_chat() else {
            return;
        };
        let (pid, mid) = (chat.peer_id, self.msg_cursor);
        let Some(mid) = mid else {
            return;
        };
        let Some(ring) = self.histories.get_mut(&pid) else {
            return;
        };
        let Some(row) = ring.iter_mut().find(|r| r.id == mid) else {
            return;
        };
        self.react_undo.entry((pid, mid)).or_insert_with(|| row.reactions.clone());
        // Telegram senza Premium ammette una sola reazione per messaggio:
        // se il mio voto sta già su questa emoji la tolgo; se sta su
        // un'altra cambia bersaglio; il mio voto non resta mai su due item
        if retract(row, |r| r.mine && model::same_emoji(&r.emoticon, emoticon)) {
            return;
        }
        // cambio bersaglio: il mio voto vecchio cala (item via se resta a zero)
        retract(row, |r| r.mine);
        match row.reactions.iter_mut().find(|r| model::same_emoji(&r.emoticon, emoticon)) {
            Some(item) => {
                item.count += 1;
                item.mine = true;
            }
            None => row.reactions.push(model::ReactionItem {
                emoticon: emoticon.to_string(),
                count: 1,
                mine: true,
            }),
        }
    }

    /// Coda le conversioni degli sticker visibili non in cache. Un asset
    /// appena fallito non parte di nuovo finché il backoff non scade.
    pub fn ensure_previews<'a>(
        &mut self,
        req: &mpsc::UnboundedSender<Request>,
        medias: impl IntoIterator<Item = &'a MediaRef>,
    ) {
        for media in medias {
            let key = media.key().to_string();
            if self.previews.contains_key(&key) || self.pending.contains(&key) {
                continue;
            }
            if let Some(&(until, _)) = self.failed.get(&key) {
                if Instant::now() < until {
                    continue;
                }
            }
            // già su disco: si mostra subito, senza fare la coda dei download
            if let Some(path) = crate::loader::cached_preview(&key) {
                self.previews.insert(key.clone(), path);
                // di una GIF può mancare ancora il file da animare
                if media.ext() != "bin" {
                    continue;
                }
            }
            if self.pending.insert(key) {
                let _ = req.send(Request::Conv(media.clone()));
            }
        }
    }

    /// Registra un asset fallito e fissa il prossimo tentativo col backoff
    /// esponenziale: 1s, 2s, 4s… fino a 60s. refresh_preview_queue gira a
    /// ogni cambio di layout: senza questo un singolo download guasto (rete
    /// assente, webp corrotto) verrebbe rilanciato all'infinito.
    pub fn conversion_failed(&mut self, key: String) {
        bump_backoff(&mut self.failed, key);
    }

    /// idem per i download di set: senza pausa, ogni freccia sul set
    /// rilanciava la richiesta e un set guasto martellava la rete; un
    /// errore non deve neanche marca il set come "caricato" (vuoto eterno)
    pub fn docs_cooling(&self, set_id: i64) -> bool {
        self.docs_failed
            .get(&set_id)
            .map(|&(until, _)| Instant::now() < until)
            .unwrap_or(false)
    }

    /// idem per i messaggi citati: request_quoted gira a ogni frame
    pub fn quoted_failed(&mut self, peer: ChatId) {
        bump_backoff(&mut self.quoted_failed, peer);
    }

    pub fn docs_failed(&mut self, set_id: i64) {
        bump_backoff(&mut self.docs_failed, set_id);
    }

    pub fn docs_fine(&mut self, set_id: i64) {
        self.docs_failed.remove(&set_id);
    }

    /// true una volta ogni READ_MARK_GAP (o alla prima richiesta): limita i
    /// mark_as_read quando nella chat aperta arrivano raffiche di messaggi.
    pub fn read_mark_due(&mut self) -> bool {
        const READ_MARK_GAP: Duration = Duration::from_secs(2);
        let now = Instant::now();
        let due = self
            .read_mark
            .map(|t| now.duration_since(t) >= READ_MARK_GAP)
            .unwrap_or(true);
        if due {
            self.read_mark = Some(now);
        }
        due
    }

    /// Se ↑ ha toccato il fondo della storia in memoria, chiede la pagina
    /// precedente (una per volta, mai oltre l'inizio o RING_CAP).
    pub fn request_older(&mut self, req: &mpsc::UnboundedSender<Request>) {
        if !std::mem::take(&mut self.want_older) {
            return;
        }
        let Some(chat) = self.current_chat() else {
            return;
        };
        let (peer_ref, peer) = (chat.peer_ref, chat.peer_id);
        if self.older_busy.contains(&peer) || self.older_done.contains(&peer) {
            return;
        }
        let Some(ring) = self.histories.get(&peer) else {
            return;
        };
        if ring.len() >= RING_CAP {
            self.older_done.insert(peer);
            self.status = crate::trf!("limite di {} messaggi in memoria", RING_CAP);
            return;
        }
        let Some(before) = ring.front().map(|r| r.id) else {
            return;
        };
        self.older_busy.insert(peer);
        self.status = crate::tr("carico messaggi precedenti…").into();
        let _ = req.send(Request::HistOlder { peer_ref, peer, before });
    }

    /// Chiede i messaggi citati dalle risposte della chat aperta che non
    /// sono né nella cronologia né già chiesti (una richiesta alla volta per
    /// chat; dopo un errore si riprova col backoff di `quoted_failed`).
    pub fn request_quoted(&mut self, req: &mpsc::UnboundedSender<Request>) {
        let Some(chat) = self.current_chat() else {
            return;
        };
        let (peer_ref, peer) = (chat.peer_ref, chat.peer_id);
        let cooling = self
            .quoted_failed
            .get(&peer)
            .is_some_and(|&(until, _)| Instant::now() < until);
        if cooling || self.quoted_busy.contains(&peer) {
            return;
        }
        let Some(ring) = self.histories.get(&peer) else {
            return;
        };
        let known = self.quoted.get(&peer);
        let mut ids: Vec<i32> = ring
            .iter()
            .filter_map(|r| r.reply_to)
            .filter(|id| !ring.iter().any(|r| r.id == *id))
            .filter(|id| !known.is_some_and(|k| k.contains_key(id)))
            .collect();
        ids.sort_unstable();
        ids.dedup();
        // GetMessages accetta fino a 100 id
        ids.truncate(100);
        if ids.is_empty() {
            return;
        }
        self.quoted_busy.insert(peer);
        let _ = req.send(Request::Quoted { peer_ref, peer, ids });
    }

    /// Il testo traducibile di un messaggio (solo i messaggi di testo).
    fn row_text(&self, peer: ChatId, id: i32) -> Option<String> {
        self.histories
            .get(&peer)?
            .iter()
            .find(|r| r.id == id)
            .and_then(|r| match &r.kind {
                model::RowKind::Text(t) if !t.trim().is_empty() => Some(t.clone()),
                _ => None,
            })
    }

    /// Mostra o nasconde la traduzione di un messaggio (chiesta la prima volta).
    pub fn toggle_translation(&mut self, peer: ChatId, id: i32) {
        match self.translations.get(&(peer, id)).cloned() {
            Some(TrState::Shown(t)) => {
                self.translations.insert((peer, id), TrState::Hidden(t));
            }
            Some(TrState::Hidden(t)) => {
                self.translations.insert((peer, id), TrState::Shown(t));
            }
            Some(TrState::Busy) => {}
            Some(TrState::Same) | None => self.tr_queue.push((peer, id, false)),
        }
    }

    /// Mostra o nasconde la trascrizione di un vocale (fatta la prima volta).
    pub fn toggle_transcript(&mut self, peer: ChatId, id: i32, media: model::MediaRef, req: &mpsc::UnboundedSender<Request>) {
        let next = match self.transcripts.remove(&(peer, id)) {
            Some(AsrState::Shown(t)) => AsrState::Hidden(t),
            Some(AsrState::Hidden(t)) => AsrState::Shown(t),
            Some(AsrState::Busy) => AsrState::Busy,
            None => {
                let _ = req.send(Request::Transcribe { peer, id, media });
                AsrState::Busy
            }
        };
        self.transcripts.insert((peer, id), next);
    }

    /// Chat a traduzione automatica: mette in coda i messaggi in arrivo
    /// non ancora tradotti (gli ultimi `last`).
    pub fn auto_translate(&mut self, peer: ChatId, last: usize) {
        if !self.translate.is_auto(peer) || !self.translate.ready() {
            return;
        }
        let Some(ring) = self.histories.get(&peer) else { return };
        let ids: Vec<i32> = ring
            .iter()
            .rev()
            .filter(|r| !r.outgoing && matches!(&r.kind, model::RowKind::Text(t) if !t.trim().is_empty()))
            .take(last)
            .map(|r| r.id)
            .filter(|id| !self.translations.contains_key(&(peer, *id)))
            .collect();
        self.tr_queue.extend(ids.into_iter().map(|id| (peer, id, true)));
    }

    /// Manda la lettura rimandata dalla soglia di `read_mark_due`.
    pub fn flush_read_mark(&mut self, req: &mpsc::UnboundedSender<Request>) {
        if !self.read_mark_pending || self.away || !self.read_mark_due() {
            return;
        }
        self.read_mark_pending = false;
        if let Some(chat) = self.current_chat() {
            crate::sync::mark_read(req, chat.peer_ref);
        }
    }

    /// Manda al worker le traduzioni in coda.
    pub fn flush_translations(&mut self, req: &mpsc::UnboundedSender<Request>) {
        if self.tr_queue.is_empty() {
            return;
        }
        if !self.translate.ready() {
            self.tr_queue.clear();
            self.status = crate::tr("configura la traduzione in Impostazioni → Traduzione").into();
            return;
        }
        for (peer, id, auto) in std::mem::take(&mut self.tr_queue) {
            if matches!(self.translations.get(&(peer, id)), Some(TrState::Busy)) {
                continue;
            }
            let Some(text) = self.row_text(peer, id) else { continue };
            self.translations.insert((peer, id), TrState::Busy);
            let cfg = Box::new(self.translate.clone());
            let _ = req.send(Request::Translate { peer, id, text, cfg, auto });
        }
    }

    /// Il messaggio ha la stella?
    pub fn is_starred(&self, peer: ChatId, id: i32) -> bool {
        let chat = peer.0;
        self.starred.iter().any(|s| s.chat == chat && s.id == id)
    }

    /// Mette o toglie la stella a un messaggio caricato; salva la lista.
    pub fn toggle_star(&mut self, peer: ChatId, id: i32) {
        let chat = peer.0;
        if self.is_starred(peer, id) {
            self.starred.retain(|s| !(s.chat == chat && s.id == id));
        } else {
            let Some(row) = self.histories.get(&peer).and_then(|r| r.iter().find(|r| r.id == id)) else {
                return;
            };
            let text = match &row.kind {
                model::RowKind::Text(t) => t.clone(),
                k => k.summary(),
            };
            let from = if row.outgoing { self.me.clone() } else { row.from.clone() };
            let chat_name = self
                .contacts
                .iter()
                .find(|d| model::same_peer(d.peer_id, peer))
                .map(|d| d.name.clone())
                .unwrap_or_default();
            self.starred.push(crate::starred::Star { chat, chat_name, id, date: row.date, from, text });
        }
        crate::starred::save(&self.starred);
    }

    /// Applica un'azione rapida riuscita (o arrivata da un altro dispositivo).
    pub fn apply_chat_action(&mut self, peer: ChatId, action: model::ChatAction) {
        if let model::ChatAction::Ttl(t) = action {
            if let Some(info) = self.peer_info.get_mut(&peer) {
                info.ttl = t;
            }
            return;
        }
        let Some(d) = self.contacts.iter_mut().find(|d| model::same_peer(d.peer_id, peer)) else {
            return;
        };
        match action {
            model::ChatAction::Archive(on) => d.archived = on,
            model::ChatAction::Pin(on) => d.pinned = on,
            model::ChatAction::Mute(on) => d.muted = on,
            model::ChatAction::MarkUnread(on) => d.unread_mark = on,
            model::ChatAction::Ttl(_) => {}
        }
        if matches!(action, model::ChatAction::Pin(_)) {
            let sel = self.contacts.get(self.contact_cursor).map(|c| c.peer_id);
            pinned_first(&mut self.contacts);
            if let Some(i) = sel.and_then(|s| self.contacts.iter().position(|c| model::same_peer(c.peer_id, s))) {
                self.contact_cursor = i;
            }
        }
    }

    /// Toglie una chat eliminata (o da cui si è usciti) da lista e memoria.
    pub fn forget_chat(&mut self, peer: ChatId) {
        let sel = self.contacts.get(self.contact_cursor).map(|c| c.peer_id);
        self.contacts.retain(|c| !model::same_peer(c.peer_id, peer));
        self.contact_cursor = sel
            .and_then(|s| self.contacts.iter().position(|c| model::same_peer(c.peer_id, s)))
            .unwrap_or(0);
        if let Some(p) = self.drafts.remove(&peer).and_then(|d| d.photo) {
            let _ = std::fs::remove_file(p);
        }
        self.histories.remove(&peer);
        self.quoted.remove(&peer);
        self.older_done.remove(&peer);
        self.typing.remove(&peer);
        self.peer_info.remove(&peer);
        self.shared.retain(|(p, _), _| *p != peer);
        self.shared_asked.retain(|(p, _)| *p != peer);
        self.translations.retain(|(p, _), _| *p != peer);
        self.transcripts.retain(|(p, _), _| *p != peer);
        if self.open == Some(peer) {
            self.open = None;
            self.msg_cursor = None;
            self.editing = None;
            self.replying = None;
            self.compose.clear();
            self.disarm_delete();
            self.discard_pending_photo();
        }
    }

    pub fn refresh_preview_queue(&mut self, req: &mpsc::UnboundedSender<Request>) {
        let mut medias: Vec<MediaRef> = Vec::new();
        if let Some(ring) = self.open_history() {
            // foto e video secondo le preferenze
            let prefs = self.media_prefs;
            medias.extend(
                ring.iter()
                    .filter(|r| prefs.auto(&r.kind))
                    .filter_map(|r| preview_media(&r.kind).cloned()),
            );
        }
        if self.show_sticker && self.set_level {
            // prima quelli del pannello aperto, tutti: un tetto sull'insieme
            // lasciava senza immagine i set lunghi (o interi, se la chat
            // aveva già molte foto)
            if let Some(docs) = self.open_set.and_then(|id| self.set_docs.get(&id)).cloned() {
                medias.splice(0..0, docs);
            }
        }
        self.ensure_previews(req, medias.iter());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dialog(name: &str, id: i64, pinned: bool) -> model::DialogInfo {
        let pid = ChatId(id);
        model::DialogInfo {
            name: name.to_string(),
            peer_ref: model::ChatRef { id: pid, auth: 0 },
            peer_id: pid,
            is_group: false,
            unread: 0,
            pinned,
            last: None,
            read_out: 0,
            photo_id: None,
            seen: model::Seen::Unknown,
            broadcast: false,
            contact: false,
            bot: false,
            mute_set: false,
            muted: false,
            archived: false,
            unread_mark: false,
        }
    }

    fn row(id: i32, text: &str) -> model::HistoryRow {
        model::HistoryRow {
            id,
            outgoing: false,
            from: "Anna".into(),
            face: None,
            kind: model::RowKind::Text(text.into()),
            reactions: Vec::new(),
            date: id as i64,
            reply_to: None,
            reply_quote: None,
            fwd: None,
            edited: false,
            comments: None,
        }
    }

    fn merged(before: &[i32], page: &[i32]) -> (Vec<i32>, bool) {
        let mut app = App::default();
        let pid = ChatId(1);
        app.histories.insert(pid, before.iter().map(|i| row(*i, "vecchio")).collect());
        let news = app.merge_page(pid, page.iter().map(|i| row(*i, "nuovo")).collect());
        let ring = &app.histories[&pid];
        for r in ring.iter().filter(|r| page.contains(&r.id)) {
            assert_eq!(r.kind.summary(), "nuovo", "la riga riletta vince");
        }
        (ring.iter().map(|r| r.id).collect(), news)
    }

    #[test]
    fn foto_dei_mittenti_chieste_una_volta() {
        let mut app = App { contacts: vec![dialog("Gruppo", 5, false)], ..Default::default() };
        app.open = Some(ChatId(5));
        let face = |photo_id| Some(model::Face { peer: model::ChatRef { id: ChatId(9), auth: 3 }, photo_id });
        // id che non esistono su disco
        let rows = [(1, face(-71)), (2, face(-71)), (3, None), (4, face(-72))];
        app.histories.insert(ChatId(5), rows.into_iter().map(|(i, face)| model::HistoryRow { face, ..row(i, "x") }).collect());
        let (tx, mut rx) = mpsc::unbounded_channel();
        app.request_avatars(&tx);
        app.request_avatars(&tx);
        let mut asked = Vec::new();
        while let Ok(Request::Avatar { peer_ref, photo_id }) = rx.try_recv() {
            assert_eq!(peer_ref.auth, 3);
            asked.push(photo_id);
        }
        assert_eq!(asked, [-71, -72]);
    }

    #[test]
    fn reazione_rifiutata_torna_com_era() {
        let pid = ChatId(1);
        let mut app = App { contacts: vec![dialog("Anna", 1, false)], open: Some(pid), msg_cursor: Some(7), ..App::default() };
        let mut r = row(7, "x");
        r.reactions = vec![model::ReactionItem { emoticon: "❤".into(), count: 2, mine: true }];
        app.histories.insert(pid, [r].into());
        let seen = |app: &App| -> Vec<(String, i32, bool)> {
            app.histories[&pid][0].reactions.iter().map(|i| (i.emoticon.clone(), i.count, i.mine)).collect()
        };
        app.optimistic_react("🦄");
        assert_eq!(seen(&app), [("❤".into(), 1, false), ("🦄".into(), 1, true)]);
        app.settle_reaction(pid, 7, false);
        assert_eq!(seen(&app), [("❤".into(), 2, true)]);
        // lo stesso cuore, scritto col selettore: si toglie, non si aggiunge
        app.optimistic_react("❤️");
        app.settle_reaction(pid, 7, true);
        assert_eq!(seen(&app), [("❤".into(), 1, false)]);
    }

    #[test]
    fn le_reazioni_veloci_di_telegram_sono_ammesse() {
        for e in model::quick_reactions(Some(ChatId(1))) {
            assert!(model::TG_REACTIONS.contains(e), "{e}");
        }
    }

    #[test]
    fn merge_page_ricuce_la_cronologia() {
        assert_eq!(merged(&[], &[1, 2]), (vec![1, 2], true));
        assert_eq!(merged(&[1, 2, 3], &[2, 3]), (vec![1, 2, 3], false));
        // 4 e 5 persi, 6 arrivato dal vivo: tornano in ordine
        assert_eq!(merged(&[1, 2, 3, 6], &[2, 3, 4, 5, 6]), (vec![1, 2, 3, 4, 5, 6], true));
        // 3 eliminato altrove
        assert_eq!(merged(&[1, 2, 3, 4], &[2, 4]), (vec![1, 2, 4], false));
        // 5 arriva mentre la pagina è in viaggio
        assert_eq!(merged(&[1, 2, 5], &[1, 2, 3]), (vec![1, 2, 3, 5], true));
        // buco: le vecchie non si attaccano
        assert_eq!(merged(&[1, 2], &[8, 9]), (vec![8, 9], true));
        // pagina vuota: non si butta niente
        assert_eq!(merged(&[1, 2], &[]), (vec![1, 2], false));
    }

    #[test]
    fn ogni_chat_tiene_la_sua_bozza() {
        let (a, b) = (ChatId(1), ChatId(2));
        let mut app = App { compose: "a metà".into(), replying: Some(7), ..App::default() };
        app.stash_draft(a);
        app.restore_draft(b);
        assert!(app.compose.is_empty() && app.replying.is_none());
        // una modifica lasciata a metà non diventa una bozza
        app.compose = "già inviato".into();
        app.editing = Some(3);
        app.stash_draft(b);
        assert!(!app.drafts.contains_key(&b) && app.editing.is_none());
        app.restore_draft(a);
        assert_eq!((app.compose.as_str(), app.replying), ("a metà", Some(7)));
        assert!(app.drafts.is_empty());
    }

    #[test]
    fn pinned_first_remette_le_fissate_sopra() {
        let mut contacts =
            vec![dialog("a", 1, false), dialog("b", 2, true), dialog("c", 3, false), dialog("d", 4, true)];
        pinned_first(&mut contacts);
        let flags: Vec<bool> = contacts.iter().map(|d| d.pinned).collect();
        assert_eq!(flags, [true, true, false, false]);
        // ordinamento stabile: l'ordine relativo dentro ogni gruppo resta
        let names: Vec<&str> = contacts.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, ["b", "d", "a", "c"]);
    }

    #[test]
    fn bump_chat_lascia_ferme_le_chat_fissate() {
        let (f1, f2, a3, a4, a5) =
            (dialog("f1", 11, true), dialog("f2", 12, true), dialog("a3", 13, false), dialog("a4", 14, false), dialog("a5", 15, false));
        let mut app = App::default();
        app.contacts = vec![f1.clone(), f2.clone(), a3.clone(), a4.clone(), a5.clone()];
        app.contact_cursor = 4;

        // un messaggio da a5 la porta alla cima delle NON fissate
        app.bump_chat(a5.peer_id, None);
        let soon = (0..2).all(|i| app.contacts[i].pinned);
        assert!(soon, "le fissate devono restare nella loro posizione");
        assert_eq!(app.contacts[2].peer_id, a5.peer_id);
        assert_eq!(app.contacts[app.contact_cursor].peer_id, a5.peer_id);

        // una chat nuova entra sempre sotto le fissate
        let fresh = dialog("nuovo", 16, false);
        app.bump_chat(fresh.peer_id, Some(fresh.clone()));
        assert!(app.contacts.iter().take(2).all(|d| d.pinned));
        assert_eq!(app.contacts[2].peer_id, fresh.peer_id);

        // una fissata che riceve messaggi NON si muove per niente
        app.bump_chat(f2.peer_id, None);
        assert_eq!(app.contacts[1].peer_id, f2.peer_id);
        assert_eq!(app.contacts[2].peer_id, fresh.peer_id);
    }
}
