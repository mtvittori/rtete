//! I tipi neutri che l'interfaccia e lo stato (`App`) usano, uguali per
//! ogni backend (Telegram, WhatsApp): nessun tipo di grammers qui dentro.
//! Ogni backend traduce i suoi oggetti in questi e li riceve indietro
//! nelle `Request` (vedi `send.rs`).

use std::any::Any;
use std::sync::Arc;

use crate::i18n::tr;

/// Id di un messaggio dentro una chat (su WhatsApp il backend mappa gli
/// id testuali su questi numeri).
pub type MsgId = i32;

/// L'identità di una chat. Per Telegram è l'id «Bot API» (tipo di peer
/// impacchettato nel numero); gli altri backend scelgono numeri stabili
/// fuori dagli intervalli di Telegram. È anche la chiave persistita (chat a
/// traduzione automatica), quindi non deve cambiare fra un avvio e l'altro.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ChatId(pub i64);

/// Gli stati di WhatsApp: la chat `status@broadcast`, che la GUI mostra a
/// parte e non nella lista (l'id è quello del backend per quel JID).
pub const WA_STATUS: ChatId = ChatId(8_512_980_454_828);

impl ChatId {
    /// Gli id dei messaggi valgono solo dentro questa chat (canali e
    /// supergruppi Telegram): una cancellazione senza chat non la tocca.
    pub fn own_msg_ids(self) -> bool {
        (-1997852516352..=-1000000000001).contains(&self.0)
            || (-4000000000000..=-2002147483649).contains(&self.0)
    }
}

/// Riferimento a una chat da passare al backend: identità più il permesso
/// del server (`access_hash` su Telegram, 0 dove non serve).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ChatRef {
    pub id: ChatId,
    pub auth: i64,
}

/// Un media del backend (foto, documento, sticker…) visto da fuori: la
/// chiave della cache, l'estensione dell'originale e l'oggetto del backend,
/// che solo lui sa scaricare o reinviare.
#[derive(Clone)]
pub struct MediaRef(Arc<MediaInner>);

struct MediaInner {
    key: String,
    ext: &'static str,
    emoji: String,
    /// larghezza e altezza dichiarate nel messaggio
    dims: Option<(u32, u32)>,
    inner: Box<dyn Any + Send + Sync>,
}

impl MediaRef {
    /// `key`: nome stabile per la cache; `ext`: estensione dell'originale
    /// ("jpg", "png", "webp", "gif" o "bin"); `emoji`: quella dello sticker.
    pub fn new<T: Any + Send + Sync>(key: String, ext: &'static str, emoji: String, inner: T) -> Self {
        Self::with_dims(key, ext, emoji, None, inner)
    }

    /// Come `new`, con le misure dell'immagine o del video: la bolla prende
    /// la forma giusta prima ancora che arrivi l'anteprima.
    pub fn with_dims<T: Any + Send + Sync>(
        key: String,
        ext: &'static str,
        emoji: String,
        dims: Option<(u32, u32)>,
        inner: T,
    ) -> Self {
        let dims = dims.filter(|(w, h)| *w > 0 && *h > 0);
        Self(Arc::new(MediaInner { key, ext, emoji, dims, inner: Box::new(inner) }))
    }

    /// Larghezza e altezza, se il messaggio le dice.
    pub fn dims(&self) -> Option<(u32, u32)> {
        self.0.dims
    }

    pub fn key(&self) -> &str {
        &self.0.key
    }

    pub fn ext(&self) -> &'static str {
        self.0.ext
    }

    /// L'emoji dello sticker (vuota per gli altri media).
    pub fn emoji(&self) -> &str {
        &self.0.emoji
    }

    /// L'oggetto del backend, se è di quel tipo.
    pub fn get<T: Any>(&self) -> Option<&T> {
        self.0.inner.downcast_ref()
    }
}

impl std::fmt::Debug for MediaRef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "MediaRef({})", self.0.key)
    }
}

