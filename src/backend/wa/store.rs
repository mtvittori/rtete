//! L'archivio locale delle chat WhatsApp. Il server non tiene la
//! cronologia: arriva una volta con l'abbinamento (history sync) e poi
//! solo i messaggi nuovi, quindi qui si salva tutto su disco.
//!
//! - `chats.json`: le chat (nome, non letti, fissate…) e i nomi dei contatti;
//! - `msgs/<id>.jsonl`: i messaggi di una chat, uno per riga.
//!
//! In RAM restano le chat e i messaggi delle ultime chat toccate. Gli id
//! testuali di WhatsApp diventano numeri progressivi per chat (`MsgId`).
//! Niente tipi di whatsapp-rust qui: il media è il protobuf in base64.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::model::{ChatId, ChatRef, DialogInfo, LastMsg, Seen};

/// La chat degli stati: tutti gli stati dei contatti, per 24 ore.
pub const STATUS_JID: &str = "status@broadcast";

/// Un canale WhatsApp (newsletter): in lista sta sotto «Canali», non fra le chat.
pub fn is_channel(jid: &str) -> bool {
    jid.ends_with("@newsletter")
}

/// Chat con i messaggi tenuti in RAM (le altre si rileggono dal disco).
const HOT_CHATS: usize = 8;

/// L'id stabile di una chat dal suo JID: FNV-1a, sopra gli intervalli di
/// Telegram (utenti fino a 2^40, gruppi e canali negativi).
pub fn chat_id_of(jid: &str) -> ChatId {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in jid.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    ChatId((1i64 << 41) + (h % (1u64 << 50)) as i64)
}

/// Un messaggio salvato.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct StoredMsg {
    pub id: i32,
    /// l'id di WhatsApp
    pub wa: String,
    pub me: bool,
    /// JID di chi l'ha scritto (gruppi)
    #[serde(default)]
    pub sender: String,
    /// il nome che il mittente si è dato (push name)
    #[serde(default)]
    pub name: String,
    /// secondi Unix
    pub ts: i64,
    /// text, image, sticker, video, audio, voice, doc, note
    #[serde(default)]
    pub kind: String,
    /// il testo o la didascalia
    #[serde(default)]
    pub text: String,
    /// il messaggio protobuf in base64 (per scaricare il media)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub mime: String,
    /// nome del documento
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub file: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub secs: u32,
    /// gif (video), animato (sticker)
    #[serde(default)]
    pub flag: bool,
    /// risposta a questo messaggio (id WhatsApp)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply: Option<String>,
    #[serde(default)]
    pub fwd: bool,
    #[serde(default)]
    pub edited: bool,
    #[serde(default)]
    pub deleted: bool,
    /// reazioni: (JID di chi, emoji); "me" per le mie
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reactions: Vec<(String, String)>,
}

/// Una chat.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ChatMeta {
    pub jid: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub group: bool,
    #[serde(default)]
    pub unread: usize,
    #[serde(default)]
    pub pinned: bool,
    /// silenziata fino a (secondi Unix; -1 per sempre)
    #[serde(default)]
    pub muted_until: i64,
    /// ultimo messaggio (secondi Unix), per l'ordine della lista
    #[serde(default)]
    pub ts: i64,
    /// l'altro ha letto fino a questo id (spunte doppie)
    #[serde(default)]
    pub read_out: i32,
    /// il prossimo id libero
    #[serde(default = "first_id")]
    pub next_id: i32,
    /// anteprima dell'ultimo messaggio
    #[serde(default)]
    pub last: Option<(i32, String, bool)>,
    #[serde(default)]
    pub archived: bool,
    /// segnata come «da leggere»
    #[serde(default)]
    pub unread_mark: bool,
    /// il gruppo «contenitore» di una community: non è una chat, nell'app
    /// non compare in lista
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub community: bool,
    /// la foto profilo: "" da chiedere, "-" nessuna, altrimenti l'id di WhatsApp
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub pic: String,
}

fn first_id() -> i32 {
    1
}

#[derive(Default, Serialize, Deserialize)]
struct Meta {
    chats: Vec<ChatMeta>,
    #[serde(default)]
    names: HashMap<String, String>,
    /// JID anonimo (`…@lid`) → JID col numero, per lo stesso contatto
    #[serde(default)]
    alias: HashMap<String, String>,
    /// i nomi della rubrica del telefono
    #[serde(default)]
    contacts: HashMap<String, String>,
    /// le foto di chi scrive nei gruppi senza avere una chat con me
    /// (come `ChatMeta::pic`)
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pics: HashMap<String, String>,
    /// la rubrica è già stata chiesta per intero (una volta sola)
    #[serde(default)]
    state_synced: bool,
    /// versione della sincronizzazione completa dello stato (fissate, silenziate…)
    #[serde(default)]
    state_sync_ver: u8,
    /// l'ultimo timer predefinito dei messaggi effimeri scelto da qui
    #[serde(default)]
    default_timer: Option<u32>,
}

