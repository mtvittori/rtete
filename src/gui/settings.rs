//! Impostazioni della GUI, salvate in `<config>/rondine/gui.conf`
//! (~/.config su Linux, %APPDATA% su Windows) come righe `chiave = valore`.

use std::path::PathBuf;

use rondine::i18n::{self, Lang};

/// La lingua dell'interfaccia: quella del sistema o una scelta.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct LangChoice(pub Option<Lang>);

impl LangChoice {
    pub fn resolve(self) -> Lang {
        self.0.unwrap_or_else(i18n::detect)
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ThemeChoice {
    /// i colori del tema Omarchy corrente, aggiornati al cambio tema
    Omarchy,
    /// la palette scura di Rondine
    Rondine,
    /// il verde di WhatsApp
    WhatsApp,
    /// il tema chiaro di Telegram
    TelegramLight,
    /// nero puro, per gli schermi OLED
    Black,
    /// grigio scuro neutro
    Graphite,
    /// chiaro, color carta
    Sepia,
}

impl ThemeChoice {
    fn code(self) -> &'static str {
        match self {
            ThemeChoice::Omarchy => "omarchy",
            ThemeChoice::Rondine => "rondine",
            ThemeChoice::WhatsApp => "whatsapp",
            ThemeChoice::TelegramLight => "telegram_chiaro",
            ThemeChoice::Black => "nero",
            ThemeChoice::Graphite => "grafite",
            ThemeChoice::Sepia => "sepia",
        }
    }

    fn from_code(v: &str) -> Option<Self> {
        match v {
            "omarchy" => Some(ThemeChoice::Omarchy),
            "rondine" | "rtete" => Some(ThemeChoice::Rondine),
            "whatsapp" => Some(ThemeChoice::WhatsApp),
            "telegram_chiaro" => Some(ThemeChoice::TelegramLight),
            "nero" => Some(ThemeChoice::Black),
            "grafite" => Some(ThemeChoice::Graphite),
            "sepia" => Some(ThemeChoice::Sepia),
            _ => None,
        }
    }
}

/// L'ambiente (Telegram o WhatsApp) e con esso la disposizione
/// dell'interfaccia; ognuno ricorda il suo tema.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum UiStyle {
    Telegram,
    WhatsApp,
}

/// Col feed unico: come si vede di che servizio è la chat aperta.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum EnvMark {
    /// l'etichetta col logo accanto al nome
    Chip,
    /// la barra in alto col colore del servizio
    Bar,
    /// le mie bolle col colore del servizio
    Bubbles,
    /// i colori (il tema) del servizio, come con gli ambienti separati
    Theme,
}

impl EnvMark {
    pub const ALL: [EnvMark; 4] = [EnvMark::Chip, EnvMark::Bar, EnvMark::Bubbles, EnvMark::Theme];

    fn bit(self) -> u8 {
        1 << self as u8
    }

    fn code(self) -> &'static str {
        match self {
            EnvMark::Chip => "etichetta",
            EnvMark::Bar => "barra",
            EnvMark::Bubbles => "bolle",
            EnvMark::Theme => "tema",
        }
    }

    fn from_code(v: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.code() == v)
    }
}

