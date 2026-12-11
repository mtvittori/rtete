//! Colori e stili. La palette è globale e cambia a caldo: quella di Rondine
//! (scura sul modello di Telegram Desktop), quella chiara di Telegram
//! Desktop (il tema «Day») o quella del tema Omarchy corrente, letta da
//! `~/.local/state/omarchy/current/theme/colors.toml`.

use std::path::PathBuf;
use std::sync::RwLock;
use std::time::SystemTime;

use iced::widget::{button, container, text_input};
use iced::{border, color, Background, Border, Color, Theme};

/// raggio degli angoli delle bolle
const UNIGRAM_BUBBLE_RADIUS: f32 = 16.0;

/// raggio ridotto sull'angolo lato mittente per bolle in serie / coda leggera
const BUBBLE_TAIL_RADIUS: f32 = 5.0;

/// raggio della pillola dei messaggi di servizio
const SERVICE_PILL_RADIUS: u32 = 12;

/// raggio delle superfici grandi (barra di scrittura, card, dialoghi)
const COMPOSER_RADIUS: u32 = 26;

/// raggio dei pannelli flottanti (lista, chat, scheda)
pub const PANEL_RADIUS: u32 = 14;

/// raggio delle superfici medie (voci di lista, ricerca, selettore)
const ITEM_RADIUS: u32 = 12;

/// raggio delle superfici piccole (pulsanti icona, segmenti)
const SMALL_RADIUS: u32 = 8;

/// quanto il testo entra nel colore dei separatori
const DIVIDER_MIX: f32 = 0.10;

/// quanto l'accento colora la selezione del testo nei campi
const SELECTION_MIX: f32 = 0.4;

#[derive(Clone, Copy)]
pub struct Pal {
    pub bg: Color,
    pub sidebar: Color,
    pub header: Color,
    pub bubble_in: Color,
    pub bubble_out: Color,
    pub accent: Color,
    pub text: Color,
    pub muted: Color,
    pub link: Color,
    pub danger: Color,
    pub selected: Color,
    pub hover: Color,
    /// colori dei nomi nei gruppi e degli avatar, scelti dal nome
    pub names: [Color; 7],
}

pub const RONDINE: Pal = Pal {
    bg: color!(0x0e1621),
    sidebar: color!(0x17212b),
    header: color!(0x17212b),
    bubble_in: color!(0x182533),
    bubble_out: color!(0x2b5278),
    accent: color!(0x5288c1),
    text: color!(0xf5f5f5),
    muted: color!(0x7f91a4),
    link: color!(0x71b7f5),
    danger: color!(0xe5534b),
    selected: color!(0x2b5278),
    hover: color!(0x202b36),
    names: [
        color!(0xe17076),
        color!(0x7bc862),
        color!(0x65aadd),
        color!(0xe5ca77),
        color!(0xee7aae),
        color!(0x6ec9cb),
        color!(0xfaa774),
    ],
};

/// Il verde di WhatsApp Desktop (modo scuro).
pub const WHATSAPP: Pal = Pal {
    bg: color!(0x0b141a),
    sidebar: color!(0x111b21),
    header: color!(0x202c33),
    bubble_in: color!(0x202c33),
    bubble_out: color!(0x005c4b),
    accent: color!(0x00a884),
    text: color!(0xe9edef),
    muted: color!(0x8696a0),
    // le spunte blu di «letto»
    link: color!(0x53bdeb),
    danger: color!(0xf15c6d),
    selected: color!(0x2a3942),
    hover: color!(0x202c33),
    names: [
        color!(0xff7eb6),
        color!(0x25d366),
        color!(0x53bdeb),
        color!(0xffd279),
        color!(0xa5b4fc),
        color!(0x06cf9c),
        color!(0xfc9775),
    ],
};