pub struct Store {
    dir: PathBuf,
    chats: BTreeMap<String, ChatMeta>,
    ids: HashMap<ChatId, String>,
    names: HashMap<String, String>,
    alias: HashMap<String, String>,
    contacts: HashMap<String, String>,
    pics: HashMap<String, String>,
    pub state_synced: bool,
    pub state_sync_ver: u8,
    pub default_timer: Option<u32>,
    /// messaggi in RAM per chat (ordinati per data), le più recenti in coda
    hot: HashMap<String, Vec<StoredMsg>>,
    order: VecDeque<String>,
}

impl Store {
    /// Apre (o crea) l'archivio nella cartella.
    pub fn open(dir: &Path) -> std::io::Result<Self> {
        crate::paths::ensure_private_dir(&dir.join("msgs"))?;
        let meta: Meta = std::fs::read(dir.join("chats.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let mut store = Self {
            dir: dir.to_path_buf(),
            chats: BTreeMap::new(),
            ids: HashMap::new(),
            names: meta.names,
            alias: meta.alias,
            contacts: meta.contacts,
            pics: meta.pics,
            state_synced: meta.state_synced,
            state_sync_ver: meta.state_sync_ver,
            default_timer: meta.default_timer,
            hot: HashMap::new(),
            order: VecDeque::new(),
        };
        for c in meta.chats {
            store.ids.insert(chat_id_of(&c.jid), c.jid.clone());
            store.chats.insert(c.jid.clone(), c);
        }
        for (lid, pn) in store.alias.clone() {
            store.ids.insert(chat_id_of(&lid), pn.clone());
            // doppioni rimasti da prima che si conoscesse il legame
            if store.chats.contains_key(&lid) {
                let _ = store.merge(&lid, &pn);
            }
        }
        Ok(store)
    }

    /// Salva chat e nomi (scrittura atomica: temporaneo e rinomina).
    pub fn save_meta(&self) -> std::io::Result<()> {
        let meta = Meta {
            chats: self.chats.values().cloned().collect(),
            names: self.names.clone(),
            alias: self.alias.clone(),
            contacts: self.contacts.clone(),
            pics: self.pics.clone(),
            state_synced: self.state_synced,
            state_sync_ver: self.state_sync_ver,
            default_timer: self.default_timer,
        };
        let body = serde_json::to_vec(&meta).map_err(std::io::Error::other)?;
        write_atomic(&self.dir.join("chats.json"), &body)
    }

    pub fn jid_of(&self, chat: ChatId) -> Option<&str> {
        self.ids.get(&chat).map(String::as_str)
    }

    pub fn chat(&self, jid: &str) -> Option<&ChatMeta> {
        self.chats.get(jid)
    }

    pub fn chat_mut(&mut self, jid: &str) -> Option<&mut ChatMeta> {
        self.chats.get_mut(jid)
    }

    /// La chat, creata se manca; `true` se è nuova.
    pub fn ensure_chat(&mut self, jid: &str, group: bool) -> bool {
        if self.chats.contains_key(jid) {
            return false;
        }
        self.ids.insert(chat_id_of(jid), jid.to_string());
        self.chats.insert(
            jid.to_string(),
            ChatMeta { jid: jid.to_string(), group, next_id: 1, ..Default::default() },
        );
        true
    }

    /// Il JID con cui si archivia una chat: lo stesso contatto arriva a
    /// volte col numero e a volte col JID anonimo (`@lid`); se il legame
    /// è noto vale sempre quello col numero.
    pub fn canon(&self, jid: &str) -> String {
        self.alias.get(jid).cloned().unwrap_or_else(|| jid.to_string())
    }

    /// Registra che `lid` e `pn` sono lo stesso contatto (in qualunque
    /// ordine arrivino) e fonde la chat doppia, se c'era. `true` se la
    /// lista delle chat è cambiata.
    pub fn link(&mut self, a: &str, b: &str) -> bool {
        let (lid, pn) = match (a.ends_with("@lid"), b.ends_with("@s.whatsapp.net")) {
            (true, true) => (a, b),
            _ if b.ends_with("@lid") && a.ends_with("@s.whatsapp.net") => (b, a),
            _ => return false,
        };
        if self.alias.get(lid).is_some_and(|p| p == pn) {
            return false;
        }
        self.alias.insert(lid.to_string(), pn.to_string());
        self.ids.insert(chat_id_of(lid), pn.to_string());
        if let Some(n) = self.names.get(lid).cloned() {
            self.names.entry(pn.to_string()).or_insert(n);
        }
        self.chats.contains_key(lid) && self.merge(lid, pn).is_ok()
    }

    /// Sposta messaggi e stato della chat `from` dentro `to` (creata se
    /// manca) e cancella `from`.
    fn merge(&mut self, from: &str, to: &str) -> std::io::Result<()> {
        let Some(old) = self.chats.get(from).cloned() else { return Ok(()) };
        let msgs = self.messages(from).clone();
        let fresh_to = !self.chats.contains_key(to);
        let before = self.chats.get(to).map(|c| c.unread).unwrap_or(0);
        self.insert(to, old.group, msgs)?;
        if let Some(c) = self.chats.get_mut(to) {
            if fresh_to {
                c.archived = old.archived;
            }
            if c.name.is_empty() {
                c.name = old.name.clone();
            }
            c.unread = before + old.unread;
            c.pinned |= old.pinned;
            c.unread_mark |= old.unread_mark;
            c.muted_until = if c.muted_until < 0 || old.muted_until < 0 { -1 } else { c.muted_until.max(old.muted_until) };
        }
        self.forget(from);
        self.ids.insert(chat_id_of(from), to.to_string());
        self.save_meta()
    }

    /// Il nome di un contatto nella rubrica del telefono (vince sul push
    /// name). `true` se è cambiato.
    pub fn set_contact(&mut self, jid: &str, name: &str) -> bool {
        let name = name.trim();
        if name.is_empty() || self.contacts.get(jid).is_some_and(|n| n == name) {
            return false;
        }
        self.contacts.insert(jid.to_string(), name.to_string());
        true
    }

    /// Le chat col JID anonimo di cui non si conosce ancora il numero.
    pub fn unlinked_lids(&self) -> Vec<String> {
        self.chats.keys().filter(|j| j.ends_with("@lid")).cloned().collect()
    }

    /// Il nome che un contatto si è dato (push name).
    pub fn set_name(&mut self, jid: &str, name: &str) {
        if !name.trim().is_empty() {
            self.names.insert(jid.to_string(), name.trim().to_string());
        }
    }

    /// Il nome da mostrare per un JID: nome della chat, nome del contatto,
    /// altrimenti il numero.
    pub fn display_name(&self, jid: &str) -> String {
        let chat = self.chats.get(jid);
        if let Some(c) = chat.filter(|c| (c.group || is_channel(jid)) && !c.name.is_empty()) {
            return c.name.clone();
        }
        if is_channel(jid) {
            return crate::i18n::tr("Canale").to_string();
        }
        // per le persone: rubrica, poi il nome che si sono dati, poi quello
        // della chat; WhatsApp a volte lo manda col numero mascherato
        // («+39 •••• 61») e quello non vale niente
        let pn = self.alias.get(jid).map(String::as_str);
        let lid = self.alias.iter().find(|(_, p)| *p == jid).map(|(l, _)| l.as_str());
        let ids = [Some(jid), pn, lid];
        for map in [&self.contacts, &self.names] {
            if let Some(n) = ids.iter().flatten().find_map(|j| map.get(*j)) {
                return n.clone();
            }
        }
        if let Some(c) = chat.filter(|c| !c.name.is_empty() && !c.name.contains('•')) {
            return c.name.clone();
        }
        let jid = pn.unwrap_or(jid);
        let user = jid.split(['@', ':']).next().unwrap_or(jid);
        if jid.ends_with("@s.whatsapp.net") && user.chars().all(|c| c.is_ascii_digit()) {
            format!("+{user}")
        } else {
            user.to_string()
        }
    }

    /// Il testo con le menzioni scritte col nome: WhatsApp le manda come
    /// `@<numero>`, ormai quasi sempre il JID anonimo (`@lid`), che a
    /// leggerlo non dice niente. Restano come sono quelle sconosciute.
    pub fn with_mentions(&self, text: &str) -> String {
        if !text.contains('@') {
            return text.to_string();
        }
        let mut out = String::with_capacity(text.len());
        let mut rest = text;
        while let Some(at) = rest.find('@') {
            let (before, tail) = rest.split_at(at);
            out.push_str(before);
            let digits = tail[1..].bytes().take_while(u8::is_ascii_digit).count();
            // un indirizzo email o un numero corto non sono menzioni
            let glued = out.chars().last().is_some_and(|c| c.is_alphanumeric());
            let name = (digits >= 6 && !glued).then(|| self.mention_name(&tail[1..=digits])).flatten();
            match name {
                Some(n) => {
                    out.push('@');
                    out.push_str(&n);
                    rest = &tail[1 + digits..];
                }
                None => {
                    out.push('@');
                    rest = &tail[1..];
                }
            }
        }
        out.push_str(rest);
        out
    }

    /// Il nome di chi è menzionato come `@<user>`: col JID anonimo se è
    /// noto, sennò col numero; `None` se non si sa niente di più.
    fn mention_name(&self, user: &str) -> Option<String> {
        let lid = self.display_name(&format!("{user}@lid"));
        if lid != user {
            return Some(lid);
        }
        let pn = self.display_name(&format!("{user}@s.whatsapp.net"));
        (pn.strip_prefix('+') != Some(user)).then_some(pn)
    }

    /// Gli sticker ricevuti e inviati, dal più recente, con la loro chat:
    /// WhatsApp non ha set da sfogliare, questi fanno da «Recenti».
    pub fn recent_stickers(&self, limit: usize) -> Vec<(String, StoredMsg)> {
        let mut out: Vec<(String, StoredMsg)> = Vec::new();
        for jid in self.chats.keys() {
            let Ok(raw) = std::fs::read_to_string(self.msgs_path(jid)) else { continue };
            out.extend(
                raw.lines()
                    .filter(|l| l.contains("\"sticker\""))
                    .filter_map(|l| serde_json::from_str::<StoredMsg>(l).ok())
                    .filter(|m| m.kind == "sticker" && m.media.is_some())
                    .map(|m| (jid.clone(), m)),
            );
        }
        out.sort_by_key(|(_, m)| std::cmp::Reverse(m.ts));
        out.truncate(limit * 3);
        out
    }

    /// Dimentica una chat eliminata: voce, messaggi in RAM e file.
    pub fn forget(&mut self, jid: &str) {
        let _ = std::fs::remove_file(self.msgs_path(jid));
        self.chats.remove(jid);
        self.hot.remove(jid);
        self.order.retain(|j| j != jid);
    }

    fn msgs_path(&self, jid: &str) -> PathBuf {
        self.dir.join("msgs").join(format!("{}.jsonl", chat_id_of(jid).0))
    }

    /// I messaggi di una chat (letti dal disco la prima volta), per data.
    pub fn messages(&mut self, jid: &str) -> &mut Vec<StoredMsg> {
        if !self.hot.contains_key(jid) {
            let mut msgs: Vec<StoredMsg> = std::fs::read_to_string(self.msgs_path(jid))
                .unwrap_or_default()
                .lines()
                .filter_map(|l| serde_json::from_str(l).ok())
                .collect();
            msgs.sort_by_key(|m| (m.ts, m.id));
            self.hot.insert(jid.to_string(), msgs);
        }
        // in fondo alla coda: è la più recente; le vecchie escono dalla RAM
        self.order.retain(|j| j != jid);
        self.order.push_back(jid.to_string());
        while self.order.len() > HOT_CHATS {
            if let Some(old) = self.order.pop_front() {
                self.hot.remove(&old);
            }
        }
        self.hot.get_mut(jid).expect("appena caricata")
    }

    /// Toglie gli stati più vecchi di 24 ore. `true` se ne ha tolti.
    pub fn prune_status(&mut self, now: i64) -> std::io::Result<bool> {
        if !self.chats.contains_key(STATUS_JID) {
            return Ok(false);
        }
        let msgs = self.messages(STATUS_JID);
        let before = msgs.len();
        msgs.retain(|m| m.ts >= now - 24 * 3600);
        if msgs.len() == before {
            return Ok(false);
        }
        let last = msgs.last().cloned();
        let left = msgs.iter().filter(|m| !m.me).count();
        if let Some(c) = self.chats.get_mut(STATUS_JID) {
            c.last = last.map(|m| (m.id, summary(&m), m.me));
            c.unread = c.unread.min(left);
        }
        self.rewrite(STATUS_JID)?;
        Ok(true)
    }

    fn rewrite(&mut self, jid: &str) -> std::io::Result<()> {
        let path = self.msgs_path(jid);
        let mut body = Vec::new();
        for m in self.messages(jid).iter() {
            serde_json::to_writer(&mut body, m).map_err(std::io::Error::other)?;
            body.push(b'\n');
        }
        write_atomic(&path, &body)
    }

    /// Salva i messaggi nuovi di una chat (quelli con un id WhatsApp già
    /// visto si saltano) e restituisce quelli entrati, con l'id assegnato.
    pub fn insert(&mut self, jid: &str, group: bool, msgs: Vec<StoredMsg>) -> std::io::Result<Vec<StoredMsg>> {
        self.ensure_chat(jid, group);
        let mut next = self.chats[jid].next_id;
        let existing = self.messages(jid);
        let newest = existing.last().map(|m| (m.ts, m.id));
        let mut fresh = Vec::new();
        for mut m in msgs {
            if existing.iter().any(|x| x.wa == m.wa) || fresh.iter().any(|x: &StoredMsg| x.wa == m.wa) {
                continue;
            }
            m.id = next;
            next += 1;
            fresh.push(m);
        }
        if fresh.is_empty() {
            return Ok(fresh);
        }
        // tutti più nuovi dell'ultimo: basta accodarli al file
        let append = newest.is_none_or(|n| fresh.iter().all(|m| (m.ts, m.id) > n));
        existing.extend(fresh.iter().cloned());
        existing.sort_by_key(|m| (m.ts, m.id));
        if let Some(last) = existing.last().cloned() {
            let chat = self.chats.get_mut(jid).expect("creata sopra");
            chat.next_id = next;
            if last.ts >= chat.ts {
                chat.ts = last.ts;
                chat.last = Some((last.id, summary(&last), last.me));
            }
        }
        if append {
            let mut f = crate::paths::private_file()
                .create(true)
                .append(true)
                .open(self.msgs_path(jid))?;
            let mut body = Vec::new();
            for m in &fresh {
                serde_json::to_writer(&mut body, m).map_err(std::io::Error::other)?;
                body.push(b'\n');
            }
            f.write_all(&body)?;
        } else {
            self.rewrite(jid)?;
        }
        Ok(fresh)
    }

    /// Cambia un messaggio (modifica, cancellazione, reazione) e riscrive
    /// la chat; restituisce la versione nuova.
    pub fn update(&mut self, jid: &str, wa: &str, f: impl FnOnce(&mut StoredMsg)) -> std::io::Result<Option<StoredMsg>> {
        if !self.chats.contains_key(jid) {
            return Ok(None);
        }
        let Some(m) = self.messages(jid).iter_mut().find(|m| m.wa == wa) else {
            return Ok(None);
        };
        f(m);
        let out = m.clone();
        self.rewrite(jid)?;
        if self.chats.get(jid).and_then(|c| c.last.as_ref()).is_some_and(|l| l.0 == out.id) {
            if let Some(c) = self.chats.get_mut(jid) {
                c.last = Some((out.id, summary(&out), out.me));
            }
        }
        Ok(Some(out))
    }

    pub fn by_wa(&mut self, jid: &str, wa: &str) -> Option<StoredMsg> {
        if !self.chats.contains_key(jid) {
            return None;
        }
        self.messages(jid).iter().find(|m| m.wa == wa).cloned()
    }

    /// La chat che contiene uno dei messaggi (per id WhatsApp), fra quelle
    /// con qualcosa da leggere: prima le chat in RAM, poi i file.
    pub fn chat_of_wa(&mut self, ids: &[String]) -> Option<String> {
        let has = |m: &StoredMsg| !m.me && ids.contains(&m.wa);
        if let Some((jid, _)) = self.hot.iter().find(|(_, msgs)| msgs.iter().any(has)) {
            return Some(jid.clone());
        }
        let mut unread: Vec<&ChatMeta> = self.chats.values().filter(|c| c.unread > 0).collect();
        unread.sort_by_key(|c| std::cmp::Reverse(c.ts));
        unread.into_iter().map(|c| c.jid.clone()).find(|jid| {
            std::fs::read_to_string(self.msgs_path(jid))
                .is_ok_and(|raw| ids.iter().any(|id| raw.contains(&format!("\"{id}\""))))
        })
    }

    /// La chat che contiene il messaggio (per id WhatsApp), qualunque sia:
    /// prima le chat in RAM, poi i file, dalle più recenti.
    pub fn chat_with_wa(&mut self, wa: &str) -> Option<String> {
        if let Some((jid, _)) = self.hot.iter().find(|(_, msgs)| msgs.iter().any(|m| m.wa == wa)) {
            return Some(jid.clone());
        }
        let mut all: Vec<&ChatMeta> = self.chats.values().collect();
        all.sort_by_key(|c| std::cmp::Reverse(c.ts));
        let needle = format!("\"{wa}\"");
        all.into_iter()
            .map(|c| c.jid.clone())
            .find(|jid| std::fs::read_to_string(self.msgs_path(jid)).is_ok_and(|raw| raw.contains(&needle)))
    }

    /// Quanti messaggi in arrivo restano da leggere dopo l'ultimo di `ids`;
    /// `None` se nessuno è della chat.
    pub fn unread_after(&mut self, jid: &str, ids: &[String]) -> Option<usize> {
        let msgs = self.messages(jid);
        let last = msgs.iter().rposition(|m| ids.contains(&m.wa))?;
        Some(msgs[last + 1..].iter().filter(|m| !m.me).count())
    }

    pub fn by_id(&mut self, jid: &str, id: i32) -> Option<StoredMsg> {
        if !self.chats.contains_key(jid) {
            return None;
        }
        self.messages(jid).iter().find(|m| m.id == id).cloned()
    }

    /// Gli ultimi `n` messaggi, dal più vecchio.
    pub fn last(&mut self, jid: &str, n: usize) -> Vec<StoredMsg> {
        if !self.chats.contains_key(jid) {
            return Vec::new();
        }
        let msgs = self.messages(jid);
        msgs[msgs.len().saturating_sub(n)..].to_vec()
    }

    /// Gli `n` messaggi prima di `before` (escluso), dal più vecchio.
    pub fn before(&mut self, jid: &str, before: i32, n: usize) -> Vec<StoredMsg> {
        if !self.chats.contains_key(jid) {
            return Vec::new();
        }
        let msgs = self.messages(jid);
        let end = msgs.iter().position(|m| m.id == before).unwrap_or(0);
        msgs[end.saturating_sub(n)..end].to_vec()
    }

    /// I messaggi in arrivo ancora da segnare come letti (gli ultimi `unread`).
    pub fn unread_tail(&mut self, jid: &str) -> Vec<StoredMsg> {
        let n = self.chats.get(jid).map(|c| c.unread).unwrap_or(0).max(1);
        let msgs = self.messages(jid);
        msgs.iter().rev().filter(|m| !m.me).take(n).cloned().collect()
    }

    /// Ricerca nel testo (dal più recente).
    pub fn search(&mut self, jid: &str, query: &str, limit: usize) -> Vec<StoredMsg> {
        let q = query.to_lowercase();
        if q.trim().is_empty() || !self.chats.contains_key(jid) {
            return Vec::new();
        }
        self.messages(jid)
            .iter()
            .rev()
            .filter(|m| !m.deleted && m.text.to_lowercase().contains(&q))
            .take(limit)
            .cloned()
            .collect()
    }

    /// La foto profilo nota di una persona o di un gruppo.
    fn pic_of(&self, jid: &str) -> &str {
        match self.chats.get(jid) {
            Some(c) => &c.pic,
            None => self.pics.get(jid).map_or("", String::as_str),
        }
    }

    /// `pic`: "" da chiedere, "-" nessuna, altrimenti l'id di WhatsApp.
    pub fn set_pic(&mut self, jid: &str, pic: &str) {
        if let Some(c) = self.chats.get_mut(jid) {
            c.pic = pic.to_string();
        } else if pic.is_empty() {
            self.pics.remove(jid);
        } else {
            self.pics.insert(jid.to_string(), pic.to_string());
        }
    }

    /// La foto di chi scrive in un gruppo, da chiedere o già nota.
    pub fn face(&mut self, sender: &str) -> Option<crate::model::Face> {
        let jid = self.canon(sender);
        if jid.is_empty() {
            return None;
        }
        let photo_id = avatar_id(&jid, self.pic_of(&jid))?;
        let id = chat_id_of(&jid);
        self.ids.insert(id, jid);
        Some(crate::model::Face { peer: ChatRef { id, auth: 0 }, photo_id })
    }

    /// Una persona come voce di lista, anche se la chat non esiste ancora:
    /// il suo id si può già aprire, la chat nasce col primo messaggio.
    pub fn person(&mut self, jid: &str) -> DialogInfo {
        let jid = self.canon(jid);
        let id = chat_id_of(&jid);
        self.ids.insert(id, jid.clone());
        DialogInfo {
            name: self.display_name(&jid),
            peer_ref: ChatRef { id, auth: 0 },
            peer_id: id,
            is_group: false,
            unread: 0,
            pinned: false,
            last: None,
            read_out: 0,
            broadcast: false,
            contact: false,
            bot: false,
            mute_set: true,
            muted: false,
            archived: false,
            unread_mark: false,
            photo_id: avatar_id(&jid, self.pic_of(&jid)),
            seen: Seen::Unknown,
        }
    }

    /// I contatti della rubrica col nome che contiene `query`.
    pub fn people(&mut self, query: &str) -> Vec<DialogInfo> {
        let q = query.trim().to_lowercase();
        let jids: std::collections::BTreeSet<String> = self
            .contacts
            .iter()
            .filter(|(_, n)| n.to_lowercase().contains(&q))
            .map(|(j, _)| self.canon(j))
            .filter(|j| j.ends_with("@s.whatsapp.net") || j.ends_with("@lid"))
            .collect();
        let mut out: Vec<DialogInfo> = jids.iter().map(|j| self.person(j)).collect();
        out.sort_by_cached_key(|d| d.name.to_lowercase());
        out
    }

    /// I canali (newsletter) in archivio senza nome.
    pub fn channel_jids(&self) -> Vec<String> {
        self.chats.values().filter(|c| is_channel(&c.jid) && c.name.is_empty()).map(|c| c.jid.clone()).collect()
    }

    /// Le chat per la lista: fissate in alto, poi la più recente.
    pub fn dialogs(&self) -> Vec<DialogInfo> {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let mut out: Vec<(&ChatMeta, DialogInfo)> = self
            .chats
            .values()
            .filter(|c| (c.ts > 0 || c.last.is_some() || !c.name.is_empty()) && !c.community)
            .map(|c| {
                let id = chat_id_of(&c.jid);
                let status = c.jid == STATUS_JID;
                let info = DialogInfo {
                    name: if status { crate::i18n::tr("Stati").to_string() } else { self.display_name(&c.jid) },
                    peer_ref: ChatRef { id, auth: 0 },
                    peer_id: id,
                    is_group: c.group || status,
                    unread: c.unread,
                    pinned: c.pinned,
                    last: c.last.as_ref().map(|(id, text, me)| LastMsg {
                        id: *id,
                        text: self.with_mentions(text),
                        outgoing: *me,
                        date: c.ts,
                    }),
                    read_out: c.read_out,
                    broadcast: is_channel(&c.jid),
                    contact: false,
                    bot: false,
                    mute_set: true,
                    muted: c.muted_until < 0 || c.muted_until > now,
                    archived: c.archived,
                    unread_mark: c.unread_mark,
                    photo_id: avatar_id(&c.jid, &c.pic),
                    seen: Seen::Unknown,
                };
                (c, info)
            })
            .collect();
        out.sort_by_key(|(c, _)| (!c.pinned, std::cmp::Reverse(c.ts)));
        out.into_iter().map(|(_, d)| d).collect()
    }
}

/// L'id della foto profilo nella cache: cambia con la foto (una foto
/// ancora da chiedere ha il suo, che non finisce mai su disco).
pub fn avatar_id(jid: &str, pic: &str) -> Option<i64> {
    (pic != "-").then(|| chat_id_of(&format!("{jid}#{pic}")).0)
}

/// Una riga che descrive il messaggio (anteprima nella lista chat).
pub fn summary(m: &StoredMsg) -> String {
    use crate::i18n::tr;
    if m.deleted {
        return tr("messaggio eliminato").into();
    }
    let what = match m.kind.as_str() {
        "image" => tr("🖼 foto"),
        "sticker" => "sticker",
        "video" => "🎥 video",
        "voice" => tr("🎤 messaggio vocale"),
        "audio" => "🎵 audio",
        "doc" => "📄",
        _ => "",
    };
    let text = match m.kind.as_str() {
        "doc" if m.text.is_empty() => m.file.clone(),
        _ => m.text.lines().next().unwrap_or("").to_string(),
    };
    match (what.is_empty(), text.is_empty()) {
        (true, _) => text,
        (false, true) => what.to_string(),
        (false, false) => format!("{what} {text}"),
    }
}

fn write_atomic(path: &Path, body: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    let mut f = crate::paths::private_file()
        .write(true)
        .create(true)
        .truncate(true)
        .open(&tmp)?;
    f.write_all(body)?;
    f.sync_all()?;
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn msg(wa: &str, ts: i64, text: &str) -> StoredMsg {
        StoredMsg { wa: wa.into(), ts, kind: "text".into(), text: text.into(), ..Default::default() }
    }

    fn tmp_store(tag: &str) -> (PathBuf, Store) {
        let dir = std::env::temp_dir().join(format!("rondine-wa-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::open(&dir).unwrap();
        (dir, store)
    }

    #[test]
    fn foto_di_chi_scrive_nei_gruppi() {
        let (dir, mut store) = tmp_store("pics");
        store.link("1@lid", "39333@s.whatsapp.net");
        let ask = store.face("1@lid").unwrap();
        // si può chiedere anche senza una chat con quella persona
        assert_eq!(store.jid_of(ask.peer.id), Some("39333@s.whatsapp.net"));
        store.set_pic("39333@s.whatsapp.net", "77");
        store.set_pic("39444@s.whatsapp.net", "-");
        store.save_meta().unwrap();
        // al riavvio si sa già quale file è, e chi non ne ha non si richiede
        let mut store = Store::open(&dir).unwrap();
        assert_eq!(Some(store.face("1@lid").unwrap().photo_id), avatar_id("39333@s.whatsapp.net", "77"));
        assert_eq!(store.face("39444@s.whatsapp.net"), None);
        assert!(store.dialogs().is_empty(), "non nascono chat");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn mentions_by_name() {
        let (dir, mut store) = tmp_store("mentions");
        store.set_name("205686000631949@lid", "Marco");
        store.set_name("393331234567@s.whatsapp.net", "Bice");
        store.link("148618887622718@lid", "393331234567@s.whatsapp.net");
        assert_eq!(
            store.with_mentions("io e @205686000631949, @148618887622718 e @393331234567!"),
            "io e @Marco, @Bice e @Bice!"
        );
        // sconosciuti, numeri corti e email restano come sono
        assert_eq!(store.with_mentions("@999999999999 @12 a@205686000631949 @"), "@999999999999 @12 a@205686000631949 @");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn chat_id_stabile_e_fuori_da_telegram() {
        let a = chat_id_of("393331234567@s.whatsapp.net");
        assert_eq!(a, chat_id_of("393331234567@s.whatsapp.net"));
        assert_ne!(a, chat_id_of("393331234568@s.whatsapp.net"));
        assert!(a.0 > 1 << 40, "sopra gli utenti Telegram");
        assert!(!a.own_msg_ids());
    }

    #[test]
    fn id_degli_stati_come_nel_modello() {
        assert_eq!(chat_id_of(STATUS_JID), crate::model::WA_STATUS);
    }

    #[test]
    fn stati_vecchi_via_dopo_24_ore() {
        let (dir, mut s) = tmp_store("stati");
        let now = 100_000;
        s.insert(STATUS_JID, true, vec![msg("a", now - 90_000, "ieri"), msg("b", now - 60, "ora")]).unwrap();
        assert!(s.prune_status(now).unwrap());
        let texts: Vec<_> = s.last(STATUS_JID, 10).into_iter().map(|m| m.text).collect();
        assert_eq!(texts, ["ora"]);
        assert!(!s.prune_status(now).unwrap());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rubrica_e_chat_nuova() {
        let (dir, mut s) = tmp_store("people");
        s.set_contact("391@s.whatsapp.net", "Zoe");
        s.set_contact("392@s.whatsapp.net", "Anna");
        // lo stesso contatto col JID anonimo: una voce sola
        s.link("77@lid", "392@s.whatsapp.net");
        s.set_contact("77@lid", "Anna");
        let names: Vec<String> = s.people("").into_iter().map(|d| d.name).collect();
        assert_eq!(names, ["Anna", "Zoe"]);
        assert_eq!(s.people("zo").len(), 1);
        // la chat non esiste ancora, ma l'id si apre e non sporca la lista
        let d = s.person("393@s.whatsapp.net");
        assert_eq!(s.jid_of(d.peer_id), Some("393@s.whatsapp.net"));
        assert!(s.dialogs().is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn lid_e_numero_diventano_una_chat_sola() {
        let (dir, mut s) = tmp_store("lid");
        let (pn, lid) = ("393331234567@s.whatsapp.net", "123456789@lid");
        s.insert(pn, false, vec![msg("a", 10, "vecchio")]).unwrap();
        s.insert(lid, false, vec![msg("b", 20, "nuovo"), msg("a", 10, "vecchio")]).unwrap();
        s.chat_mut(lid).unwrap().unread = 2;
        assert_eq!(s.dialogs().len(), 2);

        assert!(s.link(lid, pn));
        assert!(!s.link(pn, lid), "già noto");
        assert_eq!(s.dialogs().len(), 1);
        assert_eq!(s.canon(lid), pn);
        assert_eq!(s.jid_of(chat_id_of(lid)), Some(pn));
        let texts: Vec<_> = s.last(pn, 10).into_iter().map(|m| m.text).collect();
        assert_eq!(texts, ["vecchio", "nuovo"]);
        assert_eq!(s.chat(pn).unwrap().unread, 2);

        // il nome della rubrica vale anche col JID anonimo, e vince su
        // quello mascherato della chat
        assert_eq!(s.display_name(pn), "+393331234567");
        s.chat_mut(pn).unwrap().name = "+39 •••••••• 67".into();
        assert_eq!(s.display_name(pn), "+393331234567");
        assert!(s.set_contact(lid, "Mauro"));
        assert_eq!(s.display_name(pn), "Mauro");
        assert_eq!(s.display_name(lid), "Mauro");

        // il legame resta dopo la riapertura
        s.save_meta().unwrap();
        let s = Store::open(&dir).unwrap();
        assert_eq!(s.canon(lid), pn);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn insert_assegna_id_salta_i_doppi_e_rilegge_dal_disco() {
        let (dir, mut s) = tmp_store("ins");
        let jid = "393331234567@s.whatsapp.net";
        let got = s.insert(jid, false, vec![msg("A", 10, "ciao"), msg("B", 20, "come va")]).unwrap();
        assert_eq!(got.iter().map(|m| m.id).collect::<Vec<_>>(), [1, 2]);
        // lo stesso messaggio due volte (history sync e live) entra una volta
        assert!(s.insert(jid, false, vec![msg("B", 20, "come va")]).unwrap().is_empty());
        // uno più vecchio arrivato dopo: id nuovo, ma in ordine di data
        s.insert(jid, false, vec![msg("C", 5, "primo")]).unwrap();
        s.save_meta().unwrap();
        let mut s = Store::open(&dir).unwrap();
        let texts: Vec<String> = s.last(jid, 10).into_iter().map(|m| m.text).collect();
        assert_eq!(texts, ["primo", "ciao", "come va"]);
        assert_eq!(s.chat(jid).unwrap().last.as_ref().unwrap().1, "come va");
        assert_eq!(s.before(jid, 1, 10).len(), 1);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn update_cambia_il_messaggio_e_l_anteprima() {
        let (dir, mut s) = tmp_store("upd");
        let jid = "g1@g.us";
        s.insert(jid, true, vec![msg("A", 10, "ciao")]).unwrap();
        let m = s.update(jid, "A", |m| { m.text = "ciao a tutti".into(); m.edited = true; }).unwrap().unwrap();
        assert!(m.edited);
        assert_eq!(s.chat(jid).unwrap().last.as_ref().unwrap().1, "ciao a tutti");
        s.update(jid, "A", |m| m.deleted = true).unwrap();
        assert_eq!(s.dialogs()[0].last.as_ref().unwrap().text, "messaggio eliminato");
        assert!(s.update(jid, "nessuno", |_| {}).unwrap().is_none());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn dialogs_fissate_poi_recenti_e_nomi() {
        let (dir, mut s) = tmp_store("dlg");
        s.insert("1@s.whatsapp.net", false, vec![msg("A", 10, "a")]).unwrap();
        s.insert("2@s.whatsapp.net", false, vec![msg("B", 30, "b")]).unwrap();
        s.insert("3@s.whatsapp.net", false, vec![msg("C", 20, "c")]).unwrap();
        s.chat_mut("1@s.whatsapp.net").unwrap().pinned = true;
        s.set_name("3@s.whatsapp.net", "Anna");
        let names: Vec<String> = s.dialogs().into_iter().map(|d| d.name).collect();
        assert_eq!(names, ["+1", "+2", "Anna"]);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn pin_su_lid_sopravvive_al_link_e_salvataggio() {
        let (dir, mut s) = tmp_store("pinlid");
        let pn = "393331234567@s.whatsapp.net";
        let lid = "999888777@lid";
        s.insert(pn, false, vec![msg("A", 10, "ciao")]).unwrap();
        // PinUpdate arrivato col JID anonimo prima che si conosca il legame
        s.ensure_chat(lid, false);
        s.chat_mut(lid).unwrap().pinned = true;
        assert!(s.link(lid, pn));
        assert!(s.chat(pn).unwrap().pinned);
        assert!(s.dialogs().iter().find(|d| d.peer_id == chat_id_of(pn)).unwrap().pinned);
        s.state_sync_ver = 2;
        s.save_meta().unwrap();
        let reloaded = Store::open(&dir).unwrap();
        assert!(reloaded.chat(pn).unwrap().pinned);
        assert_eq!(reloaded.state_sync_ver, 2);
        std::fs::remove_dir_all(&dir).ok();
    }
}