/// One conversation row in the sidebar.
#[derive(Clone)]
pub struct DialogInfo {
    pub name: String,
    pub peer_ref: ChatRef,
    pub peer_id: ChatId,
    pub is_group: bool,
    pub unread: usize,
    /// chat fissata in alto (preferiti): resta sopra le altre.
    pub pinned: bool,
    /// ultimo messaggio, per l'anteprima nella lista chat.
    pub last: Option<LastMsg>,
    /// i miei messaggi fino a questo id sono stati letti (spunte doppie).
    pub read_out: i32,
    /// canale (solo gli amministratori scrivono), non gruppo.
    /// persona nella mia rubrica (Telegram; per le cartelle)
    pub contact: bool,
    /// un bot (Telegram; per le cartelle)
    pub bot: bool,
    /// la chat ha una sua scelta sulle notifiche (Telegram): i predefiniti
    /// per tipo non valgono
    pub mute_set: bool,
    pub broadcast: bool,
    /// silenziata: niente notifiche.
    pub muted: bool,
    /// archiviata (cartella 1 di Telegram)
    pub archived: bool,
    /// segnata a mano come «da leggere»
    pub unread_mark: bool,
    /// foto profilo o della chat (id per la cache e il download).
    pub photo_id: Option<i64>,
    /// ultimo accesso (solo chat private).
    pub seen: Seen,
}

/// Lo stato di un utente come lo mostra Telegram.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub enum Seen {
    #[default]
    Unknown,
    /// online fino a (secondi Unix)
    Online(i64),
    /// ultimo accesso (secondi Unix)
    Offline(i64),
    Recently,
    LastWeek,
    LastMonth,
}

impl Seen {
    /// online adesso (l'«online» scade da solo dopo `expires`)
    pub fn online(&self, now: i64) -> bool {
        matches!(self, Seen::Online(until) if *until > now)
    }
}

/// L'anteprima dell'ultimo messaggio di una chat.
#[derive(Clone)]
pub struct LastMsg {
    pub id: i32,
    pub text: String,
    pub outgoing: bool,
    /// secondi Unix (0 = ignoto)
    pub date: i64,
}

impl LastMsg {
    pub fn from_row(r: &HistoryRow) -> Self {
        Self {
            id: r.id,
            text: r.kind.summary(),
            outgoing: r.outgoing,
            date: r.date,
        }
    }
}

/// La foto profilo di chi ha scritto un messaggio in un gruppo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Face {
    pub peer: ChatRef,
    pub photo_id: i64,
}

/// One message rendered in the history pane.
pub struct HistoryRow {
    pub id: i32,
    pub outgoing: bool,
    /// nome del mittente (vuoto per i messaggi propri: si usa quello dell'utente).
    pub from: String,
    /// nei gruppi, la foto di chi scrive (se ne ha una)
    pub face: Option<Face>,
    pub kind: RowKind,
    /// reazioni visibili: emoji standard (quelle custom si scartano).
    pub reactions: Vec<ReactionItem>,
    /// istante di invio, secondi Unix (0 = ignoto: messaggi locali).
    pub date: i64,
    /// id del messaggio a cui questo risponde.
    pub reply_to: Option<i32>,
    /// citazione parziale scelta da chi risponde (`quote_text`): se c'è, la
    /// riga di citazione mostra questa invece dell'inizio del messaggio.
    pub reply_quote: Option<String>,
    /// origine di un inoltro: nome dell'autore originale, vuoto se nascosto.
    pub fwd: Option<String>,
    pub edited: bool,
    /// commenti di un post di canale (gruppo di discussione collegato).
    pub comments: Option<i32>,
}

/// I commenti di un post di canale: vivono nel gruppo di discussione,
/// come risposte alla copia del post (`root`).
pub struct Comments {
    pub group: ChatRef,
    pub root: i32,
    pub rows: Vec<HistoryRow>,
}

/// conteggio di una reazione standard sulla riga.
#[derive(Clone, Debug)]
pub struct ReactionItem {
    pub emoticon: String,
    pub count: i32,
    /// seleziona questa reazione al momento.
    pub mine: bool,
}

/// Le reazioni veloci di Telegram (tasti 1..8): solo fra quelle ammesse.
const QUICK_TG: [&str; 8] = ["👍", "❤", "🔥", "🤣", "🎉", "😱", "🙏", "👎"];
/// Quelle di WhatsApp, che accetta qualunque emoji.
const QUICK_WA: [&str; 8] = ["👍", "❤️", "😂", "😮", "😢", "🙏", "🔥", "🎉"];