/// Il tema chiaro di Telegram Desktop.
pub const TELEGRAM_LIGHT: Pal = Pal {
    bg: color!(0xe6ebee),
    sidebar: color!(0xffffff),
    header: color!(0xffffff),
    bubble_in: color!(0xffffff),
    bubble_out: color!(0xeffdde),
    accent: color!(0x2481cc),
    text: color!(0x000000),
    muted: color!(0x8a8a8a),
    link: color!(0x168acd),
    danger: color!(0xd14e4e),
    // azzurro chiaro: la chat scelta tiene il testo scuro
    selected: color!(0xd6e9f8),
    hover: color!(0xf1f1f1),
    // nomi più scuri, leggibili sul bianco e con le iniziali bianche
    names: [
        color!(0xc03d33),
        color!(0x4fad2d),
        color!(0x168acd),
        color!(0xd09306),
        color!(0x8544d6),
        color!(0x2996ad),
        color!(0xce671b),
    ],
};

/// Il tema chiaro di Unigram (il client Telegram per Windows). Accento,
/// bolle, testo, link e rosso vengono dal sorgente di Unigram; fondo, barra
/// laterale, testo secondario, selezione e passaggio del mouse sono stimati
/// da uno screenshot.
pub const UNIGRAM: Pal = Pal {
    bg: color!(0xbfd1a2),
    sidebar: color!(0xeaf3f2),
    header: color!(0xffffff),
    bubble_in: color!(0xffffff),
    bubble_out: color!(0xf0fddf),
    accent: color!(0x2481cc),
    text: color!(0x000000),
    muted: color!(0x5f6468),
    link: color!(0x168acd),
    danger: color!(0xd13438),
    selected: color!(0xdce6e8),
    hover: color!(0xe2eceb),
    names: [
        color!(0xc03d33),
        color!(0x4fad2d),
        color!(0x168acd),
        color!(0xd09306),
        color!(0x8544d6),
        color!(0x2996ad),
        color!(0xce671b),
    ],
};

static PAL: RwLock<Pal> = RwLock::new(RONDINE);

/// dimensione base del testo dell'app in pixel (default di iced): punto di
/// partenza di `fs`
pub const BODY_PX: f32 = 16.0;

/// bit IEEE 754 di 1.0f32: scala iniziale del testo al 100%
const SCALE_ONE_BITS: u32 = 0x3F80_0000;

/// scala globale del testo, salvata come bit di `f32` dentro un `AtomicU32`
static TEXT_SCALE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(SCALE_ONE_BITS);

/// imposta la scala globale del testo (1.0 = 100%, 1.25 = 125%)
/// Input: `scale`, fattore moltiplicativo. Output: nessuno.
/// Effetti: cambia il risultato di `text_scale` e `fs` in tutta l'app.
pub fn set_text_scale(scale: f32) {
    TEXT_SCALE.store(scale.to_bits(), std::sync::atomic::Ordering::Relaxed);
}

/// legge la scala globale del testo
/// Input: nessuno. Output: il fattore di scala corrente (1.0 se mai impostato).
/// Effetti: nessuno.
pub fn text_scale() -> f32 {
    f32::from_bits(TEXT_SCALE.load(std::sync::atomic::Ordering::Relaxed))
}

/// converte una dimensione base in pixel applicando la scala globale
/// Input: `px`, dimensione in pixel al 100%. Output: `px` moltiplicato per
/// `text_scale()`. Effetti: nessuno.
pub fn fs(px: f32) -> f32 {
    px * text_scale()
}

/// col feed unico e le bolle colorate: il colore delle mie bolle, quello
/// del servizio della chat aperta
static OUT_TINT: RwLock<Option<Color>> = RwLock::new(None);

pub fn set_out_tint(c: Option<Color>) {
    if let Ok(mut g) = OUT_TINT.write() {
        *g = c;
    }
}

fn bubble_out(p: &Pal) -> Color {
    OUT_TINT.read().ok().and_then(|g| *g).unwrap_or(p.bubble_out)
}

/// la palette in uso
pub fn p() -> Pal {
    PAL.read().map(|g| *g).unwrap_or(RONDINE)
}

pub fn set(pal: Pal) {
    if let Ok(mut g) = PAL.write() {
        *g = pal;
    }
}

fn omarchy_dir() -> PathBuf {
    let state = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/state"));
    state.join("omarchy/current")
}

/// Il nome leggibile del tema Omarchy corrente («Osaka Jade»).
pub fn omarchy_name() -> Option<String> {
    let raw = std::fs::read_to_string(omarchy_dir().join("theme.name")).ok()?;
    let words: Vec<String> = raw
        .trim()
        .split('-')
        .map(|w| {
            let mut c = w.chars();
            c.next()
                .map(|f| f.to_uppercase().chain(c).collect())
                .unwrap_or_default()
        })
        .collect();
    Some(words.join(" "))
}