#[derive(Clone, Debug)]
pub struct Settings {
    pub style: UiStyle,
    /// il tema dello stile Telegram
    pub theme: ThemeChoice,
    /// il tema dello stile WhatsApp
    pub theme_wa: ThemeChoice,
    /// chat preferite (id Bot API), per il filtro «Preferite»
    pub favorites: Vec<i64>,
    /// scala dell'interfaccia (testo e spazi)
    pub scale: f32,
    /// il font dell'interfaccia (nome della famiglia), `None` = quello predefinito dell'app
    pub font: Option<String>,
    /// lo spessore del testo normale, da 100 a 900 (400 = normale)
    pub font_weight: u16,
    /// la scala del solo testo (1.0 = invariata), da 0.70 a 1.60
    pub text_scale: f32,
    /// i link t.me / tg:// si aprono in Rondine invece che nel browser
    pub links_in_app: bool,
    /// disegno con la GPU (wgpu) invece che in software (tiny-skia)
    pub gpu: bool,
    /// notifiche desktop dei messaggi nuovi
    pub notify: bool,
    /// il testo del messaggio nella notifica (altrimenti solo «nuovo messaggio»)
    pub notify_text: bool,
    /// chiudere la finestra lascia Rondine attiva, con l'icona nella barra
    pub background: bool,
    /// anteprime delle foto scaricate da sole (altrimenti al click)
    pub auto_photos: bool,
    /// miniature dei video
    pub video_thumbs: bool,
    /// foto profilo nella lista chat
    pub avatars: bool,
    /// lato delle foto in chat, in punti
    pub photo_px: u16,
    /// tetto della cache di foto e sticker, in MB (sfoltita all'avvio)
    pub cache_mb: u32,
    pub lang: LangChoice,
    /// la barra a sinistra per passare tra Telegram e WhatsApp
    pub env_rail: bool,
    /// feed unico: le chat dei due ambienti in una lista sola, con uno
    /// stile e un tema soli (i suoi)
    pub unified: bool,
    /// col feed unico, i segni del servizio della chat aperta (uno o più
    /// insieme, un bit per `EnvMark`)
    env_marks: u8,
    /// col feed unico e i colori del servizio: la disposizione fissa
    /// (sempre Telegram o sempre WhatsApp), o `None` se segue il servizio
    pub layout_fixed: Option<UiStyle>,
    /// gli altri mi vedono online quando Rondine è davanti
    pub show_online: bool,
    /// gli altri vedono «sta scrivendo» mentre scrivo
    pub show_typing: bool,
    pub style_mix: UiStyle,
    pub theme_mix: ThemeChoice,
    /// colore d'accento scelto (0xRRGGBB) sopra il tema, uno per tema come
    /// `theme`, `theme_wa` e `theme_mix`; `None` = quello del tema
    pub accent: Option<u32>,
    pub accent_wa: Option<u32>,
    pub accent_mix: Option<u32>,
    /// riquadri squadrati (come Omarchy) invece che stondati
    pub square: bool,
    /// stile piatto dello stile Telegram: niente bolle né riquadri
    pub flat: bool,
    /// lo stile piatto dello stile WhatsApp
    pub flat_wa: bool,
    /// lo stile piatto del feed unico (stile, tema e accento in comune)
    pub flat_mix: bool,
    /// icone vettoriali (spillo, campana) invece delle emoji del sistema
    pub vettoriali: bool,
    /// immagine di sfondo della finestra (path), `None` = nessuno
    pub sfondo: Option<PathBuf>,
    /// quanto scurire lo sfondo, da 0 a 0.85: più è alto, più il testo si legge
    pub sfondo_scuro: f32,
    /// finestra e pannelli traslucidi: si vede il desktop, sfocato dal compositore
    pub trasparente: bool,
}

/// Avviata con `--telegram` o `--whatsapp`: un solo ambiente, come
/// un'app a sé (finestra, istanza e tema suoi).
static SOLO: std::sync::OnceLock<UiStyle> = std::sync::OnceLock::new();

pub fn set_solo(env: UiStyle) {
    let _ = SOLO.set(env);
}

pub fn solo() -> Option<UiStyle> {
    SOLO.get().copied()
}

/// le misure delle foto in chat proposte nelle impostazioni
pub const PHOTO_SIZES: [(u16, &str); 3] = [(220, "Piccole"), (320, "Medie"), (440, "Grandi")];
/// i tetti della cache proposti nelle impostazioni (MB)
pub const CACHE_LIMITS: [u32; 4] = [32, 128, 512, 2048];
/// lo spessore predefinito del testo normale (Regular)
const FONT_WEIGHT_DEFAULT: u16 = 400;
/// il minimo e il massimo dello spessore del testo (Thin..Black)
const FONT_WEIGHT_MIN: u16 = 100;
const FONT_WEIGHT_MAX: u16 = 900;
/// la scala predefinita del solo testo
const TEXT_SCALE_DEFAULT: f32 = 1.0;
/// il minimo e il massimo della scala del solo testo
const TEXT_SCALE_MIN: f32 = 0.70;
const TEXT_SCALE_MAX: f32 = 1.60;

