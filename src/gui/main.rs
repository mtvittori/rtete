//! Rondine GUI — la stessa Rondine (backend, worker, cache delle anteprime,
//! stato `App`) con un'interfaccia iced al posto della TUI. L'accesso
//! (numero, codice) resta alla TUI: qui si riusa la sessione salvata.

mod anim;
mod font_view;
mod fonts;
mod icons;
mod imgcache;
mod marks;
mod net;
mod notify;
mod popover;
mod rec;
mod settings;
mod shortcode;
mod style;
mod ui;

use iced::widget::selector::{self, Target};
use iced::widget::{operation, scrollable};
use iced::{keyboard, Subscription, Task};

use rondine::app::App;
use rondine::clipboard;
use rondine::model::ChatId;
use rondine::send::{Request, SendJob, SendKind};
use rondine::sync::{handle_live, handle_response};
use rondine::{links, model, paths};
use rondine::{i18n, tr, trf, translate};

use crate::net::{Carrier, Env, Link, NetEvent, Pairing};
use crate::settings::{Settings, ThemeChoice};

pub const COMPOSE: &str = "compose";
pub const HISTORY: &str = "history";
pub const SEARCH: &str = "search";
pub const FWD_SEARCH: &str = "fwd-search";
pub const CHAT_SEARCH: &str = "chat-search";
pub const NEW_SEARCH: &str = "new-search";
pub const LOGIN_FIELD: &str = "login";
/// Passi per unità della scala (1/20): il fattore si arrotonda a questo multiplo
const SCALE_STEPS: f32 = 20.0;
/// quanto resta evidenziato il messaggio raggiunto dalla citazione
/// entro quanto due click sono un doppio click (la soglia di iced)
const DOUBLE_CLICK: std::time::Duration = std::time::Duration::from_millis(300);
const FLASH: std::time::Duration = std::time::Duration::from_millis(1500);

#[derive(Debug, Clone)]
pub enum Msg {
    Net(Carrier),
    Open(ChatId),
    /// torna all'ultima conversazione aperta (anche sull'altro servizio)
    PrevChat,
    Filter(String),
    Compose(String),
    Submit,
    Scrolled(scrollable::Viewport),
    Older,
    /// una GIF è entrata in vista: la decodifica (chiave, file sorgente)
    AnimShow(String, std::path::PathBuf),
    AnimHide(String),
    /// click su una GIF ferma (poche risorse): la avvia
    AnimPlay(String, std::path::PathBuf),
    AnimLoaded(String, Result<std::sync::Arc<anim::Anim>, String>),
    AnimTick(std::time::Instant),
    /// click su una citazione: porta al messaggio originale
    Jump(i32),
    /// bounds del messaggio e della cronologia, per centrare il salto
    Jumped(i32, Option<iced::widget::selector::Target>, Option<iced::widget::selector::Target>),
    /// click su un messaggio: la barra azioni si apre appena è chiaro che
    /// non è un doppio click (aprendosi sposta la cronologia)
    Select(i32),
    SelectNow(i32, u64),
    /// il mouse entra ed esce dalla riga di un messaggio
    HoverMsg(i32),
    LeaveMsg(i32),
    /// le reazioni che escono dal pulsantino accanto al messaggio
    StripOpen(i32),
    StripClose(i32),
    /// il «+»: tutte le reazioni possibili
    StripAll(i32),
    Reply(i32),
    Edit(i32),
    AskDelete(i32),
    ConfirmDelete,
    Cancel,
    React(i32, String),
    Copy(i32),
    Save(i32),
    Play(i32),
    Transcribe(i32),
    /// 📎: selettore dei file del portale
    Attach,
    Picked(Option<std::path::PathBuf>),
    /// file trascinato sulla finestra
    Dropped(std::path::PathBuf),
    /// Ctrl-V nel campo di scrittura (iced ha già incollato il testo)
    Pasted(String),
    /// Ctrl-V fuori dal campo di scrittura
    PasteKey,
    Stickers,
    /// la scheda delle emoji nel pannello sticker
    EmojiTab,
    /// aggiunge un'emoji al testo che si sta scrivendo
    Emoji(&'static str),
    /// Invio nel campo di scrittura: l'emoji proposta, o il messaggio
    Enter,
    /// una delle emoji proposte scrivendo `:nome`
    EmojiPick(usize),
    /// Esc nel campo di scrittura: chiude le emoji proposte
    EmojiClose,
    OpenSet(i64),
    SetsBack,
    SendSticker(usize),
    Link(String),
    Key(keyboard::Event),
    /// controllo periodico del tema Omarchy
    Tick,
    ToggleSettings,
    SetTheme(ThemeChoice),
    Scale(f32),
    LinksInApp(bool),
    TgHandler,
    Join,
    Gpu(bool),
    /// font scelto nelle impostazioni
    Font(fonts::FontPick),
    /// spessore del testo normale
    FontWeight(u16),
    /// grandezza del solo testo
    TextScale(f32),
    /// quanto si vede l'alone del servizio
    Halo(f32),
    /// l'elenco dei font installati è pronto (ridisegna)
    FontsLoaded,
    /// è passata un'ora: è il momento di riguardare le librerie?
    LibsDue,
    /// controlla ora se ci sono librerie nuove
    LibsCheck,
    /// l'esito del controllo; `true` se chiesto da me
    LibsChecked(Box<Result<rondine::updates::State, String>>, bool),
    LibsAuto(bool),
    Forward(i32),
    ForwardTo(ChatId),
    FwdFilter(String),
    /// un frame mentre un'animazione corre
    Frame(std::time::Instant),
    /// la finestra ha preso o perso il fuoco
    Focus(bool),
    /// apre la foto nel visore
    View(i32),
    Notify(bool),
    NotifyText(bool),
    /// apre o chiude la scheda della chat (info, media, link…)
    ToggleInfo,
    OpenComments(i32),
    CloseComments,
    CommentDraft(String),
    SendComment,
    InfoTab(model::SharedTab),
    /// chiede conferma per bloccare (true) o sbloccare l'utente
    AskBlock(bool),
    /// chiede conferma per eliminare la chat (o uscire dal gruppo)
    AskDeleteChat,
    /// «elimina anche per l'altro» nella conferma
    Revoke(bool),
    /// il pulsante di conferma del popup
    ConfirmYes,
    /// una pagina delle impostazioni
    Page(SettingsPage),
    PfFirst(String),
    PfLast(String),
    PfUser(String),
    PfAbout(String),
    PfSave,
    /// selettore della nuova foto profilo
    PfPhoto,
    PfPhotoPicked(Option<std::path::PathBuf>),
    AutoPhotos(bool),
    VideoThumbs(bool),
    Avatars(bool),
    PhotoSize(u16),
    CacheLimit(u32),
    /// sfoltisce subito la cache al tetto scelto
    PruneNow,
    AskClear(CacheKind),
    AskEndSession(Option<i64>),
    /// scarica l'anteprima di una foto (download automatico spento)
    LoadPreview(i32),
    /// lingua dell'interfaccia (None: quella del sistema)
    Lang(Option<i18n::Lang>),
    /// passa a Telegram o a WhatsApp
    SwitchEnv(Env),
    EnvRail(bool),
    /// la barra a sinistra col feed unico: solo un servizio, o tutte (None)
    RailEnv(Option<Env>),
    /// la mia foto nella barra: apre il profilo
    MyAccount,
    LowPower(bool),
    /// «Altro» nella scheda della chat
    InfoMore,
    /// Ctrl+K: il cursore nella ricerca
    FocusSearch,
    /// apre «Nuova chat» (sul servizio dato, se non è quello in vista)
    NewChat(Option<Env>),
    NewFilter(String),
    /// Invio in «Nuova chat»: cerca sul servizio
    FindPeople,
    /// apre la chat con una persona (rubrica, ricerca o membro di un gruppo)
    OpenPerson(ChatId),
    /// mostra o nasconde la ricerca nella chat aperta
    ChatSearch,
    ChatSearchText(String),
    ChatSearchGo,
    /// un risultato: porta al messaggio
    ChatSearchHit(i32),
    /// tutti i membri del gruppo, o solo i primi
    AllMembers,
    /// microfono: comincia, butta via, ferma e invia
    RecStart,
    RecCancel,
    RecSend,
    Recorded(Result<rec::Voice, String>),
    Unified(bool),
    EnvMark(crate::settings::EnvMark, bool),
    ShowOnline(bool),
    ShowTyping(bool),
    /// un messaggio per una chat dell'altro ambiente (feed unico)
    InEnv(Env, Box<Msg>),
    /// collega WhatsApp: col QR (false) o col numero di telefono (true)
    LinkWhatsApp(bool),
    /// il numero per l'abbinamento col codice
    WaPhone(String),
    /// riprova a collegare l'ambiente in vista
    Retry,
    /// i campi dell'accesso a Telegram e l'invio
    LoginA(String),
    LoginB(String),
    LoginSubmit,
    /// mostra o nasconde la traduzione di un messaggio
    Translate(i32),
    /// traduzione automatica della chat aperta
    AutoTranslate(bool),
    TrProvider(translate::Provider),
    TrDeeplKey(String),
    TrUrl(String),
    TrKey(String),
    TrModel(String),
    /// un servizio pronto (Groq, OpenRouter, Ollama)
    TrPreset(usize),
    /// lingua di destinazione (None: quella dell'interfaccia)
    TrTarget(Option<String>),
    /// traduce una frase di prova
    TrTest,
    /// filtro della lista chat (Tutte, Non lette…)
    ChatFilter(ChatFilter),
    /// mostra le chat archiviate (o torna alla lista)
    ShowArchived(bool),
    /// menu di una chat della lista (tasto destro); None lo chiude
    ChatMenu(Option<ChatId>),
    /// archivia, fissa, silenzia, segna da leggere, timer effimero
    ChatDo(ChatId, model::ChatAction),
    ToggleFavorite(ChatId),
    /// elimina la chat dal menu della lista (passa dalla conferma)
    MenuDelete(ChatId),
    /// stella sul messaggio
    Star(i32),
    /// la lista dei messaggi importanti
    ShowStarred(bool),
    /// apre la chat sul messaggio importante (chat Bot API, id)
    OpenStarred(i64, i32),
    Unstar(i64, i32),
    /// chiamate vocali: avvia, rispondi, rifiuta, chiudi, muto
    /// chiama la chat aperta (`true`: videochiamata)
    CallStart(bool),
    /// rispondi: servizio, chiamata, anche col video
    CallAccept(Env, String, bool),
    CallReject(Env, String),
    CallHangup(Env),
    CallMute(Env),
    CallVideo(Env, bool),
    /// privacy WhatsApp: (categoria, valore) coi nomi del protocollo
    SetPrivacy(&'static str, &'static str),
    /// timer predefinito dei messaggi effimeri (secondi)
    DefaultTimer(u32),
    /// sblocca un contatto dall'elenco dei bloccati
    Unblock(model::ChatRef, model::ChatId),
    /// quale mia foto mostrare in basso a sinistra
    MyPhoto(&'static str),
    /// cambia un'impostazione dell'account Telegram
    TgSet(model::TgSet),
    /// segui le notifiche predefinite di Telegram
    TgNotify(bool),
    /// le impostazioni di quale servizio (scheda in alto col feed unico)
    SettingsEnv(Env),
    Quit,
}

/// Le pagine delle impostazioni, come in Telegram.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SettingsPage {
    Main,
    Account,
    Appearance,
    Notifications,
    Media,
    Storage,
    Devices,
    Links,
    Translation,
    /// privacy, bloccati e timer predefinito
    Privacy,
    /// verifica in due passaggi, siti collegati, autodistruzione (Telegram)
    Security,
    /// versioni delle librerie dei servizi
    Libraries,
}

/// Le parti della cache che si possono svuotare.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CacheKind {
    /// foto, sticker e miniature
    Media,
    Avatars,
    Temp,
}

impl CacheKind {
    pub fn dir(self) -> std::path::PathBuf {
        match self {
            CacheKind::Media => paths::media_dir(),
            CacheKind::Avatars => paths::media_dir().join("avatars"),
            CacheKind::Temp => paths::tmp_dir(),
        }
    }
}

/// I filtri sopra la lista chat, come in WhatsApp.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ChatFilter {
    All,
    Unread,
    Favorites,
    Groups,
    Channels,
    /// una cartella di Telegram, per id
    Folder(i32),
}

/// L'azione in attesa di conferma nel popup.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Confirm {
    Block(bool),
    DeleteChat,
    /// chiude una sessione, o tutte le altre con `None`
    EndSession(Option<i64>),
    ClearCache(CacheKind),
}

pub enum Phase {
    /// passo dell'avvio (0..=2) e cosa sta succedendo
    Connecting(u8, String),
    Failed(String),
    Ready,
    /// WhatsApp non ancora collegato: la pagina che spiega e il pulsante
    Linking,
    /// accesso a Telegram: credenziali, numero, codice o password 2FA
    Login(net::Login),
    /// WhatsApp in abbinamento: il QR (o il codice) da usare col telefono
    Pairing { qr: Option<iced::widget::qr_code::Data>, code: Option<String> },
}

/// L'ambiente che non è in vista, con tutto il suo stato: le sue chat,
/// il collegamento alla rete e a che punto è.
pub struct Parked {
    pub app: App,
    link: Option<Link>,
    pub phase: Phase,
}

/// Uno stato dell'app nuovo, con le preferenze e le liste condivise.
fn new_app(settings: &Settings) -> App {
    App {
        media_prefs: settings.media_prefs(),
        translate: translate::Config::load(),
        starred: rondine::starred::load(),
        avatars_hold: true,
        ..App::default()
    }
}