/// Quando è cambiato il tema: il cambio tema riscrive colors.toml.
pub fn omarchy_stamp() -> Option<SystemTime> {
    std::fs::metadata(omarchy_dir().join("theme/colors.toml"))
        .and_then(|m| m.modified())
        .ok()
}

fn hex(v: &str) -> Option<Color> {
    let v = v.trim().trim_matches('"').trim_start_matches('#');
    if v.len() != 6 {
        return None;
    }
    let n = u32::from_str_radix(v, 16).ok()?;
    Some(Color::from_rgb8((n >> 16) as u8, (n >> 8) as u8, n as u8))
}

pub fn mix(a: Color, b: Color, t: f32) -> Color {
    Color::from_rgb(
        a.r + (b.r - a.r) * t,
        a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t,
    )
}

/// Vero se il colore è chiaro (luminanza percepita > 0.55).
pub fn is_light(c: Color) -> bool {
    0.299 * c.r + 0.587 * c.g + 0.114 * c.b > 0.55
}

/// Colore del testo/icona leggibile sopra `bg` (bianco sui colori scuri/vivi,
/// scuro sui colori molto chiari).
pub fn on_color(bg: Color) -> Color {
    if is_light(bg) {
        color!(0x111111)
    } else {
        Color::WHITE
    }
}

/// La palette dal colors.toml del tema Omarchy (righe `chiave = "#rrggbb"`).
pub fn omarchy() -> Option<Pal> {
    let raw = std::fs::read_to_string(omarchy_dir().join("theme/colors.toml")).ok()?;
    let get = |key: &str| {
        raw.lines()
            .filter_map(|l| l.split_once('='))
            .find(|(k, _)| k.trim() == key)
            .and_then(|(_, v)| hex(v))
    };
    let bg = get("background")?;
    let text = get("foreground")?;
    let accent = get("accent").or_else(|| get("blue"))?;
    let dark_bg = get("dark_background").unwrap_or(bg);
    let lighter = get("lighter_background").unwrap_or_else(|| mix(bg, text, 0.08));
    let selection = get("selection").unwrap_or_else(|| mix(bg, accent, 0.35));
    let or = |key: &str, i: usize| get(key).unwrap_or(RONDINE.names[i]);
    Some(Pal {
        bg,
        sidebar: dark_bg,
        header: dark_bg,
        bubble_in: lighter,
        bubble_out: selection,
        accent,
        text,
        // il «muted» dei temi è pensato per i bordi: per il testo secondario
        // serve più contrasto
        muted: mix(text, bg, 0.45),
        link: get("cyan").unwrap_or(accent),
        danger: get("red").unwrap_or(RONDINE.danger),
        selected: selection,
        hover: lighter,
        names: [
            or("red", 0),
            or("green", 1),
            or("blue", 2),
            or("bright_yellow", 3),
            or("magenta", 4),
            or("cyan", 5),
            or("orange", 6),
        ],
    })
}

/// La palette di un tema.
pub fn palette(choice: crate::settings::ThemeChoice) -> Pal {
    use crate::settings::ThemeChoice as T;
    match choice {
        T::Omarchy => omarchy().unwrap_or(RONDINE),
        T::Rondine => RONDINE,
        T::WhatsApp => WHATSAPP,
        T::TelegramLight => TELEGRAM_LIGHT,
        T::Unigram => UNIGRAM,
    }
}

// --- colori derivati: sempre miscele della palette, mai colori estranei

/// il fondo dietro ai pannelli
pub fn ground() -> Color {
    let p = p();
    if is_light(p.sidebar) { mix(p.sidebar, p.text, 0.10) } else { mix(p.sidebar, Color::BLACK, 0.35) }
}

/// divisori dentro i pannelli
pub fn line() -> Color {
    let p = p();
    mix(p.sidebar, p.text, DIVIDER_MIX)
}

/// bordi più marcati e pastiglie delle chat silenziate
pub fn line2() -> Color {
    let p = p();
    mix(p.sidebar, p.text, 0.25)
}