impl Default for Settings {
    fn default() -> Self {
        Self {
            style: UiStyle::Telegram,
            theme: ThemeChoice::Omarchy,
            theme_wa: ThemeChoice::WhatsApp,
            favorites: Vec::new(),
            scale: 1.0,
            font: None,
            font_weight: FONT_WEIGHT_DEFAULT,
            text_scale: TEXT_SCALE_DEFAULT,
            links_in_app: true,
            gpu: true,
            notify: true,
            notify_text: true,
            background: true,
            auto_photos: true,
            video_thumbs: true,
            avatars: true,
            photo_px: 320,
            cache_mb: 32,
            lang: LangChoice(None),
            env_rail: true,
            unified: false,
            env_marks: EnvMark::Chip.bit(),
            layout_fixed: None,
            show_online: true,
            show_typing: true,
            style_mix: UiStyle::Telegram,
            theme_mix: ThemeChoice::Omarchy,
            accent: None,
            accent_wa: None,
            accent_mix: None,
            square: false,
            flat: false,
            flat_wa: false,
            flat_mix: false,
            vettoriali: true,
            sfondo: None,
            sfondo_scuro: 0.35,
            trasparente: false,
        }
    }
}

fn path() -> PathBuf {
    // la stessa cartella di config del resto dell'app (cross-OS)
    rondine::paths::config_dir().join("gui.conf")
}

impl Settings {
    /// Il feed unico vale con i due ambienti nella stessa finestra.
    pub fn mixed(&self) -> bool {
        self.unified && solo().is_none() && cfg!(feature = "whatsapp")
    }

    pub fn has_mark(&self, m: EnvMark) -> bool {
        self.env_marks & m.bit() != 0
    }

    pub fn set_mark(&mut self, m: EnvMark, on: bool) {
        if on {
            self.env_marks |= m.bit();
        } else {
            self.env_marks &= !m.bit();
        }
    }

    /// Stile e tema seguono l'ambiente in vista: con gli ambienti separati,
    /// o col feed unico e il segno «tema» (vale quello della chat aperta).
    pub fn per_env(&self) -> bool {
        !self.mixed() || self.has_mark(EnvMark::Theme)
    }

    /// la disposizione dell'interfaccia: quella del feed unico o
    /// dell'ambiente in vista
    pub fn layout(&self) -> UiStyle {
        if !self.per_env() {
            self.style_mix
        } else if let Some(fixed) = self.layout_fixed.filter(|_| self.mixed()) {
            fixed
        } else {
            self.style
        }
    }

    /// il tema dello stile in uso
    pub fn active_theme(&self) -> ThemeChoice {
        if !self.per_env() {
            return self.theme_mix;
        }
        match self.style {
            UiStyle::Telegram => self.theme,
            UiStyle::WhatsApp => self.theme_wa,
        }
    }

    /// il tema dello stile in uso, da cambiare
    pub fn active_theme_mut(&mut self) -> &mut ThemeChoice {
        if !self.per_env() {
            return &mut self.theme_mix;
        }
        match self.style {
            UiStyle::Telegram => &mut self.theme,
            UiStyle::WhatsApp => &mut self.theme_wa,
        }
    }

    /// l'accento scelto per lo stile in uso
    pub fn active_accent(&self) -> Option<u32> {
        if !self.per_env() {
            return self.accent_mix;
        }
        match self.style {
            UiStyle::Telegram => self.accent,
            UiStyle::WhatsApp => self.accent_wa,
        }
    }

    pub fn active_accent_mut(&mut self) -> &mut Option<u32> {
        if !self.per_env() {
            return &mut self.accent_mix;
        }
        match self.style {
            UiStyle::Telegram => &mut self.accent,
            UiStyle::WhatsApp => &mut self.accent_wa,
        }
    }

    /// lo stile piatto dello stile in uso
    pub fn active_flat(&self) -> bool {
        if !self.per_env() {
            return self.flat_mix;
        }
        match self.style {
            UiStyle::Telegram => self.flat,
            UiStyle::WhatsApp => self.flat_wa,
        }
    }

    /// lo stile piatto dello stile in uso, da cambiare
    pub fn active_flat_mut(&mut self) -> &mut bool {
        if !self.per_env() {
            return &mut self.flat_mix;
        }
        match self.style {
            UiStyle::Telegram => &mut self.flat,
            UiStyle::WhatsApp => &mut self.flat_wa,
        }
    }

    /// cosa scaricare da solo, per lo stato condiviso
    pub fn media_prefs(&self) -> rondine::app::MediaPrefs {
        rondine::app::MediaPrefs {
            photos: self.auto_photos,
            video_thumbs: self.video_thumbs,
            avatars: self.avatars,
        }
    }