pub struct Gui {
    pub app: App,
    pub phase: Phase,
    link: Option<Link>,
    /// l'ambiente in vista (Telegram o WhatsApp)
    pub env: Env,
    /// l'altro ambiente, fermo dietro le quinte (None senza WhatsApp)
    pub parked: Option<Parked>,
    /// sto aggiornando l'ambiente nascosto: niente scorrimenti né fuoco
    background: bool,
    /// da quando WhatsApp prova a collegarsi senza risposta (per l'avviso)
    pub wa_since: Option<std::time::Instant>,
    /// i campi dell'accesso (API ID e hash, oppure il dato chiesto)
    pub login_a: String,
    pub login_b: String,
    /// il numero per collegare WhatsApp col codice invece del QR
    pub wa_phone: String,
    pub filter: String,
    pub tz: jiff::tz::TimeZone,
    /// la vista è in fondo alla cronologia: i nuovi messaggi la seguono
    at_bottom: bool,
    /// «sta scrivendo» mandato: a chi e quando (si ripete ogni 4 s)
    typing_sent: Option<(model::ChatRef, std::time::Instant)>,
    /// l'ultimo tasto nel campo di scrittura
    last_key: std::time::Instant,
    pub settings: Settings,
    pub show_settings: bool,
    /// chi apre i link tg:// (letto quando si aprono le impostazioni)
    pub tg_handler: String,
    /// ultima modifica vista del colors.toml di Omarchy
    theme_stamp: Option<std::time::SystemTime>,
    /// link arrivati prima della connessione
    pending_links: Vec<String>,
    /// messaggio da inoltrare: (chat di partenza, id)
    pub forwarding: Option<(model::ChatRef, i32)>,
    pub fwd_filter: String,
    /// animazioni: pannello sticker, barra azioni del messaggio scelto
    pub panel: iced::Animation<bool>,
    /// il pannello mostra le emoji invece degli sticker
    pub emoji_tab: bool,
    pub bar: iced::Animation<bool>,
    /// cambio di servizio: la mia foto sfuma dalla vecchia (`swap_from`)
    pub swap: iced::Animation<bool>,
    pub swap_from: Option<std::path::PathBuf>,
    /// cambio di pagina nelle impostazioni
    pub page_anim: iced::Animation<bool>,
    /// videochiamata avviata in questo servizio: webcam alla connessione
    pub want_video: Option<Env>,
    /// l'istante del frame che si sta disegnando
    pub now: std::time::Instant,
    /// GIF decodificate, in vista e in corso; `anim_order` = più vecchia prima
    pub anims: std::collections::HashMap<String, std::sync::Arc<anim::Anim>>,
    pub anim_visible: std::collections::HashSet<String>,
    anim_busy: std::collections::HashSet<String>,
    anim_order: Vec<String>,
    /// istante zero del loop delle GIF
    pub anim_t0: std::time::Instant,
    /// messaggio citato da raggiungere: aspetta le pagine più vecchie
    jump: Option<i32>,
    /// messaggio appena raggiunto, evidenziato per un attimo
    pub flash: Option<(i32, std::time::Instant)>,
    /// messaggio sotto il mouse, e quello con le reazioni aperte
    pub hover_msg: Option<i32>,
    pub strip: Option<i32>,
    /// la barra delle reazioni è aperta per intero
    pub strip_all: bool,
    /// conta i click sui messaggi: un `SelectNow` vecchio non vale più
    click_seq: u64,
    pub epoch: std::time::Instant,
    /// emoji proposte scrivendo `:nome`
    pub emoji_pop: Option<shortcode::Popup>,
    /// finestra a fuoco: la chat aperta non notifica
    focused: bool,
    /// ultima rilettura al ritorno sulla finestra: chat aperta e lista.
    /// Ora di sistema: `Instant` non conta il tempo in sospensione.
    chat_read_at: Option<std::time::SystemTime>,
    list_read_at: Option<std::time::SystemTime>,
    /// foto aperta nel visore
    pub viewer: Option<std::path::PathBuf>,
    /// il compose prima dell'ultimo Ctrl-V nel campo: se gli appunti erano
    /// un'immagine o dei file, il testo incollato da iced (un percorso, o
    /// niente) si annulla
    paste_undo: Option<String>,
    /// scheda della chat aperta accanto (o al posto) della cronologia
    pub show_info: bool,
    /// testo del commento in scrittura
    pub comment_draft: String,
    pub info_tab: model::SharedTab,
    /// popup di conferma aperto
    pub confirm: Option<Confirm>,
    /// eliminazione della chat privata anche per l'altro
    pub revoke: bool,
    pub settings_page: SettingsPage,
    /// versioni delle librerie dei servizi, e se si stanno controllando
    libs: rondine::updates::State,
    libs_busy: bool,
    /// il profilo in modifica (copiato da quello letto da Telegram)
    pub pf: model::MyProfile,
    /// spazio della cache: media, foto profilo, temporanei (file, byte)
    pub cache_usage: [(usize, u64); 3],
    pub chat_filter: ChatFilter,
    pub show_archived: bool,
    /// col feed unico: il servizio scelto nella barra a sinistra
    pub rail_env: Option<Env>,
    /// la scheda della chat mostra anche le azioni meno usate
    pub info_more: bool,
    /// «Nuova chat» al posto della chat, e cosa vi si cerca
    pub show_new: bool,
    pub new_filter: String,
    /// la ricerca nella chat aperta (`None`: chiusa)
    pub chat_search: Option<String>,
    /// la scheda del gruppo mostra tutti i membri
    pub all_members: bool,
    /// il vocale che si sta registrando
    pub rec: Option<rec::Recording>,
    /// suoneria / tono di libero in corso (una sola per l'intera finestra)
    ring: Option<rondine::call_audio::Ringtone>,
    /// la chat della lista col menu aperto
    pub chat_menu: Option<ChatId>,
    /// l'ultima conversazione aperta prima di questa (anche dell'altro servizio)
    pub prev_chat: Option<(Env, ChatId)>,
    /// la lista dei messaggi importanti al posto della chat
    pub show_starred: bool,
}

fn main() -> iced::Result {
    // prima di leggere le impostazioni: le cartelle di RTete diventano di Rondine
    paths::migrate_old_dirs();
    i18n::set(Settings::load().lang.resolve());
    // GPU (wgpu) per uno scorrimento fluido; dalle impostazioni si passa
    // al disegno software (tiny-skia, ~35 MB in meno). ICED_BACKEND vince.
    if std::env::var_os("ICED_BACKEND").is_none() && !Settings::load().use_gpu() {
        std::env::set_var("ICED_BACKEND", "tiny-skia");
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    // `--telegram` / `--whatsapp`: un ambiente solo, come due app separate
    if args.iter().any(|a| a == "--telegram" || a == "-t") {
        settings::set_solo(Env::Telegram);
    } else if cfg!(feature = "whatsapp") && args.iter().any(|a| a == "--whatsapp" || a == "-w") {
        settings::set_solo(Env::WhatsApp);
    }
    let solo = settings::solo();
    let app_id = app_id();
    // i link tg:// sono di Telegram: all'istanza con Telegram che è aperta
    let link = args.into_iter().find(|a| !a.starts_with('-')).filter(|_| solo != Some(Env::WhatsApp));
    // istanza unica: la finestra già aperta (questa o quella coi due
    // ambienti, che userebbe le stesse sessioni) riceve il link e viene a fuoco
    let others: &[&str] = match solo {
        None => &["rondine-gui", "rondine-telegram", "rondine-whatsapp"],
        Some(_) => &[app_id, "rondine-gui"],
    };
    let mut first = None;
    for id in others {
        let l = link.as_deref().filter(|_| *id != "rondine-whatsapp");
        if net::hand_off(id, l) && first.is_none() {
            first = Some(*id);
        }
    }
    if let Some(id) = first {
        focus_existing(id);
        return Ok(());
    }
    rondine::loader::show_jpeg();
    net::start(app_id, solo != Some(Env::WhatsApp), link, Settings::load().cache_bytes());
    // WhatsApp già collegato: si connette insieme a Telegram
    #[cfg(feature = "whatsapp")]
    if solo != Some(Env::Telegram) && rondine::backend::wa::has_session() {
        net::start_whatsapp(None);
    }
    let res = iced::application(boot, Gui::update, ui::view)
        .title(|_: &Gui| match settings::solo() {
            Some(Env::Telegram) => "Rondine · Telegram".to_string(),
            Some(Env::WhatsApp) => "Rondine · WhatsApp".to_string(),
            None => "Rondine".to_string(),
        })
        .theme(|_: &Gui| style::theme())
        .scale_factor(|g: &Gui| g.settings.scale)
        .subscription(Gui::subscription)
        .window(iced::window::Settings {
            size: iced::Size::new(1100.0, 760.0),
            // la classe che Hyprland vede (regole finestra, scorciatoie)
            #[cfg(target_os = "linux")]
            platform_specific: iced::window::settings::PlatformSpecific {
                application_id: app_id.into(),
                ..Default::default()
            },
            ..Default::default()
        })
        .run();
    net::shutdown_calls();
    res
}

/// La classe della finestra (e il nome del socket): `rondine-gui`, o
/// `rondine-telegram` / `rondine-whatsapp` per le istanze a sé.
pub fn app_id() -> &'static str {
    match settings::solo() {
        Some(Env::Telegram) => "rondine-telegram",
        Some(Env::WhatsApp) => "rondine-whatsapp",
        None => "rondine-gui",
    }
}