/// fondo di campi e pulsanti discreti
pub fn field() -> Color {
    let p = p();
    mix(p.sidebar, p.text, 0.07)
}

/// fondo tinto d'accento (reazioni mie, scheda scelta)
pub fn tinted() -> Color {
    let p = p();
    mix(p.bubble_in, p.accent, 0.18)
}

/// modalità poche risorse: gli avatar hanno un colore solo
static LOW: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_low(on: bool) {
    LOW.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// colore dell'avatar con l'iniziale
pub fn avatar_color(seed: &str) -> Color {
    if LOW.load(std::sync::atomic::Ordering::Relaxed) {
        mix(p().sidebar, p().text, 0.12)
    } else {
        name_color(seed)
    }
}

/// superficie piena con gli angoli tondi
pub fn rounded(c: Color, radius: impl Into<border::Radius>) -> impl Fn(&Theme) -> container::Style {
    let radius = radius.into();
    move |_| container::Style {
        background: Some(Background::Color(c)),
        text_color: Some(p().text),
        border: Border { radius, ..Default::default() },
        ..Default::default()
    }
}

/// pannello flottante
pub fn panel(c: Color) -> impl Fn(&Theme) -> container::Style {
    rounded(c, border::radius(PANEL_RADIUS))
}

/// barra di scorrimento sottile, senza binario: non taglia gli angoli dei pannelli
pub fn scroll(t: &Theme, status: iced::widget::scrollable::Status) -> iced::widget::scrollable::Style {
    use iced::widget::scrollable::{self, Status};
    let hot = matches!(status, Status::Dragged { .. } | Status::Hovered { is_vertical_scrollbar_hovered: true, .. });
    let mut s = scrollable::default(t, status);
    s.vertical_rail.background = None;
    s.vertical_rail.scroller.background = Background::Color(Color { a: if hot { 0.45 } else { 0.2 }, ..p().text });
    s.vertical_rail.scroller.border = border::rounded(3);
    s
}

/// testo secondario leggibile sopra un colore pieno (chat aperta, mie bolle)
pub fn muted_on(bg: Color) -> Color {
    mix(p().text, bg, 0.35)
}

/// il fondo delle mie bolle
pub fn out_bg() -> Color {
    bubble_out(&p())
}

/// la foto di una chat fissata, con l'anello se ha messaggi nuovi
pub fn ring(on: bool) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        border: Border {
            radius: border::radius(100),
            width: 2.0,
            color: if on { p().accent } else { Color::TRANSPARENT },
        },
        ..Default::default()
    }
}

/// pulsante piatto su fondo pieno `bg` (o trasparente) che si accende al passaggio
pub fn soft(bg: Option<Color>, fg: Color, radius: u32) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let p = p();
        let hot = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: match (bg, hot) {
                (Some(c), true) => Some(Background::Color(mix(c, p.text, 0.07))),
                (Some(c), false) => Some(Background::Color(c)),
                (None, true) => Some(Background::Color(Color { a: 0.07, ..p.text })),
                (None, false) => None,
            },
            text_color: fg,
            border: border::rounded(radius),
            ..Default::default()
        }
    }
}

/// scheda di un tema nelle impostazioni, con l'anello su quello scelto
pub fn theme_card(on: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |t, status| button::Style {
        border: Border {
            radius: border::radius(11),
            width: if on { 2.0 } else { 1.0 },
            color: if on { p().accent } else { line() },
        },
        ..soft(Some(p().sidebar), p().text, 11)(t, status)
    }
}

pub fn name_color(seed: &str) -> Color {
    let h = seed.bytes().fold(0u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32));
    let names = p().names;
    names[h as usize % names.len()]
}

pub fn theme() -> Theme {
    let p = p();
    Theme::custom(
        "Rondine",
        iced::theme::Palette {
            background: p.bg,
            text: p.text,
            primary: p.accent,
            success: p.names[1],
            warning: p.names[3],
            danger: p.danger,
        },
    )
}

pub fn fill(c: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(c)),
        text_color: Some(p().text),
        ..Default::default()
    }
}