/// Tutte le reazioni standard di Telegram, scritte come le vuole il server
/// (senza selettore U+FE0F): le altre emoji le rifiuta. L'elenco è quello di
/// `ReactionTypeEmoji` in core.telegram.org/bots/api.
pub const TG_REACTIONS: &[&str] = &[
    "❤", "👍", "👎", "🔥", "🥰", "👏", "😁", "🤔", "🤯", "😱", "🤬", "😢",
    "🎉", "🤩", "🤮", "💩", "🙏", "👌", "🕊", "🤡", "🥱", "🥴", "😍", "🐳",
    "❤‍🔥", "🌚", "🌭", "💯", "🤣", "⚡", "🍌", "🏆", "💔", "🤨", "😐", "🍓",
    "🍾", "💋", "🖕", "😈", "😴", "😭", "🤓", "👻", "👨‍💻", "👀", "🎃", "🙈",
    "😇", "😨", "🤝", "✍", "🤗", "🫡", "🎅", "🎄", "☃", "💅", "🤪", "🗿",
    "🆒", "💘", "🙉", "🦄", "😘", "💊", "🙊", "😎", "👾", "🤷‍♂", "🤷", "🤷‍♀",
    "😡",
];

/// La chat è di WhatsApp? I suoi id stanno sopra quelli di Telegram
/// (vedi `chat_id_of` nel backend).
pub fn is_wa(chat: ChatId) -> bool {
    chat.0 >= 1 << 41
}

/// Le otto reazioni veloci della chat.
pub fn quick_reactions(chat: Option<ChatId>) -> &'static [&'static str; 8] {
    if chat.is_some_and(is_wa) { &QUICK_WA } else { &QUICK_TG }
}

/// La stessa emoji, con o senza selettore di variante («❤» e «❤️»).
pub fn same_emoji(a: &str, b: &str) -> bool {
    let bare = |c: &char| *c != '\u{fe0f}';
    a.chars().filter(bare).eq(b.chars().filter(bare))
}

pub enum RowKind {
    Text(String),
    Sticker {
        media: MediaRef,
        emoji: String,
        animated: bool,
    },
    /// foto Telegram, allegato immagine o gif: renderizzabili in kitty.
    Photo {
        media: MediaRef,
        caption: String,
        gif: bool,
    },
    /// documento scaricabile (Invio = salva in ~/Downloads).
    Doc {
        media: MediaRef,
        name: String,
        size: Option<usize>,
        caption: String,
    },
    /// audio riproducibile (messaggio vocale o brano): Ctrl-P lo riproduce.
    Audio {
        media: MediaRef,
        /// nome per i music/documenti; vuoto per i vocali.
        name: String,
        seconds: u32,
        caption: String,
        /// true: vocale (ogg opus senza nome).
        voice: bool,
        /// l'onda del vocale, da 0 a `WAVE_MAX` (vuota se chi l'ha mandato
        /// non l'ha messa)
        wave: Vec<u8>,
    },
    /// video (anche tondo): miniatura in GUI, `note` è l'etichetta per la TUI.
    Video {
        media: MediaRef,
        seconds: u32,
        caption: String,
        round: bool,
        note: String,
        /// GIF di Telegram: un mp4 muto e in loop, in GUI parte da solo
        gif: bool,
    },
    /// etichetta informativa: vocale, contatti, sondaggi…
    Note(String),
    Service(String),
}

impl RowKind {
    /// Una riga sola che descrive il messaggio: anteprime e citazioni.
    pub fn summary(&self) -> String {
        match self {
            RowKind::Text(t) => t.lines().next().unwrap_or("").to_string(),
            RowKind::Sticker { emoji, .. } => format!("{emoji} sticker"),
            RowKind::Photo { caption, gif, .. } => {
                let what = if *gif { "GIF" } else { tr("🖼 foto") };
                if caption.is_empty() {
                    what.into()
                } else {
                    format!("{what} {}", self::caption(caption))
                }
            }
            RowKind::Doc { name, .. } => format!("📄 {name}"),
            RowKind::Audio { voice: true, .. } => tr("🎤 messaggio vocale").into(),
            RowKind::Audio { name, .. } => format!("🎵 {name}"),
            RowKind::Video { round: true, .. } => tr("📹 videomessaggio").into(),
            RowKind::Video { gif: true, .. } => "GIF".into(),
            RowKind::Video { caption, .. } if !caption.is_empty() => {
                format!("🎥 {}", self::caption(caption))
            }
            RowKind::Video { .. } => "🎥 video".into(),
            RowKind::Note(s) | RowKind::Service(s) => s.clone(),
        }
    }
}