    pub fn load() -> Self {
        let mut s = Self::default();
        let Ok(raw) = std::fs::read_to_string(path()) else {
            return s;
        };
        for (k, v) in raw.lines().filter_map(|l| l.split_once('=')) {
            match (k.trim(), v.trim()) {
                ("tema", v) => s.theme = ThemeChoice::from_code(v).unwrap_or(s.theme),
                ("tema_whatsapp", v) => s.theme_wa = ThemeChoice::from_code(v).unwrap_or(s.theme_wa),
                ("stile", v) => s.style = if v == "whatsapp" { UiStyle::WhatsApp } else { UiStyle::Telegram },
                ("preferite", v) => s.favorites = v.split(',').filter_map(|x| x.trim().parse().ok()).collect(),
                ("scala", v) => {
                    if let Ok(f) = v.parse::<f32>() {
                        s.scale = f.clamp(0.7, 1.6);
                    }
                }
                ("font", v) => s.font = (!v.is_empty()).then(|| v.to_string()),
                ("peso_font", v) => {
                    if let Ok(w) = v.parse::<u16>() {
                        s.font_weight = w.clamp(FONT_WEIGHT_MIN, FONT_WEIGHT_MAX);
                    }
                }
                // il NaN passa il parse ma non si può fissare con clamp: va scartato
                ("scala_testo", v) => {
                    if let Some(f) = v.parse::<f32>().ok().filter(|f| !f.is_nan()) {
                        s.text_scale = f.clamp(TEXT_SCALE_MIN, TEXT_SCALE_MAX);
                    }
                }
                ("link_in_app", v) => s.links_in_app = v == "true",
                ("gpu", v) => s.gpu = v == "true",
                ("notifiche", v) => s.notify = v == "true",
                ("notifiche_testo", v) => s.notify_text = v == "true",
                ("in_background", v) => s.background = v == "true",
                ("foto_auto", v) => s.auto_photos = v == "true",
                ("miniature_video", v) => s.video_thumbs = v == "true",
                ("foto_profilo", v) => s.avatars = v == "true",
                ("misura_foto", v) => {
                    if let Ok(n) = v.parse::<u16>() {
                        s.photo_px = n.clamp(160, 600);
                    }
                }
                ("barra_ambienti", v) => s.env_rail = v != "false",
                ("feed_unico", v) => s.unified = v == "true",
                ("segno_feed", v) => {
                    s.env_marks = v.split(',').filter_map(|x| EnvMark::from_code(x.trim())).fold(0, |a, m| a | m.bit())
                }
                ("mostra_online", v) => s.show_online = v != "false",
                ("mostra_scrivo", v) => s.show_typing = v != "false",
                ("disposizione_feed", v) => {
                    s.layout_fixed = match v {
                        "telegram" => Some(UiStyle::Telegram),
                        "whatsapp" => Some(UiStyle::WhatsApp),
                        _ => None,
                    }
                }
                ("stile_feed", v) => s.style_mix = if v == "whatsapp" { UiStyle::WhatsApp } else { UiStyle::Telegram },
                ("tema_feed", v) => s.theme_mix = ThemeChoice::from_code(v).unwrap_or(s.theme_mix),
                ("accento", v) => s.accent = parse_accent(v),
                ("accento_whatsapp", v) => s.accent_wa = parse_accent(v),
                ("accento_feed", v) => s.accent_mix = parse_accent(v),
                ("angoli", v) => s.square = v == "squadrati",
                ("piatto", v) => s.flat = v == "true",
                ("piatto_whatsapp", v) => s.flat_wa = v == "true",
                ("piatto_feed", v) => s.flat_mix = v == "true",
                ("icone", v) => s.vettoriali = v != "emoji",
                ("sfondo", v) => s.sfondo = (!v.is_empty()).then(|| PathBuf::from(v)),
                ("sfondo_scuro", v) => {
                    if let Ok(f) = v.parse::<f32>() {
                        s.sfondo_scuro = f.clamp(0.0, 0.85);
                    }
                }
                ("trasparente", v) => s.trasparente = v == "true",
                ("lingua", v) => s.lang = LangChoice(Lang::from_code(v)),
                ("cache_mb", v) => {
                    if let Ok(n) = v.parse::<u32>() {
                        s.cache_mb = n.clamp(16, 8192);
                    }
                }
                _ => {}
            }
        }
        s
    }

