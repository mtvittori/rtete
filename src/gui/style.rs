//! Colori e stili. La palette è globale e cambia a caldo: quella di Rondine
//! (scura sul modello di Telegram Desktop), quella chiara di Telegram
//! Desktop (il tema «Day») o quella del tema Omarchy corrente, letta da
//! `~/.local/state/omarchy/current/theme/colors.toml`.

use std::path::PathBuf;
use std::sync::RwLock;
use std::time::SystemTime;

use iced::widget::{button, container, text_input};
use iced::{border, color, Background, Border, Color, Theme};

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
    accent: color!(0x40a7e3),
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

/// Nero puro: per gli schermi OLED.
pub const BLACK: Pal = Pal {
    bg: color!(0x000000),
    sidebar: color!(0x0a0a0a),
    header: color!(0x0a0a0a),
    bubble_in: color!(0x1a1a1a),
    bubble_out: color!(0x1f3d5c),
    accent: color!(0x4a9ee8),
    text: color!(0xeeeeee),
    muted: color!(0x8a8a8a),
    link: color!(0x6cb6f2),
    danger: color!(0xe5534b),
    selected: color!(0x1f3d5c),
    hover: color!(0x161616),
    names: RONDINE.names,
};

/// Grigio scuro neutro.
pub const GRAPHITE: Pal = Pal {
    bg: color!(0x1c1c1e),
    sidebar: color!(0x262628),
    header: color!(0x262628),
    bubble_in: color!(0x2f2f32),
    bubble_out: color!(0x3d5a80),
    accent: color!(0x6a9fd6),
    text: color!(0xececec),
    muted: color!(0x9a9aa0),
    link: color!(0x7db4ee),
    danger: color!(0xe5534b),
    selected: color!(0x3a3a3e),
    hover: color!(0x323235),
    names: RONDINE.names,
};

/// Chiaro, color carta.
pub const SEPIA: Pal = Pal {
    bg: color!(0xefe6d2),
    sidebar: color!(0xf7f0e0),
    header: color!(0xf7f0e0),
    bubble_in: color!(0xfbf6ea),
    bubble_out: color!(0xe3d5a8),
    accent: color!(0xb5733a),
    text: color!(0x3b2f22),
    muted: color!(0x8a7b66),
    link: color!(0x9c5a22),
    danger: color!(0xc0392b),
    selected: color!(0xe2d3b0),
    hover: color!(0xefe4cc),
    names: TELEGRAM_LIGHT.names,
};

static PAL: RwLock<Pal> = RwLock::new(RONDINE);
/// disposizione in stile WhatsApp (bolle con la punta, campo tondo…)
static WA: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_wa(on: bool) {
    WA.store(on, std::sync::atomic::Ordering::Relaxed);
}

pub fn wa() -> bool {
    WA.load(std::sync::atomic::Ordering::Relaxed)
}