/// Caption ripulita: righe collassate, tagliata a lunghezza ragionevole.
pub fn caption(text: &str) -> String {
    let one_line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    const MAX: usize = 48;
    let mut cut = String::new();
    for ch in one_line.chars() {
        if cut.chars().count() >= MAX {
            cut.push('…');
            break;
        }
        cut.push(ch);
    }
    cut
}

/// Dimensioni umane: 342 kB, 1,2 MB…
pub fn fmt_size(mut bytes: f64) -> String {
    const UNITS: [&str; 5] = ["B", "kB", "MB", "GB", "TB"];
    let mut unit = 0;
    while bytes >= 1024.0 && unit + 1 < UNITS.len() {
        bytes /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        // "1,2 MB" col separatore decimale della lingua: format! usa
        // sempre il punto, quindi arrotondo alla prima decimale a mano
        let round10 = (bytes * 10.0).round();
        let whole = (round10 / 10.0).trunc() as u64;
        let frac = round10 as i64 % 10;
        format!("{whole}{}{frac} {}", crate::i18n::decimal_sep(), UNITS[unit])
    }
}

/// durata in "m:ss" (o "h:mm:ss")
pub fn fmt_secs(seconds: u32) -> String {
    let h = seconds / 3600;
    let m = (seconds % 3600) / 60;
    let s = seconds % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// PNG e JPEG partono come foto (compresse dal servizio), il resto come file.
pub fn is_photo_file(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "png" | "jpg" | "jpeg"))
}

/// Il livello massimo dell'onda di un vocale (5 bit, come su Telegram).
pub const WAVE_MAX: u8 = 31;

/// L'onda ridotta (o stirata) a `n` livelli: il più alto di ogni tratto.
pub fn wave_resample(wave: &[u8], n: usize) -> Vec<u8> {
    if wave.is_empty() {
        return Vec::new();
    }
    let at = |i: usize| i * wave.len() / n;
    (0..n)
        .map(|i| wave[at(i)..at(i + 1).max(at(i) + 1)].iter().copied().max().unwrap_or(0))
        .collect()
}

/// L'onda di Telegram: livelli da 5 bit uno in fila all'altro.
pub fn wave_unpack(bytes: &[u8]) -> Vec<u8> {
    (0..bytes.len() * 8 / 5)
        .map(|i| {
            let (byte, shift) = (i * 5 / 8, i * 5 % 8);
            let next = bytes.get(byte + 1).copied().unwrap_or(0);
            ((u16::from_le_bytes([bytes[byte], next]) >> shift) as u8) & WAVE_MAX
        })
        .collect()
}

/// L'inverso di `wave_unpack`.
pub fn wave_pack(wave: &[u8]) -> Vec<u8> {
    let mut out = vec![0u8; (wave.len() * 5).div_ceil(8)];
    for (i, v) in wave.iter().enumerate() {
        let (byte, shift) = (i * 5 / 8, i * 5 % 8);
        let [lo, hi] = (u16::from((*v).min(WAVE_MAX)) << shift).to_le_bytes();
        out[byte] |= lo;
        if hi != 0 {
            out[byte + 1] |= hi;
        }
    }
    out
}

/// Le cifre di un numero di telefono internazionale («+39 333…»), se lo è.
pub fn phone_digits(s: &str) -> Option<String> {
    let rest = s.trim().strip_prefix('+')?;
    let digits: String = rest.chars().filter(char::is_ascii_digit).collect();
    let clean = rest.chars().all(|c| c.is_ascii_digit() || " -().".contains(c));
    (clean && (7..=15).contains(&digits.len())).then_some(digits)
}

/// Confronto fra chat (uguaglianza degli id).
pub fn same_peer(a: ChatId, b: ChatId) -> bool {
    a == b
}

/// One installed sticker set.
pub struct StickerSetInfo {
    pub set_id: i64,
    pub title: String,
    pub short_name: String,
}