    pub fn save(&self) {
        // da sola l'istanza non tocca l'ambiente dell'ultima volta né il
        // tema dell'altro, che magari è aperto accanto e lo sta cambiando
        if let Some(env) = solo() {
            let disk = Self::load();
            let mut s = self.clone();
            s.style = disk.style;
            match env {
                UiStyle::Telegram => {
                    s.theme_wa = disk.theme_wa;
                    s.accent_wa = disk.accent_wa;
                    s.flat_wa = disk.flat_wa;
                }
                UiStyle::WhatsApp => {
                    s.theme = disk.theme;
                    s.accent = disk.accent;
                    s.flat = disk.flat;
                }
            }
            s.flat_mix = disk.flat_mix;
            return s.write();
        }
        self.write()
    }

    fn write(&self) {
        let p = path();
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let theme = self.theme.code();
        let style = match self.style {
            UiStyle::Telegram => "telegram",
            UiStyle::WhatsApp => "whatsapp",
        };
        let favorites: Vec<String> = self.favorites.iter().map(|i| i.to_string()).collect();
        let _ = std::fs::write(
            p,
            format!(
                "tema = {theme}\nscala = {:.2}\nlink_in_app = {}\ngpu = {}\nnotifiche = {}\nnotifiche_testo = {}\n\
                 foto_auto = {}\nminiature_video = {}\nfoto_profilo = {}\nmisura_foto = {}\ncache_mb = {}\nlingua = {}\n\
                 stile = {style}\ntema_whatsapp = {}\npreferite = {}\nbarra_ambienti = {}\n\
                 feed_unico = {}\nstile_feed = {}\ntema_feed = {}\nsegno_feed = {}\ndisposizione_feed = {}\n\
                 mostra_online = {}\nmostra_scrivo = {}\nfont = {}\npeso_font = {}\nscala_testo = {:.2}\n\
                 accento = {}\naccento_whatsapp = {}\naccento_feed = {}\nangoli = {}\npiatto = {}\npiatto_whatsapp = {}\npiatto_feed = {}\nicone = {}\n\
                 sfondo = {}\nsfondo_scuro = {:.2}\ntrasparente = {}\nin_background = {}\n",
                self.scale,
                self.links_in_app,
                self.gpu,
                self.notify,
                self.notify_text,
                self.auto_photos,
                self.video_thumbs,
                self.avatars,
                self.photo_px,
                self.cache_mb,
                self.lang.0.map_or("auto", |l| l.code()),
                self.theme_wa.code(),
                favorites.join(","),
                self.env_rail,
                self.unified,
                if self.style_mix == UiStyle::WhatsApp { "whatsapp" } else { "telegram" },
                self.theme_mix.code(),
                EnvMark::ALL.into_iter().filter(|&m| self.has_mark(m)).map(EnvMark::code).collect::<Vec<_>>().join(","),
                match self.layout_fixed {
                    None => "servizio",
                    Some(UiStyle::Telegram) => "telegram",
                    Some(UiStyle::WhatsApp) => "whatsapp",
                },
                self.show_online,
                self.show_typing,
                self.font.as_deref().unwrap_or_default(),
                self.font_weight,
                self.text_scale,
                fmt_accent(self.accent),
                fmt_accent(self.accent_wa),
                fmt_accent(self.accent_mix),
                if self.square { "squadrati" } else { "tondi" },
                self.flat,
                self.flat_wa,
                self.flat_mix,
                if self.vettoriali { "vettoriali" } else { "emoji" },
                self.sfondo.as_ref().map(|p| p.display().to_string()).unwrap_or_default(),
                self.sfondo_scuro,
                self.trasparente,
                self.background,
            ),
        );
    }
}

/// `#rrggbb` → 0xRRGGBB; qualsiasi altra cosa (anche «tema») = nessun accento
fn parse_accent(v: &str) -> Option<u32> {
    let h = v.trim().strip_prefix('#')?;
    (h.len() == 6).then(|| u32::from_str_radix(h, 16).ok()).flatten()
}

fn fmt_accent(a: Option<u32>) -> String {
    a.map_or_else(|| "tema".to_string(), |c| format!("#{c:06x}"))
}