/// riquadri squadrati (come Omarchy) invece che stondati
static SQUARE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_square(on: bool) {
    SQUARE.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// il raggio degli angoli: quello chiesto, o 0 con i riquadri squadrati
pub fn rad(r: f32) -> f32 {
    if SQUARE.load(std::sync::atomic::Ordering::Relaxed) {
        0.0
    } else {
        r
    }
}

/// stile piatto: niente bolle né riquadri, i messaggi stanno sul fondo
/// della cronologia e i pannelli si separano con un filo di 1px
static FLAT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_flat_mode(on: bool) {
    FLAT.store(on, std::sync::atomic::Ordering::Relaxed);
}

pub fn flat_mode() -> bool {
    FLAT.load(std::sync::atomic::Ordering::Relaxed)
}

/// il filo che separa due pannelli nello stile piatto
pub fn hairline() -> Color {
    let p = p();
    mix(p.bg, p.text, 0.10)
}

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

/// pannelli traslucidi: gli sfondi prendono un'alpha, così si vede quello che
/// c'è sotto (lo sfondo scelto, o il desktop con la finestra trasparente)
static TRANSLUCENT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// quanto sono opachi i pannelli quando la finestra è traslucida
const PANEL_ALPHA: f32 = 0.82;

pub fn set_translucent(on: bool) {
    TRANSLUCENT.store(on, std::sync::atomic::Ordering::Relaxed);
}

pub fn translucent() -> bool {
    TRANSLUCENT.load(std::sync::atomic::Ordering::Relaxed)
}

/// gli stessi colori coi pannelli resi trasparenti; testo e accenti restano
/// opachi, che è quello che serve per leggerli
fn faded(mut p: Pal) -> Pal {
    for c in [
        &mut p.bg,
        &mut p.sidebar,
        &mut p.header,
        &mut p.bubble_in,
        &mut p.bubble_out,
        &mut p.selected,
        &mut p.hover,
    ] {
        c.a = PANEL_ALPHA;
    }
    p
}

/// la palette in uso
pub fn p() -> Pal {
    PAL.read().map(|g| *g).unwrap_or(RONDINE)
}

pub fn set(mut pal: Pal) {
    if translucent() {
        pal = faded(pal);
    }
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

/// Mescola due colori: l'alpha resta quello del primo, così un pannello
/// traslucido mischiato con del nero o con l'accento resta traslucido.
pub fn mix(a: Color, b: Color, t: f32) -> Color {
    Color {
        r: a.r + (b.r - a.r) * t,
        g: a.g + (b.g - a.g) * t,
        b: a.b + (b.b - a.b) * t,
        a: a.a,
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

fn luma(c: Color) -> f32 {
    0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b
}

/// I colori dell'accento scelti sopra un tema: bottoni, link, bolle mie e
/// voce selezionata prendono il colore, il resto resta del tema.
pub fn with_accent(mut p: Pal, rgb: u32) -> Pal {
    let a = Color::from_rgb8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8);
    p.accent = a;
    if luma(p.bg) < 0.5 {
        p.link = mix(a, Color::WHITE, 0.35);
        p.bubble_out = mix(p.bg, a, 0.45);
        p.selected = mix(p.sidebar, a, 0.4);
    } else {
        p.link = mix(a, Color::BLACK, 0.2);
        p.bubble_out = mix(Color::WHITE, a, 0.2);
        p.selected = mix(Color::WHITE, a, 0.18);
    }
    p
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

/// `tail`: primo messaggio di una serie; in stile WhatsApp l'angolo verso
/// chi scrive resta vivo, come la punta delle sue bolle.
pub fn bubble(outgoing: bool, selected: bool, tail: bool) -> impl Fn(&Theme) -> container::Style {
    move |_| {
        let p = p();
        if flat_mode() {
            // senza riquadri: il messaggio sta sul fondo della cronologia,
            // le mie righe hanno solo un velo del colore delle mie bolle
            let bg = match (selected, outgoing) {
                (true, _) => mix(p.bg, p.accent, 0.20),
                (false, true) => mix(p.bg, bubble_out(&p), 0.35),
                (false, false) => p.bg,
            };
            return container::Style {
                background: Some(Background::Color(bg)),
                text_color: Some(p.text),
                border: border::rounded(rad(6.0)),
                ..Default::default()
            };
        }
        let radius = if wa() {
            let r = border::radius(rad(8.0));
            match (tail, outgoing) {
                (true, true) => r.top_right(0),
                (true, false) => r.top_left(0),
                _ => r,
            }
        } else {
            border::radius(rad(12.0))
        };
        container::Style {
            background: Some(Background::Color(if outgoing { bubble_out(&p) } else { p.bubble_in })),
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
        // piatto: badge e pillole quasi squadrati, come i riquadri di Omarchy
        border: border::rounded(rad(if flat_mode() { 4.0 } else { 10.0 })),
        ..Default::default()
    }
}

pub fn avatar(c: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(c)),
        text_color: Some(Color::WHITE),
        border: border::rounded(rad(100.0)),
        ..Default::default()
    }
}

/// voce della lista chat: evidenziata se aperta, chiara al passaggio
pub fn chat_item(open: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let p = p();
        // piatto: la voce aperta è un velo d'accento, il passaggio appena
        // percettibile, senza riquadri
        let (open_c, hover_c) = if flat_mode() {
            (mix(p.sidebar, p.accent, 0.18), mix(p.sidebar, p.text, 0.07))
        } else {
            (p.selected, p.hover)
        };
        button::Style {
            background: Some(Background::Color(match (open, status) {
                (true, _) => open_c,
                (false, button::Status::Hovered | button::Status::Pressed) => hover_c,
                _ => p.sidebar,
            })),
            text_color: p.text,
            ..Default::default()
        }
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
            border: border::rounded(rad(8.0)),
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
        border: border::rounded(rad(8.0)),
        ..Default::default()
    }
}

/// i filtri sopra la lista chat (Tutte, Non lette…): pillole come WhatsApp
pub fn chip(on: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let p = p();
        // piatto: niente pillole, i filtri sono parole accese dall'accento
        let (bg, fg) = if flat_mode() {
            (
                match (on, status) {
                    (true, _) => mix(p.sidebar, p.accent, 0.16),
                    (false, button::Status::Hovered | button::Status::Pressed) => p.hover,
                    _ => Color::TRANSPARENT,
                },
                if on { mix(p.accent, p.text, 0.35) } else { p.muted },
            )
        } else {
            (
                match (on, status) {
                    (true, _) => mix(p.sidebar, p.accent, 0.3),
                    (false, button::Status::Hovered | button::Status::Pressed) => p.hover,
                    _ => mix(p.sidebar, p.text, 0.08),
                },
                if on { mix(p.accent, p.text, 0.35) } else { p.muted },
            )
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: fg,
            border: border::rounded(rad(if flat_mode() { 4.0 } else { 14.0 })),
            ..Default::default()
        }
    }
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
        border: border::rounded(rad(100.0)),
        ..Default::default()
    }
}