/// Id finti per i «set» speciali: preferiti e usati di recente.
pub const FAVED_SET: i64 = -1;
pub const RECENT_SET: i64 = -2;

/// La scheda di una chat: descrizione, contatti, membri, blocco.
#[derive(Clone, Debug, Default)]
pub struct PeerInfo {
    /// bio dell'utente o descrizione del gruppo/canale
    pub about: String,
    pub username: Option<String>,
    pub phone: Option<String>,
    /// membri (gruppi e canali)
    pub members: Option<i32>,
    /// l'utente è bloccato da me (solo chat private)
    pub blocked: bool,
    pub bot: bool,
    /// la chat con me stesso (Messaggi salvati)
    pub me: bool,
    /// messaggi effimeri: secondi dopo cui si cancellano (0 = spenti)
    pub ttl: i32,
}

/// Un membro di un gruppo.
pub struct Member {
    /// la chat privata con lui (può non essere ancora fra i dialoghi)
    pub dialog: DialogInfo,
    pub role: Role,
    pub me: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Role {
    Owner,
    Admin,
    Member,
}

/// I membri di un gruppo: i primi dell'elenco, quanti sono e quanti online.
#[derive(Default)]
pub struct Members {
    pub list: Vec<Member>,
    pub total: usize,
    pub online: Option<i32>,
}

impl Members {
    /// Prima chi è online, poi chi amministra, poi per nome.
    pub fn sort(&mut self, now: i64) {
        self.list.sort_by_cached_key(|m| (!m.dialog.seen.online(now), m.role, m.dialog.name.to_lowercase()));
    }
}

/// Le schede dei contenuti condivisi di una chat.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum SharedTab {
    Media,
    Files,
    Links,
    Audio,
    Voice,
    /// i messaggi fissati: non è una scheda, serve alla barra sopra la chat
    Pinned,
}

impl SharedTab {
    pub const ALL: [SharedTab; 5] =
        [SharedTab::Media, SharedTab::Files, SharedTab::Links, SharedTab::Audio, SharedTab::Voice];

    pub fn label(self) -> &'static str {
        match self {
            SharedTab::Media => "Media",
            SharedTab::Files => tr("File"),
            SharedTab::Links => "Link",
            SharedTab::Audio => tr("Musica"),
            SharedTab::Voice => tr("Vocali"),
            SharedTab::Pinned => tr("Fissati"),
        }
    }
}

/// Un elemento dei contenuti condivisi: la riga e, per i link, gli URL.
pub struct SharedItem {
    pub row: HistoryRow,
    pub links: Vec<String>,
}

/// Il mio profilo, per le impostazioni.
#[derive(Clone, Debug, Default)]
pub struct MyProfile {
    pub first: String,
    pub last: String,
    pub username: String,
    pub phone: String,
    pub about: String,
    /// foto profilo piccola già in cache
    pub photo: Option<std::path::PathBuf>,
}

/// Una sessione attiva dell'account (un dispositivo collegato).
#[derive(Clone, Debug)]
pub struct Session {
    pub hash: i64,
    pub current: bool,
    pub device: String,
    pub app: String,
    pub place: String,
    pub ip: String,
    /// ultima attività, secondi Unix
    pub active: i64,
}

/// Un colpo da ricerca: id, data, autore e testo potentemente tagsliato.
pub struct SearchHit {
    pub id: i32,
    /// secondi Unix
    pub ts: i64,
    pub outgoing: bool,
    pub from: String,
    pub date: String,
    pub snippet: String,
}

/// Esito della risoluzione di un link.
pub enum LinkHit {
    /// chat da aprire (dialogo nuovo se non era fra i tuoi)
    Chat { dialog: DialogInfo, post: Option<i32> },
    /// invito a una chat di cui sei già membro
    Already(ChatId),
    /// invito da accettare: titolo e membri per la conferma
    Invite { hash: String, title: String, members: i32 },
    /// invito accettato: la chat (se l'update la nomina)
    Joined(Option<ChatId>),
}