/// stile della bolla di un messaggio: fondo in/out, bordo sottile o di
/// selezione, angoli arrotondati raggruppati per serie.
/// Input: `outgoing`, messaggio nostro; `selected`, bolla scelta/evidenziata;
/// `first`/`last`, posizione nella serie di messaggi consecutivi.
pub fn bubble(outgoing: bool, selected: bool, first: bool, last: bool) -> impl Fn(&Theme) -> container::Style {
    move |_| {
        let p = p();
        let mut radius = border::radius(UNIGRAM_BUBBLE_RADIUS);
        if outgoing {
            if !first {
                radius = radius.top_right(BUBBLE_TAIL_RADIUS);
            }
            if last || !first {
                radius = radius.bottom_right(BUBBLE_TAIL_RADIUS);
            }
        } else {
            if !first {
                radius = radius.top_left(BUBBLE_TAIL_RADIUS);
            }
            if last || !first {
                radius = radius.bottom_left(BUBBLE_TAIL_RADIUS);
            }
        }
        let bg = if outgoing { bubble_out(&p) } else { p.bubble_in };
        container::Style {
            background: Some(Background::Color(bg)),
            text_color: Some(p.text),
            border: Border {
                radius,
                width: if selected { 2.0 } else { 0.0 },
                color: p.link,
            },
            ..Default::default()
        }
    }
}

pub fn pill(c: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(c)),
        text_color: Some(p().text),
        border: border::rounded(12),
        ..Default::default()
    }
}

/// superficie rialzata con bordo sottile (card impostazioni, menu contestuali,
/// barra azioni e dialoghi).
pub fn card(c: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| {
        let p = p();
        container::Style {
            background: Some(Background::Color(c)),
            text_color: Some(p.text),
            border: Border {
                radius: border::radius(12),
                width: 1.0,
                color: Color { a: 0.09, ..p.text },
            },
            ..Default::default()
        }
    }
}

/// contenitore circolare o stondato tinto per le icone di lista e impostazioni.
pub fn icon_badge(tint: Color, round: bool) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(Color { a: 0.14, ..tint })),
        text_color: Some(tint),
        border: border::rounded(if round { 100 } else { 9 }),
        ..Default::default()
    }
}

/// pillola dei messaggi di servizio e dei separatori di data: armonizzata col
/// tema attivo (sia chiaro che scuro).
pub fn service_pill(_: &Theme) -> container::Style {
    let p = p();
    let bg = mix(p.bg, p.text, if is_light(p.bg) { 0.09 } else { 0.11 });
    container::Style {
        background: Some(Background::Color(bg)),
        text_color: Some(mix(p.text, p.muted, 0.35)),
        border: Border {
            radius: border::radius(SERVICE_PILL_RADIUS),
            width: 1.0,
            color: Color { a: 0.07, ..p.text },
        },
        ..Default::default()
    }
}

/// voce di lista: evidenziata se aperta, morbida al passaggio, altrimenti trasparente
pub fn list_item(open: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let p = p();
        button::Style {
            background: match (open, status) {
                (true, _) => Some(Background::Color(p.selected)),
                (false, button::Status::Hovered | button::Status::Pressed) => {
                    Some(Background::Color(p.hover))
                }
                _ => None,
            },
            text_color: p.text,
            border: border::rounded(ITEM_RADIUS),
            ..Default::default()
        }
    }
}

/// barra di scrittura fluttuante con angoli morbidi e bordo leggero
pub fn composer_bar(_: &Theme) -> container::Style {
    let p = p();
    container::Style {
        background: Some(Background::Color(p.bubble_in)),
        text_color: Some(p.text),
        border: Border {
            radius: border::radius(COMPOSER_RADIUS),
            width: 1.0,
            color: line(),
        },
        ..Default::default()
    }
}

/// pulsante di invio nella barra di scrittura: pieno d'accento quando c'è
/// qualcosa da inviare, discreto quando è vuoto.
pub fn send_button(ready: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let p = p();
        if ready {
            let bg = match status {
                button::Status::Hovered | button::Status::Pressed => {
                    mix(p.accent, on_color(p.accent), 0.14)
                }
                _ => p.accent,
            };
            button::Style {
                background: Some(Background::Color(bg)),
                text_color: on_color(p.accent),
                border: border::rounded(100),
                ..Default::default()
            }
        } else {
            button::Style {
                background: match status {
                    button::Status::Hovered | button::Status::Pressed => {
                        Some(Background::Color(p.hover))
                    }
                    _ => None,
                },
                text_color: p.muted,
                border: border::rounded(10),
                ..Default::default()
            }
        }
    }
}