pub fn danger(_: &Theme, _: button::Status) -> button::Style {
    button::Style {
        background: Some(Background::Color(p().danger)),
        text_color: Color::WHITE,
        border: border::rounded(rad(8.0)),
        ..Default::default()
    }
}

/// il campo nudo dello stile piatto: nessun riquadro, solo il testo sul
/// pannello (composer e ricerca)
pub fn input_bare(_: &Theme, _: text_input::Status) -> text_input::Style {
    let p = p();
    text_input::Style {
        background: Background::Color(Color::TRANSPARENT),
        border: Border::default(),
        icon: p.muted,
        placeholder: p.muted,
        value: p.text,
        selection: mix(p.selected, p.accent, 0.4),
    }
}

/// campi di testo: angoli tondi come bolle e pulsanti, bordo che si
/// accende con il fuoco
pub fn input(_: &Theme, status: text_input::Status) -> text_input::Style {
    let p = p();
    let focused = matches!(status, text_input::Status::Focused { .. });
    if flat_mode() {
        // una riga di testo sul pannello: solo il fuoco la accende
        let edge = match status {
            text_input::Status::Focused { .. } => p.accent,
            text_input::Status::Hovered => mix(p.bg, p.text, 0.22),
            _ => mix(p.bg, p.text, 0.10),
        };
        return text_input::Style {
            background: Background::Color(mix(p.bg, p.text, 0.04)),
            border: Border {
                radius: border::radius(rad(4.0)),
                width: if focused { 1.0 } else { 0.0 },
                color: edge,
            },
            icon: p.muted,
            placeholder: p.muted,
            value: p.text,
            selection: mix(p.selected, p.accent, 0.4),
        };
    }
    let edge = match status {
        text_input::Status::Focused { .. } => p.accent,
        text_input::Status::Hovered => mix(p.selected, p.text, 0.2),
        _ => p.selected,
    };
    let (fill, radius) = if wa() { (p.header, 20.0) } else { (mix(p.bg, Color::BLACK, 0.15), 12.0) };
    text_input::Style {
        background: Background::Color(fill),
        border: Border {
            radius: border::radius(rad(radius)),
            width: 1.0,
            color: edge,
        },
        icon: p.muted,
        placeholder: p.muted,
        value: p.text,
        selection: mix(p.selected, p.accent, 0.4),
    }
}

/// riquadro della citazione: più scuro della bolla, così autore e testo
/// si leggono su qualunque tema
pub fn quote_box(outgoing: bool) -> impl Fn(&Theme) -> container::Style {
    move |_| {
        let p = p();
        let base = if outgoing { bubble_out(&p) } else { p.bubble_in };
        container::Style {
            background: Some(Background::Color(mix(base, Color::BLACK, 0.28))),
            text_color: Some(p.text),
            border: border::rounded(rad(8.0)),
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