/// Quello che succede sul server mentre l'app è aperta, tradotto dal
/// backend: messaggi nuovi, modifiche, letture, «sta scrivendo»…
// i payload viaggiano interi, una volta per evento (come in send.rs)
#[allow(clippy::large_enum_variant)]
/// Un'azione rapida su una chat (menu della lista, scheda della chat).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ChatAction {
    Archive(bool),
    Pin(bool),
    Mute(bool),
    /// segna come da leggere (true) o toglie il segno
    MarkUnread(bool),
    /// messaggi effimeri: secondi (0 = spenti)
    Ttl(i32),
}

pub enum Live {
    /// messaggio nuovo (anche mio, da un altro dispositivo); `dialog` è la
    /// voce di lista pronta se il backend l'ha già (chat mai vista)
    NewMessage {
        chat: ChatId,
        row: HistoryRow,
        dialog: Option<DialogInfo>,
    },
    Edited { chat: ChatId, row: HistoryRow },
    /// messaggi cancellati; senza chat valgono per tutte quelle con id
    /// condivisi (vedi `ChatId::own_msg_ids`)
    Deleted { chat: Option<ChatId>, ids: Vec<i32> },
    Reactions { chat: ChatId, msg: i32, items: Vec<ReactionItem> },
    /// letta altrove (telefono, web): restano `still` non letti
    ReadInbox { chat: ChatId, still: i32 },
    /// l'altro ha letto i miei messaggi fino a `max_id` (spunte doppie)
    ReadOutbox { chat: ChatId, max_id: i32 },
    Blocked { chat: ChatId, blocked: bool },
    /// archiviata, fissata, silenziata, «da leggere» o timer cambiati altrove
    ChatChanged { chat: ChatId, action: ChatAction },
    Seen { chat: ChatId, seen: Seen },
    /// «sta scrivendo»: `who` nei gruppi, `what` = None se ha smesso
    Typing {
        chat: ChatId,
        who: Option<ChatId>,
        what: Option<&'static str>,
    },
}

/// Le impostazioni di privacy dell'account WhatsApp.
#[derive(Clone, Debug, Default)]
pub struct WaPrivacy {
    /// (categoria, valore) coi nomi del protocollo: «last», «contacts»…
    pub values: Vec<(String, String)>,
    /// i contatti bloccati
    pub blocked: Vec<BlockedPeer>,
    /// timer predefinito dei messaggi effimeri (secondi, 0 spento), se noto:
    /// il server lo fa impostare ma non leggere
    pub default_timer: Option<u32>,
}

impl WaPrivacy {
    pub fn value(&self, category: &str) -> Option<&str> {
        self.values.iter().find(|(c, _)| c == category).map(|(_, v)| v.as_str())
    }
}

#[derive(Clone, Debug)]
pub struct BlockedPeer {
    pub peer: ChatId,
    pub peer_ref: ChatRef,
    pub name: String,
}

/// Le impostazioni dell'account Telegram, lette tutte insieme.
#[derive(Clone, Debug, Default)]
pub struct TgSettings {
    /// (voce, base «all»/«contacts»/«none», ci sono eccezioni)
    pub privacy: Vec<(String, String, bool)>,
    pub blocked: Vec<BlockedPeer>,
    /// chat nuove da chi non è in rubrica: in archivio e silenziate
    pub archive_new: bool,
    /// le chat archiviate silenziate restano in archivio quando scrivono
    pub keep_archived: bool,
    /// non mostrare quando leggo (e non vedere quando leggono gli altri)
    pub hide_read: bool,
    pub two_fa: bool,
    pub two_fa_hint: String,
    pub recovery_email: bool,
    pub login_email: String,
    /// siti in cui ho fatto login con Telegram
    pub web: Vec<WebSession>,
    /// mesi (in giorni) di inattività prima che l'account si cancelli
    pub account_ttl_days: i32,
    /// giorni senza uso prima che una sessione si chiuda
    pub session_ttl_days: i32,
    /// timer predefinito delle chat nuove (secondi, 0 spento)
    pub default_ttl: i32,
    /// contenuti sensibili; `None` se l'account non può cambiarlo
    pub sensitive: Option<bool>,
}

impl TgSettings {
    pub fn privacy(&self, key: &str) -> Option<(&str, bool)> {
        self.privacy.iter().find(|p| p.0 == key).map(|p| (p.1.as_str(), p.2))
    }
}