/// Porta a fuoco la finestra di Rondine già aperta (Hyprland).
pub fn focus_existing(app_id: &str) {
    let lua = format!(r#"hl.dsp.focus({{ window = "class:{app_id}" }})"#);
    let ok = std::process::Command::new("hyprctl")
        .args(["dispatch", &lua])
        .output()
        .is_ok_and(|o| o.status.success() && !String::from_utf8_lossy(&o.stdout).contains("rror"));
    if !ok {
        let _ = std::process::Command::new("hyprctl")
            .args(["dispatch", "focuswindow", &format!("class:{app_id}")])
            .output();
    }
}

fn boot() -> Gui {
    let mut settings = Settings::load();
    // da sola l'ambiente scelto all'avvio; con WhatsApp quello dell'ultima
    // volta; senza, lo stile scelto
    if let Some(env) = settings::solo() {
        settings.style = env;
    }
    let env = if cfg!(feature = "whatsapp") { settings.style } else { Env::Telegram };
    apply_theme(settings.active_theme());
    style::set_text_scale(settings.text_scale);
    style::set_low(settings.low_power);
    imgcache::set_low(settings.low_power);
    // mentre ci si collega: le foto profilo già su disco vanno in memoria
    if settings.avatars {
        imgcache::preload(CacheKind::Avatars.dir());
    }
    // senza font scelto il sistema dei font resta intatto
    if settings.font.is_some() {
        fonts::apply(settings.font.as_deref(), settings.font_weight);
    }
    let telegram = Parked { app: new_app(&settings), link: None, phase: Phase::Connecting(0, tr("avvio…").into()) };
    let whatsapp = whatsapp_slot(&settings);
    let (active, parked) = match (env, whatsapp) {
        (Env::WhatsApp, Some(wa)) if settings::solo().is_some() => (wa, None),
        (Env::WhatsApp, Some(wa)) => (wa, Some(telegram)),
        (_, _) if settings::solo().is_some() => (telegram, None),
        (_, wa) => (telegram, wa),
    };
    let env = if (parked.is_some() || settings::solo() == Some(Env::WhatsApp)) && env == Env::WhatsApp {
        Env::WhatsApp
    } else {
        Env::Telegram
    };
    Gui {
        env,
        parked,
        background: false,
        wa_since: None,
        login_a: String::new(),
        login_b: String::new(),
        wa_phone: String::new(),
        settings: settings.clone(),
        show_settings: false,
        tg_handler: String::new(),
        theme_stamp: style::omarchy_stamp(),
        pending_links: Vec::new(),
        forwarding: None,
        fwd_filter: String::new(),
        panel: iced::Animation::new(false).quick(),
        emoji_tab: false,
        bar: iced::Animation::new(false).quick(),
        swap: iced::Animation::new(true),
        swap_from: None,
        page_anim: iced::Animation::new(true),
        want_video: None,
        now: std::time::Instant::now(),
        jump: None,
        flash: None,
        hover_msg: None,
        strip: None,
        strip_all: false,
        click_seq: 0,
        anims: Default::default(),
        anim_visible: Default::default(),
        anim_busy: Default::default(),
        anim_order: Vec::new(),
        anim_t0: std::time::Instant::now(),
        epoch: std::time::Instant::now(),
        emoji_pop: None,
        focused: true,
        chat_read_at: None,
        list_read_at: None,
        viewer: None,
        paste_undo: None,
        show_info: false,
        comment_draft: String::new(),
        info_tab: model::SharedTab::Media,
        confirm: None,
        revoke: false,
        settings_page: SettingsPage::Main,
        libs: rondine::updates::State::load(),
        libs_busy: false,
        pf: model::MyProfile::default(),
        cache_usage: [(0, 0); 3],
        chat_filter: ChatFilter::All,
        show_archived: false,
        rail_env: None,
        info_more: false,
        show_new: false,
        new_filter: String::new(),
        chat_search: None,
        all_members: false,
        rec: None,
        ring: None,
        chat_menu: None,
        prev_chat: None,
        show_starred: false,
        app: active.app,
        phase: active.phase,
        link: active.link,
        filter: String::new(),
        tz: jiff::tz::TimeZone::system(),
        at_bottom: true,
        typing_sent: None,
        last_key: std::time::Instant::now(),
    }
}

/// L'ambiente WhatsApp all'avvio: già collegato (si connette subito) o
/// da collegare. Senza la feature non c'è.
#[cfg(feature = "whatsapp")]
fn whatsapp_slot(settings: &Settings) -> Option<Parked> {
    let phase = if rondine::backend::wa::has_session() {
        Phase::Connecting(0, tr("mi collego a WhatsApp…").into())
    } else {
        Phase::Linking
    };
    Some(Parked { app: new_app(settings), link: None, phase })
}

#[cfg(not(feature = "whatsapp"))]
fn whatsapp_slot(_: &Settings) -> Option<Parked> {
    None
}

/// Arrotonda un fattore di scala al passo di `SCALE_STEPS`.
/// Input: il fattore grezzo. Output: il fattore arrotondato. Effetti: nessuno.
fn round_scale(factor: f32) -> f32 {
    (factor * SCALE_STEPS).round() / SCALE_STEPS
}

fn apply_theme(choice: ThemeChoice) {
    style::set(style::palette(choice));
}

impl Gui {
    fn subscription(&self) -> Subscription<Msg> {
        let mut subs = vec![
            Subscription::run(net::events).map(Msg::Net),
            keyboard::listen().map(Msg::Key),
            iced::event::listen_with(|e, status, _| match e {
                iced::Event::Window(iced::window::Event::Focused) => Some(Msg::Focus(true)),
                iced::Event::Window(iced::window::Event::Unfocused) => Some(Msg::Focus(false)),
                iced::Event::Window(iced::window::Event::FileDropped(p)) => Some(Msg::Dropped(p)),
                // nel campo di scrittura il Ctrl-V lo cattura text_input (on_paste)
                iced::Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. })
                    if status == iced::event::Status::Ignored
                        && modifiers.command()
                        && key.as_ref() == keyboard::Key::Character("v") =>
                {
                    Some(Msg::PasteKey)
                }
                // iced lo tiene per sé (toglie il fuoco dal campo)
                iced::Event::Keyboard(keyboard::Event::KeyPressed { key, .. })
                    if status == iced::event::Status::Captured
                        && key == keyboard::Key::Named(keyboard::key::Named::Escape) =>
                {
                    Some(Msg::EmojiClose)
                }
                // da qualunque campo
                iced::Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. })
                    if modifiers.command() && key.as_ref() == keyboard::Key::Character("k") =>
                {
                    Some(Msg::FocusSearch)
                }
                iced::Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. })
                    if modifiers.command() && key.as_ref() == keyboard::Key::Character("f") =>
                {
                    Some(Msg::ChatSearch)
                }
                iced::Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. })
                    if modifiers.command() && key.as_ref() == keyboard::Key::Character("n") =>
                {
                    Some(Msg::NewChat(None))
                }
                iced::Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. })
                    if modifiers.alt() && key == keyboard::Key::Named(keyboard::key::Named::ArrowLeft) =>
                {
                    Some(Msg::PrevChat)
                }
                _ => None,
            }),
        ];
        // frame a ogni ridisegno solo mentre un'animazione corre: ferma
        // la finestra non consuma niente
        let now = std::time::Instant::now();
        if self.panel.is_animating(now)
            || self.bar.is_animating(now)
            || self.swap.is_animating(now)
            || self.page_anim.is_animating(now)
            || self.flash.is_some()
        {
            subs.push(iced::window::frames().map(Msg::Frame));
        }
        // le GIF in vista avanzano a 20 fotogrammi al secondo
        if self.anim_visible.iter().any(|k| self.anims.contains_key(k)) {
            subs.push(iced::time::every(std::time::Duration::from_millis(50)).map(Msg::AnimTick));
        }
        // una miniatura decodificata: ridisegno, così compare
        subs.push(Subscription::run(imgcache::done).map(|()| Msg::Frame(std::time::Instant::now())));
        // il tema Omarchy si ricontrolla ogni 2s; con qualcuno che scrive
        // ogni 400 ms, per i puntini e perché il «sta scrivendo» scada
        let every = if matches!(self.phase, Phase::Connecting(..)) {
            // la rotella della schermata di avvio
            Some(80)
        } else if ui::net_state(self) != rondine::send::Net::Online {
            // la rotellina di «Connessione…» in testata
            Some(80)
        } else if !self.app.typing.is_empty() || self.typing_sent.is_some() || self.app.read_mark_pending {
            Some(400)
        } else if self.rec.is_some() {
            // l'onda del vocale che scorre
            Some(if self.settings.low_power { 400 } else { 100 })
        } else if self.active_call().is_some_and(|(_, c)| {
            c.is_live() && (c.video_on || rondine::call_video::has(rondine::call_video::Slot::Remote))
        }) {
            // i fotogrammi del video (15 al secondo)
            Some(66)
        } else if self.active_call().is_some() {
            // cronometro della chiamata e scomparsa dell'avviso finale
            Some(500)
        } else if self.settings.active_theme() == ThemeChoice::Omarchy && !self.settings.low_power {
            Some(2000)
        } else {
            None
        };
        if let Some(ms) = every {
            subs.push(iced::time::every(std::time::Duration::from_millis(ms)).map(|_| Msg::Tick));
        }
        subs.push(iced::time::every(std::time::Duration::from_secs(3600)).map(|_| Msg::LibsDue));
        Subscription::batch(subs)
    }

    /// il click corrente: con questo un `SelectNow` vale subito
    pub fn click_seq(&self) -> u64 {
        self.click_seq
    }

    fn req(&self) -> Option<tokio::sync::mpsc::UnboundedSender<Request>> {
        self.link.as_ref().map(|l| l.req.clone())
    }

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        self.now = std::time::Instant::now();
        let (was_sticker, was_sel) = (self.app.show_sticker, self.app.msg_cursor);
        let mut task = self.handle(msg);
        // testo cambiato per altre vie (invio, altra chat): proposte vecchie
        if self.emoji_pop.as_ref().is_some_and(|p| p.text != self.app.compose) {
            self.emoji_pop = None;
        }
        // videochiamata avviata: a chiamata connessa si accende la webcam
        if let Some(env) = self.want_video {
            match self.active_call() {
                Some((e, c)) if e == env && c.phase == model::CallPhase::Active => {
                    self.want_video = None;
                    task = Task::batch([task, self.handle(Msg::CallVideo(env, true))]);
                }
                Some((_, c)) if c.is_live() => {}
                // finita (o mai partita): niente webcam
                _ => self.want_video = None,
            }
        }
        // le animazioni partono dai cambi di stato, da qualunque messaggio
        if self.app.show_sticker != was_sticker {
            self.panel.go_mut(self.app.show_sticker, self.now);
        }
        if self.app.msg_cursor != was_sel && self.app.msg_cursor.is_some() {
            self.bar = iced::Animation::new(false).quick().go(true, self.now);
        }
        task
    }

    fn handle(&mut self, msg: Msg) -> Task<Msg> {
        let task = match msg {
            Msg::Frame(at) => {
                self.now = at;
                if self.flash.is_some_and(|(_, t)| at.saturating_duration_since(t) > FLASH) {
                    self.flash = None;
                }
                return Task::none();
            }
            Msg::View(id) => {
                // l'originale a piena risoluzione se c'è, sennò l'anteprima
                self.viewer = self.row_media(id, |k| match k {
                    model::RowKind::Photo { media, .. } => rondine::loader::original(media)
                        .or_else(|| self.app.previews.get(media.key()).cloned()),
                    _ => None,
                });
                return Task::none();
            }
            Msg::Focus(on) => {
                self.focused = on;
                if let Some(req) = self.req() {
                    if on {
                        self.app.away = false;
                        self.app.read_open(&req);
                    } else if std::mem::take(&mut self.app.read_mark_pending) {
                        // arrivati con la finestra davanti: letti, anche se
                        // la soglia ne aveva rimandato l'avviso
                        if let Some(c) = self.app.current_chat() {
                            let _ = req.send(Request::MarkRead(c.peer_ref));
                        }
                    }
                }
                self.app.away = !on;
                if on {
                    self.recheck_theme();
                    self.refresh_chats();
                }
                self.send_presence();
                if !on {
                    self.stop_typing();
                }
                if let (true, Some(p)) = (on, self.app.open) {
                    notify::dismiss(p);
                }
                return Task::none();
            }
            Msg::Notify(on) => {
                self.settings.notify = on;
                self.settings.save();
                Task::none()
            }
            Msg::NotifyText(on) => {
                self.settings.notify_text = on;
                self.settings.save();
                Task::none()
            }
            Msg::Forward(id) => {
                if let Some(chat) = self.app.current_chat() {
                    self.forwarding = Some((chat.peer_ref, id));
                    self.fwd_filter.clear();
                    self.app.msg_cursor = None;
                    return operation::focus(FWD_SEARCH);
                }
                Task::none()
            }
            Msg::FwdFilter(s) => {
                self.fwd_filter = s;
                Task::none()
            }
            Msg::ForwardTo(pid) => {
                let dest = self
                    .app
                    .contacts
                    .iter()
                    .find(|c| model::same_peer(c.peer_id, pid))
                    .map(|c| (c.peer_ref, c.name.clone()));
                if let (Some((from, id)), Some((to, to_name)), Some(req)) =
                    (self.forwarding.take(), dest, self.req())
                {
                    let _ = req.send(Request::Forward { from, id, to, to_name: to_name.clone() });
                    self.app.status = trf!("inoltro a {}…", to_name);
                }
                Task::none()
            }
            Msg::Net(c) => match c.take() {
                // click su una notifica dell'altro ambiente: ci si sposta lì
                Some((env, NetEvent::OpenPeer(pid))) => {
                    let switch = self.switch_env(env);
                    Task::batch([switch, self.open_chat(pid)])
                }
                Some((env, ev)) => {
                    let task = self.in_env(env, |g| g.on_net(ev));
                    // è arrivata una pagina più vecchia: forse c'è il messaggio cercato
                    Task::batch([task, self.continue_jump()])
                }
                None => Task::none(),
            },
            Msg::SwitchEnv(env) => self.switch_env(env),
            Msg::LoginA(s) => {
                self.login_a = s;
                Task::none()
            }
            Msg::LoginB(s) => {
                self.login_b = s;
                Task::none()
            }
            Msg::LoginSubmit => {
                let a = std::mem::take(&mut self.login_a);
                let b = std::mem::take(&mut self.login_b);
                let text = match &self.phase {
                    Phase::Login(net::Login::Credentials(_)) => format!("{} {}", a.trim(), b.trim()),
                    _ => a,
                };
                if !text.trim().is_empty() {
                    net::answer(text);
                    self.phase = Phase::Connecting(1, tr("verifico l'account…").into());
                }
                Task::none()
            }
            Msg::LinkWhatsApp(by_phone) => {
                #[cfg(feature = "whatsapp")]
                {
                    let phone = by_phone.then(|| self.wa_phone.clone());
                    self.phase = Phase::Connecting(0, tr("mi collego a WhatsApp…").into());
                    self.wa_since = Some(std::time::Instant::now());
                    net::start_whatsapp(phone);
                }
                #[cfg(not(feature = "whatsapp"))]
                let _ = by_phone;
                Task::none()
            }
            Msg::WaPhone(s) => {
                self.wa_phone = s.chars().filter(|c| c.is_ascii_digit() || *c == '+' || *c == ' ').take(20).collect();
                Task::none()
            }
            Msg::Retry => {
                self.phase = Phase::Connecting(0, tr("avvio…").into());
                match self.env {
                    Env::Telegram => net::start_telegram(),
                    #[cfg(feature = "whatsapp")]
                    Env::WhatsApp => net::start_whatsapp(None),
                    #[cfg(not(feature = "whatsapp"))]
                    Env::WhatsApp => {}
                }
                Task::none()
            }
            Msg::Open(pid) => self.open_chat(pid),
            Msg::PrevChat => {
                let Some((env, pid)) = self.prev_chat else {
                    return Task::none();
                };
                if env == self.env && self.app.open == Some(pid) {
                    return Task::none();
                }
                let before = self.app.open.map(|id| (self.env, id));
                let switch = if env != self.env { self.switch_env(env) } else { Task::none() };
                let open = self.open_chat(pid);
                if before.is_some_and(|b| b != (env, pid)) {
                    self.prev_chat = before;
                }
                Task::batch([switch, open])
            }
            Msg::Filter(s) => {
                self.filter = s;
                Task::none()
            }
            Msg::Compose(s) => {
                let cap = self.app.compose_cap();
                let new: String = s.chars().take(cap).collect();
                let old = std::mem::replace(&mut self.app.compose, new);
                self.emoji_pop = None;
                let task = match shortcode::on_edit(&old, &self.app.compose) {
                    shortcode::Edit::Replace(text, at) => {
                        self.app.compose = text;
                        operation::move_cursor_to(COMPOSE, at)
                    }
                    shortcode::Edit::Suggest(p) => {
                        self.emoji_pop = Some(p);
                        Task::none()
                    }
                    shortcode::Edit::None => Task::none(),
                };
                self.typed();
                task
            }
            Msg::Enter => match self.emoji_pop.as_ref().map(|p| p.sel) {
                Some(i) => self.pick_emoji(i),
                None => self.submit(),
            },
            Msg::EmojiPick(i) => self.pick_emoji(i),
            Msg::EmojiClose => match self.emoji_pop.take() {
                Some(p) => operation::focus(COMPOSE).chain(operation::move_cursor_to(COMPOSE, p.cursor())),
                None => Task::none(),
            },
            Msg::Submit => self.submit(),
            Msg::Scrolled(v) => {
                // ancorata in fondo: offset() = distanza dal fondo,
                // reversed() = distanza dalla cima
                self.at_bottom = v.absolute_offset().y < 8.0;
                if v.absolute_offset_reversed().y < 120.0 {
                    self.app.want_older = true;
                    if let Some(req) = self.req() {
                        self.app.request_older(&req);
                    }
                }
                // arrivano a raffica: niente giro completo di after_change
                return Task::none();
            }
            Msg::Older => {
                self.app.want_older = true;
                Task::none()
            }
            // con le poche risorse una GIF parte solo col click
            Msg::AnimShow(key, _) if self.settings.low_power && !self.anims.contains_key(&key) => {
                return Task::none();
            }
            Msg::AnimShow(key, src) | Msg::AnimPlay(key, src) => {
                self.anim_visible.insert(key.clone());
                if self.anims.contains_key(&key) || !self.anim_busy.insert(key.clone()) {
                    return Task::none();
                }
                let px = self.settings.photo_px as u32;
                return Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || anim::decode(&src, px).map(std::sync::Arc::new))
                            .await
                            .unwrap_or_else(|e| Err(format!("join: {e}")))
                    },
                    move |res| Msg::AnimLoaded(key.clone(), res),
                );
            }
            Msg::AnimHide(key) => {
                self.anim_visible.remove(&key);
                Task::none()
            }
            Msg::AnimLoaded(key, res) => {
                // chi fallisce resta nell'insieme dei «in corso»: niente nuovi tentativi
                if let Ok(a) = res {
                    self.anim_busy.remove(&key);
                    self.anims.insert(key.clone(), a);
                    self.anim_order.retain(|k| *k != key);
                    self.anim_order.push(key);
                    // tiene in memoria al massimo 8 GIF: via le più vecchie fuori vista
                    while self.anims.len() > 8 {
                        let Some(i) = self.anim_order.iter().position(|k| !self.anim_visible.contains(k)) else {
                            break;
                        };
                        let old = self.anim_order.remove(i);
                        self.anims.remove(&old);
                        self.anim_busy.remove(&old);
                    }
                }
                Task::none()
            }
            Msg::AnimTick(at) => {
                self.now = at;
                return Task::none();
            }
            Msg::Jump(id) => {
                self.jump = Some(id);
                self.continue_jump()
            }
            Msg::Jumped(id, item, history) => {
                let (Some(item), Some(Target::Scrollable { bounds, content_bounds, .. })) = (item, history) else {
                    return Task::none();
                };
                // la cronologia è ancorata in fondo: l'offset è la distanza dal
                // fondo; cima della finestra = centro del messaggio - metà vista
                let item = item.bounds();
                let from_top = item.y - bounds.y + item.height / 2.0 - bounds.height / 2.0;
                let max_top = (content_bounds.height - bounds.height).max(0.0);
                let from_bottom = max_top - from_top.clamp(0.0, max_top);
                self.at_bottom = from_bottom < 8.0;
                self.flash = Some((id, self.now));
                return operation::scroll_to(HISTORY, scrollable::AbsoluteOffset { x: None, y: Some(from_bottom) });
            }
            Msg::HoverMsg(id) => {
                self.hover_msg = Some(id);
                if self.strip != Some(id) {
                    self.strip = None;
                }
                return Task::none();
            }
            Msg::LeaveMsg(id) => {
                if self.hover_msg == Some(id) {
                    self.hover_msg = None;
                }
                return Task::none();
            }
            Msg::StripOpen(id) => {
                if self.strip != Some(id) {
                    self.strip_all = false;
                }
                self.strip = Some(id);
                return Task::none();
            }
            Msg::StripAll(id) => {
                self.strip = Some(id);
                self.strip_all = true;
                return Task::none();
            }
            Msg::StripClose(id) => {
                if self.strip == Some(id) {
                    self.strip = None;
                }
                return Task::none();
            }
            Msg::Select(id) => {
                self.click_seq += 1;
                let seq = self.click_seq;
                return Task::perform(async { tokio::time::sleep(DOUBLE_CLICK).await }, move |()| Msg::SelectNow(id, seq));
            }
            Msg::SelectNow(_, seq) if seq != self.click_seq => return Task::none(),
            Msg::SelectNow(id, _) => {
                // un click sinistro in attesa non deve richiudere la barra
                self.click_seq += 1;
                self.app.msg_cursor = if self.app.msg_cursor == Some(id) { None } else { Some(id) };
                self.app.disarm_delete();
                Task::none()
            }
            Msg::Reply(id) => {
                // il primo click del doppio non apre più la barra azioni
                self.click_seq += 1;
                self.app.replying = Some(id);
                self.app.editing = None;
                self.app.msg_cursor = None;
                self.app.disarm_delete();
                operation::focus(COMPOSE)
            }
            Msg::Edit(id) => {
                let text = self.app.open_history().and_then(|ring| {
                    ring.iter().find(|r| r.id == id).and_then(|r| match &r.kind {
                        model::RowKind::Text(t) => Some(t.clone()),
                        _ => None,
                    })
                });
                match text {
                    Some(t) => {
                        self.app.discard_pending_photo();
                        self.app.editing = Some(id);
                        self.app.replying = None;
                        self.app.msg_cursor = None;
                        self.app.compose = t;
                        Task::batch([operation::focus(COMPOSE), operation::move_cursor_to_end(COMPOSE)])
                    }
                    None => Task::none(),
                }
            }
            Msg::AskDelete(id) => {
                self.app.del_arm = true;
                self.app.del_id = Some(id);
                Task::none()
            }
            Msg::ConfirmDelete => {
                let target = self.app.del_id.take();
                self.app.del_arm = false;
                if let (Some(id), Some(chat), Some(req)) =
                    (target, self.app.current_chat(), self.req())
                {
                    let _ = req.send(Request::Del { peer_ref: chat.peer_ref, id });
                    self.app.status = tr("cancello il messaggio…").into();
                    if self.app.msg_cursor == Some(id) {
                        self.app.msg_cursor = None;
                    }
                }
                Task::none()
            }
            Msg::Cancel => {
                self.cancel();
                Task::none()
            }
            Msg::React(id, emoticon) => {
                let mine_already = self
                    .app
                    .open_history()
                    .and_then(|ring| ring.iter().find(|r| r.id == id))
                    .is_some_and(|r| r.reactions.iter().any(|i| i.mine && model::same_emoji(&i.emoticon, &emoticon)));
                if let (Some(chat), Some(req)) = (self.app.current_chat(), self.req()) {
                    let _ = req.send(Request::React {
                        peer_ref: chat.peer_ref,
                        msg_id: id,
                        emoticon: (!mine_already).then(|| emoticon.clone()),
                    });
                    // optimistic_react lavora sul cursore di selezione
                    let cursor = self.app.msg_cursor.replace(id);
                    self.app.optimistic_react(&emoticon);
                    self.app.msg_cursor = cursor;
                    self.strip = None;
                }
                Task::none()
            }
            Msg::Copy(id) => {
                let text = self
                    .app
                    .open_history()
                    .and_then(|ring| ring.iter().find(|r| r.id == id))
                    .and_then(clipboard::copy_text);
                match text {
                    Some(t) => {
                        self.app.status = tr("copiato negli appunti").into();
                        iced::clipboard::write(t)
                    }
                    None => Task::none(),
                }
            }
            Msg::Save(id) => {
                let job = self.row_media(id, |k| match k {
                    model::RowKind::Doc { media, name, .. } => Some((media.clone(), name.clone())),
                    _ => None,
                });
                if let (Some((media, name)), Some(req)) = (job, self.req()) {
                    self.app.status = trf!("salvo «{}» in ~/Downloads…", name);
                    let _ = req.send(Request::Save { media, name });
                }
                Task::none()
            }
            Msg::Transcribe(id) => {
                let media = self.row_media(id, |k| match k {
                    model::RowKind::Audio { media, voice: true, .. } => Some(media.clone()),
                    _ => None,
                });
                if let (Some(media), Some(req), Some(peer)) = (media, self.req(), self.app.open) {
                    self.app.toggle_transcript(peer, id, media, &req);
                }
                Task::none()
            }
            Msg::Play(id) => {
                let job = self.row_media(id, |k| match k {
                    model::RowKind::Audio { media, name, voice, .. } => {
                        let label = if *voice { "voce".to_string() } else { name.clone() };
                        let fname = if *voice {
                            format!("voce-{}.ogg", media.key())
                        } else {
                            paths::sanitize_file_name(name).unwrap_or_else(|| "brano".into())
                        };
                        Some((media.clone(), fname, label, false))
                    }
                    model::RowKind::Video { media, .. } => Some((
                        media.clone(),
                        format!("video-{}.mp4", media.key()),
                        "video".to_string(),
                        true,
                    )),
                    _ => None,
                });
                if let (Some((media, fname, label, video)), Some(req)) = (job, self.req()) {
                    self.app.status = trf!("scarico «{}» e la riproduco…", label);
                    let _ = req.send(Request::Play { media, fname, label, video });
                }
                Task::none()
            }
            Msg::Attach => {
                if self.app.open.is_none() || self.app.editing.is_some() {
                    return Task::none();
                }
                // portale xdg (FileChooser di GTK): niente librerie GTK nel processo
                let pick = rfd::AsyncFileDialog::new().set_title(tr("Allega un file")).pick_file();
                Task::perform(pick, |f| Msg::Picked(f.map(|f| f.path().to_path_buf())))
            }
            Msg::Picked(Some(path)) | Msg::Dropped(path) => {
                if self.app.open.is_some() && self.app.editing.is_none() {
                    clipboard::attach_file(&mut self.app, path);
                }
                operation::focus(COMPOSE)
            }
            Msg::Picked(None) => operation::focus(COMPOSE),
            Msg::Pasted(new) => {
                if self.app.open.is_none() || self.app.editing.is_some() {
                    self.app.compose = new;
                    return Task::none();
                }
                self.paste_undo = Some(std::mem::replace(&mut self.app.compose, new));
                if let Some(link) = &self.link {
                    clipboard::ctrl_paste(&mut self.app, &link.res);
                }
                Task::none()
            }
            Msg::PasteKey => {
                self.paste_undo = None;
                if let Some(link) = &self.link {
                    clipboard::ctrl_paste(&mut self.app, &link.res);
                }
                operation::focus(COMPOSE)
            }
            Msg::Stickers => {
                self.app.show_sticker = !self.app.show_sticker;
                if self.app.show_sticker && self.app.sets.is_none() {
                    if let Some(req) = self.req() {
                        let _ = req.send(Request::Sets);
                    }
                }
                // come Telegram: la prima volta si apre sui preferiti;
                // WhatsApp, come WhatsApp Desktop, si apre sulle emoji
                if self.app.show_sticker && self.app.open_set.is_none() && !self.emoji_tab {
                    if self.env == Env::WhatsApp {
                        return self.handle(Msg::EmojiTab);
                    }
                    return self.handle(Msg::OpenSet(model::FAVED_SET));
                }
                Task::none()
            }
            Msg::EmojiTab => {
                self.emoji_tab = true;
                Task::none()
            }
            Msg::Emoji(e) => {
                let cap = self.app.compose_cap();
                if self.app.compose.chars().count() + e.chars().count() <= cap {
                    self.app.compose.push_str(e);
                    self.typed();
                }
                operation::focus(COMPOSE)
            }
            Msg::OpenSet(set_id) => {
                self.emoji_tab = false;
                self.app.open_set = Some(set_id);
                self.app.set_level = true;
                let short = self
                    .app
                    .sets
                    .as_ref()
                    .and_then(|s| s.iter().find(|s| s.set_id == set_id))
                    .map(|s| s.short_name.clone())
                    .or_else(|| (set_id < 0).then(String::new));
                if !self.app.set_docs.contains_key(&set_id) && !self.app.docs_cooling(set_id) {
                    if let (Some(short), Some(req)) = (short, self.req()) {
                        let _ = req.send(Request::SetDocs { set_id, short });
                        self.app.status = tr("scarico il set…").into();
                    }
                }
                Task::none()
            }
            Msg::SetsBack => {
                self.emoji_tab = false;
                self.app.set_level = false;
                Task::none()
            }
            Msg::SendSticker(i) => {
                let media = self
                    .app
                    .open_set
                    .and_then(|id| self.app.set_docs.get(&id))
                    .and_then(|docs| docs.get(i))
                    .cloned();
                if let (Some(media), Some(chat), Some(req)) =
                    (media, self.app.current_chat(), self.req())
                {
                    let _ = req.send(Request::Send(SendJob {
                        peer: chat.peer_ref,
                        peer_id: chat.peer_id,
                        kind: SendKind::Sticker(media),
                        reply_to: self.app.replying,
                    }));
                    self.app.replying = None;
                    self.app.show_sticker = false;
                    self.app.status = tr("invio sticker…").into();
                    return self.snap_bottom();
                }
                Task::none()
            }
            Msg::Link(url) => {
                match links::parse_link(&url).filter(|_| self.settings.links_in_app) {
                    Some(link) => self.follow(link),
                    None => links::open_external(&url),
                }
                Task::none()
            }
            Msg::Tick => {
                let now = std::time::Instant::now();
                // fermo da 5 s: non sto più scrivendo
                if self.typing_sent.is_some() && now.duration_since(self.last_key).as_secs() >= 5 {
                    self.stop_typing();
                }
                self.app.typing.retain(|_, (until, _)| *until > now);
                self.app.prune_ended_call();
                if let Some(p) = &mut self.parked {
                    p.app.prune_ended_call();
                }
                self.sync_ringtone();
                if let Some(req) = self.req() {
                    self.app.flush_read_mark(&req);
                }
                self.recheck_theme();
                Task::none()
            }
            Msg::ToggleSettings => {
                self.show_settings = !self.show_settings;
                if self.show_settings {
                    self.tg_handler = settings::tg_handler();
                    self.settings_page = SettingsPage::Appearance;
                    self.show_info = false;
                    self.show_starred = false;
                    // col feed unico e un servizio scelto nella barra, le
                    // impostazioni sono di quel servizio
                    let switch = match self.rail_env {
                        Some(e) if self.feed() && e != self.env => self.switch_env(e),
                        _ => Task::none(),
                    };
                    if let Some(req) = self.req() {
                        let _ = req.send(Request::Profile);
                    }
                    return Task::batch([switch, Task::perform(fonts::load_list(), |_| Msg::FontsLoaded)]);
                }
                Task::none()
            }
            Msg::Page(page) => {
                if page != self.settings_page {
                    self.kick_page();
                }
                self.settings_page = page;
                match page {
                    SettingsPage::Account => {
                        if let Some(p) = &self.app.profile {
                            self.pf = p.clone();
                        }
                    }
                    SettingsPage::Devices => {
                        if let Some(req) = self.req() {
                            let _ = req.send(Request::Sessions);
                        }
                    }
                    SettingsPage::Storage => self.measure_cache(),
                    SettingsPage::Privacy | SettingsPage::Security => {
                        if let Some(req) = self.req() {
                            let _ = req.send(if self.env == Env::Telegram { Request::TgSettings } else { Request::Privacy });
                        }
                    }
                    SettingsPage::Appearance => return Task::perform(fonts::load_list(), |_| Msg::FontsLoaded),
                    _ => {}
                }
                Task::none()
            }
            Msg::PfFirst(v) => {
                self.pf.first = v.chars().take(64).collect();
                Task::none()
            }
            Msg::PfLast(v) => {
                self.pf.last = v.chars().take(64).collect();
                Task::none()
            }
            Msg::PfUser(v) => {
                self.pf.username = v.trim_start_matches('@').chars().take(32).collect();
                Task::none()
            }
            Msg::PfAbout(v) => {
                self.pf.about = v.chars().take(70).collect();
                Task::none()
            }
            Msg::PfSave => {
                if self.pf.first.trim().is_empty() {
                    self.app.status = tr("il nome non può essere vuoto").into();
                    return Task::none();
                }
                let old_username = self.app.profile.as_ref().map(|p| p.username.clone()).unwrap_or_default();
                if let Some(req) = self.req() {
                    let _ = req.send(Request::SaveProfile { profile: self.pf.clone(), old_username });
                    self.app.status = tr("salvo il profilo…").into();
                }
                Task::none()
            }
            Msg::PfPhoto => {
                let pick = rfd::AsyncFileDialog::new()
                    .set_title(tr("Nuova foto profilo"))
                    .add_filter(tr("Immagini"), &["jpg", "jpeg", "png"])
                    .pick_file();
                return Task::perform(pick, |f| Msg::PfPhotoPicked(f.map(|f| f.path().to_path_buf())));
            }
            Msg::PfPhotoPicked(Some(path)) => {
                if let Some(req) = self.req() {
                    let _ = req.send(Request::ProfilePhoto(path));
                    self.app.status = tr("carico la foto profilo…").into();
                }
                Task::none()
            }
            Msg::PfPhotoPicked(None) => Task::none(),
            Msg::AutoPhotos(on) => {
                self.settings.auto_photos = on;
                self.media_changed()
            }
            Msg::VideoThumbs(on) => {
                self.settings.video_thumbs = on;
                self.media_changed()
            }
            Msg::Avatars(on) => {
                self.settings.avatars = on;
                self.media_changed()
            }
            Msg::PhotoSize(px) => {
                self.settings.photo_px = px;
                self.settings.save();
                Task::none()
            }
            Msg::CacheLimit(mb) => {
                self.settings.cache_mb = mb;
                self.settings.save();
                Task::none()
            }
            Msg::PruneNow => {
                rondine::loader::prune_cache_to(self.settings.cache_bytes());
                // le anteprime tolte dal disco si riscaricano quando servono
                self.app.previews.retain(|_, p| p.exists());
                self.measure_cache();
                self.app.status = tr("cache sfoltita").into();
                Task::none()
            }
            Msg::AskClear(kind) => {
                self.confirm = Some(Confirm::ClearCache(kind));
                Task::none()
            }
            Msg::AskEndSession(hash) => {
                self.confirm = Some(Confirm::EndSession(hash));
                Task::none()
            }
            Msg::LoadPreview(id) => {
                let media = self.row_media(id, |k| rondine::app::preview_media(k).cloned());
                if let (Some(media), Some(req)) = (media, self.req()) {
                    self.app.ensure_previews(&req, [&media]);
                }
                Task::none()
            }
            Msg::Lang(l) => {
                self.settings.lang = settings::LangChoice(l);
                self.settings.save();
                i18n::set(self.settings.lang.resolve());
                Task::none()
            }
            Msg::Translate(id) => {
                if let Some(peer) = self.app.open {
                    self.app.toggle_translation(peer, id);
                    self.app.msg_cursor = None;
                }
                Task::none()
            }
            Msg::AutoTranslate(on) => {
                if let Some(peer) = self.app.open {
                    self.app.translate.set_auto(peer, on);
                    self.save_translate();
                    if on {
                        self.app.auto_translate(peer, rondine::app::AUTO_TRANSLATE_LAST);
                    }
                }
                Task::none()
            }
            Msg::TrProvider(p) => {
                self.app.translate.provider = p;
                self.save_translate();
                Task::none()
            }
            Msg::TrDeeplKey(k) => {
                self.app.translate.deepl_key = k.trim().to_string();
                self.save_translate();
                Task::none()
            }
            Msg::TrUrl(u) => {
                self.app.translate.oa_url = u.trim().to_string();
                self.save_translate();
                Task::none()
            }
            Msg::TrKey(k) => {
                self.app.translate.oa_key = k.trim().to_string();
                self.save_translate();
                Task::none()
            }
            Msg::TrModel(m) => {
                self.app.translate.oa_model = m.trim().to_string();
                self.save_translate();
                Task::none()
            }
            Msg::TrPreset(i) => {
                if let Some((_, url, model)) = translate::PRESETS.get(i) {
                    self.app.translate.oa_url = url.to_string();
                    self.app.translate.oa_model = model.to_string();
                    self.save_translate();
                }
                Task::none()
            }
            Msg::TrTarget(t) => {
                self.app.translate.target = t;
                self.save_translate();
                Task::none()
            }
            Msg::TrTest => {
                if let Some(req) = self.req() {
                    self.app.tr_test = None;
                    let _ = req.send(Request::TranslateTest(Box::new(self.app.translate.clone())));
                    self.app.status = tr("provo la traduzione…").into();
                }
                Task::none()
            }
            Msg::ChatFilter(f) => {
                self.chat_filter = f;
                self.show_archived = false;
                Task::none()
            }
            Msg::ShowArchived(on) => {
                self.show_archived = on;
                self.chat_menu = None;
                Task::none()
            }
            Msg::ChatMenu(pid) => {
                self.chat_menu = if self.chat_menu == pid { None } else { pid };
                Task::none()
            }
            Msg::ChatDo(pid, action) => {
                self.chat_menu = None;
                let target = self.app.contacts.iter().find(|c| model::same_peer(c.peer_id, pid)).map(|c| c.peer_ref);
                let target = target.or_else(|| self.app.current_chat().filter(|c| c.peer_id == pid).map(|c| c.peer_ref));
                if let (Some(peer_ref), Some(req)) = (target, self.req()) {
                    let _ = req.send(Request::ChatAction { peer_ref, peer: pid, action });
                }
                Task::none()
            }
            Msg::ToggleFavorite(pid) => {
                self.chat_menu = None;
                {
                    let id = pid.0;
                    let favs = &mut self.settings.favorites;
                    if favs.contains(&id) {
                        favs.retain(|x| *x != id);
                    } else {
                        favs.push(id);
                    }
                    self.settings.save();
                }
                Task::none()
            }
            Msg::MenuDelete(pid) => {
                self.chat_menu = None;
                let open = self.open_chat(pid);
                self.revoke = false;
                self.confirm = Some(Confirm::DeleteChat);
                return open;
            }
            Msg::Star(id) => {
                if let Some(chat) = self.app.current_chat() {
                    let (peer, peer_ref) = (chat.peer_id, chat.peer_ref);
                    self.app.toggle_star(peer, id);
                    self.app.msg_cursor = None;
                    // su WhatsApp la stella arriva anche al telefono
                    let on = self.app.is_starred(peer, id);
                    if let Some(req) = self.req() {
                        let _ = req.send(Request::Star { peer_ref, id, on });
                    }
                }
                Task::none()
            }
            Msg::ShowStarred(on) => {
                self.show_starred = on;
                if on {
                    self.show_settings = false;
                    self.show_info = false;
                }
                Task::none()
            }
            Msg::OpenStarred(chat, id) => {
                // il messaggio può stare nell'altro ambiente: prima ci si va
                let p = ChatId(chat);
                let elsewhere = !self.app.contacts.iter().any(|c| model::same_peer(c.peer_id, p))
                    && self.parked.as_ref().is_some_and(|k| k.app.contacts.iter().any(|c| model::same_peer(c.peer_id, p)));
                let mut switch = Task::none();
                if elsewhere {
                    let other = if self.env == Env::Telegram { Env::WhatsApp } else { Env::Telegram };
                    switch = self.switch_env(other);
                }
                match Some(ChatId(chat))
                    .filter(|p| self.app.contacts.iter().any(|c| model::same_peer(c.peer_id, *p)))
                {
                    Some(p) => {
                        self.show_starred = false;
                        self.show_archived = self.app.contacts.iter().any(|c| c.peer_id == p && c.archived);
                        self.app.link_open = Some((p, Some(id)));
                    }
                    None => self.app.status = tr("la chat non è più fra le tue").into(),
                }
                // niente return: più sotto il link_open apre la chat
                switch
            }
            Msg::Unstar(chat, id) => {
                self.app.starred.retain(|s| !(s.chat == chat && s.id == id));
                rondine::starred::save(&self.app.starred);
                Task::none()
            }
            Msg::CallStart(video) => {
                if self.active_call().is_some_and(|(_, c)| c.is_live()) {
                    self.app.status = tr("c'è già una chiamata in corso").into();
                    return Task::none();
                }
                let Some(chat) = self.app.current_chat().cloned() else {
                    return Task::none();
                };
                if chat.is_group || chat.broadcast || chat.peer_id == model::WA_STATUS {
                    self.app.status = tr("le chiamate di gruppo non sono ancora supportate").into();
                    return Task::none();
                }
                // il microfono è uno solo: interrompe l'eventuale vocale in registrazione
                self.rec = None;
                self.app.status = tr("Chiamata in corso…").into();
                if let Some(req) = self.req() {
                    let _ = req.send(Request::CallStart {
                        peer_ref: chat.peer_ref,
                        peer: chat.peer_id,
                        peer_name: chat.name,
                        video,
                    });
                    // la webcam si accende appena la chiamata è connessa
                    self.want_video = video.then_some(self.env);
                }
                Task::none()
            }
            Msg::CallAccept(env, id, video) => {
                self.rec = None;
                self.ring = None;
                notify::dismiss_call();
                self.want_video = video.then_some(env);
                self.in_env(env, move |g| {
                    if let Some(req) = g.req() {
                        let _ = req.send(Request::CallAccept { id, video });
                    }
                    Task::none()
                })
            }
            Msg::CallReject(env, id) => {
                self.ring = None;
                notify::dismiss_call();
                self.in_env(env, move |g| {
                    if let Some(req) = g.req() {
                        let _ = req.send(Request::CallReject { id });
                    }
                    Task::none()
                })
            }
            Msg::CallHangup(env) => {
                self.ring = None;
                notify::dismiss_call();
                self.in_env(env, |g| {
                    if let Some(req) = g.req() {
                        let _ = req.send(Request::CallHangup);
                    }
                    Task::none()
                })
            }
            Msg::CallMute(env) => self.in_env(env, |g| {
                if let (Some(c), Some(req)) = (&g.app.call, g.req()) {
                    let _ = req.send(Request::CallMute(!c.muted));
                }
                Task::none()
            }),
            Msg::SetPrivacy(category, value) => {
                if let Some(req) = self.req() {
                    let _ = req.send(Request::SetPrivacy { category: category.into(), value: value.into() });
                    self.app.status = tr("salvo…").into();
                }
                Task::none()
            }
            Msg::DefaultTimer(secs) => {
                if let Some(req) = self.req() {
                    let _ = req.send(Request::DefaultTimer(secs));
                    self.app.status = tr("salvo…").into();
                }
                Task::none()
            }
            Msg::SettingsEnv(env) => self.switch_env(env),
            Msg::TgNotify(on) => {
                self.settings.tg_notify = on;
                self.settings.save();
                // già lette alla connessione: con Telegram in vista si rinfrescano
                if let (true, Env::Telegram, Some(req)) = (on, self.env, self.req()) {
                    let _ = req.send(Request::NotifyDefaults);
                }
                Task::none()
            }
            Msg::TgSet(set) => {
                if let Some(req) = self.req() {
                    let _ = req.send(Request::TgSet(set));
                    self.app.status = tr("salvo…").into();
                }
                Task::none()
            }
            Msg::MyPhoto(code) => {
                self.settings.my_photo = code.into();
                self.settings.save();
                Task::none()
            }
            Msg::Unblock(peer_ref, peer) => {
                if let Some(req) = self.req() {
                    let _ = req.send(Request::Block { peer_ref, peer, blocked: false });
                    self.app.status = tr("sblocco l'utente…").into();
                }
                Task::none()
            }
            Msg::CallVideo(env, on) => self.in_env(env, move |g| {
                if let Some(req) = g.req() {
                    let _ = req.send(Request::CallVideo(on));
                }
                Task::none()
            }),
            Msg::Quit => {
                self.ring = None;
                notify::dismiss_call();
                net::shutdown_calls();
                return iced::exit();
            }
            Msg::SetTheme(choice) => {
                // il tema vale solo per lo stile in uso
                *self.settings.active_theme_mut() = choice;
                apply_theme(choice);
                self.theme_stamp = style::omarchy_stamp();
                self.settings.save();
                Task::none()
            }
            Msg::Scale(f) => {
                self.settings.scale = round_scale(f);
                self.settings.save();
                Task::none()
            }
            Msg::Font(pick) => {
                self.settings.font = match pick {
                    fonts::FontPick::Default => None,
                    fonts::FontPick::Family { name, .. } => Some(name),
                };
                fonts::apply(self.settings.font.as_deref(), self.settings.font_weight);
                self.settings.save();
                Task::none()
            }
            Msg::FontWeight(weight) => {
                self.settings.font_weight = weight;
                fonts::apply(self.settings.font.as_deref(), weight);
                self.settings.save();
                Task::none()
            }
            Msg::TextScale(f) => {
                self.settings.text_scale = round_scale(f);
                style::set_text_scale(self.settings.text_scale);
                self.settings.save();
                Task::none()
            }
            Msg::Halo(f) => {
                self.settings.halo = (f * 10.0).round() / 10.0;
                self.settings.save();
                Task::none()
            }
            Msg::FontsLoaded => Task::none(),
            Msg::LibsDue if self.settings.lib_updates && self.libs.due() => self.check_libs(false),
            Msg::LibsDue => Task::none(),
            Msg::LibsCheck => self.check_libs(true),
            Msg::LibsChecked(res, asked) => {
                self.libs_busy = false;
                match *res {
                    Ok(state) => {
                        self.libs = state;
                        let news = self.libs.take_news();
                        self.libs.save();
                        // con la pagina davanti le novità si vedono già lì
                        if !news.is_empty() && !asked {
                            let list: Vec<String> =
                                news.iter().map(|l| format!("{}: {} → {}", l.label(), l.current, l.latest)).collect();
                            notify::info(tr("Librerie nuove per Rondine"), &list.join("\n"));
                        }
                    }
                    // da solo riprova fra un'ora, senza disturbare
                    Err(e) if asked => self.app.status = e,
                    Err(_) => {}
                }
                Task::none()
            }
            Msg::LibsAuto(on) => {
                self.settings.lib_updates = on;
                self.settings.save();
                Task::none()
            }
            Msg::EnvRail(on) => {
                self.settings.env_rail = on;
                self.settings.save();
                Task::none()
            }
            Msg::RailEnv(env) => {
                self.show_settings = false;
                self.show_starred = false;
                if self.feed() {
                    // la mia foto segue il servizio scelto, con la sua animazione
                    self.swap_from = ui::rail_pick(self).0;
                    self.rail_env = env;
                    self.kick_swap();
                    Task::none()
                } else {
                    match env {
                        Some(e) => self.switch_env(e),
                        None => Task::none(),
                    }
                }
            }
            Msg::MyAccount => {
                let open = if self.show_settings { Task::none() } else { self.handle(Msg::ToggleSettings) };
                Task::batch([open, self.handle(Msg::Page(SettingsPage::Account))])
            }
            Msg::InfoMore => {
                self.info_more = !self.info_more;
                Task::none()
            }
            Msg::FocusSearch => {
                self.show_archived = false;
                return operation::focus(SEARCH);
            }
            Msg::NewChat(env) => {
                if let Some(env) = env {
                    let _ = self.switch_env(env);
                }
                let Some(req) = self.req() else {
                    return Task::none();
                };
                self.show_settings = false;
                self.show_starred = false;
                self.forwarding = None;
                self.show_new = true;
                self.new_filter.clear();
                self.app.found = None;
                let _ = req.send(Request::People { query: String::new() });
                return operation::focus(NEW_SEARCH);
            }
            Msg::NewFilter(s) => {
                self.new_filter = s;
                Task::none()
            }
            Msg::FindPeople => {
                let query = self.new_filter.trim().to_string();
                if let (false, Some(req)) = (query.is_empty(), self.req()) {
                    self.app.status = trf!("cerco «{}»…", query);
                    self.app.found = None;
                    let _ = req.send(Request::People { query });
                }
                Task::none()
            }
            Msg::OpenPerson(pid) => {
                let a = &self.app;
                let known = a.contacts.iter().any(|d| d.peer_id == pid);
                let who = a
                    .found
                    .iter()
                    .flat_map(|(_, l)| l)
                    .chain(a.people.iter().flatten())
                    .chain(a.open.and_then(|o| a.members.get(&o)).iter().flat_map(|m| m.list.iter().map(|m| &m.dialog)))
                    .find(|d| d.peer_id == pid)
                    .cloned();
                if let (false, Some(d)) = (known, who) {
                    let at = self.app.contacts.iter().take_while(|c| c.pinned).count();
                    self.app.contacts.insert(at, d);
                }
                self.open_chat(pid)
            }
            Msg::ChatSearch => {
                self.app.search_results = None;
                if self.chat_search.take().is_some() || self.app.current_chat().is_none() {
                    return operation::focus(COMPOSE);
                }
                self.show_settings = false;
                self.show_starred = false;
                self.show_new = false;
                self.chat_search = Some(String::new());
                return operation::focus(CHAT_SEARCH);
            }
            Msg::ChatSearchText(s) => {
                if self.chat_search.is_some() {
                    self.chat_search = Some(s);
                    self.app.search_results = None;
                }
                Task::none()
            }
            Msg::ChatSearchGo => {
                let query = self.chat_search.as_deref().unwrap_or("").trim().to_string();
                if let (false, Some(chat), Some(req)) = (query.is_empty(), self.app.current_chat(), self.req()) {
                    let _ = req.send(Request::Search { peer_ref: chat.peer_ref, query: query.clone() });
                    self.app.status = trf!("cerco «{}»…", query);
                }
                Task::none()
            }
            Msg::ChatSearchHit(id) => {
                self.jump = Some(id);
                self.continue_jump()
            }
            Msg::AllMembers => {
                self.all_members = !self.all_members;
                Task::none()
            }
            Msg::RecStart => {
                if self.active_call().is_some_and(|(_, c)| c.uses_mic()) {
                    self.app.status = tr("microfono in uso nella chiamata").into();
                    return Task::none();
                }
                if let (None, Some(chat)) = (&self.rec, self.app.current_chat().map(|c| c.peer_ref)) {
                    match rec::Recording::start(self.env, chat) {
                        Ok(r) => {
                            self.app.status.clear();
                            self.rec = Some(r);
                        }
                        Err(e) => self.app.status = e,
                    }
                }
                Task::none()
            }
            Msg::RecCancel => {
                self.rec = None;
                Task::none()
            }
            Msg::RecSend => {
                let Some(r) = self.rec.take() else {
                    return Task::none();
                };
                let reply_to = self.app.replying.take();
                // ffmpeg ci mette un attimo a chiudere il file: fuori dall'interfaccia
                let (tx, rx) = iced::futures::channel::oneshot::channel();
                std::thread::spawn(move || {
                    let _ = tx.send(r.finish(reply_to));
                });
                Task::perform(rx, |res| Msg::Recorded(res.unwrap_or_else(|e| Err(e.to_string()))))
            }
            Msg::Recorded(Err(e)) => {
                self.app.status = e;
                Task::none()
            }
            Msg::Recorded(Ok(v)) => self.in_env(v.env, move |g| {
                if let Some(req) = g.req() {
                    g.app.uploading = Some(tr("messaggio vocale").into());
                    let kind = SendKind::Voice { path: v.path.display().to_string(), seconds: v.seconds, wave: v.wave };
                    let job = SendJob { peer: v.chat, peer_id: v.chat.id, kind, reply_to: v.reply_to };
                    let _ = req.send(Request::Send(job));
                }
                Task::none()
            }),
            Msg::LowPower(on) => {
                self.settings.low_power = on;
                style::set_low(on);
                imgcache::set_low(on);
                self.settings.save();
                let prefs = self.settings.media_prefs();
                self.app.media_prefs = prefs;
                if let Some(p) = &mut self.parked {
                    p.app.media_prefs = prefs;
                }
                if on {
                    // i fotogrammi già decodificati sono la memoria più grossa
                    self.anims.clear();
                    self.anim_order.clear();
                    self.anim_busy.clear();
                    self.anim_visible.clear();
                }
                self.app.status = tr("il disegno cambia dal prossimo avvio").into();
                Task::none()
            }
            Msg::ShowOnline(on) => {
                self.settings.show_online = on;
                self.settings.save();
                self.send_presence();
                Task::none()
            }
            Msg::ShowTyping(on) => {
                self.settings.show_typing = on;
                self.settings.save();
                if !on {
                    self.stop_typing();
                }
                Task::none()
            }
            Msg::EnvMark(m, on) => {
                self.settings.set_mark(m, on);
                self.settings.save();
                // il segno «tema» cambia stile e tema subito
                apply_theme(self.settings.active_theme());
                self.theme_stamp = style::omarchy_stamp();
                Task::none()
            }
            Msg::Unified(on) => {
                // si parte dal tema che si sta guardando
                if on {
                    self.settings.theme_mix = self.settings.active_theme();
                }
                self.settings.unified = on;
                self.settings.save();
                apply_theme(self.settings.active_theme());
                self.theme_stamp = style::omarchy_stamp();
                Task::none()
            }
            Msg::InEnv(env, m) => match *m {
                // aprire una chat (o eliminarla, con la conferma) porta
                // nel suo ambiente; il resto si fa dietro le quinte
                m @ (Msg::Open(_) | Msg::MenuDelete(_)) => {
                    let before = self.app.open.map(|id| (self.env, id));
                    let target_pid = match m {
                        Msg::Open(pid) => Some(pid),
                        _ => None,
                    };
                    let switch = self.switch_env(env);
                    let then = self.update(m);
                    if let (Some(b), Some(pid)) = (before, target_pid) {
                        if b != (env, pid) {
                            self.prev_chat = Some(b);
                        }
                    }
                    Task::batch([switch, then])
                }
                m => self.in_env(env, |g| g.update(m)),
            },
            Msg::Gpu(on) => {
                self.settings.gpu = on;
                self.settings.save();
                self.app.status = tr("vale dal prossimo avvio").into();
                Task::none()
            }
            Msg::LinksInApp(on) => {
                self.settings.links_in_app = on;
                self.settings.save();
                Task::none()
            }
            Msg::TgHandler => {
                if !settings::set_tg_handler() {
                    self.app.status = tr("xdg-mime non ha funzionato").into();
                }
                self.tg_handler = settings::tg_handler();
                Task::none()
            }
            Msg::Join => {
                if let (Some((hash, title, _)), Some(req)) = (self.app.invite.take(), self.req()) {
                    let _ = req.send(Request::Join(hash));
                    self.app.status = trf!("entro in «{}»…", title);
                }
                Task::none()
            }
            Msg::OpenComments(id) => {
                if let (Some(chat), Some(req)) = (self.app.current_chat(), self.req()) {
                    let (peer_ref, peer) = (chat.peer_ref, chat.peer_id);
                    self.app.comments = Some((peer, id, None));
                    self.show_info = false;
                    let _ = req.send(Request::Comments { peer_ref, peer, id });
                }
                Task::none()
            }
            Msg::CloseComments => {
                self.app.comments = None;
                Task::none()
            }
            Msg::CommentDraft(s) => {
                self.comment_draft = s;
                Task::none()
            }
            Msg::SendComment => {
                let text = self.comment_draft.trim().to_string();
                let Some((_, _, Some(Ok(c)))) = &self.app.comments else {
                    return Task::none();
                };
                if text.is_empty() {
                    return Task::none();
                }
                if let Some(req) = self.req() {
                    let job = rondine::send::SendJob {
                        peer: c.group,
                        peer_id: c.group.id,
                        kind: rondine::send::SendKind::Text(text),
                        reply_to: Some(c.root),
                    };
                    let _ = req.send(Request::Send(job));
                    self.comment_draft.clear();
                }
                Task::none()
            }
            Msg::ToggleInfo => {
                self.show_info = !self.show_info && self.app.open.is_some();
                if self.show_info {
                    self.show_settings = false;
                    self.load_info(true);
                }
                Task::none()
            }
            Msg::InfoTab(tab) => {
                self.info_tab = tab;
                self.load_info(false);
                Task::none()
            }
            Msg::AskBlock(on) => {
                self.confirm = Some(Confirm::Block(on));
                Task::none()
            }
            Msg::AskDeleteChat => {
                self.revoke = false;
                self.confirm = Some(Confirm::DeleteChat);
                Task::none()
            }
            Msg::Revoke(on) => {
                self.revoke = on;
                Task::none()
            }
            Msg::ConfirmYes if matches!(self.confirm, Some(Confirm::EndSession(_) | Confirm::ClearCache(_))) => {
                match self.confirm.take() {
                    Some(Confirm::EndSession(hash)) => {
                        if let Some(req) = self.req() {
                            let _ = req.send(Request::EndSession(hash));
                            self.app.status = tr("chiudo la sessione…").into();
                        }
                    }
                    Some(Confirm::ClearCache(kind)) => self.clear_cache(kind),
                    _ => {}
                }
                Task::none()
            }
            Msg::ConfirmYes => {
                let what = self.confirm.take();
                let chat = self.app.current_chat().map(|c| (c.peer_ref, c.peer_id));
                if let (Some(what), Some((peer_ref, peer)), Some(req)) = (what, chat, self.req()) {
                    match what {
                        Confirm::Block(blocked) => {
                            let _ = req.send(Request::Block { peer_ref, peer, blocked });
                            self.app.status = if blocked { tr("blocco l'utente…") } else { tr("sblocco l'utente…") }.into();
                        }
                        Confirm::DeleteChat => {
                            let _ = req.send(Request::DeleteChat { peer_ref, peer, revoke: self.revoke });
                            self.app.status = tr("elimino la chat…").into();
                            self.show_info = false;
                            notify::dismiss(peer);
                        }
                        Confirm::EndSession(_) | Confirm::ClearCache(_) => {}
                    }
                }
                Task::none()
            }
            Msg::Key(keyboard::Event::KeyPressed { key, modifiers, .. }) => {
                if let Some(p) = &mut self.emoji_pop {
                    use keyboard::key::Named;
                    match key {
                        keyboard::Key::Named(Named::ArrowUp) => p.step(false),
                        keyboard::Key::Named(Named::ArrowDown) => p.step(true),
                        keyboard::Key::Named(Named::Tab) => {
                            let i = p.sel;
                            return self.pick_emoji(i);
                        }
                        keyboard::Key::Named(Named::Escape) => self.emoji_pop = None,
                        _ => {}
                    }
                } else if key == keyboard::Key::Named(keyboard::key::Named::Escape) {
                    self.cancel();
                }
                // Ctrl+1 / Ctrl+2: Telegram o WhatsApp, anche senza la barra
                match key.as_ref() {
                    keyboard::Key::Character("1") if modifiers.command() => self.switch_env(Env::Telegram),
                    keyboard::Key::Character("2") if modifiers.command() => self.switch_env(Env::WhatsApp),
                    _ => Task::none(),
                }
            }
            Msg::Key(_) => Task::none(),
        };
        self.after_change();
        // un link risolto: la chat si apre appena è nella lista
        if let Some((pid, post)) = self.app.link_open {
            if self.app.contacts.iter().any(|c| model::same_peer(c.peer_id, pid)) {
                self.app.link_open = None;
                self.show_settings = false;
                let open = self.open_chat(pid);
                self.app.msg_cursor = post;
                return Task::batch([task, open]);
            }
        }
        task
    }

    /// Un link Telegram: le chat private si cercano fra le proprie, il
    /// resto lo risolve il worker (username, inviti).
    fn follow(&mut self, link: links::TgLink) {
        if let links::TgLink::Private { channel, post } = link {
            let pid = links::channel_chat(channel);
            match pid.filter(|p| self.app.contacts.iter().any(|c| model::same_peer(c.peer_id, *p))) {
                Some(p) => self.app.link_open = Some((p, post)),
                None => self.app.status = tr("link a una chat privata che non è fra le tue").into(),
            }
            return;
        }
        if let Some(req) = self.req() {
            let _ = req.send(Request::Link(link));
            self.app.status = tr("apro il link…").into();
        }
    }

    /// Link da fuori (argomento o altra istanza): come un click in chat,
    /// ma sempre dentro Rondine.
    fn external_link(&mut self, url: String) {
        if self.link.is_none() {
            self.pending_links.push(url);
            return;
        }
        match links::parse_link(&url) {
            Some(link) => self.follow(link),
            None => self.app.status = trf!("link non riconosciuto: {}", url),
        }
    }

    /// Esc o ✕: chiude il primo pannello o annulla l'azione in corso.
    fn cancel(&mut self) {
        if self.viewer.take().is_some() {
            return;
        }
        if self.confirm.take().is_some() {
            return;
        }
        if self.chat_menu.take().is_some() || self.strip.take().is_some() {
            return;
        }
        if std::mem::take(&mut self.show_starred) {
            return;
        }
        if self.forwarding.is_none() && !self.show_settings && std::mem::take(&mut self.show_new) {
            return;
        }
        if self.rec.take().is_some() {
            return;
        }
        if self.forwarding.is_none() && !self.show_settings && self.chat_search.take().is_some() {
            self.app.search_results = None;
            self.app.status.clear();
            return;
        }
        if self.forwarding.take().is_some() {
            return;
        }
        if self.show_settings {
            self.show_settings = false;
            return;
        }
        if self.show_info {
            self.show_info = false;
            return;
        }
        let a = &mut self.app;
        if a.invite.take().is_some() {
        } else if a.show_sticker {
            a.show_sticker = false;
        } else if a.del_arm {
            a.disarm_delete();
        } else if a.editing.take().is_some() {
            a.compose.clear();
        } else if a.replying.take().is_some() {
        } else if a.pending_photo.is_some() || a.pending_file.is_some() {
            a.discard_pending_photo();
        } else {
            a.msg_cursor = None;
        }
        a.status.clear();
    }

    /// La riga `id` della chat aperta: dalla cronologia o dai contenuti
    /// condivisi della scheda (media vecchi non ancora caricati).
    fn row_media<T>(&self, id: i32, f: impl Fn(&model::RowKind) -> Option<T>) -> Option<T> {
        let peer = self.app.open?;
        self.app
            .open_history()
            .and_then(|ring| ring.iter().find(|r| r.id == id))
            .or_else(|| {
                self.app
                    .shared
                    .iter()
                    .filter(|((p, _), _)| *p == peer)
                    .flat_map(|(_, items)| items.iter().map(|it| &it.row))
                    .find(|r| r.id == id)
            })
            .and_then(|r| f(&r.kind))
    }

    /// Salva la configurazione della traduzione (file 0600, con le chiavi).
    fn save_translate(&mut self) {
        self.app.tr_test = None;
        if let Err(e) = self.app.translate.save() {
            self.app.status = trf!("traduzione: {}", e);
        }
    }

    /// Le preferenze dei media cambiate: salvate e passate allo stato.
    fn media_changed(&mut self) -> Task<Msg> {
        self.settings.save();
        self.app.media_prefs = self.settings.media_prefs();
        Task::none()
    }

    /// Di nuovo sulla finestra: si rileggono la chat aperta e le liste, caso
    /// mai gli update live ne avessero persi. Col fuoco che segue il mouse
    /// succede di continuo, quindi non più di tanto spesso.
    fn refresh_chats(&mut self) {
        let due = |at: Option<std::time::SystemTime>, secs: u64| {
            // orologio spostato indietro: meglio rileggere
            at.is_none_or(|t| t.elapsed().map_or(true, |d| d.as_secs() >= secs))
        };
        let (chat, list) = (due(self.chat_read_at, 3), due(self.list_read_at, 60));
        let now = std::time::SystemTime::now();
        let parked = self.parked.as_mut().map(|p| (&mut p.app, &p.link));
        for (app, link) in std::iter::once((&mut self.app, &self.link)).chain(parked) {
            // senza rete ci pensa il ritorno in linea
            let Some(link) = link.as_ref().filter(|_| app.net != rondine::send::Net::Connecting) else {
                continue;
            };
            if list {
                let _ = link.req.send(Request::Dialogs);
                self.list_read_at = Some(now);
            }
            if chat {
                app.refresh_open(&link.req);
                self.chat_read_at = Some(now);
            }
        }
    }

    /// Riapplica il tema Omarchy se è cambiato sul disco.
    fn recheck_theme(&mut self) {
        let stamp = style::omarchy_stamp();
        if stamp != self.theme_stamp {
            self.theme_stamp = stamp;
            apply_theme(self.settings.active_theme());
        }
    }

    /// Guarda se sono uscite librerie nuove, fuori dal thread della GUI.
    fn check_libs(&mut self, asked: bool) -> Task<Msg> {
        if std::mem::replace(&mut self.libs_busy, true) {
            return Task::none();
        }
        let state = self.libs.clone();
        let job = async move {
            tokio::task::spawn_blocking(move || rondine::updates::check(state)).await.unwrap_or_else(|e| Err(e.to_string()))
        };
        Task::perform(job, move |res| Msg::LibsChecked(Box::new(res), asked))
    }

    fn measure_cache(&mut self) {
        for (i, kind) in [CacheKind::Media, CacheKind::Avatars, CacheKind::Temp].into_iter().enumerate() {
            self.cache_usage[i] = rondine::loader::dir_usage(&kind.dir());
        }
    }

    /// Svuota una parte della cache; quello che serve si riscarica.
    fn clear_cache(&mut self, kind: CacheKind) {
        let a = &mut self.app;
        match kind {
            CacheKind::Media => {
                rondine::loader::clear_dir(&kind.dir());
                a.previews.clear();
                a.failed.clear();
            }
            CacheKind::Avatars => {
                rondine::loader::clear_dir(&kind.dir());
                a.avatars.clear();
                a.avatar_asked.clear();
            }
            CacheKind::Temp => {
                // un invio o un allegato in attesa usano i temporanei
                if a.uploading.is_some() || a.pending_photo.is_some() {
                    a.status = tr("c'è un invio in corso: riprova dopo").into();
                    return;
                }
                rondine::loader::clear_dir(&kind.dir());
            }
        }
        imgcache::clear();
        a.status = tr("cache svuotata").into();
        self.measure_cache();
    }

    /// Chiede la scheda della chat aperta e i contenuti della scheda scelta;
    /// `fresh`: all'apertura si rileggono anche quelli già in memoria.
    fn load_info(&mut self, fresh: bool) {
        let (Some(chat), Some(req)) = (self.app.current_chat(), self.req()) else {
            return;
        };
        let (peer_ref, peer) = (chat.peer_ref, chat.peer_id);
        let members = chat.is_group && !chat.broadcast && peer != model::WA_STATUS;
        if fresh {
            let _ = req.send(Request::Info { peer_ref, peer });
            if members {
                let _ = req.send(Request::Members { peer_ref, peer });
            }
            self.app.shared_asked.retain(|(p, _)| *p != peer);
        }
        if self.app.shared_asked.insert((peer, self.info_tab)) {
            let _ = req.send(Request::Shared { peer_ref, peer, tab: self.info_tab });
        }
    }

    /// dopo ogni messaggio: pagine vecchie, citazioni, anteprime da convertire
    fn after_change(&mut self) {
        let Some(link) = &self.link else {
            return;
        };
        let req = link.req.clone();
        self.app.request_older(&req);
        self.app.request_quoted(&req);
        self.app.request_avatars(&req);
        self.app.refresh_preview_queue(&req);
        self.app.flush_translations(&req);
        if self.app.show_sticker && self.app.set_level {
            if let Some(docs) = self.app.open_set.and_then(|id| self.app.set_docs.get(&id)).cloned() {
                self.app.ensure_previews(&req, docs.iter());
            }
        }
    }

    /// Porta al messaggio `self.jump`: se è già in memoria ne cerca la
    /// posizione, sennò carica pagine più vecchie finché non arriva (o
    /// finisce la cronologia).
    fn continue_jump(&mut self) -> Task<Msg> {
        let Some(id) = self.jump else {
            return Task::none();
        };
        let Some(peer) = self.app.open else {
            self.jump = None;
            return Task::none();
        };
        if self.app.open_history().is_some_and(|ring| ring.iter().any(|r| r.id == id)) {
            self.jump = None;
            return selector::find(selector::id(format!("msg-{id}"))).then(move |item| {
                selector::find(selector::id(HISTORY)).map(move |history| Msg::Jumped(id, item.clone(), history))
            });
        }
        if self.app.older_done.contains(&peer) {
            self.jump = None;
            self.app.status = tr("messaggio troppo indietro: non è fra quelli caricati").into();
        } else if !self.app.older_busy.contains(&peer) {
            self.app.want_older = true;
            if let Some(req) = self.req() {
                self.app.request_older(&req);
            }
        }
        Task::none()
    }

    /// la cronologia è ancorata in fondo: l'offset 0 (START) è l'ultimo
    /// messaggio, END sarebbe la cima
    fn snap_bottom(&mut self) -> Task<Msg> {
        self.at_bottom = true;
        operation::snap_to(HISTORY, scrollable::RelativeOffset::START)
    }

    fn on_net(&mut self, ev: NetEvent) -> Task<Msg> {
        match ev {
            NetEvent::Status(step, s) => {
                self.phase = Phase::Connecting(step, s);
                Task::none()
            }
            NetEvent::Settled => {
                self.app.avatars_hold = false;
                Task::done(Msg::LibsDue)
            }
            NetEvent::Failed(e) => {
                self.phase = Phase::Failed(e);
                if self.env == Env::WhatsApp {
                    self.wa_since = None;
                }
                Task::none()
            }
            NetEvent::Login(l) => {
                self.phase = Phase::Login(l);
                operation::focus(LOGIN_FIELD)
            }
            NetEvent::Pair(p) => {
                // WhatsApp ha risposto: niente avviso di attesa
                self.wa_since = None;
                match p {
                    Pairing::Qr(qr) => {
                        self.phase = Phase::Pairing { qr: iced::widget::qr_code::Data::new(qr).ok(), code: None }
                    }
                    Pairing::Code(code) => self.phase = Phase::Pairing { qr: None, code: Some(code) },
                    Pairing::Paired => {
                        self.phase = Phase::Connecting(1, tr("Abbinato! Scarico le chat dal telefono…").into())
                    }
                    // durante l'abbinamento resta il QR; prima, la riga di stato
                    Pairing::Status(s) => {
                        if !matches!(self.phase, Phase::Pairing { .. }) {
                            self.phase = Phase::Connecting(0, s);
                        }
                    }
                }
                Task::none()
            }
            NetEvent::Ready { link, contacts, me } => {
                if self.env == Env::WhatsApp {
                    self.wa_since = None;
                }
                self.app.contacts = contacts;
                self.app.me = me;
                // online come la finestra (e come vuole l'impostazione)
                let _ = link.req.send(Request::Presence(self.focused && self.settings.show_online));
                self.link = Some(link);
                self.phase = Phase::Ready;
                for url in std::mem::take(&mut self.pending_links) {
                    self.external_link(url);
                }
                Task::none()
            }
            NetEvent::Link(url) => {
                self.external_link(url);
                Task::none()
            }
            NetEvent::OpenPeer(pid) => self.open_chat(pid),
            NetEvent::Response(rondine::send::Response::Live(u)) => {
                let Some(link) = &self.link else {
                    return Task::none();
                };
                let req = link.req.clone();
                // messaggio in arrivo: chi e da dove, prima che l'evento sparisca
                let incoming = match &u {
                    model::Live::NewMessage { chat, row, .. } if !row.outgoing => Some((*chat, row.from.clone())),
                    _ => None,
                };
                // letta da un'altra sessione: la notifica non serve più
                let read_elsewhere = match &u {
                    model::Live::ReadInbox { chat, .. } => Some(*chat),
                    _ => None,
                };
                handle_live(&mut self.app, u, &req);
                if let Some((peer, from)) = incoming {
                    self.notify(peer, from);
                }
                if let Some(peer) = read_elsewhere {
                    let read = self
                        .app
                        .contacts
                        .iter()
                        .find(|d| model::same_peer(d.peer_id, peer))
                        .is_some_and(|d| d.unread == 0);
                    if read {
                        notify::dismiss(peer);
                    }
                }
                Task::none()
            }
            NetEvent::Response(r) => {
                let Some(link) = &self.link else {
                    return Task::none();
                };
                let req = link.req.clone();
                if let rondine::send::Response::Clipboard(hit) = &r {
                    match (hit, self.paste_undo.take()) {
                        // il testo l'ha già messo iced nel campo
                        (clipboard::ClipboardHit::Text(_) | clipboard::ClipboardHit::Empty, Some(_)) => {
                            self.app.status.clear();
                            return Task::none();
                        }
                        (_, Some(before)) => self.app.compose = before,
                        (_, None) => {}
                    }
                }
                if matches!(&r, rondine::send::Response::Sent(Ok(_))) {
                    if let Some((peer, id, _)) = self.app.comments {
                        if let Some(chat) = self.app.current_chat().filter(|d| d.peer_id == peer) {
                            let _ = req.send(Request::Comments { peer_ref: chat.peer_ref, peer, id });
                        }
                    }
                }
                // l'esito si vede nell'elenco, non nella riga di stato
                let searched = matches!(
                    &r,
                    rondine::send::Response::Searched { res: Ok(_), .. } | rondine::send::Response::People { res: Ok(_), .. }
                );
                let back_online = matches!(&r, rondine::send::Response::Net(rondine::send::Net::Updating));
                let profile = matches!(&r, rondine::send::Response::Profile(Ok(_)));
                let incoming_call = match &r {
                    rondine::send::Response::Call(model::CallEvent::Incoming { peer, peer_name, video, .. }) => {
                        Some((*peer, peer_name.clone(), *video))
                    }
                    _ => None,
                };
                let is_call_ev = matches!(&r, rondine::send::Response::Call(_));
                // WhatsApp scollegato da qui: si torna alla pagina per collegarlo
                if self.env == Env::WhatsApp && matches!(&r, rondine::send::Response::SessionEnded(Ok(_))) {
                    self.app = new_app(&self.settings);
                    self.link = None;
                    self.phase = Phase::Linking;
                    self.show_settings = false;
                    self.sync_ringtone();
                    return Task::none();
                }
                handle_response(&mut self.app, r, &req);
                // rete tornata: la lista si ricarica da sé, la chat aperta va
                // riletta (senza la finestra davanti, al ritorno)
                if back_online {
                    if self.focused {
                        self.app.refresh_open(&req);
                    } else {
                        self.chat_read_at = None;
                    }
                }
                if is_call_ev {
                    if let Some((peer, name, video)) = incoming_call {
                        if !self.focused || self.background {
                            let icon = self
                                .app
                                .contacts
                                .iter()
                                .find(|d| model::same_peer(d.peer_id, peer))
                                .and_then(|d| d.photo_id)
                                .and_then(|id| self.app.avatars.get(&id))
                                .map(std::path::PathBuf::as_path);
                            let body = if video {
                                tr("Videochiamata in arrivo")
                            } else {
                                tr("Chiamata vocale in arrivo")
                            };
                            notify::show_call(self.env, peer, &name, body, icon);
                        }
                    } else if self.active_call().is_none_or(|(_, c)| c.phase != model::CallPhase::Incoming) {
                        notify::dismiss_call();
                    }
                    self.sync_ringtone();
                }
                if searched {
                    self.app.status.clear();
                    return Task::none();
                }
                if profile {
                    if let Some(p) = &self.app.profile {
                        self.pf = p.clone();
                    }
                }
                // aprire una chat porta già in fondo: chi ha scorso in su resta lì
                if self.at_bottom {
                    return self.snap_bottom();
                }
                Task::none()
            }
        }
    }

    /// Due ambienti, insieme o in due istanze: il marchio e i temi dicono
    /// di quale si tratta.
    /// Il feed unico è attivo: una lista sola con le chat dei due ambienti.
    pub fn feed(&self) -> bool {
        self.settings.mixed() && self.parked.is_some()
    }

    pub fn other_env(&self) -> Env {
        if self.env == Env::Telegram { Env::WhatsApp } else { Env::Telegram }
    }

    pub fn two_envs(&self) -> bool {
        self.parked.is_some() || settings::solo().is_some()
    }

    /// Nome dell'ultima conversazione aperta (se diversa da quella attuale ed esistente).
    pub fn prev_chat_name(&self) -> Option<&str> {
        let (env, pid) = self.prev_chat?;
        if env == self.env && self.app.open == Some(pid) {
            return None;
        }
        let app = if env == self.env {
            &self.app
        } else {
            &self.parked.as_ref()?.app
        };
        app.contacts
            .iter()
            .find(|d| model::same_peer(d.peer_id, pid))
            .map(|d| d.name.as_str())
    }

    /// La chiamata presente in uno dei due ambienti (visibile anche quando si guarda l'altro).
    pub fn active_call(&self) -> Option<(Env, &model::CallInfo)> {
        if let Some(c) = self.app.call.as_ref() {
            return Some((self.env, c));
        }
        self.parked
            .as_ref()
            .and_then(|p| p.app.call.as_ref().map(|c| (self.other_env(), c)))
    }

    /// Allinea la suoneria / il tono di libero allo stato attuale della chiamata.
    fn sync_ringtone(&mut self) {
        use rondine::call_audio::{RingKind, Ringtone};
        let want = match self.active_call().map(|(_, c)| &c.phase) {
            Some(model::CallPhase::Incoming) => Some(RingKind::Incoming),
            Some(model::CallPhase::Ringing) => Some(RingKind::Outgoing),
            _ => None,
        };
        match (want, self.ring.as_ref().map(Ringtone::kind)) {
            (Some(k), Some(cur)) if k == cur => {}
            (Some(k), _) => {
                self.ring = None;
                self.ring = Ringtone::start(k);
            }
            (None, Some(_)) => self.ring = None,
            (None, None) => {}
        }
    }

    /// Passa all'altro ambiente: ognuno tiene le sue chat, il suo stile e
    /// il suo tema; la lista dei messaggi importanti è una sola e viene via.
    fn switch_env(&mut self, to: Env) -> Task<Msg> {
        if to == self.env {
            return Task::none();
        }
        if self.parked.is_none() {
            return Task::none();
        }
        // la foto di adesso sfumerà nella nuova
        self.swap_from = ui::rail_pick(self).0;
        // il «sta scrivendo» va annullato dal servizio a cui è stato mandato
        self.stop_typing();
        let before = self.app.open.map(|id| (self.env, id));
        self.leave_chat();
        self.show_new = false;
        let Some(mut p) = self.parked.take() else {
            return Task::none();
        };
        std::mem::swap(&mut self.app, &mut p.app);
        std::mem::swap(&mut self.link, &mut p.link);
        std::mem::swap(&mut self.phase, &mut p.phase);
        self.app.starred = std::mem::take(&mut p.app.starred);
        // la chat aperta di là non si vede più: i nuovi arrivati contano
        p.app.away = true;
        self.app.away = !self.focused;
        self.parked = Some(p);
        self.env = to;
        let now = std::time::Instant::now();
        self.now = now;
        self.kick_swap();
        if self.show_settings {
            self.kick_page();
        }
        // il profilo di qua è ancora senza foto (chiesto prima di connettersi)
        let incomplete = self.app.profile.as_ref().is_none_or(|p| p.photo.is_none() || p.phone.is_empty());
        if incomplete && !self.app.profile_asked && self.app.profile_tries < 6 {
            if let Some(req) = self.req() {
                self.app.profile_asked = true;
                self.app.profile_tries += 1;
                let _ = req.send(Request::Profile);
            }
        }
        // impostazioni aperte su una pagina che dipende dal servizio: si
        // rilegge quella del servizio arrivato (Sicurezza è solo di Telegram)
        if self.show_settings {
            if self.settings_page == SettingsPage::Security && to != Env::Telegram {
                self.settings_page = SettingsPage::Privacy;
            }
            if self.settings_page == SettingsPage::Links && to != Env::Telegram {
                self.settings_page = SettingsPage::Appearance;
            }
            if matches!(self.settings_page, SettingsPage::Privacy | SettingsPage::Security) {
                if let Some(req) = self.req() {
                    let _ = req.send(if to == Env::Telegram { Request::TgSettings } else { Request::Privacy });
                }
            }
            if self.settings_page == SettingsPage::Account {
                if let Some(p) = &self.app.profile {
                    self.pf = p.clone();
                }
            }
        }
                // le cartelle sono di Telegram: di qua, senza feed unico, non hanno chat
        if matches!(self.chat_filter, ChatFilter::Folder(_)) && to != Env::Telegram && !self.feed() {
            self.chat_filter = ChatFilter::All;
        }
        if let Some(b) = before {
            if self.app.open.map(|id| (self.env, id)) != Some(b) {
                self.prev_chat = Some(b);
            }
        }
        // e quella di qua torna in vista: quanto arrivato intanto è letto
        let back = self.app.current_chat().filter(|d| d.unread > 0).map(|d| d.peer_ref);
        if let (Some(chat), Some(req)) = (back, self.req()) {
            rondine::sync::mark_read(&req, chat);
            if let Some(d) = self.app.contacts.iter_mut().find(|d| model::same_peer(d.peer_id, chat.id)) {
                d.unread = 0;
            }
        }
        self.settings.style = to;
        self.settings.save();
        apply_theme(self.settings.active_theme());
        self.theme_stamp = style::omarchy_stamp();
        let mixed = self.settings.mixed();
        // quello che era aperto riguardava l'altro ambiente
        self.show_info = false;
        self.info_more = false;
        self.show_settings = false;
        self.show_starred = false;
        self.chat_menu = None;
        self.confirm = None;
        self.forwarding = None;
        self.viewer = None;
        // col feed unico la lista (ricerca, archivio) è la stessa
        if !mixed {
            self.show_archived = false;
            self.filter.clear();
        }
        self.snap_bottom()
    }

    /// Esegue `f` sull'ambiente `env`: quello in vista direttamente, l'altro
    /// scambiandolo per un attimo (i task di scorrimento e fuoco si buttano).
    fn in_env(&mut self, env: Env, f: impl FnOnce(&mut Self) -> Task<Msg>) -> Task<Msg> {
        if env == self.env {
            return f(self);
        }
        let Some(mut p) = self.parked.take() else {
            return Task::none();
        };
        std::mem::swap(&mut self.app, &mut p.app);
        std::mem::swap(&mut self.link, &mut p.link);
        std::mem::swap(&mut self.phase, &mut p.phase);
        let (env_was, at_bottom) = (self.env, self.at_bottom);
        self.env = env;
        self.background = true;
        let _ = f(self);
        // nel feed unico le sue chat si vedono: anche qui foto e anteprime
        self.after_change();
        self.background = false;
        self.env = env_was;
        self.at_bottom = at_bottom;
        std::mem::swap(&mut self.app, &mut p.app);
        std::mem::swap(&mut self.link, &mut p.link);
        std::mem::swap(&mut self.phase, &mut p.phase);
        self.parked = Some(p);
        Task::none()
    }

    /// Fa partire lo sfumato della mia foto (da `swap_from` a quella nuova).
    fn kick_swap(&mut self) {
        let now = std::time::Instant::now();
        self.now = now;
        self.swap = iced::Animation::new(false).duration(std::time::Duration::from_millis(260));
        self.swap.go_mut(true, now);
    }

    /// Fa entrare la pagina delle impostazioni con la sua piccola animazione.
    fn kick_page(&mut self) {
        let now = std::time::Instant::now();
        self.now = now;
        self.page_anim = iced::Animation::new(false).duration(std::time::Duration::from_millis(180));
        self.page_anim.go_mut(true, now);
    }

    /// Notifica di un messaggio nuovo: non per le chat silenziate né per
    /// quella aperta mentre la finestra è a fuoco.
    fn notify(&self, peer: ChatId, from: String) {
        // gli stati non suonano, come nell'app
        if !self.settings.notify || peer == model::WA_STATUS || self.app.guests.contains(&peer) || (self.focused && !self.background && self.app.open == Some(peer)) {
            return;
        }
        let Some(d) = self.app.contacts.iter().find(|d| model::same_peer(d.peer_id, peer)) else {
            return;
        };
        // le notifiche predefinite di Telegram per il tipo di chat, se
        // scelto: il silenzio vale solo se la chat non ha una scelta sua
        let by_type = (self.env == Env::Telegram && self.settings.tg_notify)
            .then(|| self.app.notify_defaults.map(|n| n.for_dialog(d)))
            .flatten();
        if d.muted || (!d.mute_set && by_type.is_some_and(|t| t.muted)) {
            return;
        }
        let previews = by_type.is_none_or(|t| t.previews);
        let text = match (&d.last, self.settings.notify_text && previews) {
            (Some(l), true) => l.text.clone(),
            _ => tr("nuovo messaggio").to_string(),
        };
        let body = if d.is_group && !d.broadcast && !from.is_empty() {
            format!("{from}: {text}")
        } else {
            text
        };
        let icon = d.photo_id.and_then(|id| self.app.avatars.get(&id));
        notify::show(self.env, peer, &d.name, &body, icon.map(|p| p.as_path()));
    }

    /// Cambiando chat la ricerca si chiude e un vocale a metà si butta:
    /// non deve finire a un altro.
    fn leave_chat(&mut self) {
        self.rec = None;
        self.chat_search = None;
        self.app.search_results = None;
        self.all_members = false;
    }

    fn open_chat(&mut self, pid: ChatId) -> Task<Msg> {
        notify::dismiss(pid);
        let Some(i) = self.app.contacts.iter().position(|c| model::same_peer(c.peer_id, pid)) else {
            return Task::none();
        };
        self.app.contact_cursor = i;
        self.show_settings = false;
        self.show_new = false;
        self.show_starred = false;
        self.chat_menu = None;
        if self.app.open == Some(pid) {
            return operation::focus(COMPOSE);
        }
        let chat = &self.app.contacts[i];
        let (peer_ref, peer) = (chat.peer_ref, chat.peer_id);
        if let Some(prev) = self.app.open {
            if !model::same_peer(prev, pid) {
                self.prev_chat = Some((self.env, prev));
            }
        }
        self.leave_chat();
        self.click_seq += 1;
        self.hover_msg = None;
        self.strip = None;
        let prev = self.app.open.replace(pid);
        // i sensori della chat vecchia spariscono senza avvisare
        self.anim_visible.clear();
        self.jump = None;
        if let Some(req) = self.req() {
            let _ = req.send(Request::Hist { peer_ref, peer });
            // i messaggi fissati, per la barra sopra la chat
            if self.env == Env::Telegram {
                let _ = req.send(Request::Shared { peer_ref, peer, tab: model::SharedTab::Pinned });
            }
        }
        self.info_more = false;
        let a = &mut self.app;
        a.status = tr("carico la cronologia…").into();
        a.disarm_delete();
        a.msg_cursor = None;
        match prev {
            Some(prev) => a.stash_draft(prev),
            // nessuna chat: non c'è a chi tenerlo
            None => {
                a.editing = None;
                a.discard_pending_photo();
            }
        }
        a.restore_draft(pid);
        a.show_sticker = false;
        self.confirm = None;
        if self.show_info {
            self.load_info(true);
        }
        Task::batch([self.snap_bottom(), operation::focus(COMPOSE).chain(operation::move_cursor_to_end(COMPOSE))])
    }

    /// Mette l'emoji proposta `i` al posto del nome.
    fn pick_emoji(&mut self, i: usize) -> Task<Msg> {
        let Some((text, at)) = self.emoji_pop.take().and_then(|p| p.accept(i)) else {
            return Task::none();
        };
        self.app.compose = text;
        self.typed();
        operation::focus(COMPOSE).chain(operation::move_cursor_to(COMPOSE, at))
    }

    /// Invio nel campo di scrittura: foto in attesa, modifica o testo nuovo.
    /// Online sui due servizi: con la finestra davanti, se si vuole farsi
    /// vedere. (Su WhatsApp, da «non disponibile», non arriva nemmeno
    /// l'online degli altri.)
    fn send_presence(&self) {
        let on = self.focused && self.settings.show_online;
        for l in self.link.iter().chain(self.parked.as_ref().and_then(|p| p.link.as_ref())) {
            let _ = l.req.send(Request::Presence(on));
        }
    }

    /// Un tasto nel campo: «sta scrivendo» alla chat aperta, ripetuto
    /// ogni 4 s (Telegram lo fa scadere dopo 6); campo vuoto: smesso.
    fn typed(&mut self) {
        self.last_key = std::time::Instant::now();
        if self.app.compose.trim().is_empty() {
            self.stop_typing();
            return;
        }
        let Some(peer) = self.app.current_chat().map(|c| c.peer_ref) else { return };
        if !self.settings.show_typing || self.app.editing.is_some() {
            return;
        }
        let fresh = self
            .typing_sent
            .is_some_and(|(p, at)| p.id == peer.id && at.elapsed().as_secs() < 4);
        if fresh {
            return;
        }
        if self.typing_sent.is_some_and(|(p, _)| p.id != peer.id) {
            self.stop_typing();
        }
        if let Some(req) = self.req() {
            let _ = req.send(Request::Typing { peer_ref: peer, on: true });
            self.typing_sent = Some((peer, std::time::Instant::now()));
        }
    }

    fn stop_typing(&mut self) {
        let Some((peer, _)) = self.typing_sent.take() else { return };
        if let Some(req) = self.req() {
            let _ = req.send(Request::Typing { peer_ref: peer, on: false });
        }
    }

    fn submit(&mut self) -> Task<Msg> {
        self.stop_typing();
        let Some(req) = self.req() else {
            return Task::none();
        };
        let Some((peer, peer_id)) = self.app.current_chat().map(|c| (c.peer_ref, c.peer_id)) else {
            return Task::none();
        };
        let a = &mut self.app;
        let kind = if let Some(path) = a.pending_photo.take() {
            a.status.clear();
            a.uploading = Some(tr("immagine dagli appunti").into());
            SendKind::Photo { path, caption: std::mem::take(&mut a.compose) }
        } else if let Some(path) = a.pending_file.take() {
            a.status.clear();
            a.uploading = path.file_name().map(|n| n.to_string_lossy().into_owned());
            SendKind::File { path: path.display().to_string(), caption: std::mem::take(&mut a.compose) }
        } else if let Some(id) = a.editing {
            if a.compose.trim().is_empty() {
                a.status = tr("testo vuoto: niente da modificare").into();
                return Task::none();
            }
            a.editing = None;
            a.status = tr("salvo la modifica…").into();
            SendKind::EditText { id, text: std::mem::take(&mut a.compose) }
        } else if !a.compose.trim().is_empty() {
            a.status = tr("invio…").into();
            SendKind::Text(std::mem::take(&mut a.compose))
        } else {
            return Task::none();
        };
        let reply_to = match kind {
            SendKind::EditText { .. } => None,
            _ => a.replying.take(),
        };
        let _ = req.send(Request::Send(SendJob { peer, peer_id, kind, reply_to }));
        self.snap_bottom()
    }
}