/// Chi apre oggi i link `tg://` (il .desktop registrato in xdg-mime).
pub fn tg_handler() -> String {
    std::process::Command::new("xdg-mime")
        .args(["query", "default", "x-scheme-handler/tg"])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

pub fn set_tg_handler() -> bool {
    std::process::Command::new("xdg-mime")
        .args(["default", "rondine-gui.desktop", "x-scheme-handler/tg"])
        .status()
        .is_ok_and(|s| s.success())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ogni_stile_tiene_il_suo_tema() {
        let mut s = Settings::default();
        assert_eq!(s.active_theme(), ThemeChoice::Omarchy);
        s.style = UiStyle::WhatsApp;
        assert_eq!(s.active_theme(), ThemeChoice::WhatsApp);
        // il tema cambiato nello stile WhatsApp non tocca Telegram
        *s.active_theme_mut() = ThemeChoice::Rondine;
        s.style = UiStyle::Telegram;
        assert_eq!(s.active_theme(), ThemeChoice::Omarchy);
        *s.active_theme_mut() = ThemeChoice::WhatsApp;
        s.style = UiStyle::WhatsApp;
        assert_eq!(s.active_theme(), ThemeChoice::Rondine);
    }

    #[test]
    fn salva_e_rilegge_stile_temi_e_preferite() {
        let dir = std::env::temp_dir().join(format!("rondine-conf-{}", std::process::id()));
        std::env::set_var("XDG_CONFIG_HOME", &dir);
        let mut s = Settings::default();
        s.style = UiStyle::WhatsApp;
        s.theme = ThemeChoice::Rondine;
        s.theme_wa = ThemeChoice::Omarchy;
        s.favorites = vec![42, -100123];
        s.font = Some("Segoe UI".into());
        s.font_weight = 500;
        s.text_scale = 1.25;
        s.flat = true;
        s.flat_wa = true;
        s.flat_mix = true;
        s.vettoriali = false;
        s.save();
        let back = Settings::load();
        assert_eq!(back.style, UiStyle::WhatsApp);
        assert_eq!(back.theme, ThemeChoice::Rondine);
        assert_eq!(back.theme_wa, ThemeChoice::Omarchy);
        assert_eq!(back.favorites, vec![42, -100123]);
        assert_eq!(back.font.as_deref(), Some("Segoe UI"));
        assert_eq!(back.font_weight, 500);
        assert_eq!(back.text_scale, 1.25);
        assert_eq!((back.flat, back.flat_wa, back.flat_mix), (true, true, true));
        assert!(!back.vettoriali);
        // le impostazioni di prima del cambio di nome restano valide
        std::fs::write(path(), "tema = rtete\n").unwrap();
        let old = Settings::load();
        assert_eq!((old.style, old.theme, old.theme_wa), (UiStyle::Telegram, ThemeChoice::Rondine, ThemeChoice::WhatsApp));
        assert_eq!((old.font.as_deref(), old.font_weight, old.text_scale), (None, FONT_WEIGHT_DEFAULT, TEXT_SCALE_DEFAULT));
        // valori vuoti o non numerici: restano i predefiniti
        std::fs::write(path(), "font = \npeso_font = pesante\nscala_testo = grande\n").unwrap();
        let bad = Settings::load();
        assert_eq!((bad.font.as_deref(), bad.font_weight, bad.text_scale), (None, FONT_WEIGHT_DEFAULT, TEXT_SCALE_DEFAULT));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn ogni_stile_tiene_il_suo_piatto() {
        let mut s = Settings::default();
        assert!(!s.active_flat());
        s.flat = true;
        assert!(s.active_flat());
        // WhatsApp ha il suo: cambiare l'uno non tocca l'altro
        s.style = UiStyle::WhatsApp;
        assert!(!s.active_flat());
        *s.active_flat_mut() = true;
        s.style = UiStyle::Telegram;
        assert!(s.active_flat());
        s.flat = false;
        assert!(!s.active_flat());
    }

    #[test]
    fn telegram_chiaro_si_salva_e_si_rilegge() {
        // il codice scritto nel file e quello riletto da `load()`
        assert_eq!(ThemeChoice::TelegramLight.code(), "telegram_chiaro");
        assert_eq!(ThemeChoice::from_code("telegram_chiaro"), Some(ThemeChoice::TelegramLight));

        // la riga `tema = telegram_chiaro` riporta il tema giusto
        let mut s = Settings::default();
        s.theme = ThemeChoice::from_code("telegram_chiaro").unwrap_or(s.theme);
        assert_eq!(s.active_theme(), ThemeChoice::TelegramLight);
    }
}