/// Un sito in cui ho fatto login con Telegram.
#[derive(Clone, Debug)]
pub struct WebSession {
    pub hash: i64,
    pub domain: String,
    pub browser: String,
    pub platform: String,
    pub ip: String,
    pub region: String,
    pub active: i64,
}

/// Un cambio a un'impostazione Telegram (anche la risposta: torna uguale
/// se riuscito, per aggiornare la pagina senza rileggere tutto).
#[derive(Clone, Debug)]
pub enum TgSet {
    Privacy(String, String),
    /// "archive_new", "keep_archived", "hide_read"
    Global(String, bool),
    AccountTtl(i32),
    SessionTtl(i32),
    DefaultTtl(i32),
    Sensitive(bool),
    ResetWeb(i64),
    /// notifiche predefinite per tipo (0 private, 1 gruppi, 2 canali)
    Notify(u8, TypeNotify),
}

/// Le notifiche predefinite di Telegram per un tipo di chat.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TypeNotify {
    pub muted: bool,
    pub previews: bool,
}

impl Default for TypeNotify {
    fn default() -> Self {
        Self { muted: false, previews: true }
    }
}

/// Le notifiche predefinite di Telegram (salvate nell'account): chat
/// private, gruppi, canali.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NotifyDefaults {
    pub users: TypeNotify,
    pub groups: TypeNotify,
    pub channels: TypeNotify,
}

impl NotifyDefaults {
    /// 0 chat private, 1 gruppi, 2 canali
    pub fn kind(&self, k: u8) -> TypeNotify {
        match k {
            0 => self.users,
            1 => self.groups,
            _ => self.channels,
        }
    }
    pub fn set(&mut self, k: u8, t: TypeNotify) {
        match k {
            0 => self.users = t,
            1 => self.groups = t,
            _ => self.channels = t,
        }
    }
    /// quello che vale per una chat
    pub fn for_dialog(&self, d: &DialogInfo) -> TypeNotify {
        self.kind(if d.broadcast { 2 } else if d.is_group { 1 } else { 0 })
    }
}

/// Una cartella delle chat di Telegram, usata come filtro della lista.
#[derive(Clone, Debug, Default)]
pub struct Folder {
    pub id: i32,
    pub title: String,
    pub include: Vec<ChatId>,
    pub exclude: Vec<ChatId>,
    pub pinned: Vec<ChatId>,
    pub contacts: bool,
    pub non_contacts: bool,
    pub groups: bool,
    pub broadcasts: bool,
    pub bots: bool,
    pub exclude_muted: bool,
    pub exclude_read: bool,
    pub exclude_archived: bool,
}

impl Folder {
    /// La chat sta nella cartella? Le chat scelte a mano ci stanno sempre,
    /// quelle escluse mai; le altre se la categoria c'è e i filtri le lasciano.
    pub fn contains(&self, d: &DialogInfo) -> bool {
        let has = |v: &[ChatId]| v.iter().any(|&x| same_peer(x, d.peer_id));
        if has(&self.exclude) {
            return false;
        }
        if has(&self.include) || has(&self.pinned) {
            return true;
        }
        if (self.exclude_muted && d.muted)
            || (self.exclude_read && d.unread == 0 && !d.unread_mark)
            || (self.exclude_archived && d.archived)
        {
            return false;
        }
        if d.broadcast {
            self.broadcasts
        } else if d.is_group {
            self.groups
        } else if d.bot {
            self.bots
        } else if d.contact {
            self.contacts
        } else {
            self.non_contacts
        }
    }
}

/// Fase di una chiamata vocale (e in futuro video).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CallPhase {
    /// chiamata in arrivo: squilla, in attesa di Rispondi o Rifiuta
    Incoming,
    /// chiamata in uscita: invito inviato
    Outgoing,
    /// l'altro dispositivo sta squillando
    Ringing,
    /// chiamata in corso: audio attivo
    Active,
    /// chiamata conclusa (mostrata brevemente con il motivo)
    Ended(String),
}