/// campo di testo piatto dentro un contenitore (ricerca o barra di scrittura)
pub fn flat_input(_: &Theme, _status: text_input::Status) -> text_input::Style {
    let p = p();
    text_input::Style {
        background: Background::Color(Color::TRANSPARENT),
        border: Border {
            radius: border::radius(SMALL_RADIUS),
            width: 0.0,
            color: Color::TRANSPARENT,
        },
        icon: p.muted,
        placeholder: p.muted,
        value: p.text,
        selection: mix(p.selected, p.accent, SELECTION_MIX),
    }
}

/// guscio del campo di ricerca nella sidebar: fondo leggero e bordo sottile
pub fn search_shell(active: bool) -> impl Fn(&Theme) -> container::Style {
    move |_| {
        let p = p();
        container::Style {
            background: Some(Background::Color(field())),
            text_color: Some(p.text),
            border: Border {
                radius: border::radius(10),
                width: if active { 1.0 } else { 0.0 },
                color: p.accent,
            },
            ..Default::default()
        }
    }
}

/// binario dello switch compatto Telegram / WhatsApp nella testata
pub fn switcher_track(_: &Theme) -> container::Style {
    let p = p();
    container::Style {
        background: Some(Background::Color(mix(p.sidebar, p.text, 0.06))),
        text_color: Some(p.text),
        border: Border {
            radius: border::radius(ITEM_RADIUS),
            width: 1.0,
            color: Color { a: 0.08, ..p.text },
        },
        ..Default::default()
    }
}

/// singolo segmento dello switch Telegram / WhatsApp
pub fn switcher_segment(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let p = p();
        let active_bg = if is_light(p.sidebar) {
            p.header
        } else {
            mix(p.sidebar, p.text, 0.14)
        };
        button::Style {
            background: match (active, status) {
                (true, _) => Some(Background::Color(active_bg)),
                (false, button::Status::Hovered | button::Status::Pressed) => {
                    Some(Background::Color(p.hover))
                }
                _ => None,
            },
            text_color: if active { p.text } else { p.muted },
            border: Border {
                radius: border::radius(SMALL_RADIUS),
                width: if active { 1.0 } else { 0.0 },
                color: Color { a: 0.12, ..p.text },
            },
            ..Default::default()
        }
    }
}

/// pastiglia dei non letti (accento per chat attive, discreta per chat silenziate)
pub fn unread_badge(muted: bool) -> impl Fn(&Theme) -> container::Style {
    move |_| {
        let p = p();
        if muted {
            container::Style {
                background: Some(Background::Color(line2())),
                text_color: Some(p.text),
                border: border::rounded(10),
                ..Default::default()
            }
        } else {
            container::Style {
                background: Some(Background::Color(p.accent)),
                text_color: Some(on_color(p.accent)),
                border: border::rounded(10),
                ..Default::default()
            }
        }
    }
}

/// piccolo contatore sull'icona dello switch servizi, con bordo dello sfondo
/// per staccarlo dal logo
pub fn switcher_badge(_: &Theme) -> container::Style {
    let p = p();
    container::Style {
        background: Some(Background::Color(p.accent)),
        text_color: Some(on_color(p.accent)),
        border: Border {
            radius: border::radius(10),
            width: 1.5,
            color: p.sidebar,
        },
        ..Default::default()
    }
}

/// separatore sottile (verticale o orizzontale)
pub fn divider(_: &Theme) -> container::Style {
    let p = p();
    container::Style {
        background: Some(Background::Color(mix(p.sidebar, p.text, DIVIDER_MIX))),
        ..Default::default()
    }
}

/// pulsante icona compatto per testate e barre
pub fn icon_button(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let p = p();
        button::Style {
            background: match (active, status) {
                (true, _) => Some(Background::Color(p.selected)),
                (false, button::Status::Hovered | button::Status::Pressed) => {
                    Some(Background::Color(p.hover))
                }
                _ => None,
            },
            text_color: if active { p.accent } else { p.muted },
            border: border::rounded(SMALL_RADIUS),
            ..Default::default()
        }
    }
}