/// Stato corrente di una chiamata nell'app.
#[derive(Clone, Debug)]
pub struct CallInfo {
    /// identificativo della chiamata lato backend
    pub id: String,
    pub peer: ChatId,
    pub peer_ref: ChatRef,
    pub peer_name: String,
    /// chiamata in arrivo offerta come video
    pub video: bool,
    pub phase: CallPhase,
    /// istante di connessione (per il cronometro)
    pub connected_at: Option<std::time::Instant>,
    /// istante di chiusura (per togliere il banner dopo pochi secondi)
    pub ended_at: Option<std::time::Instant>,
    pub muted: bool,
    /// emoji di verifica della cifratura (Telegram): uguali sui due telefoni
    pub emojis: Option<String>,
    /// il video è acceso (webcam e immagine dell'altro)
    pub video_on: bool,
    /// l'altro ha chiesto di passare al video
    pub video_asked: bool,
}

impl CallInfo {
    pub fn is_live(&self) -> bool {
        !matches!(self.phase, CallPhase::Ended(_))
    }

    /// La chiamata sta usando il microfono (incompatibile con la registrazione di un vocale).
    pub fn uses_mic(&self) -> bool {
        matches!(self.phase, CallPhase::Outgoing | CallPhase::Ringing | CallPhase::Active)
    }

    pub fn elapsed_secs(&self) -> u64 {
        self.connected_at.map_or(0, |t| t.elapsed().as_secs())
    }
}

/// Eventi di chiamata mandati dal backend all'app.
#[derive(Clone, Debug)]
pub enum CallEvent {
    /// chiamata in arrivo (deve squillare)
    Incoming {
        id: String,
        peer: ChatId,
        peer_ref: ChatRef,
        peer_name: String,
        video: bool,
    },
    /// chiamata in uscita avviata
    Outgoing {
        id: String,
        peer: ChatId,
        peer_ref: ChatRef,
        peer_name: String,
    },
    /// l'altro dispositivo sta squillando
    Ringing { id: String },
    /// chiamata connessa: audio attivo
    Active { id: String },
    /// stato del microfono aggiornato
    Muted { id: String, muted: bool },
    /// emoji di verifica della chiave (Telegram)
    Emojis { id: String, text: String },
    /// il video si è acceso o spento
    Video { id: String, on: bool },
    /// l'altro chiede di passare al video
    VideoRequest { id: String },
    /// chiamata terminata (con motivo leggibile)
    Ended { id: String, reason: String },
    /// chiamata persa (non deve squillare; se squillava, si ferma)
    Missed {
        id: String,
        peer: ChatId,
        peer_name: String,
        was_ringing: bool,
    },
    /// gestita su un altro dispositivo (non deve squillare)
    EndedElsewhere {
        id: String,
        accepted: bool,
    },
    /// errore durante avvio o accettazione
    Error(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    // ---------- fmt_size / fmt_secs ----------
    #[test]
    fn size_unit() {
        assert_eq!(fmt_size(342.0), "342 B");
        assert_eq!(fmt_size(1024.0), "1,0 kB");
        assert_eq!(fmt_size(1024.0 * 1024.0 * 1.2), "1,2 MB");
        assert_eq!(fmt_size(1024.0 * 1024.0 * 1024.0 * 15.75), "15,8 GB");
        assert_eq!(fmt_size(0.0), "0 B");
    }

    #[test]
    fn secs_clock() {
        assert_eq!(fmt_secs(0), "0:00");
        assert_eq!(fmt_secs(91), "1:31");
        assert_eq!(fmt_secs(3800), "1:03:20");
    }

    // ---------- caption ----------
    #[test]
    fn caption_collapses_and_cuts() {
        assert_eq!(caption("  a   b\t c "), "a b c");
        let long = "x".repeat(200);
        let cut = caption(&long);
        assert!(cut.ends_with('…'));
        assert!(cut.chars().count() < 200);
    }

    #[test]
    fn own_msg_ids_solo_canali() {
        // utente, gruppo piccolo, canale (formato Bot API)
        assert!(!ChatId(777).own_msg_ids());
        assert!(!ChatId(-4242).own_msg_ids());
        assert!(ChatId(-1001234567890).own_msg_ids());
    }

    #[test]
    fn media_ref_porta_l_oggetto_del_backend() {
        let m = MediaRef::new("k".into(), "png", "🙂".into(), 42u32);
        assert_eq!(m.key(), "k");
        assert_eq!(m.ext(), "png");
        assert_eq!(m.emoji(), "🙂");
        assert_eq!(m.get::<u32>(), Some(&42));
        assert!(m.get::<String>().is_none());
    }
}