pub fn avatar(c: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(c)),
        text_color: Some(Color::WHITE),
        border: border::rounded(100),
        ..Default::default()
    }
}

/// pulsante piatto (azioni, sticker, reazioni)
pub fn flat(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let p = p();
        button::Style {
            background: match (active, status) {
                (true, _) => Some(Background::Color(p.selected)),
                (false, button::Status::Hovered | button::Status::Pressed) => {
                    Some(Background::Color(p.hover))
                }
                _ => None,
            },
            text_color: p.text,
            border: border::rounded(8),
            ..Default::default()
        }
    }
}

pub fn primary(_: &Theme, status: button::Status) -> button::Style {
    let p = p();
    button::Style {
        background: Some(Background::Color(match status {
            button::Status::Hovered | button::Status::Pressed => p.link,
            _ => p.accent,
        })),
        text_color: Color::WHITE,
        border: border::rounded(8),
        ..Default::default()
    }
}

/// i filtri sopra la lista chat (Tutte, Non lette…): pillole come WhatsApp
pub fn chip(on: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    let p = p();
    let (bg, fg) = if on { (p.accent, on_color(p.accent)) } else { (field(), p.muted) };
    soft(Some(bg), fg, 14)
}

/// una reazione sotto il messaggio
pub fn reaction(mine: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    let p = p();
    if mine { soft(Some(tinted()), p.accent, 12) } else { soft(Some(mix(p.bubble_in, p.text, 0.08)), p.text, 12) }
}

/// il pulsante tondo d'invio di WhatsApp
pub fn send_round(_: &Theme, status: button::Status) -> button::Style {
    let p = p();
    button::Style {
        background: Some(Background::Color(match status {
            button::Status::Hovered | button::Status::Pressed => mix(p.accent, Color::WHITE, 0.15),
            _ => p.accent,
        })),
        text_color: Color::WHITE,
        border: border::rounded(100),
        ..Default::default()
    }
}

pub fn danger(_: &Theme, _: button::Status) -> button::Style {
    button::Style {
        background: Some(Background::Color(p().danger)),
        text_color: Color::WHITE,
        border: border::rounded(8),
        ..Default::default()
    }
}

/// campi di testo nei moduli (login, impostazioni, inoltro): adattivi a temi
/// chiari e scuri, bordo che si accende con il fuoco
pub fn input(_: &Theme, status: text_input::Status) -> text_input::Style {
    let p = p();
    let edge = match status {
        text_input::Status::Focused { .. } => p.accent,
        text_input::Status::Hovered => mix(p.selected, p.text, 0.2),
        _ => Color { a: 0.14, ..p.text },
    };
    let bg = if is_light(p.bg) {
        p.header
    } else {
        mix(p.bg, p.text, 0.05)
    };
    text_input::Style {
        background: Background::Color(bg),
        border: Border {
            radius: border::radius(10),
            width: 1.0,
            color: edge,
        },
        icon: p.muted,
        placeholder: p.muted,
        value: p.text,
        selection: mix(p.selected, p.accent, 0.4),
    }
}

/// riquadro della citazione: leggero velo del colore dell'autore, leggibile
/// su temi sia chiari che scuri
pub fn quote_box(tint: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| {
        let p = p();
        container::Style {
            background: Some(Background::Color(Color { a: 0.13, ..tint })),
            text_color: Some(p.text),
            border: border::rounded(8),
            ..Default::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// scala di prova: 125%
    const TEST_SCALE: f32 = 1.25;
    /// `BODY_PX` scalato al 125%
    const BODY_PX_AT_TEST_SCALE: f32 = 20.0;

    /// verifica `fs` al 100% e al 125%, poi ripristina la scala a 100%
    #[test]
    fn fs_applies_text_scale() {
        set_text_scale(1.0);
        assert_eq!(fs(BODY_PX), 16.0);
        set_text_scale(TEST_SCALE);
        assert_eq!(fs(BODY_PX), BODY_PX_AT_TEST_SCALE);
        set_text_scale(1.0);
    }
}
