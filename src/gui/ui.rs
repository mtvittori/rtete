//! Le viste iced: lista chat a sinistra, cronologia a bolle a destra,
//! barra di scrittura e pannello sticker.

use std::collections::VecDeque;

use rondine::model::MediaRef;
use iced::font::Weight;
use iced::widget::text::{self, Span};
use iced::widget::{
    button, column, container, image, mouse_area, rich_text, row, scrollable, space, span,
    text_input, tooltip, Column, Row,
};
use iced::{Alignment, Center, Element, Fill, Font, Length};

use rondine::app::{App, AsrState, TrState};
use rondine::model::{self, HistoryRow, RowKind};
use rondine::{tr, trf};

use crate::icons::{icon, Icon};
use crate::net::Env;
use crate::settings::EnvMark;
use crate::style;
use crate::settings::{Settings, ThemeChoice, UiStyle};
use crate::{CacheKind, ChatFilter, Confirm, Gui, Msg, Phase, SettingsPage, CHAT_SEARCH, COMPOSE, FWD_SEARCH, HISTORY, NEW_SEARCH, SEARCH};

const BOLD: Font = Font {
    weight: Weight::Bold,
    ..Font::DEFAULT
};
/// segni brevi (TG, WA, contatori) nel carattere a spaziatura fissa
const MONO: Font = Font {
    weight: Weight::Bold,
    ..Font::MONOSPACE
};
const STICKER_PX: f32 = 170.0;
const GRID_COLS: usize = 6;
/// caratteri della citazione sopra una risposta
const QUOTE_CHARS: usize = 44;
const COMPACT_W: f32 = 76.0;
/// sotto questa larghezza la lista chat mostra solo gli avatar
const COMPACT_BELOW: f32 = 760.0;
/// larghezza della scheda di un tema in Impostazioni
const THEME_CARD_W: f32 = 150.0;
/// larghezza della scheda della chat accanto alla cronologia
const INFO_W: f32 = 288.0;
/// sotto questa larghezza la scheda prende il posto della cronologia
const INFO_SIDE_BELOW: f32 = 1050.0;
/// lato delle miniature nella griglia dei media condivisi
const SHARED_PX: f32 = 78.0;
// --- misure della lista chat, delle bolle e dei controlli
/// larghezza della lista chat
const UNIGRAM_SIDEBAR_W: f32 = 312.0;
/// spazio ai lati della lista
const UNIGRAM_LIST_PAD: f32 = 8.0;
/// lato dell'avatar, distanza dal testo e spazio interno di una voce
const UNIGRAM_ITEM_AVATAR: f32 = 46.0;
const UNIGRAM_ITEM_GAP: f32 = 12.0;
const UNIGRAM_ITEM_PAD: [u16; 2] = [10, 8];
/// misure del testo di una voce
const UNIGRAM_NAME_PX: f32 = 14.0;
const UNIGRAM_TIME_PX: f32 = 11.0;
const UNIGRAM_PREVIEW_PX: f32 = 13.0;
/// pastiglia dei messaggi non letti: pillola tonda
const UNIGRAM_BADGE_H: f32 = 20.0;
const UNIGRAM_BADGE_MIN_W: f32 = 20.0;
const UNIGRAM_BADGE_DIGIT_W: f32 = 7.0;
const UNIGRAM_BADGE_PAD_X: f32 = 6.0;
/// spazio fra i pannelli flottanti e dal bordo della finestra
const PANEL_GAP: f32 = 8.0;
/// la barra degli ambienti a sinistra: larghezza e lato di una voce
const RAIL_W: f32 = 56.0;
const RAIL_ITEM: f32 = 44.0;
/// quante chat fissate stanno nella striscia in cima alla lista
const PINS_MAX: usize = 5;
/// da questa larghezza le impostazioni hanno l'elenco delle pagine accanto
const SETTINGS_NAV_FROM: f32 = 700.0;
const SETTINGS_NAV_W: f32 = 212.0;
/// filo sottile fra pannelli (verticale o orizzontale)
const UNIGRAM_DIVIDER_W: f32 = 1.0;
/// testata della chat: spazio interno, avatar, nome, riquadro del pulsante info
const UNIGRAM_CHAT_PAD: [u16; 2] = [12, 16];
const UNIGRAM_CHAT_AVATAR: f32 = 40.0;
const UNIGRAM_CHAT_NAME_PX: f32 = 15.0;
const UNIGRAM_INFO_BOX: f32 = 40.0;
/// cronologia: spazio interno e pillola dei messaggi di servizio
const UNIGRAM_HISTORY_PAD: [u16; 2] = [12, 20];
const UNIGRAM_SERVICE_PAD: [u16; 2] = [4, 12];
const UNIGRAM_SERVICE_PX: f32 = 12.0;
/// avatar dell'autore nei gruppi e distanza dal messaggio
const UNIGRAM_AUTHOR_AVATAR: f32 = 32.0;
const UNIGRAM_AUTHOR_GAP: f32 = 8.0;
/// oltre questo silenzio un messaggio apre una nuova serie
const UNIGRAM_SERIES_SECS: i64 = 300;
/// bolla: larghezza massima e spazio interno
const UNIGRAM_BUBBLE_W: f32 = 440.0;
/// il pulsantino delle reazioni accanto alla bolla, e quanto ne dista
const REACT_BTN: f32 = 26.0;
const REACT_GAP: f32 = 6.0;
const UNIGRAM_BUBBLE_PAD: iced::Padding = iced::Padding {
    top: 7.0,
    right: 12.0,
    bottom: 7.0,
    left: 12.0,
};
/// attorno a foto e video la bolla è una cornice sottile
const MEDIA_BUBBLE_PAD: iced::Padding = iced::Padding { top: 4.0, right: 4.0, bottom: 4.0, left: 4.0 };
const MEDIA_RADIUS: f32 = 12.0;
/// fondo di ora, durata e pulsanti sopra le foto
const OVER_MEDIA: iced::Color = iced::Color { r: 0.0, g: 0.0, b: 0.0, a: 0.55 };
/// barra di scrittura fluttuante: altezza e spaziature
const UNIGRAM_COMPOSE_H: f32 = 52.0;
const UNIGRAM_COMPOSE_BAR_PAD: [u16; 2] = [0, 6];
const UNIGRAM_COMPOSE_PAD: [u16; 2] = [10, 8];
const UNIGRAM_COMPOSE_GAP: f32 = 4.0;
const UNIGRAM_COMPOSE_OUTER_PAD: iced::Padding = iced::Padding {
    top: 8.0,
    right: 16.0,
    bottom: 16.0,
    left: 16.0,
};
/// pulsante icona quadrato nelle barre
const ICON_BTN_SIZE: f32 = 32.0;
/// icona di un singolo servizio nello switch integrato
const SWITCH_LOGO_PX: f32 = 18.0;

/// Altezza di riga (relativa) per emoji nelle reazioni o nei testi.
const GLYPH_LINE_HEIGHT: f32 = 1.5;

/// Taglia con «…» a circa `max` caratteri (iced non ha l'ellissi).
fn ellipsize(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let cut: String = s.chars().take(max.saturating_sub(1)).collect();
    format!("{}…", cut.trim_end())
}

/// Caratteri che entrano in `max` (misura a 100%) con il testo scalato: a 125%
/// ogni carattere occupa 1.25 volte, quindi il limite scende di conseguenza.
/// Input: `max`, limite a 100%. Output: il nuovo limite. Effetti: nessuno.
fn scaled_chars(max: usize) -> usize {
    (max as f32 / style::text_scale()).round().max(1.0) as usize
}

/// Testo della UI alla dimensione di corpo scalata con `style::fs`: sostituisce
/// la funzione `text` di iced, così ogni testo segue la scala globale.
/// Input: il contenuto. Output: il widget di testo. Effetti: nessuno.
pub(crate) fn text<'a>(content: impl text::IntoFragment<'a>) -> iced::widget::Text<'a> {
    iced::widget::text(content).size(style::fs(style::BODY_PX))
}

/// Area che scorre in verticale, con la barra sottile.
fn vscroll<'a>(content: impl Into<Element<'a, Msg>>) -> iced::widget::Scrollable<'a, Msg> {
    let bar = scrollable::Scrollbar::new().width(5).scroller_width(5).margin(2);
    iced::widget::Scrollable::with_direction(content, scrollable::Direction::Vertical(bar)).style(style::scroll)
}

/// Pulsante icona compatto e centrato, per barre e intestazioni.
fn icon_btn<'a>(kind: Icon, color: iced::Color, size: f32, active: bool, msg: Msg) -> Element<'a, Msg> {
    button(container(icon(kind, color, size)).center(ICON_BTN_SIZE))
        .on_press(msg)
        .padding(0)
        .style(style::icon_button(active))
        .into()
}

pub fn view(g: &Gui) -> Element<'_, Msg> {
    style::set_out_tint(out_tint(g));
    match &g.phase {
        Phase::Ready => iced::widget::responsive(move |size| {
            let info = g.show_info && g.app.current_chat().is_some();
            let comments = g.app.comments.as_ref().is_some_and(|c| Some(c.0) == g.app.open);
            let right = if g.forwarding.is_some() {
                forward_picker(g)
            } else if g.show_settings {
                settings(g)
            } else if g.show_starred {
                starred_view(g)
            } else if g.show_new {
                new_chat(g)
            } else if comments && size.width < INFO_SIDE_BELOW {
                comments_panel(g, false)
            } else if comments {
                row![chat(g), comments_panel(g, true)].spacing(PANEL_GAP).into()
            } else if info && size.width < INFO_SIDE_BELOW {
                info_panel(g, false)
            } else if info {
                row![chat(g), info_panel(g, true)].spacing(PANEL_GAP).into()
            } else {
                chat(g)
            };
            let mut pane = Column::new();
            if let Some((env, call)) = g.active_call() {
                pane = pane.push(call_banner(g, env, call));
            }
            if let Some((_, title, members)) = &g.app.invite {
                pane = pane.push(invite(title, *members));
            }
            // finestra stretta: la lista diventa una colonna di avatar
            let compact = size.width < COMPACT_BELOW;
            let right_pane: Element<'_, Msg> = container(pane.push(right)).width(Fill).height(Fill).into();
            // pannelli flottanti su un fondo più scuro
            let mut panes = Row::new().spacing(PANEL_GAP);
            if show_rail(g, compact) {
                panes = panes.push(rail(g));
            }
            panes = panes.push(sidebar(g, compact)).push(right_pane);
            let main: Element<'_, Msg> = container(panes)
                .padding(PANEL_GAP)
                .width(Fill)
                .height(Fill)
                .style(style::fill(style::ground()))
                .into();
            let mut layers = iced::widget::Stack::new().push(main);
            if let Some(what) = g.confirm {
                layers = layers.push(confirm_dialog(g, what));
            }
            if let Some(path) = &g.viewer {
                layers = layers.push(photo_viewer(path));
            }
            layers.into()
        })
        .into(),
        // account già noto: la finestra di sempre con la lista «scheletro» e
        // «Connessione…» in testata, come Telegram
        Phase::Connecting(..) if skeleton_ok(g) => {
            let layout = iced::widget::responsive(move |size| {
                let compact = size.width < COMPACT_BELOW;
                let mut panes = Row::new().spacing(PANEL_GAP);
                if show_rail(g, compact) {
                    panes = panes.push(rail(g));
                }
                panes = panes.push(skeleton_sidebar(g, compact)).push(container(chat(g)).width(Fill).height(Fill));
                container(panes)
                    .padding(PANEL_GAP)
                    .width(Fill)
                    .height(Fill)
                    .style(style::fill(style::ground()))
                    .into()
            });
            if g.parked.is_some() && !g.settings.env_rail {
                let top = container(env_switcher(g, true))
                    .width(Fill)
                    .align_x(Center)
                    .padding([14, 16])
                    .style(style::fill(style::p().bg));
                column![top, layout].into()
            } else {
                layout.into()
            }
        }
        phase => {
            let screen: Element<'_, Msg> = match phase {
                Phase::Connecting(step, s) => loading(g, *step, s),
                Phase::Failed(e) => failed(g, e),
                Phase::Linking => wa_linking(g),
                Phase::Login(l) => tg_login(g, l),
                Phase::Pairing { qr, code } => wa_pairing(qr.as_ref(), code.as_deref()),
                Phase::Ready => unreachable!(),
            };
            // fuori dalla lista (login, QR, collegamento): lo switch sta in alto
            // come pillola centrata, senza occupare una colonna laterale
            if g.parked.is_some() {
                let top = container(env_switcher(g, true))
                    .width(Fill)
                    .align_x(Center)
                    .padding([14, 16])
                    .style(style::fill(style::p().bg));
                column![top, screen].into()
            } else {
                screen
            }
        }
    }
}

/// La barra degli ambienti a sinistra (non nella finestra stretta).
fn show_rail(g: &Gui, compact: bool) -> bool {
    g.settings.env_rail && !compact
}

/// Nella finestra stretta, senza barra, lo switch Telegram/WhatsApp sta in testata.
fn show_env_switch(g: &Gui, compact: bool) -> bool {
    compact && g.parked.is_some() && g.settings.env_rail && !g.settings.mixed()
}

/// Colore e sigla del servizio, presi dal tema.
fn env_tag(env: Env) -> (iced::Color, &'static str) {
    let p = style::p();
    match env {
        Env::Telegram => (p.names[2], "TG"),
        Env::WhatsApp => (p.names[1], "WA"),
    }
}

/// La pastiglia TG / WA accanto a un nome o su una foto.
fn env_pill<'a>(env: Env, size: f32) -> Element<'a, Msg> {
    let (color, tag) = env_tag(env);
    container(text(tag).size(style::fs(size)).font(MONO).color(style::on_color(color)))
        .padding([1, 4])
        .style(style::rounded(color, 8))
        .into()
}

/// La barra a sinistra: servizi, messaggi importanti, impostazioni, profilo.
fn rail(g: &Gui) -> Element<'_, Msg> {
    let p = style::p();
    let item = |face: Element<'static, Msg>, on: bool, badge: Option<(usize, iced::Color)>, m: Msg| -> Element<'static, Msg> {
        let mut st = iced::widget::Stack::new().push(container(face).center(RAIL_ITEM));
        if let Some((n, c)) = badge.filter(|b| b.0 > 0) {
            let dot = container(text(n.min(99).to_string()).size(style::fs(9.0)).font(MONO).color(style::on_color(c)))
                .padding([1, 4])
                .style(style::rounded(c, 8));
            st = st.push(container(dot).width(RAIL_ITEM).height(RAIL_ITEM).padding(3).align_x(iced::Right).align_y(iced::Top));
        }
        let bg = on.then(|| style::mix(style::ground(), p.text, 0.12));
        button(st).on_press(m).padding(0).style(style::soft(bg, p.text, 12)).into()
    };
    // in vista una pagina (impostazioni, importanti): nessun servizio acceso
    let list = !g.show_settings && !g.show_starred;
    let tint = |on: bool| if on { p.text } else { p.muted };
    let logo = container(rondine_logo(style::on_color(p.accent), 26.0))
        .center(40)
        .style(style::rounded(p.accent, 12));
    let mut col = Column::new().spacing(6).align_x(Center).push(logo).push(
        container(container(space()).width(24).height(1).style(style::fill(style::line2()))).padding([8, 0]),
    );
    let feed = g.feed();
    if feed {
        let on = list && g.rail_env.is_none();
        col = col.push(item(icon(Icon::Chats, tint(on), 20.0), on, None, Msg::RailEnv(None)));
    }
    if g.parked.is_some() {
        for env in [Env::Telegram, Env::WhatsApp] {
            let (color, _) = env_tag(env);
            let on = list && if feed { g.rail_env == Some(env) } else { g.env == env };
            let face = service_logo(env, 24.0, true);
            col = col.push(item(face, on, Some((env_unread(g, env), color)), Msg::RailEnv(Some(env))));
        }
    }
    let star = if g.show_starred { Icon::StarFilled } else { Icon::Star };
    col = col
        .push(item(icon(star, tint(g.show_starred), 20.0), g.show_starred, None, Msg::ShowStarred(!g.show_starred)))
        .push(space().height(Fill))
        .push(item(icon(Icon::Sliders, tint(g.show_settings), 20.0), g.show_settings, None, Msg::ToggleSettings))
        .push(button(rail_photo(g, 40.0)).on_press(Msg::MyAccount).padding(0).style(style::soft(None, p.text, 100)));
    container(col).width(RAIL_W).height(Fill).padding([8, 0]).center_x(RAIL_W).into()
}

/// Chat non lette (non silenziate né archiviate) per uno dei due servizi.
fn env_unread(g: &Gui, env: Env) -> usize {
    let count = |app: &App| {
        app.contacts
            .iter()
            .filter(|d| {
                (d.unread > 0 || d.unread_mark)
                    && !d.muted
                    && !d.archived
                    && d.peer_id != model::WA_STATUS
            })
            .count()
    };
    if env == g.env {
        count(&g.app)
    } else {
        g.parked.as_ref().map_or(0, |p| count(&p.app))
    }
}

/// i colori dei due servizi, per lo switch e le schermate d'avvio
const TELEGRAM_BLUE: iced::Color = iced::color!(0x2aabee);
const WHATSAPP_GREEN: iced::Color = iced::color!(0x25d366);

fn brand(env: Env) -> (iced::Color, &'static str) {
    match env {
        Env::Telegram => (TELEGRAM_BLUE, "Telegram"),
        Env::WhatsApp => (WHATSAPP_GREEN, "WhatsApp"),
    }
}

/// Il marchio vettoriale di Rondine (rondine in volo), tinto col colore passato.
fn rondine_logo<'a>(color: iced::Color, size: f32) -> Element<'a, Msg> {
    use iced::widget::svg;
    static HANDLE: std::sync::OnceLock<svg::Handle> = std::sync::OnceLock::new();
    let handle = HANDLE.get_or_init(|| svg::Handle::from_memory(include_bytes!("icons/rondine.svg").as_slice()));
    svg(handle.clone())
        .width(size)
        .height(size)
        .style(move |_theme, _status| svg::Style { color: Some(color) })
        .into()
}

/// Il logo del servizio: `color` usa la versione a colori (sfumata e piena),
/// altrimenti la sagoma bianca monocromatica da mettere sul suo colore.
fn service_logo<'a>(env: Env, size: f32, color: bool) -> Element<'a, Msg> {
    use iced::widget::svg;
    static HANDLES: std::sync::OnceLock<[svg::Handle; 4]> = std::sync::OnceLock::new();
    let handles = HANDLES.get_or_init(|| {
        let tg = include_str!("icons/telegram.path").trim();
        let wa = include_str!("icons/whatsapp.path").trim();
        let mono = |path: &str| {
            svg::Handle::from_memory(
                format!(r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="#fff" d="{path}"/></svg>"##)
                    .into_bytes(),
            )
        };
        [
            mono(tg),
            svg::Handle::from_memory(include_bytes!("icons/telegram.svg").as_slice()),
            mono(wa),
            svg::Handle::from_memory(include_bytes!("icons/whatsapp.svg").as_slice()),
        ]
    });
    let i = if env == Env::Telegram { 0 } else { 2 } + color as usize;
    svg(handles[i].clone()).width(size).height(size).into()
}

/// Selettore compatto Telegram / WhatsApp integrato nella testata (o centrato
/// con etichetta nelle schermate di avvio e abbinamento).
fn env_switcher(g: &Gui, labeled: bool) -> Element<'_, Msg> {
    let p = style::p();
    let seg = |env: Env| -> Element<'_, Msg> {
        let (_, name) = brand(env);
        let active = env == g.env;
        let n = env_unread(g, env);
        let content: Element<'_, Msg> = if labeled {
            let mut r = row![
                service_logo(env, SWITCH_LOGO_PX, true),
                text(name)
                    .size(style::fs(13.0))
                    .font(if active { BOLD } else { Font::DEFAULT })
                    .color(if active { p.text } else { p.muted }),
            ]
            .spacing(6)
            .align_y(Center);
            if n > 0 {
                r = r.push(
                    container(
                        text(n.min(99).to_string())
                            .size(style::fs(10.5))
                            .font(BOLD)
                            .color(style::on_color(p.accent)),
                    )
                    .padding([1, 6])
                    .style(style::unread_badge(false)),
                );
            }
            r.into()
        } else {
            let mut face = iced::widget::Stack::new()
                .push(container(service_logo(env, SWITCH_LOGO_PX, true)).center(24));
            if n > 0 {
                let badge = container(
                    text(n.min(99).to_string())
                        .size(style::fs(9.0))
                        .font(BOLD)
                        .color(style::on_color(p.accent)),
                )
                .padding([0, 4])
                .style(style::switcher_badge);
                face = face.push(
                    container(badge)
                        .width(28)
                        .height(24)
                        .align_x(iced::Right)
                        .align_y(iced::Top),
                );
            }
            face.into()
        };
        let pad: [u16; 2] = if labeled { [6, 12] } else { [2, 3] };
        button(content)
            .on_press(Msg::SwitchEnv(env))
            .padding(pad)
            .style(style::switcher_segment(active))
            .into()
    };
    container(row![seg(Env::Telegram), seg(Env::WhatsApp)].spacing(2).align_y(Center))
        .padding(3)
        .style(style::switcher_track)
        .into()
}

/// L'accesso a Telegram nella finestra, un passo alla volta.
fn tg_login<'a>(g: &'a Gui, l: &'a crate::net::Login) -> Element<'a, Msg> {
    use crate::net::Login;
    let p = style::p();
    let field = |ph: &'static str, v: &'a str, secret: bool, on: fn(String) -> Msg, first: bool| -> Element<'a, Msg> {
        let mut t = text_input(ph, v).size(style::fs(style::BODY_PX)).secure(secret).on_input(on).on_submit(Msg::LoginSubmit).style(style::input).padding(10);
        if first {
            t = t.id(crate::LOGIN_FIELD);
        }
        t.into()
    };
    let (title, help, error, fields): (&str, String, Option<&String>, Element<'a, Msg>) = match l {
        Login::Credentials(e) => (
            tr("Collega Telegram"),
            tr("Serve una volta sola: su my.telegram.org → API development tools crea un'app e copia qui API ID e API hash.").into(),
            e.as_ref(),
            column![field("API ID", &g.login_a, false, Msg::LoginA, true), field("API hash", &g.login_b, true, Msg::LoginB, false)]
                .spacing(8)
                .into(),
        ),
        Login::Phone(e) => (
            tr("Il tuo numero"),
            tr("Col prefisso internazionale: ti arriva un codice nell'app Telegram.").into(),
            e.as_ref(),
            field("+39 333 1234567", &g.login_a, false, Msg::LoginA, true),
        ),
        Login::Code(e) => (
            tr("Il codice"),
            tr("Scrivi il codice che Telegram ti ha mandato (nell'app o per SMS).").into(),
            e.as_ref(),
            field("12345", &g.login_a, false, Msg::LoginA, true),
        ),
        Login::Password { hint, error } => (
            tr("Password 2FA"),
            if hint.is_empty() { tr("L'account ha la verifica in due passaggi.").into() } else { trf!("Suggerimento: {}", hint) },
            error.as_ref(),
            field("••••••", &g.login_a, true, Msg::LoginA, true),
        ),
    };
    let mut col = column![
        container(service_logo(Env::Telegram, 84.0, true)).center(84),
        text(title).size(style::fs(24.0)).font(BOLD),
        container(text(help).size(style::fs(13.0)).color(p.muted).align_x(Center)).max_width(440),
        container(fields).width(360),
    ];
    if let Some(e) = error {
        col = col.push(text(e.as_str()).size(style::fs(13.0)).color(p.danger));
    }
    if matches!(l, Login::Credentials(_)) {
        col = col.push(
            button(text("my.telegram.org").size(style::fs(13.0)).color(p.link))
                .on_press(Msg::Link("https://my.telegram.org/apps".into()))
                .style(style::flat(false)),
        );
    }
    centered(col.push(button(text(tr("Avanti"))).on_press(Msg::LoginSubmit).padding([10, 22]).style(style::primary)))
}

/// WhatsApp da collegare: come si fa e cosa sapere, poi il QR.
fn wa_linking(g: &Gui) -> Element<'_, Msg> {
    let p = style::p();
    let step = |n: &'static str, t: &'static str| -> Element<'_, Msg> {
        row![
            container(text(n).size(13).font(BOLD).color(iced::Color::WHITE)).center(24).style(style::avatar(WHATSAPP_GREEN)),
            text(t).size(style::fs(14.0)),
        ]
        .spacing(10)
        .align_y(Center)
        .into()
    };
    centered(column![
        container(service_logo(Env::WhatsApp, 92.0, true)).center(92),
        text(tr("Collega WhatsApp")).size(style::fs(26.0)).font(BOLD),
        text(tr("Rondine si collega come dispositivo, come WhatsApp Web.")).color(p.muted),
        space().height(6),
        container(
            column![
                step("1", tr("Apri WhatsApp sul telefono")),
                step("2", tr("Impostazioni → Dispositivi collegati → Collega un dispositivo")),
                step("3", tr("Inquadra il QR che comparirà qui")),
            ]
            .spacing(10),
        )
        .padding([14, 22])
        .style(style::pill(p.sidebar)),
        container(
            text(tr("Collegamento non ufficiale: WhatsApp potrebbe sospendere il numero, meglio provare prima con un numero secondario. Le chat arrivano dal telefono e restano solo su questo PC."))
                .size(style::fs(12.0))
                .color(p.muted)
                .align_x(Center),
        )
        .max_width(480),
        space().height(4),
        button(text(tr("Mostra il QR"))).on_press(Msg::LinkWhatsApp(false)).padding([10, 22]).style(style::send_round),
        space().height(8),
        // oppure il codice di 8 caratteri, se il QR non si può inquadrare
        text(tr("Oppure collega col numero di telefono:")).size(style::fs(13.0)).color(p.muted),
        row![
            text_input("+39 333 1234567", &g.wa_phone).size(style::fs(style::BODY_PX))
                .on_input(Msg::WaPhone)
                .on_submit(Msg::LinkWhatsApp(true))
                .style(style::input)
                .padding(9)
                .width(220),
            button(text(tr("Ricevi il codice")))
                .on_press_maybe((g.wa_phone.chars().filter(|c| c.is_ascii_digit()).count() >= 8).then_some(Msg::LinkWhatsApp(true)))
                .padding([9, 14])
                .style(style::flat(true)),
        ]
        .spacing(8)
        .align_y(Center),
    ])
}

/// Il QR da inquadrare (o il codice da scrivere sul telefono).
fn wa_pairing<'a>(qr: Option<&'a iced::widget::qr_code::Data>, code: Option<&'a str>) -> Element<'a, Msg> {
    let p = style::p();
    let what: Element<'a, Msg> = match (qr, code) {
        (Some(data), _) => container(iced::widget::qr_code(data).cell_size(5))
            .padding(14)
            .style(style::fill(iced::Color::WHITE))
            .into(),
        (None, Some(c)) => text(c).size(style::fs(40.0)).font(BOLD).into(),
        (None, None) => text(tr("aspetto il QR…")).color(p.muted).into(),
    };
    let (title, how) = if code.is_some() && qr.is_none() {
        (
            tr("Scrivi il codice sul telefono"),
            tr("WhatsApp → Dispositivi collegati → Collega un dispositivo → Collega con il numero di telefono"),
        )
    } else {
        (tr("Inquadra il QR col telefono"), tr("WhatsApp → Impostazioni → Dispositivi collegati → Collega un dispositivo"))
    };
    centered(column![
        text(title).size(style::fs(22.0)).font(BOLD),
        text(how).size(style::fs(13.0)).color(p.muted),
        space().height(6),
        what,
        text(tr("Il QR si rinnova da solo ogni poco: se scade, aspetta il nuovo.")).size(style::fs(12.0)).color(p.muted),
    ])
}

/// Foto a tutta finestra: rotella per lo zoom, trascina per spostarla,
/// Esc o chiudi per uscire.
fn photo_viewer(path: &std::path::Path) -> Element<'_, Msg> {
    let p = style::p();
    let bar = row![
        space().width(Fill),
        button(text(tr("Apri fuori")).size(style::fs(13.0)))
            .on_press(Msg::Link(format!("file://{}", path.display())))
            .padding([6, 12])
            .style(style::flat(false)),
        icon_btn(Icon::Close, iced::Color::WHITE, 18.0, false, Msg::Cancel),
    ]
    .spacing(8)
    .align_y(Center);
    container(
        column![
            container(bar).padding(10),
            image::viewer(image::Handle::from_path(path))
                .width(Fill)
                .height(Fill)
                .min_scale(0.5)
                .max_scale(8.0)
                .scale_step(0.15),
            container(text(tr("rotella per lo zoom · trascina per spostare · Esc chiude")).size(style::fs(12.0)).color(p.muted))
                .center_x(Fill)
                .padding(8),
        ],
    )
    .width(Fill)
    .height(Fill)
    .style(style::fill(iced::Color { a: 0.94, ..style::mix(p.bg, iced::Color::BLACK, 0.6) }))
    .into()
}

fn centered<'a>(c: Column<'a, Msg>) -> Element<'a, Msg> {
    container(c.spacing(12).align_x(Center))
        .center(Fill)
        .padding(16)
        .style(style::fill(style::p().bg))
        .into()
}

/// il marchio della schermata di avvio: la rondine sul colore d'accento
fn logo<'a>(c: iced::Color) -> Element<'a, Msg> {
    container(rondine_logo(iced::Color::WHITE, 56.0))
        .center(92)
        .style(style::avatar(c))
        .into()
}

/// La rotella: dodici puntini in cerchio, la scia sbiadisce dietro la
/// testa (un giro al secondo, guidato dal Tick dell'avvio).
fn spinner<'a>(g: &Gui, size: f32) -> Element<'a, Msg> {
    const N: usize = 12;
    let p = style::p();
    let head = (g.now.duration_since(g.epoch).as_millis() / 83) as usize % N;
    let dot = size * 0.14;
    let r = (size - dot) / 2.0;
    let mut wheel = iced::widget::Stack::new().width(size).height(size);
    for i in 0..N {
        let a = i as f32 / N as f32 * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
        let age = (head + N - i) % N;
        let c = iced::Color { a: (1.0 - age as f32 / N as f32).max(0.12), ..p.accent };
        wheel = wheel.push(
            container(container(space()).width(dot).height(dot).style(style::avatar(c))).padding(
                iced::Padding { top: r + r * a.sin(), left: r + r * a.cos(), right: 0.0, bottom: 0.0 },
            ),
        );
    }
    wheel.into()
}

/// Si può mostrare la finestra «scheletro» invece della schermata di
/// avvio? Solo con un account già usato su questo PC (altrimenti arriva
/// l'accesso o il QR) e finché WhatsApp risponde.
fn skeleton_ok(g: &Gui) -> bool {
    use std::sync::atomic::{AtomicBool, Ordering};
    // si ricorda solo il sì: il file della sessione non sparisce da solo
    static TG: AtomicBool = AtomicBool::new(false);
    static WA: AtomicBool = AtomicBool::new(false);
    let known = |flag: &AtomicBool, check: fn() -> bool| {
        flag.load(Ordering::Relaxed) || {
            let yes = check();
            flag.store(yes, Ordering::Relaxed);
            yes
        }
    };
    match g.env {
        Env::Telegram => known(&TG, rondine::backend::tg::has_session),
        Env::WhatsApp => {
            #[cfg(feature = "whatsapp")]
            let has = known(&WA, rondine::backend::wa::has_session);
            #[cfg(not(feature = "whatsapp"))]
            let has = {
                let _ = &WA;
                false
            };
            // WhatsApp muto da 30 s: meglio la schermata che lo spiega
            has && !g.wa_since.is_some_and(|t| t.elapsed().as_secs() >= 30)
        }
    }
}

/// Lo stato del collegamento da mostrare in testata: quello dell'avvio
/// (passi 0-1 «Connessione», 2 «Aggiornamento») o quello in linea.
pub fn net_state(g: &Gui) -> rondine::send::Net {
    use rondine::send::Net;
    let of = |phase: &Phase, app: &App| match phase {
        Phase::Connecting(step, _) => {
            if *step >= 2 {
                Net::Updating
            } else {
                Net::Connecting
            }
        }
        Phase::Ready => app.net,
        _ => Net::Online,
    };
    let mine = of(&g.phase, &g.app);
    let other = g.parked.as_ref().map(|k| of(&k.phase, &k.app));
    let rank = |n: Net| match n {
        Net::Online => 0,
        Net::Updating => 1,
        Net::Connecting => 2,
    };
    match (g.feed(), g.rail_env, other) {
        (true, Some(e), Some(o)) if e != g.env => o,
        (true, None, Some(o)) if rank(o) > rank(mine) => o,
        _ => mine,
    }
}

/// Il titolo della lista: il nome, o la rotellina con «Connessione…» /
/// «Aggiornamento…» finché il servizio non è in linea.
fn list_title<'a>(g: &Gui, title: &'a str) -> Element<'a, Msg> {
    use rondine::send::Net;
    let p = style::p();
    match net_state(g) {
        Net::Online => text(title).size(style::fs(20.0)).font(BOLD).width(Fill).into(),
        n => row![
            spinner(g, 16.0),
            text(if n == Net::Connecting { tr("Connessione…") } else { tr("Aggiornamento…") })
                .size(style::fs(17.0))
                .font(BOLD)
                .color(p.muted),
        ]
        .spacing(10)
        .align_y(Center)
        .width(Fill)
        .into(),
    }
}

/// La lista durante l'avvio: righe grigie che pulsano al posto delle chat.
fn skeleton_sidebar(g: &Gui, compact: bool) -> Element<'_, Msg> {
    const NAME_W: [f32; 6] = [128.0, 92.0, 150.0, 110.0, 76.0, 136.0];
    const LINE_W: [f32; 6] = [196.0, 160.0, 214.0, 132.0, 182.0, 150.0];
    let p = style::p();
    let t = g.now.duration_since(g.epoch).as_secs_f32();
    // un'onda che scende lungo la lista
    let shade = |i: usize| iced::Color { a: 0.06 + 0.07 * (0.5 + 0.5 * (t * 3.2 - i as f32 * 0.45).sin()), ..p.text };
    let bar = |w: f32, h: f32, c: iced::Color| container(space()).width(w).height(h).style(style::rounded(c, h / 2.0));
    let mut list = Column::new().spacing(2);
    for i in 0..10 {
        let c = shade(i);
        let face = container(space())
            .width(UNIGRAM_ITEM_AVATAR)
            .height(UNIGRAM_ITEM_AVATAR)
            .style(style::rounded(c, UNIGRAM_ITEM_AVATAR / 2.0));
        if compact {
            list = list.push(container(face).center_x(Fill).padding([6, 4]));
            continue;
        }
        let lines = column![bar(NAME_W[i % 6], 12.0, c), bar(LINE_W[i % 6], 10.0, c)].spacing(10);
        list = list.push(
            container(row![face, lines].spacing(UNIGRAM_ITEM_GAP).align_y(Center)).padding([8, 10]).width(Fill),
        );
    }
    let head: Element<'_, Msg> = if compact {
        container(spinner(g, 18.0)).center_x(Fill).padding([16, 4]).into()
    } else {
        container(list_title(g, "")).height(36).padding([0, 6]).into()
    };
    let head = column![container(head).padding([10, 12]), h_divider()];
    container(column![head, list.padding(list_pad())].height(Fill).clip(true))
        .width(sidebar_width(compact))
        .height(Fill)
        .style(style::panel(p.sidebar))
        .into()
}

/// Schermata di avvio: marchio, rotella e i tre passi (fatti, in corso,
/// da fare) con la riga di stato che arriva dalla rete.
fn loading<'a>(g: &Gui, step: u8, status: &'a str) -> Element<'a, Msg> {
    let p = style::p();
    let steps_l = match g.env {
        Env::Telegram => [tr("Connessione a Telegram"), tr("Verifica dell'account"), tr("Caricamento delle chat")],
        Env::WhatsApp => [tr("Connessione a WhatsApp"), tr("Sincronizzazione col telefono"), tr("Caricamento delle chat")],
    };
    let (color, name) = brand(g.env);
    let mut steps = Column::new().spacing(8);
    for (i, label) in steps_l.iter().enumerate() {
        let (mark, color): (Element<'_, Msg>, iced::Color) = match (i as u8).cmp(&step) {
            std::cmp::Ordering::Less => (icon(Icon::Check, p.link, 14.0), p.link),
            std::cmp::Ordering::Equal => (icon(Icon::Unread, p.accent, 12.0), p.text),
            std::cmp::Ordering::Greater => (container(space()).width(14).height(14).into(), p.muted),
        };
        steps = steps.push(
            row![container(mark).center(18), text(*label).size(style::fs(14.0)).color(color)]
                .spacing(8)
                .align_y(Center),
        );
    }
    let card = container(steps).padding([14, 22]).style(style::card(p.sidebar));
    // con due ambienti il marchio dice quale si sta collegando
    let subtitle = if g.two_envs() { trf!("{} leggero per Linux", name) } else { tr("Telegram leggero per Linux").into() };
    // WhatsApp che non risponde: lo si dice, invece di far girare la rotella
    let silent = g.env == Env::WhatsApp && g.wa_since.is_some_and(|t| t.elapsed().as_secs() >= 30);
    let hint: Element<'_, Msg> = if silent {
        container(
            text(tr("WhatsApp non risponde: controlla la connessione (deve raggiungere web.whatsapp.com). Rondine continua a riprovare da sola."))
                .size(style::fs(12.0))
                .color(p.danger)
                .align_x(Center),
        )
        .max_width(460)
        .into()
    } else {
        space().height(0).into()
    };
    centered(column![
        logo(if g.two_envs() { color } else { p.accent }),
        text("Rondine").size(style::fs(30.0)).font(BOLD),
        text(subtitle).size(style::fs(13.0)).color(p.muted),
        space().height(14),
        spinner(g, 54.0),
        text(status).size(style::fs(13.0)).color(p.muted),
        space().height(6),
        card,
        hint,
    ])
}

/// Avvio fallito: cosa è successo e come rimediare. Con due ambienti
/// l'altro resta usabile: qui si riprova, non si chiude.
fn failed<'a>(g: &Gui, e: &'a str) -> Element<'a, Msg> {
    let p = style::p();
    let (title, hint) = match g.env {
        Env::Telegram => (
            tr("Rondine non riesce a partire"),
            tr("Controlla la connessione e riprova."),
        ),
        Env::WhatsApp => (
            tr("WhatsApp non si collega"),
            tr("Controlla la connessione; se hai scollegato il dispositivo dal telefono, ricollegalo col QR."),
        ),
    };
    let mut buttons = row![button(text(tr("Riprova"))).on_press(Msg::Retry).padding([8, 18]).style(style::primary)].spacing(8);
    if g.parked.is_none() {
        buttons = buttons.push(button(text(tr("Chiudi"))).on_press(Msg::Quit).padding([8, 18]).style(style::flat(false)));
    }
    centered(column![
        container(icon(Icon::Alert, iced::Color::WHITE, 44.0))
            .center(88)
            .style(style::avatar(p.danger)),
        text(title).size(style::fs(22.0)).font(BOLD),
        container(text(e).color(p.danger).align_x(Center)).max_width(520),
        text(hint).size(style::fs(12.0)).color(p.muted),
        space().height(6),
        buttons,
    ])
}

// ---------------------------------------------------------------- sidebar

/// La larghezza della lista chat: quella stretta in modo compatto, altrimenti
/// quella piena. Input: `compact`, se la lista mostra solo gli avatar.
/// Output: la larghezza. Effetti: nessuno.
fn sidebar_width(compact: bool) -> f32 {
    if compact {
        COMPACT_W
    } else {
        UNIGRAM_SIDEBAR_W
    }
}

/// Filo orizzontale sottile sotto le intestazioni.
fn h_divider<'a>() -> Element<'a, Msg> {
    container(space())
        .width(Fill)
        .height(UNIGRAM_DIVIDER_W)
        .style(style::divider)
        .into()
}

/// L'ingranaggio delle impostazioni nella lista.
fn gear_button(g: &Gui) -> Element<'_, Msg> {
    let p = style::p();
    let color = if g.show_settings { p.accent } else { p.muted };
    icon_btn(Icon::Settings, color, 17.0, g.show_settings, Msg::ToggleSettings)
}

/// La stella dei messaggi importanti nella lista.
fn star_button(g: &Gui) -> Element<'_, Msg> {
    let p = style::p();
    let (kind, color) = if g.show_starred {
        (Icon::StarFilled, p.accent)
    } else {
        (Icon::Star, p.muted)
    };
    icon_btn(kind, color, 16.5, g.show_starred, Msg::ShowStarred(!g.show_starred))
}

/// Riconosce i prefissi emoji generati da `RowKind::summary()` così la GUI
/// li sostituisce con icone vettoriali monocromatiche coerenti col tema.
fn strip_preview_icon(s: &str) -> (Option<Icon>, &str) {
    const PREFIXES: [(&str, Icon); 10] = [
        ("🖼 ", Icon::Image),
        ("📷 ", Icon::Image),
        ("🎥 ", Icon::Video),
        ("📹 ", Icon::Video),
        ("🎤 ", Icon::Mic),
        ("📄 ", Icon::File),
        ("🎵 ", Icon::Music),
        ("📍 ", Icon::MapPin),
        ("📊 ", Icon::BarChart),
        ("📇 ", Icon::Contact),
    ];
    for (prefix, kind) in PREFIXES {
        if let Some(rest) = s.strip_prefix(prefix) {
            return (Some(kind), rest);
        }
    }
    (None, s)
}

/// Le cartelle di Telegram, da qualunque parte sia (in vista o parcheggiato).
fn tg_folders(g: &Gui) -> &[model::Folder] {
    if g.env == Env::Telegram {
        &g.app.folders
    } else {
        g.parked.as_ref().map_or(&[][..], |k| &k.app.folders[..])
    }
}

fn sidebar(g: &Gui, compact: bool) -> Element<'_, Msg> {
    let app = &g.app;
    let p = style::p();
    let needle = g.filter.to_lowercase();
    let open = app.open;
    let favorite = |d: &model::DialogInfo| g.settings.favorites.contains(&d.peer_id.0);
    // archivio a parte; il filtro scelto vale per la lista principale
    let visible = |d: &&model::DialogInfo| {
        if d.archived != g.show_archived {
            return false;
        }
        if !needle.is_empty() {
            return d.name.to_lowercase().contains(&needle);
        }
        g.show_archived
            || match g.chat_filter {
                ChatFilter::All => true,
                ChatFilter::Unread => d.unread > 0 || d.unread_mark,
                ChatFilter::Favorites => favorite(d),
                ChatFilter::Groups => d.is_group && !d.broadcast,
                ChatFilter::Channels => d.broadcast,
                ChatFilter::Folder(id) => match tg_folders(g).iter().find(|f| f.id == id) {
                    Some(f) => f.contains(d),
                    None => true,
                },
            }
    };
    // le chat da mostrare con il loro ambiente: col feed unico anche
    // quelle dell'altro, tutte per data (le fissate in alto)
    let mut entries: Vec<(Env, &App, &model::DialogInfo)> = app.contacts.iter().map(|d| (g.env, app, d)).collect();
    let feed = g.feed();
    if let (true, Some(k)) = (feed, &g.parked) {
        entries.extend(k.app.contacts.iter().map(|d| (g.other_env(), &k.app, d)));
        entries.sort_by_key(|(_, _, d)| (!d.pinned, std::cmp::Reverse(d.last.as_ref().map_or(0, |l| l.date))));
        // il servizio scelto nella barra a sinistra
        if let Some(only) = g.rail_env.filter(|_| show_rail(g, compact)) {
            entries.retain(|e| e.0 == only);
        }
    }
    // le cartelle sono di Telegram: le chat WhatsApp non ci stanno
    if matches!(g.chat_filter, ChatFilter::Folder(_)) && needle.is_empty() && !g.show_archived {
        entries.retain(|e| e.0 == Env::Telegram);
    }
    // gli stati di WhatsApp non sono una chat: hanno la loro voce in cima
    let status = entries.iter().position(|e| e.2.peer_id == model::WA_STATUS).map(|i| entries.remove(i));
    // i canali WhatsApp, come nell'app, non stanno fra le chat: hanno la
    // loro voce e il filtro «Canali»
    let wa_channels: Vec<&model::DialogInfo> = entries
        .iter()
        .filter(|e| e.0 == Env::WhatsApp && e.2.broadcast && !e.2.archived)
        .map(|e| e.2)
        .collect();
    if g.chat_filter != ChatFilter::Channels && needle.is_empty() {
        entries.retain(|e| !(e.0 == Env::WhatsApp && e.2.broadcast));
    }
    let mut list = Column::new().spacing(2);
    if let (false, false, true, Some((env, _, d))) = (compact, g.show_archived, needle.is_empty(), status) {
        let badge_ico = container(icon(Icon::Status, p.accent, 18.0))
            .center(38)
            .style(style::icon_badge(p.accent, true));
        let mut line = row![
            container(badge_ico).width(UNIGRAM_ITEM_AVATAR).align_x(Center),
            text(tr("Stati")).size(style::fs(UNIGRAM_NAME_PX)).font(BOLD).width(Fill),
        ]
        .spacing(UNIGRAM_ITEM_GAP)
        .align_y(Center);
        if d.unread > 0 {
            line = line.push(unigram_badge(d.unread.min(999).to_string(), false));
        }
        let open_it = Msg::Open(d.peer_id);
        list = list.push(
            button(line)
                .on_press(if env == g.env { open_it } else { Msg::InEnv(env, Box::new(open_it)) })
                .padding([8, 10])
                .width(Fill)
                .style(style::list_item(env == g.env && open == Some(model::WA_STATUS))),
        );
    }
    if !compact && !g.show_archived && needle.is_empty() && g.chat_filter == ChatFilter::All && !wa_channels.is_empty() {
        let unread: usize = wa_channels.iter().filter(|d| !d.muted).map(|d| d.unread).sum();
        let badge_ico = container(icon(Icon::Channel, p.accent, 18.0))
            .center(38)
            .style(style::icon_badge(p.accent, true));
        let mut line = row![
            container(badge_ico).width(UNIGRAM_ITEM_AVATAR).align_x(Center),
            text(tr("Canali")).size(style::fs(UNIGRAM_NAME_PX)).width(Fill),
            text(wa_channels.len().to_string()).size(style::fs(12.0)).color(p.muted),
        ]
        .spacing(UNIGRAM_ITEM_GAP)
        .align_y(Center);
        if unread > 0 {
            line = line.push(unigram_badge(unread.min(999).to_string(), true));
        }
        list = list.push(
            button(line)
                .on_press(Msg::ChatFilter(ChatFilter::Channels))
                .padding([8, 10])
                .width(Fill)
                .style(style::list_item(false)),
        );
    }
    if !compact && !g.show_archived && needle.is_empty() {
        let archived: Vec<&model::DialogInfo> = entries.iter().map(|e| e.2).filter(|d| d.archived).collect();
        // su WhatsApp la voce c'è sempre, come nell'app
        if !archived.is_empty() || g.env == Env::WhatsApp || feed {
            let unread = archived.iter().filter(|d| d.unread > 0 && !d.muted).count();
            let badge_ico = container(icon(Icon::Archive, p.muted, 18.0))
                .center(38)
                .style(style::icon_badge(p.muted, true));
            let mut line = row![
                container(badge_ico).width(UNIGRAM_ITEM_AVATAR).align_x(Center),
                text(tr("Archiviate")).size(style::fs(UNIGRAM_NAME_PX)).width(Fill),
            ]
            .spacing(UNIGRAM_ITEM_GAP)
            .align_y(Center);
            if unread > 0 {
                line = line.push(unigram_badge(unread.to_string(), true));
            }
            list = list.push(
                button(line)
                    .on_press(Msg::ShowArchived(true))
                    .padding([8, 10])
                    .width(Fill)
                    .style(style::list_item(false)),
            );
        }
    }
    // le prime fissate stanno nella striscia in alto: nell'elenco quelle
    // seguono la data come le altre
    let strip = !compact && !g.show_archived && needle.is_empty() && g.chat_filter == ChatFilter::All;
    let pins: Vec<(Env, &App, &model::DialogInfo)> = if strip {
        entries.iter().filter(|e| e.2.pinned && visible(&e.2)).take(PINS_MAX).copied().collect()
    } else {
        Vec::new()
    };
    if !pins.is_empty() {
        let in_strip = |e: &(Env, &App, &model::DialogInfo)| pins.iter().any(|p| p.0 == e.0 && p.2.peer_id == e.2.peer_id);
        entries.sort_by_key(|e| {
            (!(e.2.pinned && !in_strip(e)), std::cmp::Reverse(e.2.last.as_ref().map_or(0, |l| l.date)))
        });
    }
    for &(env, app, d) in entries.iter().filter(|e| visible(&e.2)) {
        // un'azione su una chat dell'altro ambiente passa da lì
        let here = move |m: Msg| if env == g.env { m } else { Msg::InEnv(env, Box::new(m)) };
        let is_open = env == g.env && open.is_some_and(|o| model::same_peer(o, d.peer_id));
        let face_of = |size: f32| -> Element<'_, Msg> {
            if feed { env_badge(g, avatar(app, d, size), env, size) } else { avatar(app, d, size) }
        };
        if compact {
            let mut face = iced::widget::Stack::new().push(face_of(44.0));
            if d.unread > 0 || d.unread_mark {
                let b: Element<'_, Msg> = if d.unread > 0 {
                    container(
                        text(d.unread.min(99).to_string())
                            .size(style::fs(10.0))
                            .font(BOLD)
                            .color(if d.muted { p.text } else { style::on_color(p.accent) }),
                    )
                    .padding([1, 5])
                    .style(style::unread_badge(d.muted))
                    .into()
                } else {
                    container(space()).width(10).height(10).style(style::unread_badge(d.muted)).into()
                };
                face = face.push(container(b).width(44.0).align_x(iced::Right));
            }
            list = list.push(
                button(container(face).center_x(Fill))
                    .on_press(here(Msg::Open(d.peer_id)))
                    .padding([6, 4])
                    .width(Fill)
                    .style(style::list_item(is_open)),
            );
            continue;
        }
        // voce piatta, foto tonda e barretta se è aperta
        list = list.push(
            mouse_area(unigram_chat_item(g, app, d, env)).on_right_press(Msg::ChatMenu(Some(d.peer_id))),
        );
        if g.chat_menu == Some(d.peer_id) {
            list = list.push(chat_menu(d, favorite(d), here));
        }
    }
    let head: Element<'_, Msg> = if compact {
        let mut col = Column::new().spacing(6).align_x(Center);
        if show_env_switch(g, true) {
            col = col.push(env_switcher(g, false));
        }
        col = col.push(row![star_button(g), gear_button(g)].spacing(4).align_y(Center));
        column![container(col).center_x(Fill).padding([10, 4]), h_divider()].into()
    } else if g.show_archived {
        let bar = row![
            icon_btn(Icon::Back, p.text, 18.0, false, Msg::ShowArchived(false)),
            text(tr("Archiviate")).size(style::fs(16.0)).font(BOLD).width(Fill),
        ]
        .spacing(8)
        .align_y(Center);
        column![container(bar).padding([10, 12]), h_divider()].into()
    } else {
        unigram_sidebar_head(g, &pins)
    };
    let empty = !compact && !entries.iter().any(|e| visible(&e.2));
    let mut body = Column::new().push(head);
    if empty {
        let what = if g.show_archived { tr("Nessuna chat archiviata") } else { tr("Nessuna chat qui") };
        body = body.push(container(text(what).size(style::fs(13.0)).color(p.muted)).center_x(Fill).padding(20));
    }
    body = body.push(vscroll(list.padding(list_pad())).height(Fill));
    if g.settings.low_power && !compact {
        let soft = std::env::var("ICED_BACKEND").is_ok_and(|b| b == "tiny-skia");
        let label = if soft { tr("poche risorse · tiny-skia · media al clic") } else { tr("poche risorse · media al clic") };
        let dot = container(space()).width(6).height(6).style(style::rounded(p.accent, 3));
        body = body.push(h_divider()).push(
            container(
                row![dot, text(label).size(style::fs(11.0)).font(Font::MONOSPACE).color(p.muted)].spacing(8).align_y(Center),
            )
            .padding([9, 16]),
        );
    }
    container(body)
        .width(sidebar_width(compact))
        .height(Fill)
        .style(style::panel(p.sidebar))
        .into()
}

/// Lo spazio intorno alla lista chat.
fn list_pad() -> iced::Padding {
    iced::Padding {
        top: 6.0,
        right: UNIGRAM_LIST_PAD,
        bottom: 8.0,
        left: UNIGRAM_LIST_PAD,
    }
}

/// La testata della lista: titolo, ricerca, chat fissate e filtri.
fn unigram_sidebar_head<'a>(g: &'a Gui, pins: &[(Env, &'a App, &'a model::DialogInfo)]) -> Element<'a, Msg> {
    let p = style::p();
    let title = match (g.feed(), g.rail_env) {
        (true, Some(e)) => brand(e).1,
        _ => tr("Chat"),
    };
    let mut top = row![list_title(g, title)]
        .spacing(4)
        .height(36)
        .align_y(Center);
    top = top.push(icon_btn(Icon::Edit, p.muted, 18.0, g.show_new, Msg::NewChat(None)));
    if !show_rail(g, false) {
        top = top.push(star_button(g)).push(gear_button(g));
    }
    let mut search_row = row![
        icon(Icon::Search, p.muted, 16.0),
        text_input(tr("Cerca chat…"), &g.filter)
            .id(SEARCH)
            .size(style::fs(14.0))
            .style(style::flat_input)
            .on_input(Msg::Filter)
            .padding([8, 2])
            .width(Fill),
    ]
    .spacing(6)
    .align_y(Center);
    search_row = if g.filter.is_empty() {
        search_row.push(text("Ctrl K").size(style::fs(10.0)).font(Font::MONOSPACE).color(p.muted))
    } else {
        search_row.push(
            button(container(icon(Icon::Close, p.muted, 13.0)).center(20))
                .on_press(Msg::Filter(String::new()))
                .padding(0)
                .style(style::icon_button(false)),
        )
    };
    let search = container(search_row)
        .padding([1, 12])
        .width(Fill)
        .style(style::search_shell(!g.filter.is_empty()));
    let mut col = column![top, search].spacing(12);
    if !pins.is_empty() {
        let faces = pins.iter().map(|&(env, app, d)| {
            let open = Msg::Open(d.peer_id);
            let news = (d.unread > 0 || d.unread_mark) && !d.muted;
            let face = container(avatar(app, d, 42.0)).padding(4).style(style::ring(news));
            let name = d.name.split_whitespace().next().unwrap_or("");
            let cell = column![
                face,
                text(ellipsize(name, scaled_chars(8)))
                    .size(style::fs(11.0))
                    .color(p.muted)
                    .wrapping(text::Wrapping::None),
            ]
            .spacing(4)
            .align_x(Center)
            .width(Fill);
            button(cell)
                .on_press(if env == g.env { open } else { Msg::InEnv(env, Box::new(open)) })
                .padding([2, 0])
                .width(Fill)
                .style(style::soft(None, p.text, 10))
                .into()
        });
        col = col.push(
            column![
                text(tr("FISSATE")).size(style::fs(11.0)).font(BOLD).color(p.muted),
                // sempre cinque posti: con poche fissate non si allargano
                Row::with_children(faces).extend((pins.len()..PINS_MAX).map(|_| space().width(Fill).into())),
            ]
            .spacing(6),
        );
    }
    let unread = env_unread(g, Env::Telegram) + env_unread(g, Env::WhatsApp);
    let filter = |label: &'static str, f: ChatFilter| -> Element<'a, Msg> {
        let on = g.chat_filter == f;
        let mut line = row![text(label).size(style::fs(12.0))].spacing(6).align_y(Center);
        if f == ChatFilter::Unread && unread > 0 {
            line = line.push(text(unread.min(99).to_string()).size(style::fs(10.0)).font(MONO));
        }
        button(line).on_press(Msg::ChatFilter(f)).padding([5, 10]).style(style::chip(on)).into()
    };
    let mut filters = vec![filter(tr("Tutte"), ChatFilter::All), filter(tr("Non lette"), ChatFilter::Unread)];
    if !g.settings.favorites.is_empty() || g.chat_filter == ChatFilter::Favorites {
        filters.push(filter(tr("Preferite"), ChatFilter::Favorites));
    }
    filters.push(filter(tr("Gruppi"), ChatFilter::Groups));
    filters.push(filter(tr("Canali"), ChatFilter::Channels));
    let tg_shown = g.env == Env::Telegram || g.feed();
    for f in tg_folders(g).iter().filter(|_| tg_shown) {
        let on = g.chat_filter == ChatFilter::Folder(f.id);
        filters.push(
            button(text(f.title.as_str()).size(style::fs(12.0)))
                .on_press(Msg::ChatFilter(ChatFilter::Folder(f.id)))
                .padding([5, 10])
                .style(style::chip(on))
                .into(),
        );
    }
    col = col.push(Row::with_children(filters).spacing(6).wrap());
    container(col).padding(iced::Padding { top: 16.0, right: 16.0, bottom: 2.0, left: 16.0 }).into()
}

/// La pastiglia dei messaggi non letti: pillola piena d'accento per chat attive,
/// discreta e neutra per chat silenziate.
fn unigram_badge<'a>(count: String, muted: bool) -> Element<'a, Msg> {
    let p = style::p();
    let fg = if muted { p.text } else { style::on_color(p.accent) };
    let digits = count.trim().chars().count() as f32;
    let width = (UNIGRAM_BADGE_PAD_X * 2.0 + digits * UNIGRAM_BADGE_DIGIT_W).max(UNIGRAM_BADGE_MIN_W);
    container(text(count).size(style::fs(UNIGRAM_TIME_PX)).font(BOLD).color(fg))
        .width(width)
        .height(UNIGRAM_BADGE_H)
        .align_x(Center)
        .align_y(Center)
        .style(style::unread_badge(muted))
        .into()
}

/// Caratteri che entrano nel nome e nell'anteprima di una voce.
fn unigram_list_room(time: &str, d: &model::DialogInfo) -> (usize, usize) {
    let width = sidebar_width(false);
    let mut room = width - UNIGRAM_ITEM_AVATAR - 58.0 - time.chars().count() as f32 * 7.5;
    if d.last.as_ref().is_some_and(|l| l.outgoing) {
        room -= 20.0;
    }
    if d.is_group {
        room -= 20.0;
    }
    let name = (room / 7.8).max(4.0) as usize;
    let preview = ((width - UNIGRAM_ITEM_AVATAR - 84.0) / 6.6) as usize;
    (name, preview)
}

/// Una voce della lista chat: foto tonda, nome in evidenza, icone vettoriali
/// coerenti col tema, anteprima e pastiglia dei non letti.
fn unigram_chat_item<'a>(g: &Gui, app: &App, d: &model::DialogInfo, env: Env) -> Element<'a, Msg> {
    let p = style::p();
    let open = env == g.env && g.app.open.is_some_and(|o| model::same_peer(o, d.peer_id));
    let here = move |m: Msg| if env == g.env { m } else { Msg::InEnv(env, Box::new(m)) };
    let face: Element<'a, Msg> = if g.feed() {
        env_badge(g, avatar_dot(app, d, UNIGRAM_ITEM_AVATAR, iced::Top), env, UNIGRAM_ITEM_AVATAR)
    } else {
        avatar(app, d, UNIGRAM_ITEM_AVATAR)
    };
    let time = d.last.as_ref().map(|l| list_time(g, l.date)).unwrap_or_default();
    let muted = if open { style::muted_on(p.selected) } else { p.muted };
    let (name_max, preview_max) = unigram_list_room(&time, d);
    // riga 1: (gruppo/canale) nome … spunte e ora
    let mut top = Row::new().spacing(5).align_y(Center);
    if d.broadcast {
        top = top.push(icon(Icon::Channel, p.muted, 13.5));
    } else if d.is_group {
        top = top.push(icon(Icon::Group, p.muted, 13.5));
    }
    top = top.push(
        container(
            text(ellipsize(&d.name, scaled_chars(name_max)))
                .size(style::fs(UNIGRAM_NAME_PX))
                .font(BOLD)
                .wrapping(text::Wrapping::None),
        )
        .width(Fill)
        .clip(true),
    );
    if let Some(last) = &d.last {
        if last.outgoing {
            top = top.push(ticks(last.id, d.read_out, 12.0));
        }
        let news = d.unread > 0 && !d.muted;
        top = top.push(text(time).size(style::fs(UNIGRAM_TIME_PX)).color(if open { muted } else if news { p.accent } else { p.muted }));
    }
    // riga 2: anteprima (con icona media vettoriale) o «sta scrivendo…» … stato e pastiglia
    let (preview_icon, preview_text, color) = match app.typing_in(d.peer_id) {
        Some(t) => (None, format!("{t}{}", dots(g)), if open { p.text } else { p.link }),
        None => {
            let raw = d.last.as_ref().and_then(|l| l.text.lines().next()).unwrap_or("");
            let (ic, clean) = strip_preview_icon(raw);
            (ic, clean.to_string(), muted)
        }
    };
    // un messaggio a metà passa davanti all'ultimo della chat (quella aperta
    // nell'altro ambiente lo ha ancora nel suo campo di scrittura)
    let draft = if open || app.typing_in(d.peer_id).is_some() {
        None
    } else if app.open == Some(d.peer_id) {
        Some(app.compose.as_str()).filter(|_| app.editing.is_none())
    } else {
        app.drafts.get(&d.peer_id).map(|x| x.text.as_str())
    };
    let draft = draft.map(str::trim).filter(|t| !t.is_empty());
    let mut bottom = Row::new().spacing(5).align_y(Center);
    let (preview_icon, preview_text, preview_max) = match draft {
        Some(t) => {
            bottom = bottom.push(text(tr("Bozza:")).size(style::fs(UNIGRAM_PREVIEW_PX)).color(p.danger));
            (None, t.to_string(), preview_max.saturating_sub(7))
        }
        None => (preview_icon, preview_text, preview_max),
    };
    if let Some(ic) = preview_icon {
        bottom = bottom.push(icon(ic, color, 13.0));
    }
    bottom = bottom.push(
        container(
            text(ellipsize(&preview_text, scaled_chars(preview_max)))
                .size(style::fs(UNIGRAM_PREVIEW_PX))
                .color(color)
                .wrapping(text::Wrapping::None),
        )
        .width(Fill)
        .clip(true),
    );
    if d.muted {
        bottom = bottom.push(icon(Icon::BellOff, p.muted, 12.5));
    }
    if d.pinned {
        bottom = bottom.push(icon(Icon::Pin, p.muted, 12.0));
    }
    if d.unread > 0 {
        bottom = bottom.push(unigram_badge(d.unread.to_string(), d.muted));
    } else if d.unread_mark {
        bottom = bottom.push(
            container(space())
                .width(10)
                .height(10)
                .style(style::unread_badge(d.muted)),
        );
    }
    let line = row![face, column![top, bottom].spacing(3).width(Fill)]
        .spacing(UNIGRAM_ITEM_GAP)
        .align_y(Center);
    button(line)
        .on_press(here(Msg::Open(d.peer_id)))
        .padding(UNIGRAM_ITEM_PAD)
        .width(Fill)
        .style(style::list_item(open || g.chat_menu == Some(d.peer_id)))
        .into()
}

/// Un leggero alone del colore del servizio intorno a una foto tonda.
fn env_halo<'a>(face: Element<'a, Msg>, env: Env, size: f32, strength: f32) -> Element<'a, Msg> {
    let color = brand(env).0;
    container(face)
        .width(size)
        .height(size)
        .style(move |t| container::Style {
            shadow: iced::Shadow { color: color.scale_alpha((0.9 * strength.sqrt()).min(1.0)), offset: iced::Vector::ZERO, blur_radius: 9.0 * strength },
            ..style::rounded(color, size / 2.0)(t)
        })
        .into()
}

/// Col feed unico: il servizio della chat, nell'angolo della foto o come
/// alone intorno.
fn env_badge<'a>(g: &Gui, face: Element<'a, Msg>, env: Env, size: f32) -> Element<'a, Msg> {
    if env_mark(g, EnvMark::Halo) {
        return env_halo(face, env, size, g.settings.halo);
    }
    // un filo del colore della lista intorno, per staccarlo dalla foto
    let dot = container(env_pill(env, 8.0)).padding(2).style(style::rounded(style::p().sidebar, 10));
    iced::widget::Stack::new()
        .push(face)
        .push(container(dot).width(size).height(size).align_x(iced::Right).align_y(iced::Bottom))
        .into()
}

/// Il menu di una chat della lista (tasto destro), aperto sotto la voce.
fn chat_menu<'a>(d: &model::DialogInfo, favorite: bool, here: impl Fn(Msg) -> Msg) -> Element<'a, Msg> {
    let p = style::p();
    let pid = d.peer_id;
    let item = |ic: Icon, label: &'static str, m: Msg| -> Element<'a, Msg> {
        button(
            row![
                container(icon(ic, p.muted, 15.0)).center(20),
                text(label).size(style::fs(13.5)),
            ]
            .spacing(10)
            .align_y(Center),
        )
        .on_press(here(m))
        .width(Fill)
        .padding([7, 12])
        .style(style::flat(false))
        .into()
    };
    let unread = d.unread > 0 || d.unread_mark;
    let mut col = column![
        item(Icon::Archive, if d.archived { tr("Togli dall'archivio") } else { tr("Archivia") }, Msg::ChatDo(pid, model::ChatAction::Archive(!d.archived))),
        item(Icon::Pin, if d.pinned { tr("Non fissare") } else { tr("Fissa in alto") }, Msg::ChatDo(pid, model::ChatAction::Pin(!d.pinned))),
        item(if d.muted { Icon::Bell } else { Icon::BellOff }, if d.muted { tr("Riattiva le notifiche") } else { tr("Silenzia le notifiche") }, Msg::ChatDo(pid, model::ChatAction::Mute(!d.muted))),
        item(Icon::Unread, if unread { tr("Segna come letta") } else { tr("Segna come da leggere") }, Msg::ChatDo(pid, model::ChatAction::MarkUnread(!unread))),
        item(if favorite { Icon::StarFilled } else { Icon::Star }, if favorite { tr("Togli dalle preferite") } else { tr("Aggiungi alle preferite") }, Msg::ToggleFavorite(pid)),
    ]
    .spacing(2);
    col = col.push(
        button(
            row![
                container(icon(Icon::Trash, p.danger, 15.0)).center(20),
                text(if d.is_group { tr("Esci ed elimina") } else { tr("Elimina chat") })
                    .size(style::fs(13.5))
                    .color(p.danger),
            ]
            .spacing(10)
            .align_y(Center),
        )
        .on_press(here(Msg::MenuDelete(pid)))
        .width(Fill)
        .padding([7, 12])
        .style(style::flat(false)),
    );
    container(col)
        .padding(4)
        .width(Fill)
        .style(style::card(style::mix(p.sidebar, p.text, 0.04)))
        .into()
}

/// ✓ inviato, ✓✓ letto: segni vettoriali di `marks::ticks`, nel colore dei link
/// se letto. Input: id del messaggio, ultimo id letto dall'altro, lato in pixel.
/// Output: l'elemento dei segni. Effetti: nessuno.
fn ticks<'a>(id: i32, read_out: i32, size: f32) -> Element<'a, Msg> {
    let p = style::p();
    let read = id > 0 && id <= read_out;
    crate::marks::ticks(read, if read { p.link } else { p.muted }, size)
}

/// ora di oggi, giorno della settimana, oppure la data
fn list_time(g: &Gui, secs: i64) -> String {
    let Some(z) = local(g, secs) else {
        return String::new();
    };
    let today = jiff::Zoned::now().date();
    let d = z.date();
    if d == today {
        z.strftime("%H:%M").to_string()
    } else if (today - d).get_days() < 7 && d < today {
        rondine::i18n::weekdays()[d.weekday().to_monday_zero_offset() as usize].to_string()
    } else {
        z.strftime("%d/%m/%y").to_string()
    }
}

/// Foto profilo tonda (o iniziale su colore) con il pallino «online».
fn avatar<'a>(app: &App, d: &model::DialogInfo, size: f32) -> Element<'a, Msg> {
    avatar_dot(app, d, size, iced::Bottom)
}

/// La foto tonda, o l'iniziale finché non c'è.
fn round_photo<'a>(app: &App, photo_id: Option<i64>, name: &str, size: f32) -> Element<'a, Msg> {
    let photo = photo_id.filter(|_| app.media_prefs.avatars);
    match photo.and_then(|id| app.avatars.get(&id)) {
        // tutte alla stessa misura: è quella preparata all'avvio
        Some(path) => image(crate::imgcache::thumb(path, crate::imgcache::AVATAR_SIDE))
            .width(size)
            .height(size)
            .content_fit(iced::ContentFit::Cover)
            .border_radius(size / 2.0)
            .into(),
        None => initial(name, size),
    }
}

/// Come `avatar`, col pallino «online» in alto o in basso.
fn avatar_dot<'a>(app: &App, d: &model::DialogInfo, size: f32, at: iced::alignment::Vertical) -> Element<'a, Msg> {
    let face = round_photo(app, d.photo_id, &d.name, size);
    if !d.seen.online(jiff::Timestamp::now().as_second()) {
        return face;
    }
    let p = style::p();
    let dot = container(space())
        .width(size * 0.28)
        .height(size * 0.28)
        .style(move |_: &iced::Theme| iced::widget::container::Style {
            background: Some(iced::Background::Color(p.names[1])),
            border: iced::Border {
                radius: (size * 0.14).into(),
                width: 2.0,
                color: p.sidebar,
            },
            ..Default::default()
        });
    iced::widget::stack![
        face,
        container(dot).width(size).height(size).align_x(iced::Right).align_y(at)
    ]
    .into()
}

/// col feed unico, se il segno `m` del servizio della chat aperta è acceso
fn env_mark(g: &Gui, m: EnvMark) -> bool {
    g.feed() && g.settings.has_mark(m)
}

/// Col feed unico, accanto al nome della chat aperta: di che servizio è.
fn env_chip<'a>(g: &Gui, name: Element<'a, Msg>) -> Element<'a, Msg> {
    if !env_mark(g, EnvMark::Chip) {
        return name;
    }
    row![name, env_pill(g.env, 9.0)].spacing(8).align_y(Center).into()
}

/// la barra in alto della chat: col segno «barra» ha il colore del servizio
fn header_style(g: &Gui) -> impl Fn(&iced::Theme) -> container::Style {
    let bar = env_mark(g, EnvMark::Bar).then(|| match g.env {
        Env::Telegram => iced::color!(0x229ed9),
        Env::WhatsApp => iced::color!(0x008069),
    });
    let top = iced::border::top(style::PANEL_RADIUS);
    move |t| match bar {
        Some(c) => container::Style {
            text_color: Some(iced::Color::WHITE),
            ..style::rounded(c, top)(t)
        },
        None => style::rounded(style::p().header, top)(t),
    }
}

/// col segno «bolle», il colore delle mie bolle per il servizio della chat
/// aperta: quelli veri delle due app, scuri o chiari come il tema
fn out_tint(g: &Gui) -> Option<iced::Color> {
    if !env_mark(g, EnvMark::Bubbles) {
        return None;
    }
    let bg = style::p().bg;
    let light = 0.299 * bg.r + 0.587 * bg.g + 0.114 * bg.b > 0.5;
    Some(match (g.env, light) {
        (Env::Telegram, false) => iced::color!(0x2b5278),
        (Env::Telegram, true) => iced::color!(0xcfe7fb),
        (Env::WhatsApp, false) => iced::color!(0x005c4b),
        (Env::WhatsApp, true) => iced::color!(0xd9fdd3),
    })
}

fn initial<'a>(name: &str, size: f32) -> Element<'a, Msg> {
    let initial: String = name
        .chars()
        .find(|c| c.is_alphanumeric())
        .map(|c| c.to_uppercase().collect())
        .unwrap_or_else(|| "?".into());
    let fg = style::on_color(style::avatar_color(name));
    container(text(initial).size(size * 0.42).font(BOLD).color(fg))
        .width(size)
        .height(size)
        .align_x(Center)
        .align_y(Center)
        .style(style::avatar(style::avatar_color(name)))
        .into()
}

// ------------------------------------------------------------------- chat

fn chat(g: &Gui) -> Element<'_, Msg> {
    let app = &g.app;
    let Some(chat) = app.current_chat() else {
        let p = style::p();
        let mut empty = column![text(tr("Scegli una chat a sinistra")).color(p.muted)]
            .spacing(12)
            .align_x(Center);
        if let Some(prev_name) = g.prev_chat_name() {
            let back = button(
                row![
                    icon(Icon::Back, p.text, 15.0),
                    text(trf!("Torna a {}", prev_name)).size(style::fs(13.0)).color(p.text),
                ]
                .spacing(6)
                .align_y(Center),
            )
            .on_press(Msg::PrevChat)
            .padding([7, 14])
            .style(style::soft(Some(p.header), p.text, 16));
            empty = empty.push(back);
        }
        return container(empty)
            .center(Fill)
            .style(style::panel(p.bg))
            .into();
    };
    let header = unigram_chat_header(g, chat);

    let mut body = column![header];
    if let Some(q) = &g.chat_search {
        body = body.push(chat_search(g, q));
    }
    let pinned = app.shared.get(&(chat.peer_id, model::SharedTab::Pinned)).and_then(|v| v.first());
    if let Some(it) = pinned {
        body = body.push(pinned_bar(&it.row));
    }
    body = body.push(history(g));
    // il pannello sale e scende: resta nel layout finché l'animazione corre
    let panel_h = g.panel.interpolate(0.0, 300.0, g.now);
    if panel_h > 0.5 {
        body = body.push(container(stickers(app, g.env == Env::WhatsApp, g.emoji_tab)).height(panel_h).clip(true));
    }
    body = body.push(banners(app));
    // gli stati si guardano soltanto
    if chat.peer_id != model::WA_STATUS {
        if let Some(pop) = g.emoji_pop.as_ref().filter(|_| g.rec.is_none()) {
            body = body.push(emoji_pop(pop));
        }
        body = body.push(match &g.rec {
            Some(r) => recorder(r),
            None => composer(app, true),
        });
    }
    if !app.status.is_empty() {
        body = body.push(
            container(text(app.status.as_str()).size(style::fs(12.0)).color(style::p().muted)).padding([4, 16]),
        );
    }
    container(body)
        .width(Fill)
        .height(Fill)
        .style(style::panel(style::p().bg))
        .into()
}

/// La barra in alto della chat: foto, nome in grassetto, sottotitolo e
/// pulsante info vettoriale, con filo divisorio in basso.
fn unigram_chat_header<'a>(g: &'a Gui, chat: &'a model::DialogInfo) -> Element<'a, Msg> {
    let p = style::p();
    let mut face = avatar(&g.app, chat, UNIGRAM_CHAT_AVATAR);
    if env_mark(g, EnvMark::Halo) {
        face = env_halo(face, g.env, UNIGRAM_CHAT_AVATAR, g.settings.halo);
    }
    let who = mouse_area(
        row![
            face,
            column![
                env_chip(
                    g,
                    text(chat.name.as_str())
                        .font(BOLD)
                        .size(style::fs(UNIGRAM_CHAT_NAME_PX))
                        .into(),
                ),
                subtitle(g, chat),
            ]
            .spacing(1)
        ]
        .spacing(12)
        .align_y(Center),
    )
    .on_press(Msg::ToggleInfo)
    .interaction(iced::mouse::Interaction::Pointer);
    let info_color = if env_mark(g, EnvMark::Bar) {
        iced::Color::WHITE
    } else if g.show_info {
        p.accent
    } else {
        p.muted
    };
    let find_color = if g.chat_search.is_some() && !env_mark(g, EnvMark::Bar) { p.accent } else if env_mark(g, EnvMark::Bar) { iced::Color::WHITE } else { p.muted };
    let find = container(icon_btn(Icon::Search, find_color, 19.0, g.chat_search.is_some(), Msg::ChatSearch))
        .center(UNIGRAM_INFO_BOX);
    let info = container(icon_btn(Icon::Panel, info_color, 20.0, g.show_info, Msg::ToggleInfo))
        .center(UNIGRAM_INFO_BOX);
    // chiamate 1:1: su Telegram solo con le persone (niente io, gruppi, canali)
    let can_call = !chat.is_group
        && !chat.broadcast
        && chat.peer_id != model::WA_STATUS
        && (g.env == Env::WhatsApp || chat.peer_id.0 > 0 && chat.peer_id.0 != 1 << 40);
    let mut actions = Row::new().align_y(Center);
    if can_call {
        let busy = g.active_call().is_some_and(|(_, c)| c.is_live());
        let call_color = if env_mark(g, EnvMark::Bar) {
            iced::Color::WHITE
        } else if busy {
            p.accent
        } else {
            p.muted
        };
        actions = actions
            .push(container(icon_btn(Icon::Video, call_color, 19.0, busy, Msg::CallStart(true))).center(UNIGRAM_INFO_BOX))
            .push(container(icon_btn(Icon::Phone, call_color, 19.0, busy, Msg::CallStart(false))).center(UNIGRAM_INFO_BOX));
    }
    actions = actions.push(find).push(info);
    let mut left = Row::new().spacing(6).align_y(Center);
    if let Some(prev_name) = g.prev_chat_name() {
        let back_color = if env_mark(g, EnvMark::Bar) { iced::Color::WHITE } else { p.muted };
        let back_btn = tooltip(
            container(icon_btn(Icon::Back, back_color, 18.0, false, Msg::PrevChat))
                .center(UNIGRAM_INFO_BOX),
            container(text(trf!("Torna a {}", prev_name)).size(style::fs(12.0)).color(p.text))
                .padding([5, 10])
                .style(style::rounded(p.bg, 8)),
            tooltip::Position::Bottom,
        );
        left = left.push(back_btn);
    }
    left = left.push(container(who).width(Fill));
    column![
        container(row![left.width(Fill), actions].align_y(Center))
            .padding(UNIGRAM_CHAT_PAD)
            .width(Fill)
            .style(header_style(g)),
        h_divider(),
    ]
    .into()
}

/// Il messaggio fissato sotto la testata: click per raggiungerlo.
fn pinned_bar(r: &HistoryRow) -> Element<'_, Msg> {
    let p = style::p();
    let summary = r.kind.summary();
    let (kind, clean) = strip_preview_icon(summary.lines().next().unwrap_or(""));
    let mut what = Row::new().spacing(4).align_y(Center);
    if let Some(k) = kind {
        what = what.push(icon(k, p.text, 12.0));
    }
    what = what.push(text(clean.to_string()).size(style::fs(13.0)).wrapping(text::Wrapping::None));
    let line = row![
        container(space()).width(3).height(30).style(style::rounded(p.accent, 2)),
        container(column![
            text(tr("Messaggio fissato")).size(style::fs(12.0)).font(BOLD).color(p.accent),
            what,
        ])
        .width(Fill)
        .clip(true),
        icon(Icon::Pin, p.muted, 15.0),
    ]
    .spacing(10)
    .align_y(Center);
    column![
        button(line).on_press(Msg::Jump(r.id)).padding([6, 16]).width(Fill).style(style::soft(Some(p.header), p.text, 0)),
        h_divider(),
    ]
    .into()
}

/// sotto il nome della chat: sta scrivendo, online, ultimo accesso
fn subtitle<'a>(g: &Gui, chat: &model::DialogInfo) -> Element<'a, Msg> {
    let mut p = style::p();
    // sulla barra colorata il bianco si legge, i colori del tema no
    if env_mark(g, EnvMark::Bar) {
        p.link = iced::Color::WHITE;
        p.muted = iced::Color { a: 0.8, ..iced::Color::WHITE };
    }
    if let Some(t) = g.app.typing_in(chat.peer_id) {
        return text(format!("{t}{}", dots(g))).size(style::fs(12.0)).color(p.link).into();
    }
    let now = jiff::Timestamp::now().as_second();
    let members = g.app.peer_info.get(&chat.peer_id).and_then(|i| i.members)
        .or_else(|| g.app.members.get(&chat.peer_id).map(|m| m.total as i32));
    let line = match chat.seen {
        _ if chat.peer_id == model::WA_STATUS => tr("gli stati dei contatti, per 24 ore").to_string(),
        _ if chat.broadcast => match members {
            Some(n) => trf!("canale · {} iscritti", n),
            None => tr("canale").to_string(),
        },
        _ if chat.is_group => match members {
            Some(n) => trf!("gruppo · {} membri", n),
            None => tr("gruppo").to_string(),
        },
        s if s.online(now) => return text(tr("online")).size(style::fs(12.0)).color(p.link).into(),
        model::Seen::Online(t) | model::Seen::Offline(t) => match local(g, t) {
            Some(z) if z.date() == jiff::Zoned::now().date() => {
                trf!("ultimo accesso alle {}", z.strftime("%H:%M"))
            }
            Some(z) => trf!("ultimo accesso il {} alle {}", z.strftime("%d/%m"), z.strftime("%H:%M")),
            None => tr("chat privata").into(),
        },
        model::Seen::Recently => tr("ultimo accesso di recente").into(),
        model::Seen::LastWeek => tr("ultimo accesso questa settimana").into(),
        model::Seen::LastMonth => tr("ultimo accesso questo mese").into(),
        model::Seen::Unknown => tr("chat privata").into(),
    };
    text(line).size(style::fs(12.0)).color(p.muted).into()
}

fn history(g: &Gui) -> Element<'_, Msg> {
    let app = &g.app;
    let Some(ring) = app.open_history() else {
        return container(text(tr("carico la cronologia…")).color(style::p().muted))
            .center(Fill)
            .into();
    };
    let peer = app.open.expect("chat aperta");
    let group = app.current_chat().is_some_and(|c| c.is_group && !c.broadcast);
    let mut col = Column::new().padding(UNIGRAM_HISTORY_PAD);
    if !app.older_done.contains(&peer) {
        let label = if app.older_busy.contains(&peer) {
            tr("carico…")
        } else {
            tr("messaggi precedenti")
        };
        col = col.push(
            container(
                button(text(label).size(style::fs(12.0)))
                    .on_press(Msg::Older)
                    .style(style::flat(false)),
            )
            .center_x(Fill),
        );
    }
    let mut last_day = None;
    let mut prev: Option<&HistoryRow> = None;
    for (i, r) in ring.iter().enumerate() {
        let day = local(g, r.date).map(|z| z.date());
        let new_day = day.is_some() && day != last_day;
        if let Some(d) = day.filter(|_| new_day) {
            last_day = day;
            let label = day_label(d);
            col = col.push(container(unigram_service_pill(label)).center_x(Fill).padding([10, 0]));
        }
        // come Telegram: i messaggi di fila dello stesso autore (entro 5
        // minuti) stanno stretti e il nome compare solo sul primo
        let first = new_day
            || prev.is_none_or(|p| {
                p.outgoing != r.outgoing
                    || p.from != r.from
                    || matches!(p.kind, RowKind::Service(_))
                    || r.date - p.date > 300
            });
        // nei gruppi la foto dell'autore a sinistra, solo sull'ultimo
        // messaggio della serie; le bolle raggruppano gli angoli
        let last = closes_series(g, r, ring.get(i + 1));
        let mut item = message(g, ring, r, first, last);
        if group && !r.outgoing && !matches!(r.kind, RowKind::Service(_)) {
            item = author_row(g, r, ring.get(i + 1), item);
        }
        col = col.push(
            container(item)
                .id(format!("msg-{}", r.id))
                .padding(iced::Padding::ZERO.top(if first { 10 } else { 2 })),
        );
        prev = Some(r);
    }
    vscroll(col)
        .id(HISTORY)
        .anchor_bottom()
        .on_scroll(Msg::Scrolled)
        .height(Fill)
        .into()
}

/// La pillola di un messaggio di servizio o dell'etichetta del giorno in
/// stile Unigram: fondo grigio, testo bianco, centrata.
/// Input: il testo. Output: la pillola. Effetti: nessuno.
fn unigram_service_pill<'a>(label: String) -> Element<'a, Msg> {
    let pill = container(text(label).size(style::fs(UNIGRAM_SERVICE_PX)))
        .padding(UNIGRAM_SERVICE_PAD)
        .style(style::service_pill);
    container(pill).center_x(Fill).into()
}

/// Se il messaggio chiude la serie: dopo non c'è nulla, o c'è un altro autore,
/// un altro verso, un messaggio di servizio, un altro giorno o più di cinque
/// minuti. Input: la UI, il messaggio e quello che segue.
/// Output: `true` se chiude la serie. Effetti: nessuno.
fn closes_series(g: &Gui, r: &HistoryRow, next: Option<&HistoryRow>) -> bool {
    let Some(next) = next else {
        return true;
    };
    let other = next.outgoing != r.outgoing
        || next.from != r.from
        || matches!(next.kind, RowKind::Service(_))
        || next.date - r.date > UNIGRAM_SERIES_SECS;
    other || local(g, next.date).map(|z| z.date()) != local(g, r.date).map(|z| z.date())
}

/// Nei gruppi in stile Unigram il messaggio sta accanto alla foto dell'autore,
/// che compare solo sull'ultimo messaggio della serie (altrimenti resta uno
/// spazio vuoto della stessa larghezza).
/// Input: la UI, il messaggio, quello che segue e la bolla.
/// Output: la riga. Effetti: nessuno.
fn author_row<'a>(
    g: &Gui,
    r: &HistoryRow,
    next: Option<&HistoryRow>,
    body: Element<'a, Msg>,
) -> Element<'a, Msg> {
    let face: Element<'a, Msg> = if closes_series(g, r, next) {
        round_photo(&g.app, r.face.map(|f| f.photo_id), &r.from, UNIGRAM_AUTHOR_AVATAR)
    } else {
        space().width(UNIGRAM_AUTHOR_AVATAR).into()
    };
    row![face, body].spacing(UNIGRAM_AUTHOR_GAP).align_y(iced::Bottom).into()
}

/// ora, «modificato» e spunte in fondo alla bolla
/// `over`: sopra una foto, tutto in bianco
fn meta<'a>(g: &Gui, r: &HistoryRow, over: bool) -> Row<'a, Msg> {
    let p = style::p();
    let mut label = String::new();
    if r.edited {
        label.push_str(tr("modificato "));
    }
    if let Some(z) = local(g, r.date) {
        label.push_str(&z.strftime("%H:%M").to_string());
    }
    let mut m = Row::new().spacing(3).align_y(Center);
    if g.app.open.is_some_and(|peer| g.app.is_starred(peer, r.id)) {
        m = m.push(icon(Icon::StarFilled, p.names[3], 10.5));
    }
    let color = match (over, r.outgoing) {
        (true, _) => iced::Color::WHITE,
        (_, true) => style::muted_on(style::out_bg()),
        _ => p.muted,
    };
    m = m.push(text(label).size(style::fs(11.0)).color(color));
    if r.outgoing {
        let read_out = g.app.current_chat().map_or(0, |c| c.read_out);
        m = m.push(if over {
            crate::marks::ticks(r.id > 0 && r.id <= read_out, iced::Color::WHITE, 11.0)
        } else {
            ticks(r.id, read_out, 11.0)
        });
    }
    m
}

/// Foto e video: la bolla è la loro cornice, e il testo che li accompagna
/// ha un margine suo.
fn is_visual(kind: &RowKind) -> bool {
    matches!(kind, RowKind::Photo { .. } | RowKind::Video { round: false, .. })
}

fn message<'a>(
    g: &'a Gui,
    ring: &'a VecDeque<HistoryRow>,
    r: &'a HistoryRow,
    first: bool,
    last: bool,
) -> Element<'a, Msg> {
    let app = &g.app;
    let p = style::p();
    if let RowKind::Service(s) = &r.kind {
        return unigram_service_pill(s.clone());
    }
    let selected = app.msg_cursor == Some(r.id);
    let flashing = g.flash.is_some_and(|(id, _)| id == r.id);
    let group = app.current_chat().is_some_and(|c| c.is_group && !c.broadcast);
    let mut content = Column::new().spacing(4);
    let visual = is_visual(&r.kind);
    let inset = |e: Element<'a, Msg>| -> Element<'a, Msg> {
        if visual { container(e).padding([2, 8]).into() } else { e }
    };
    if first && group && !r.outgoing && !r.from.is_empty() {
        content = content.push(inset(
            text(r.from.as_str())
                .size(style::fs(13.0))
                .font(BOLD)
                .color(style::name_color(&r.from))
                .into(),
        ));
    }
    if let Some(f) = &r.fwd {
        // autore nascosto: solo «inoltrato»
        let label = if f.is_empty() { tr("inoltrato").to_string() } else { trf!("inoltrato da {}", f) };
        content = content.push(inset(
            row![icon(Icon::Forward, p.link, 12.0), text(label).size(style::fs(12.0)).color(p.link)]
                .spacing(5)
                .align_y(Center)
                .into(),
        ));
    }
    if r.reply_to.is_some() {
        content = content.push(inset(quote(app, ring, r)));
    }
    let bare = matches!(r.kind, RowKind::Sticker { .. } | RowKind::Video { round: true, .. });
    // testo: l'ora sta in fondo a destra accanto all'ultima riga e la
    // bolla è larga quanto il messaggio; media: l'ora va sotto
    content = match &r.kind {
        RowKind::Text(t) => content.push(
            row![container(linked(t)).max_width(UNIGRAM_BUBBLE_W - 90.0), meta(g, r, false)]
                .spacing(10)
                .align_y(iced::Bottom),
        ),
        // senza didascalia l'ora sta sulla foto, come in Telegram
        RowKind::Photo { caption, .. } | RowKind::Video { caption, round: false, .. } if caption.is_empty() => {
            let time = container(meta(g, r, true)).padding([2, 7]).style(style::pill(OVER_MEDIA));
            content.push(iced::widget::stack![
                body(g, r),
                container(time).padding(6).align_right(Fill).align_bottom(Fill),
            ])
        }
        _ => content.push(column![body(g, r), inset(meta(g, r, false).into())].spacing(4).align_x(Alignment::End)),
    };
    // la traduzione sotto il testo, con la lingua d'origine
    if let (RowKind::Text(_), Some(peer)) = (&r.kind, app.open) {
        match app.translations.get(&(peer, r.id)) {
            Some(TrState::Shown(t)) => {
                let label = match &t.source {
                    Some(src) => trf!("tradotto da {}", src.to_uppercase()),
                    None => tr("tradotto").to_string(),
                };
                let line = container(space()).width(Fill).height(1).style(style::fill(iced::Color { a: 0.20, ..p.text }));
                content = content.push(
                    column![
                        line,
                        row![icon(Icon::Globe, p.link, 12.0), text(label).size(style::fs(11.0)).color(p.link)]
                            .spacing(5)
                            .align_y(Center),
                        container(linked(&t.text)).max_width(UNIGRAM_BUBBLE_W - 30.0),
                    ]
                    .spacing(4),
                );
            }
            Some(TrState::Busy) => content = content.push(
                row![icon(Icon::Globe, p.muted, 12.0), text(tr("traduco…")).size(style::fs(11.0)).color(p.muted)]
                    .spacing(5)
                    .align_y(Center),
            ),
            _ => {}
        }
    }
    if !r.reactions.is_empty() {
        let chips = r.reactions.iter().map(|it| {
            button(text(format!("{} {}", it.emoticon, it.count)).size(style::fs(12.0)).line_height(GLYPH_LINE_HEIGHT))
                .padding([2, 8])
                .style(style::reaction(it.mine))
                .on_press(Msg::React(r.id, it.emoticon.clone()))
                .into()
        });
        content = content.push(inset(Row::with_children(chips).spacing(4).wrap().into()));
    }
    if let Some(n) = r.comments {
        let label = match n {
            0 => tr("Commenta").to_string(),
            1 => tr("1 commento").to_string(),
            n => trf!("{} commenti", n),
        };
        let line = container(space()).width(Fill).height(1).style(style::fill(iced::Color { a: 0.20, ..p.text }));
        content = content.push(inset(column![
            line,
            button(
                row![icon(Icon::Comment, p.link, 13.0), text(label).size(style::fs(12.5)).color(p.link)]
                    .spacing(6)
                    .align_y(Center),
            )
            .on_press(Msg::OpenComments(r.id))
            .padding([3, 0])
            .style(|_: &iced::Theme, _| button::Style::default()),
        ]
        .spacing(4)
        .into()));
    }

    let bubble: Element<'a, Msg> = if bare {
        container(content).max_width(UNIGRAM_BUBBLE_W).padding(2).into()
    } else {
        container(content)
            .max_width(UNIGRAM_BUBBLE_W)
            .padding(if visual { MEDIA_BUBBLE_PAD } else { UNIGRAM_BUBBLE_PAD })
            .style(style::bubble(r.outgoing, selected || flashing, first, last))
            .into()
    };
    // click: azioni; doppio click: risposta al volo; destro: azioni subito
    let bubble = mouse_area(bubble)
        .on_press(Msg::Select(r.id))
        .on_right_press(Msg::SelectNow(r.id, g.click_seq()))
        .on_double_click(Msg::Reply(r.id));
    let align = if r.outgoing { Alignment::End } else { Alignment::Start };
    // accanto alla bolla c'è sempre il posto per il pulsantino delle
    // reazioni: quando compare non si muove niente
    let side = REACT_BTN + REACT_GAP;
    let room = if r.outgoing { iced::Padding::ZERO.left(side) } else { iced::Padding::ZERO.right(side) };
    let corner = if r.outgoing { Alignment::Start } else { Alignment::End };
    let line = iced::widget::stack![
        container(bubble).padding(room),
        container(react_button(g, r)).width(Fill).height(Fill).align_x(corner).align_y(Alignment::End),
    ];
    // tutta la riga, come Telegram Desktop: anche lo spazio vuoto risponde
    let line = mouse_area(container(line).width(Fill).align_x(align))
        .on_enter(Msg::HoverMsg(r.id))
        .on_exit(Msg::LeaveMsg(r.id))
        .on_double_click(Msg::Reply(r.id));
    let mut col = column![line].align_x(align).width(Fill);
    if selected {
        // la barra si apre scendendo
        let h = g.bar.interpolate(0.0, 160.0, g.now);
        col = col.push(
            container(actions(g, r)).max_height(h).clip(true).padding(iced::Padding::ZERO.top(4)),
        );
    }
    col.into()
}

/// Il pulsantino che compare accanto al messaggio sotto il mouse; passandoci
/// sopra escono le reazioni, come in Telegram Desktop.
fn react_button<'a>(g: &Gui, r: &HistoryRow) -> Element<'a, Msg> {
    let id = r.id;
    let open = g.strip == Some(id);
    if !open && g.hover_msg != Some(id) {
        return space().width(REACT_BTN).height(REACT_BTN).into();
    }
    let p = style::p();
    let face = text(model::quick_reactions(g.app.open)[0]).size(13).line_height(GLYPH_LINE_HEIGHT);
    let btn = mouse_area(container(face).center(REACT_BTN).style(style::card(p.sidebar)))
        .on_enter(Msg::StripOpen(id))
        .on_press(Msg::StripOpen(id))
        .interaction(iced::mouse::Interaction::Pointer);
    let strip = open.then(|| {
        if g.strip_all {
            return all_reactions(g, r);
        }
        let quick = model::quick_reactions(g.app.open).iter().map(|e| {
            let mine = my_reaction(r, e);
            button(text(*e).size(18).line_height(GLYPH_LINE_HEIGHT))
                .on_press(Msg::React(id, e.to_string()))
                .padding([3, 6])
                .style(style::flat(mine))
                .into()
        });
        mouse_area(container(Row::with_children(quick).push(more_reactions(id, 18, [3, 9])).spacing(2)).padding(4).style(style::card(p.sidebar)))
            .on_exit(Msg::StripClose(id))
            // la rotella chiude: sotto si può tornare a scorrere
            .on_scroll(move |_| Msg::StripClose(id))
            .interaction(iced::mouse::Interaction::Idle)
            .into()
    });
    crate::popover::popover(btn, strip, r.outgoing)
}

/// Il «+» in fondo alle reazioni veloci: apre l'elenco completo.
fn more_reactions<'a>(id: i32, size: u32, pad: [u16; 2]) -> Element<'a, Msg> {
    button(text("+").size(size).line_height(GLYPH_LINE_HEIGHT).color(style::p().muted))
        .on_press(Msg::StripAll(id))
        .padding(pad)
        .style(style::flat(false))
        .into()
}

fn my_reaction(r: &HistoryRow, emoji: &str) -> bool {
    r.reactions.iter().any(|it| it.mine && model::same_emoji(&it.emoticon, emoji))
}

/// Tutte le reazioni possibili: su Telegram quelle standard, su WhatsApp
/// ogni emoji del pannello.
fn all_reactions<'a>(g: &Gui, r: &HistoryRow) -> Element<'a, Msg> {
    const COLUMNS: f32 = 8.0;
    let id = r.id;
    let pick = |e: &'static str| (Msg::React(id, e.to_string()), my_reaction(r, e));
    let grid = if g.app.open.is_some_and(model::is_wa) {
        emoji_groups(pick)
    } else {
        emoji_cells(model::TG_REACTIONS, pick)
    };
    // a destra resta il posto per la barra di scorrimento
    let grid = container(grid).width(COLUMNS * (EMOJI_CELL + EMOJI_GAP) + 10.0);
    let card = container(vscroll(grid)).max_height(300).padding(6).style(style::card(style::p().sidebar));
    mouse_area(card)
        .on_exit(Msg::StripClose(id))
        .interaction(iced::mouse::Interaction::Idle)
        .into()
}

/// la riga di citazione sopra una risposta
fn quote<'a>(app: &'a App, ring: &'a VecDeque<HistoryRow>, r: &'a HistoryRow) -> Element<'a, Msg> {
    let id = r.reply_to.unwrap_or_default();
    let target = ring.iter().find(|x| x.id == id).map(Some).or_else(|| {
        let peer = app.open?;
        app.quoted.get(&peer)?.get(&id).map(|o| o.as_ref())
    });
    let (who, what) = match target {
        Some(Some(t)) => (author(app, t).to_string(), t.kind.summary()),
        Some(None) => (String::new(), tr("messaggio eliminato").into()),
        None => (String::new(), "…".into()),
    };
    let p = style::p();
    let what = r.reply_quote.clone().unwrap_or(what);
    let (what_icon, clean_what) = strip_preview_icon(what.lines().next().unwrap_or(""));
    let what = ellipsize(clean_what, scaled_chars(QUOTE_CHARS));
    let tint = if who.is_empty() { p.link } else { style::name_color(&who) };
    let tint = if style::is_light(p.bg) {
        tint
    } else {
        style::mix(tint, iced::Color::WHITE, 0.15)
    };
    let mut lines = Column::new().spacing(1);
    if !who.is_empty() {
        lines = lines.push(
            text(ellipsize(&who, scaled_chars(QUOTE_CHARS)))
                .size(style::fs(12.0))
                .font(BOLD)
                .color(tint)
                .wrapping(text::Wrapping::None),
        );
    }
    let body_c = iced::Color { a: 0.85, ..p.text };
    let mut what_row = Row::new().spacing(4).align_y(Center);
    if let Some(ic) = what_icon {
        what_row = what_row.push(icon(ic, body_c, 11.5));
    }
    what_row = what_row.push(text(what).size(style::fs(12.0)).color(body_c).wrapping(text::Wrapping::None));
    lines = lines.push(what_row);
    let bar = container(space())
        .width(3)
        .height(if who.is_empty() { 16 } else { 32 })
        .style(style::pill(tint));
    let boxed = container(row![bar, lines].spacing(8).align_y(Center))
        .padding([5, 10])
        .max_width(UNIGRAM_BUBBLE_W - 30.0)
        .clip(true)
        .style(style::quote_box(tint));
    // click: salta al messaggio originale (se esiste ancora)
    match target {
        Some(None) => boxed.into(),
        _ => mouse_area(boxed)
            .on_press(Msg::Jump(id))
            .interaction(iced::mouse::Interaction::Pointer)
            .into(),
    }
}

fn author<'a>(app: &'a App, r: &'a HistoryRow) -> &'a str {
    if r.outgoing {
        &app.me
    } else {
        &r.from
    }
}

/// La GIF che si anima da sola in loop (come in Telegram): finché non è
/// decodificata si vede l'anteprima ferma. `src` è il file da decodificare.
/// Riempie `size` (vedi `media_box`); gli sticker ci stanno dentro interi.
fn animated<'a>(
    g: &'a Gui,
    media: &MediaRef,
    src: std::path::PathBuf,
    size: iced::Size,
    fit: iced::ContentFit,
    poster: Option<&std::path::PathBuf>,
) -> Element<'a, Msg> {
    let key = media.key().to_string();
    let handle = match (g.anims.get(&key), poster) {
        (Some(a), _) => Some(a.frame_at(g.now.saturating_duration_since(g.anim_t0)).clone()),
        (None, Some(path)) => Some(crate::imgcache::handle(path)),
        (None, None) => None,
    };
    let shown: Element<'a, Msg> = match handle {
        Some(h) => image(h).width(size.width).height(size.height).content_fit(fit).border_radius(MEDIA_RADIUS).into(),
        None => container(space()).width(size.width).height(size.height).into(),
    };
    let hide = Msg::AnimHide(key.clone());
    iced::widget::sensor(shown)
        .on_show(move |_| Msg::AnimShow(key.clone(), src.clone()))
        .on_hide(hide)
        .into()
}

/// Il riquadro di una foto o di un video: le sue proporzioni, dentro `px` di
/// larghezza e 1,25 volte tanto di altezza. Le immagini piccole crescono al
/// più del doppio; quelle strettissime o bassissime si tagliano un po'.
fn media_box((w, h): (u32, u32), px: f32) -> iced::Size {
    const MIN: iced::Size = iced::Size::new(130.0, 90.0);
    let (w, h, max_h) = (w.max(1) as f32, h.max(1) as f32, px * 1.25);
    let k = (px / w).min(max_h / h).min(2.0);
    iced::Size::new((w * k).clamp(MIN.width, px).round(), (h * k).clamp(MIN.height, max_h).round())
}

/// Il riquadro di uno sticker che si muove: il lato lungo è `STICKER_PX`.
fn sticker_box(media: &MediaRef) -> iced::Size {
    let (w, h) = media.dims().unwrap_or((1, 1));
    let k = STICKER_PX / w.max(h) as f32;
    iced::Size::new(w as f32 * k, h as f32 * k)
}

/// Le misure di un media: quelle dichiarate, o quelle dell'anteprima;
/// finché non si sa niente, un 4:3.
fn media_dims(app: &App, media: &MediaRef) -> (u32, u32) {
    media
        .dims()
        .or_else(|| crate::imgcache::dims(app.previews.get(media.key())?))
        .unwrap_or((4000, 3000))
}

/// Il lato lungo a cui decodificare un'immagine per riempire `size` su uno
/// schermo a scala 1,6. Non di più: sopra i 2 MB iced la carica in ritardo
/// e la bolla resta vuota per un attimo.
fn side_for((w, h): (u32, u32), size: iced::Size) -> u32 {
    let (w, h) = (w.max(1) as f32, h.max(1) as f32);
    let k = (size.width / w).max(size.height / h);
    (w.max(h) * k * 1.6).ceil() as u32
}

/// Un'anteprima che riempie il suo riquadro, o il riquadro vuoto con
/// `empty` in mezzo finché non c'è.
fn framed<'a>(app: &App, media: &MediaRef, size: iced::Size, empty: Element<'a, Msg>) -> Element<'a, Msg> {
    match app.previews.get(media.key()) {
        Some(path) => image(crate::imgcache::thumb(path, side_for(media_dims(app, media), size)))
            .width(size.width)
            .height(size.height)
            .content_fit(iced::ContentFit::Cover)
            .border_radius(MEDIA_RADIUS)
            .into(),
        None => {
            let p = style::p();
            let tint = style::mix(p.bubble_in, p.text, 0.06);
            container(empty)
                .center_x(size.width)
                .center_y(size.height)
                .style(move |_: &iced::Theme| container::Style {
                    background: Some(tint.into()),
                    border: iced::border::rounded(MEDIA_RADIUS),
                    ..Default::default()
                })
                .into()
        }
    }
}

/// La didascalia sotto una foto o un video: va a capo alla sua larghezza.
fn caption_under(caption: &str, size: iced::Size) -> Element<'_, Msg> {
    container(linked(caption)).padding([0, 8]).max_width(size.width.max(240.0)).into()
}

fn preview<'a>(app: &App, media: &MediaRef, px: f32) -> Option<Element<'a, Msg>> {
    let path = app.previews.get(media.key())?;
    Some(
        image(crate::imgcache::handle(path))
            .width(px)
            .content_fit(iced::ContentFit::ScaleDown)
            .border_radius(10)
            .into(),
    )
}

fn body<'a>(g: &'a Gui, r: &'a HistoryRow) -> Element<'a, Msg> {
    let app = &g.app;
    match &r.kind {
        RowKind::Video { media, caption, gif: true, .. }
            if rondine::loader::cache_raw(media.key(), "mp4").exists() =>
        {
            // GIF di Telegram: loop muto nella bolla, click = player
            let size = media_box(media_dims(app, media), g.settings.photo_px as f32);
            let src = rondine::loader::cache_raw(media.key(), "mp4");
            // poche risorse: ferma finché non la si avvia
            let still = g.settings.low_power && !g.anims.contains_key(media.key());
            let click = if still { Msg::AnimPlay(media.key().to_string(), src.clone()) } else { Msg::Play(r.id) };
            let badge = container(text(if still { tr("GIF · riproduci") } else { "GIF" }).size(style::fs(11.0)).color(iced::Color::WHITE))
                .padding([1, 6])
                .style(style::pill(iced::Color::from_rgba(0.0, 0.0, 0.0, 0.55)));
            let clip = iced::widget::stack![
                animated(g, media, src, size, iced::ContentFit::Cover, app.previews.get(media.key())),
                container(badge).padding(6).align_left(Fill).align_top(Fill),
            ];
            let mut c = column![mouse_area(clip)
                .on_press(click)
                .interaction(iced::mouse::Interaction::Pointer)]
            .spacing(6);
            if !caption.is_empty() {
                c = c.push(caption_under(caption, size));
            }
            c.into()
        }
        RowKind::Video { media, seconds, caption, round, .. } => {
            let size = if *round {
                iced::Size::new(220.0, 220.0)
            } else {
                media_box(media_dims(app, media), g.settings.photo_px as f32)
            };
            let thumb: Element<'a, Msg> = match app.previews.get(media.key()).filter(|_| *round) {
                Some(path) => image(crate::imgcache::handle(path))
                    .width(size.width)
                    .height(size.height)
                    .content_fit(iced::ContentFit::Cover)
                    .border_radius(size.width / 2.0)
                    .into(),
                None => framed(app, media, size, space().into()),
            };
            let play = button(container(icon(Icon::Play, iced::Color::WHITE, 20.0)).center(44))
                .on_press(Msg::Play(r.id))
                .padding(0)
                .style(|_: &iced::Theme, status| {
                    let alpha = match status {
                        button::Status::Hovered | button::Status::Pressed => 0.72,
                        _ => 0.55,
                    };
                    button::Style {
                        background: Some(iced::Background::Color(iced::Color::from_rgba(0.0, 0.0, 0.0, alpha))),
                        border: iced::border::rounded(100),
                        ..Default::default()
                    }
                });
            let dur = container(text(model::fmt_secs(*seconds)).size(style::fs(11.0)).color(iced::Color::WHITE))
                .padding([1, 6])
                .style(style::pill(iced::Color::from_rgba(0.0, 0.0, 0.0, 0.55)));
            let dur: Element<'a, Msg> = if *seconds > 0 { dur.into() } else { space().into() };
            let mut c = column![iced::widget::stack![
                thumb,
                container(play).center(Fill),
                container(dur).padding(6).align_left(Fill).align_top(Fill),
            ]]
            .spacing(6);
            if !caption.is_empty() {
                c = c.push(caption_under(caption, size));
            }
            c.into()
        }
        RowKind::Text(t) => linked(t),
        RowKind::Sticker { media, emoji, .. } => {
            // quelli che si muovono (tgs, webm, webp animati) vanno in loop
            if let Some(src) = rondine::loader::moving_sticker(media) {
                let key = media.key();
                let still = g.settings.low_power && !g.anims.contains_key(key);
                if g.anims.contains_key(key) || app.previews.contains_key(key) {
                    let clip = animated(g, media, src.clone(), sticker_box(media), iced::ContentFit::Contain, app.previews.get(key));
                    return if still {
                        mouse_area(clip)
                            .on_press(Msg::AnimPlay(key.to_string(), src))
                            .interaction(iced::mouse::Interaction::Pointer)
                            .into()
                    } else {
                        clip
                    };
                }
            }
            preview(app, media, STICKER_PX).unwrap_or_else(|| text(emoji.as_str()).size(64).into())
        }
        RowKind::Photo { media, caption, gif } => {
            let mut c = Column::new().spacing(6);
            // click sulla foto: visore a tutta finestra con zoom
            let size = media_box(media_dims(app, media), g.settings.photo_px as f32);
            let p = style::p();
            let src = rondine::loader::cache_raw(media.key(), "gif");
            let pic: Element<'a, Msg> = if app.previews.contains_key(media.key()) {
                let img = if *gif && src.exists() {
                    animated(g, media, src, size, iced::ContentFit::Cover, app.previews.get(media.key()))
                } else {
                    framed(app, media, size, space().into())
                };
                mouse_area(img)
                    .on_press(Msg::View(r.id))
                    .interaction(iced::mouse::Interaction::ZoomIn)
                    .into()
            } else if !app.media_prefs.photos && !app.pending.contains(media.key()) {
                // download automatico spento: la foto arriva con un click
                let ask = row![
                    icon(Icon::Download, p.text, 15.0),
                    text(if *gif { tr("Mostra la GIF") } else { tr("Mostra la foto") }).size(style::fs(13.0)),
                ]
                .spacing(8)
                .align_y(Center);
                mouse_area(framed(app, media, size, ask.into()))
                    .on_press(Msg::LoadPreview(r.id))
                    .interaction(iced::mouse::Interaction::Pointer)
                    .into()
            } else {
                framed(app, media, size, icon(Icon::Image, p.muted, 28.0).into())
            };
            c = c.push(pic);
            if !caption.is_empty() {
                c = c.push(caption_under(caption, size));
            }
            c.into()
        }
        RowKind::Doc { name, size, caption, .. } => {
            let p = style::p();
            let mut info = name.clone();
            if let Some(s) = size {
                info.push_str(&format!(" · {}", model::fmt_size(*s as f64)));
            }
            let file_badge = container(icon(Icon::File, p.accent, 20.0))
                .center(38)
                .style(style::icon_badge(p.accent, false));
            let mut c = column![row![
                file_badge,
                text(info).width(Length::Shrink),
                button(
                    row![
                        icon(Icon::Download, style::on_color(p.accent), 13.5),
                        text(tr("Salva")).size(style::fs(12.5)).color(style::on_color(p.accent)),
                    ]
                    .spacing(5)
                    .align_y(Center),
                )
                .on_press(Msg::Save(r.id))
                .padding([5, 10])
                .style(style::primary),
            ]
            .spacing(10)
            .align_y(Center)]
            .spacing(6);
            if !caption.is_empty() {
                c = c.push(linked(caption));
            }
            c.into()
        }
        RowKind::Audio { name, seconds, caption, voice, wave, .. } => {
            let p = style::p();
            let label = name.clone();
            let play_btn = button(container(icon(Icon::Play, style::on_color(p.accent), 16.0)).center(36))
                .on_press(Msg::Play(r.id))
                .padding(0)
                .style(style::send_round);
            let what: Element<'a, Msg> = if *voice {
                let color = if r.outgoing { style::muted_on(style::out_bg()) } else { p.accent };
                waveform(&model::wave_resample(wave, 40), color)
            } else {
                text(label).size(style::fs(14.0)).into()
            };
            let script = g.app.open.and_then(|peer| g.app.transcripts.get(&(peer, r.id)));
            let muted = if r.outgoing { style::muted_on(style::out_bg()) } else { p.muted };
            let mut under = row![text(model::fmt_secs(*seconds)).size(style::fs(12.0)).color(muted)].spacing(12).align_y(Center);
            if *voice {
                let label = match script {
                    Some(AsrState::Busy) => tr("trascrivo…"),
                    Some(AsrState::Shown(_)) => tr("Nascondi testo"),
                    _ => tr("Trascrivi"),
                };
                under = under.push(
                    button(text(label).size(style::fs(12.0)).color(if r.outgoing { muted } else { p.link }))
                        .on_press_maybe((!matches!(script, Some(AsrState::Busy))).then_some(Msg::Transcribe(r.id)))
                        .padding([1, 5])
                        .style(style::flat(false)),
                );
            }
            let mut c = column![row![
                play_btn,
                column![what, under].spacing(1),
            ]
            .spacing(10)
            .align_y(Center)]
            .spacing(6);
            if let Some(AsrState::Shown(t)) = script {
                let said: Element<'a, Msg> = if t.is_empty() {
                    text(tr("Nessuna parola riconosciuta")).size(style::fs(13.0)).color(muted).into()
                } else {
                    container(linked(t)).max_width(UNIGRAM_BUBBLE_W - 30.0).into()
                };
                c = c.push(said);
            }
            if !caption.is_empty() {
                c = c.push(linked(caption));
            }
            c.into()
        }
        RowKind::Note(s) => text(s.as_str()).color(style::p().muted).into(),
        RowKind::Service(s) => text(s.as_str()).into(),
    }
}

/// testo con i link cliccabili (http/https, aperti con xdg-open)
fn linked(t: &str) -> Element<'_, Msg> {
    let mut spans: Vec<Span<'_, String>> = Vec::new();
    let mut plain = 0;
    let mut i = 0;
    while i < t.len() {
        let rest = &t[i..];
        if rest.starts_with("https://") || rest.starts_with("http://") {
            let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
            let url = rest[..end].trim_end_matches(['.', ',', ')', ';', ':', '!', '?', '»', '"']);
            if plain < i {
                spans.push(span(&t[plain..i]));
            }
            spans.push(span(url).link(url.to_string()).underline(true).color(style::p().link));
            i += url.len();
            plain = i;
            continue;
        }
        i += rest.chars().next().map_or(1, char::len_utf8);
    }
    if plain < t.len() {
        spans.push(span(&t[plain..]));
    }
    rich_text(spans).size(style::fs(style::BODY_PX))
        .on_link_click(Msg::Link)
        .color(style::p().text)
        .wrapping(text::Wrapping::WordOrGlyph)
        .into()
}

/// la barra azioni sotto il messaggio selezionato
fn actions<'a>(g: &Gui, r: &'a HistoryRow) -> Element<'a, Msg> {
    let p = style::p();
    let act = |ic: Icon, label: &'static str, m: Msg| {
        button(
            row![icon(ic, p.muted, 14.0), text(label).size(style::fs(12.5))]
                .spacing(5)
                .align_y(Center),
        )
        .on_press(m)
        .padding([5, 9])
        .style(style::flat(false))
    };
    let mut bar = Row::new().spacing(2).align_y(Center);
    for e in model::quick_reactions(g.app.open) {
        let mine = my_reaction(r, e);
        bar = bar.push(
            button(text(*e).size(16).line_height(GLYPH_LINE_HEIGHT))
                .on_press(Msg::React(r.id, e.to_string()))
                .padding([2, 6])
                .style(style::flat(mine)),
        );
    }
    bar = bar.push(more_reactions(r.id, 16, [2, 8]));
    bar = bar.push(space().width(6)).push(act(Icon::Reply, tr("Rispondi"), Msg::Reply(r.id)));
    if r.outgoing && matches!(r.kind, RowKind::Text(_)) {
        bar = bar.push(act(Icon::Edit, tr("Modifica"), Msg::Edit(r.id)));
    }
    if matches!(&r.kind, RowKind::Text(t) if !t.trim().is_empty()) {
        let shown = g
            .app
            .open
            .and_then(|p| g.app.translations.get(&(p, r.id)))
            .is_some_and(|s| matches!(s, TrState::Shown(_)));
        bar = bar.push(act(Icon::Globe, if shown { tr("Originale") } else { tr("Traduci") }, Msg::Translate(r.id)));
    }
    let starred = g.app.open.is_some_and(|peer| g.app.is_starred(peer, r.id));
    bar = bar.push(act(
        if starred { Icon::StarFilled } else { Icon::Star },
        if starred { tr("Non importante") } else { tr("Importante") },
        Msg::Star(r.id),
    ));
    bar = bar.push(act(Icon::Forward, tr("Inoltra"), Msg::Forward(r.id)));
    bar = bar.push(act(Icon::Copy, tr("Copia"), Msg::Copy(r.id)));
    if r.outgoing {
        bar = bar.push(
            button(
                row![icon(Icon::Trash, p.danger, 14.0), text(tr("Elimina")).size(style::fs(12.5)).color(p.danger)]
                    .spacing(5)
                    .align_y(Center),
            )
            .on_press(Msg::AskDelete(r.id))
            .padding([5, 9])
            .style(style::flat(false)),
        );
    }
    container(bar.wrap())
        .padding(5)
        .style(style::card(p.sidebar))
        .into()
}

// ------------------------------------------------------ scrittura e pannelli

fn banners(app: &App) -> Element<'_, Msg> {
    let p = style::p();
    let close = || icon_btn(Icon::Close, p.muted, 15.0, false, Msg::Cancel);
    let bar = |ic: Option<Icon>, label: String, extra: Option<Element<'static, Msg>>| -> Element<'static, Msg> {
        let mut r = Row::new().spacing(8).align_y(Center);
        if let Some(k) = ic {
            r = r.push(icon(k, p.link, 15.0));
        }
        r = r.push(text(label).size(style::fs(13.5)).color(p.link).width(Fill));
        if let Some(e) = extra {
            r = r.push(e);
        }
        container(r.push(close()))
            .padding([6, 16])
            .style(style::fill(p.sidebar))
            .into()
    };
    let mut col = Column::new();
    if app.del_arm {
        col = col.push(bar(
            Some(Icon::Trash),
            tr("Eliminare il messaggio per tutti?").into(),
            Some(
                button(text(tr("Elimina")).size(style::fs(13.0)))
                    .on_press(Msg::ConfirmDelete)
                    .padding([5, 12])
                    .style(style::danger)
                    .into(),
            ),
        ));
    }
    if let Some(id) = app.replying {
        let what = app
            .open_history()
            .and_then(|ring| ring.iter().find(|r| r.id == id))
            .map(|r| {
                let summary = r.kind.summary();
                let (_, clean) = strip_preview_icon(&summary);
                format!("{}: {}", author(app, r), clean)
            })
            .unwrap_or_else(|| tr("messaggio").into());
        let what: String = what.chars().take(100).collect();
        col = col.push(bar(Some(Icon::Reply), trf!("Rispondi a {}", what), None));
    }
    if app.editing.is_some() {
        col = col.push(bar(Some(Icon::Edit), tr("Modifica del messaggio — Invio salva").into(), None));
    }
    if let Some(e) = attachment(app) {
        col = col.push(e);
    }
    if let Some(name) = &app.uploading {
        col = col.push(
            container(
                row![
                    icon(Icon::Upload, p.muted, 14.0),
                    text(trf!("Invio di «{}» in corso…", name)).size(style::fs(13.0)).color(p.muted),
                ]
                .spacing(8)
                .align_y(Center),
            )
            .padding([6, 16])
            .width(Fill)
            .style(style::fill(p.sidebar)),
        );
    }
    col.into()
}

/// L'allegato in attesa: miniatura (se è un'immagine), nome e peso.
fn attachment(app: &App) -> Option<Element<'_, Msg>> {
    let (path, name) = match (&app.pending_photo, &app.pending_file) {
        (Some(p), _) => (std::path::PathBuf::from(p), tr("Immagine dagli appunti").to_string()),
        (None, Some(p)) => (
            p.clone(),
            p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        ),
        (None, None) => return None,
    };
    let kb = std::fs::metadata(&path).map(|m| m.len() / 1024).unwrap_or(0);
    let size = if kb >= 1024 { format!("{:.1} MB", kb as f64 / 1024.0) } else { format!("{kb} KB") };
    let p = style::p();
    let thumb: Element<'_, Msg> = if model::is_photo_file(&path) {
        image(crate::imgcache::handle(&path)).height(64).border_radius(8).into()
    } else {
        container(icon(Icon::File, p.accent, 26.0))
            .center(56)
            .style(style::icon_badge(p.accent, false))
            .into()
    };
    let info = column![
        text(ellipsize(&name, 60)).font(BOLD),
        text(trf!("{} · scrivi una didascalia e premi Invio", size)).size(style::fs(12.0)).color(p.muted),
    ]
    .spacing(2)
    .width(Fill);
    let close = icon_btn(Icon::Close, p.muted, 16.0, false, Msg::Cancel);
    Some(
        container(row![thumb, info, close].spacing(12).align_y(Center))
            .padding([8, 16])
            .style(style::fill(p.sidebar))
            .into(),
    )
}

/// La barra di scrittura fluttuante: allegato, campo piatto, sticker e
/// invio d'accento con icona vettoriale.
fn unigram_composer<'a>(app: &'a App, stickers: bool, placeholder: &'a str) -> Element<'a, Msg> {
    let p = style::p();
    let mut bar = Row::new().spacing(UNIGRAM_COMPOSE_GAP).align_y(Center);
    let round = |k: Icon, color: iced::Color, m: Msg| -> Element<'a, Msg> {
        button(container(icon(k, color, 20.0)).center(40)).on_press(m).padding(0).style(style::soft(None, color, 100)).into()
    };
    bar = bar.push(round(Icon::Paperclip, p.muted, Msg::Attach));
    bar = bar.push(
        text_input(placeholder, &app.compose)
            .size(style::fs(style::BODY_PX))
            .style(style::flat_input)
            .id(COMPOSE)
            .on_input(Msg::Compose)
            .on_paste(Msg::Pasted)
            .on_submit(Msg::Enter)
            .padding(UNIGRAM_COMPOSE_PAD)
            .width(Fill),
    );
    if stickers {
        let sc = if app.show_sticker { p.accent } else { p.muted };
        bar = bar.push(round(Icon::Smile, sc, Msg::Stickers));
    }
    // campo vuoto: al posto dell'invio c'è il microfono
    let empty = app.compose.trim().is_empty() && app.editing.is_none() && app.pending_photo.is_none() && app.pending_file.is_none();
    let (what, go) = if empty && app.uploading.is_none() { (Icon::Mic, Msg::RecStart) } else { (Icon::ArrowUp, Msg::Submit) };
    bar = bar.push(
        button(container(icon(what, style::on_color(p.accent), 18.0)).center(40))
            .on_press(go)
            .padding(0)
            .style(style::send_button(true)),
    );
    let inner = container(bar)
        .height(UNIGRAM_COMPOSE_H)
        .align_y(Center)
        .padding(UNIGRAM_COMPOSE_BAR_PAD)
        .style(style::composer_bar);
    container(inner).padding(UNIGRAM_COMPOSE_OUTER_PAD).into()
}

/// L'onda di un vocale: una barretta per livello. Senza dati resta piatta.
fn waveform<'a>(wave: &[u8], color: iced::Color) -> Element<'a, Msg> {
    const H: f32 = 24.0;
    let flat = [0; 40];
    let wave = if wave.is_empty() { &flat[..] } else { wave };
    Row::with_children(wave.iter().map(|v| {
        let h = 3.0 + (H - 3.0) * f32::from(*v) / f32::from(model::WAVE_MAX);
        container(space())
            .width(3)
            .height(h)
            .style(move |_: &iced::Theme| container::Style {
                background: Some(iced::Background::Color(color)),
                border: iced::border::rounded(2),
                ..Default::default()
            })
            .into()
    }))
    .spacing(2)
    .height(H)
    .align_y(Center)
    .into()
}

/// Al posto della barra di scrittura mentre si registra un vocale.
fn recorder<'a>(r: &crate::rec::Recording) -> Element<'a, Msg> {
    let p = style::p();
    let secs = r.started.elapsed().as_secs();
    let dot = container(space()).width(10).height(10).style(|_: &iced::Theme| container::Style {
        background: Some(iced::Background::Color(style::p().danger)),
        border: iced::border::rounded(5),
        ..Default::default()
    });
    let bar = row![
        button(container(icon(Icon::Trash, p.muted, 18.0)).center(40))
            .on_press(Msg::RecCancel)
            .padding(0)
            .style(style::soft(None, p.muted, 100)),
        dot,
        text(format!("{}:{:02}", secs / 60, secs % 60)).font(MONO).size(style::fs(14.0)),
        waveform(&r.live_wave(40), p.accent),
        text(tr("Esc annulla")).size(style::fs(13.0)).color(p.muted).width(Fill).wrapping(text::Wrapping::None),
        button(container(icon(Icon::ArrowUp, style::on_color(p.accent), 18.0)).center(40))
            .on_press(Msg::RecSend)
            .padding(0)
            .style(style::send_button(true)),
    ]
    .spacing(10)
    .align_y(Center);
    let inner = container(bar)
        .height(UNIGRAM_COMPOSE_H)
        .align_y(Center)
        .padding(UNIGRAM_COMPOSE_BAR_PAD)
        .style(style::composer_bar);
    container(inner).padding(UNIGRAM_COMPOSE_OUTER_PAD).into()
}

/// La ricerca nella chat aperta: il campo e, sotto, i messaggi trovati.
fn chat_search<'a>(g: &'a Gui, q: &'a str) -> Element<'a, Msg> {
    let p = style::p();
    let field = container(
        row![
            icon(Icon::Search, p.muted, 16.0),
            text_input(tr("Cerca in questa chat, poi Invio…"), q)
                .id(CHAT_SEARCH)
                .size(style::fs(14.0))
                .style(style::flat_input)
                .on_input(Msg::ChatSearchText)
                .on_submit(Msg::ChatSearchGo)
                .padding([8, 2])
                .width(Fill),
            icon_btn(Icon::Close, p.muted, 14.0, false, Msg::ChatSearch),
        ]
        .spacing(6)
        .align_y(Center),
    )
    .padding([1, 12])
    .style(style::search_shell(!q.is_empty()));
    let mut col = column![field].spacing(6);
    match &g.app.search_results {
        Some(hits) if hits.is_empty() => {
            col = col.push(text(tr("Nessun messaggio trovato")).size(style::fs(12.0)).color(p.muted));
        }
        Some(hits) => {
            let rows = hits.iter().map(|h| {
                let from = if h.outgoing { tr("Tu") } else { h.from.as_str() };
                let head = row![
                    text(ellipsize(from, 40)).size(style::fs(12.0)).font(BOLD).width(Fill),
                    text(short_date(g, h.ts)).size(style::fs(11.0)).color(p.muted),
                ];
                let line = text(ellipsize(h.snippet.lines().next().unwrap_or(""), scaled_chars(90)))
                    .size(style::fs(13.0))
                    .color(p.muted);
                button(column![head, line].spacing(1))
                    .on_press(Msg::ChatSearchHit(h.id))
                    .padding([6, 10])
                    .width(Fill)
                    .style(style::flat(false))
                    .into()
            });
            col = col.push(container(vscroll(Column::with_children(rows).spacing(2))).max_height(240));
        }
        None => {}
    }
    column![container(col).padding([8, 16]).width(Fill).style(style::fill(p.bg)), h_divider()].into()
}

/// «Nuova chat»: la rubrica del servizio, e con Invio la sua ricerca.
fn new_chat(g: &Gui) -> Element<'_, Msg> {
    let p = style::p();
    let app = &g.app;
    let typed = g.new_filter.trim();
    let needle = typed.to_lowercase();
    let person = |d: &model::DialogInfo| -> Element<'_, Msg> {
        button(
            row![avatar(app, d, 36.0), text(d.name.clone()).width(Fill)]
                .spacing(12)
                .align_y(Center),
        )
        .on_press(Msg::OpenPerson(d.peer_id))
        .padding([6, 10])
        .width(Fill)
        .style(style::flat(false))
        .into()
    };
    let label = |t: &'static str| text(t).size(style::fs(11.0)).font(BOLD).color(p.muted);
    let note = |t: &'static str| text(t).size(style::fs(12.0)).color(p.muted);
    let mut list = Column::new().spacing(2);
    match app.found.as_ref().filter(|(q, _)| q == typed) {
        Some((_, l)) if l.is_empty() => list = list.push(note(tr("Nessuno trovato"))),
        Some((_, l)) => {
            list = list.push(label(tr("RISULTATI"))).extend(l.iter().map(person)).push(space().height(10));
        }
        None => {}
    }
    match &app.people {
        None => list = list.push(note(tr("carico…"))),
        Some(l) => {
            let mut near = l.iter().filter(|d| d.name.to_lowercase().contains(&needle)).peekable();
            if near.peek().is_some() {
                list = list.push(label(tr("CONTATTI"))).extend(near.take(300).map(person));
            }
        }
    }
    let mut head = row![text(tr("Nuova chat")).size(style::fs(20.0)).font(BOLD).width(Fill)].spacing(6).align_y(Center);
    if g.parked.as_ref().is_some_and(|k| matches!(k.phase, Phase::Ready)) {
        for env in [Env::Telegram, Env::WhatsApp] {
            head = head.push(
                button(text(brand(env).1).size(style::fs(12.0)))
                    .on_press(Msg::NewChat(Some(env)))
                    .padding([5, 10])
                    .style(style::chip(g.env == env)),
            );
        }
    }
    head = head.push(icon_btn(Icon::Close, p.muted, 17.0, false, Msg::Cancel));
    let hint = match g.env {
        Env::Telegram => tr("Invio cerca su Telegram: nome, @username o numero col +"),
        Env::WhatsApp => tr("Per chi non è in rubrica: numero col + e Invio"),
    };
    let mut col = column![
        head,
        text_input(tr("Cerca una persona…"), &g.new_filter)
            .id(NEW_SEARCH)
            .size(style::fs(style::BODY_PX))
            .style(style::input)
            .on_input(Msg::NewFilter)
            .on_submit(Msg::FindPeople)
            .padding(9),
        note(hint),
    ]
    .spacing(12)
    .max_width(520);
    if !app.status.is_empty() {
        col = col.push(text(app.status.as_str()).size(style::fs(12.0)).color(p.muted));
    }
    container(col.push(vscroll(list).height(Fill)))
        .padding(24)
        .center_x(Fill)
        .height(Fill)
        .style(style::panel(p.bg))
        .into()
}

/// I membri di un gruppo nella sua scheda: online per primi, col ruolo.
fn members<'a>(g: &'a Gui, m: &'a model::Members) -> Element<'a, Msg> {
    const FIRST: usize = 6;
    let p = style::p();
    let now = jiff::Timestamp::now().as_second();
    let seen = m.list.iter().filter(|m| m.dialog.seen.online(now)).count() as i32;
    let online = m.online.unwrap_or(0).max(seen);
    let mut head = row![text(tr("Membri")).size(style::fs(14.0)).font(BOLD).width(Fill)].align_y(Center);
    if online > 0 {
        head = head.push(text(trf!("{} online", online)).size(style::fs(12.0)).color(p.link));
    }
    let mut col = column![head].spacing(2);
    let shown = if g.all_members { m.list.len() } else { FIRST };
    for who in m.list.iter().take(shown) {
        let name = if who.me { tr("Tu").to_string() } else { ellipsize(&who.dialog.name, scaled_chars(22)) };
        let mut line = row![avatar(&g.app, &who.dialog, 30.0), text(name).size(style::fs(13.5)).width(Fill)]
            .spacing(10)
            .align_y(Center);
        let role = match who.role {
            model::Role::Owner => tr("proprietario"),
            model::Role::Admin => tr("admin"),
            model::Role::Member => "",
        };
        if !role.is_empty() {
            line = line.push(text(role).size(style::fs(11.0)).color(p.muted));
        }
        col = col.push(
            button(line)
                .on_press_maybe((!who.me).then_some(Msg::OpenPerson(who.dialog.peer_id)))
                .padding([4, 6])
                .width(Fill)
                .style(style::soft(None, p.text, 10)),
        );
    }
    if m.list.len() > FIRST {
        let t = if g.all_members { tr("Mostra meno").to_string() } else { trf!("Mostra tutti ({})", m.list.len()) };
        col = col.push(
            button(text(t).size(style::fs(12.0)))
                .on_press(Msg::AllMembers)
                .padding([4, 6])
                .style(style::soft(None, p.link, 10)),
        );
    }
    col.into()
}

/// La barra di scrittura della chat; il testo d'aiuto cambia con l'allegato.
/// Input: l'app e se mostrare gli sticker. Output: la barra. Effetti: nessuno.
fn composer(app: &App, stickers: bool) -> Element<'_, Msg> {
    let attached = app.pending_photo.is_some() || app.pending_file.is_some();
    let placeholder = if attached { tr("Didascalia…") } else { tr("Scrivi un messaggio…") };
    unigram_composer(app, stickers, placeholder)
}

/// Le emoji del pannello, per gruppi (titolo, emoji).
const EMOJI: &[(&str, &[&str])] = &[
    ("Faccine", &[
        "😀", "😃", "😄", "😁", "😆", "😅", "🤣", "😂", "🙂", "🙃", "😉", "😊", "😇", "🥰", "😍", "🤩",
        "😘", "😗", "😚", "😙", "😋", "😛", "😜", "🤪", "😝", "🤑", "🤗", "🤭", "🤫", "🤔", "🤐", "🤨",
        "😐", "😑", "😶", "😏", "😒", "🙄", "😬", "😌", "😔", "😪", "🤤", "😴", "😷", "🤒", "🤕", "🤢",
        "🤮", "🤧", "🥵", "🥶", "🥴", "😵", "🤯", "🤠", "🥳", "😎", "🤓", "🧐", "😕", "😟", "🙁", "😮",
        "😯", "😲", "😳", "🥺", "😦", "😧", "😨", "😰", "😥", "😢", "😭", "😱", "😖", "😣", "😞", "😓",
        "😩", "😫", "🥱", "😤", "😡", "😠", "🤬", "😈", "👿", "💀", "💩", "🤡", "👻", "👽", "🤖", "😺",
    ]),
    ("Gesti", &[
        "👍", "👎", "👌", "🤌", "✌️", "🤞", "🤟", "🤘", "🤙", "👈", "👉", "👆", "👇", "☝️", "✋", "🤚",
        "🖐️", "🖖", "👋", "👏", "🙌", "👐", "🤲", "🤝", "🙏", "✍️", "💪", "👀", "🧠", "👶", "🧒", "👦",
        "👧", "🧑", "👨", "👩", "🧓", "👴", "👵", "🙋", "🙆", "🙅", "🤷", "🤦", "💁", "🙇", "🏃", "💃",
    ]),
    ("Cuori", &[
        "❤️", "🧡", "💛", "💚", "💙", "💜", "🖤", "🤍", "🤎", "💔", "❣️", "💕", "💞", "💓", "💗", "💖",
        "💘", "💝", "💋", "💯", "💢", "💥", "💫", "💦", "💨", "💬", "💤", "✨", "⭐", "🌟", "🔥", "🎉",
    ]),
    ("Natura e cibo", &[
        "🐶", "🐱", "🐭", "🐹", "🐰", "🦊", "🐻", "🐼", "🐨", "🐯", "🦁", "🐮", "🐷", "🐸", "🐵", "🐔",
        "🐧", "🐦", "🦆", "🦉", "🐴", "🦄", "🐝", "🦋", "🐌", "🐢", "🐍", "🐙", "🐬", "🐳", "🌸", "🌹",
        "🌻", "🌷", "🌱", "🌲", "🍀", "🍁", "☀️", "🌙", "☁️", "🌧️", "⛄", "🌈", "🍎", "🍐", "🍊", "🍋",
        "🍌", "🍉", "🍇", "🍓", "🍒", "🍑", "🥑", "🍅", "🥕", "🌽", "🥐", "🍞", "🧀", "🍕", "🍔", "🍟",
        "🌭", "🌮", "🍝", "🍣", "🍦", "🍰", "🎂", "🍫", "🍪", "☕", "🍵", "🍺", "🍻", "🍷", "🥂", "🍾",
    ]),
    ("Oggetti e simboli", &[
        "⚽", "🏀", "🎾", "🏆", "🎮", "🎲", "🎵", "🎶", "🎸", "🎤", "🎧", "📷", "📱", "💻", "⌚", "💡",
        "📚", "✏️", "📌", "📎", "🔑", "🔒", "🎁", "🎈", "🎄", "💰", "💸", "🛒", "🚗", "🚲", "✈️", "🚀",
        "🏠", "🏖️", "⏰", "📅", "✅", "❌", "❗", "❓", "⚠️", "🚫", "🆗", "🆕", "➡️", "⬅️", "🔝", "🔴",
    ]),
];

/// Le emoji proposte scrivendo `:nome`, sopra la barra di scrittura.
fn emoji_pop(pop: &crate::shortcode::Popup) -> Element<'_, Msg> {
    let p = style::p();
    let rows = pop.hits.iter().enumerate().map(|(i, h)| {
        button(
            row![
                container(text(h.emoji).size(18).line_height(GLYPH_LINE_HEIGHT)).center(26),
                text(format!(":{}:", h.name)).size(style::fs(13.5)),
            ]
            .spacing(8)
            .align_y(Center),
        )
        .on_press(Msg::EmojiPick(i))
        .padding([2, 10])
        .width(Fill)
        .style(style::flat(i == pop.sel))
        .into()
    });
    container(container(Column::with_children(rows)).width(300).padding(6).style(style::card(p.header)))
        .padding(iced::Padding { top: 6.0, right: 16.0, bottom: 0.0, left: 16.0 })
        .into()
}

const EMOJI_CELL: f32 = 36.0;
const EMOJI_GAP: f32 = 2.0;

/// Emoji in fila, a capo da sole. `pick`: il messaggio del clic e se
/// l'emoji è quella scelta.
fn emoji_cells<'a>(list: &[&'static str], pick: impl Fn(&'static str) -> (Msg, bool)) -> Element<'a, Msg> {
    Row::with_children(list.iter().map(|&e| {
        let (msg, on) = pick(e);
        button(container(text(e).size(24).line_height(GLYPH_LINE_HEIGHT)).center(EMOJI_CELL))
            .on_press(msg)
            .padding(0)
            .style(style::flat(on))
            .into()
    }))
    .spacing(EMOJI_GAP)
    .wrap()
    .into()
}

/// La scheda delle emoji: un clic aggiunge l'emoji al testo.
fn emoji_grid<'a>() -> Element<'a, Msg> {
    scrollable(emoji_groups(|e| (Msg::Emoji(e), false))).height(Fill).width(Fill).into()
}

/// Tutte le emoji del pannello, coi titoli dei gruppi.
fn emoji_groups<'a>(pick: impl Fn(&'static str) -> (Msg, bool)) -> Element<'a, Msg> {
    let p = style::p();
    let mut col = Column::new().spacing(4);
    // i titoli scritti per esteso: il test delle traduzioni li trova solo così
    let titles = [tr("Faccine"), tr("Gesti"), tr("Cuori"), tr("Natura e cibo"), tr("Oggetti e simboli")];
    for ((_, list), title) in EMOJI.iter().zip(titles) {
        col = col.push(text(title).size(style::fs(12.0)).color(p.muted));
        col = col.push(emoji_cells(list, &pick)).push(space().height(6));
    }
    col.into()
}

/// `wa`: WhatsApp, che non ha set né preferiti: emoji e sticker recenti.
/// `emoji`: la scheda delle emoji è quella aperta.
fn stickers(app: &App, wa: bool, emoji: bool) -> Element<'_, Msg> {
    let p = style::p();
    // schede in alto come Telegram: emoji, preferiti, recenti, tutti i set
    let here = app.open_set.filter(|_| app.set_level && !emoji);
    let tab = |ic: Icon, label: &'static str, on: bool, m: Msg| {
        let fg = if on { p.accent } else { p.muted };
        button(
            row![icon(ic, fg, 14.0), text(label).size(style::fs(13.0)).color(if on { p.text } else { p.muted })]
                .spacing(6)
                .align_y(Center),
        )
        .on_press(m)
        .padding([5, 10])
        .style(style::flat(on))
    };
    let title = match here {
        Some(model::FAVED_SET) | Some(model::RECENT_SET) | None => "",
        Some(id) => app
            .sets
            .as_ref()
            .and_then(|sets| sets.iter().find(|s| s.set_id == id))
            .map(|s| s.title.as_str())
            .unwrap_or(""),
    };
    let mut head = Row::new().spacing(6).align_y(Center);
    head = head.push(tab(Icon::Smile, tr("Emoji"), emoji, Msg::EmojiTab));
    if !wa {
        head = head.push(tab(Icon::Star, tr("Preferiti"), here == Some(model::FAVED_SET), Msg::OpenSet(model::FAVED_SET)));
    }
    head = head.push(tab(Icon::Clock, tr("Recenti"), here == Some(model::RECENT_SET), Msg::OpenSet(model::RECENT_SET)));
    if !wa {
        head = head
            .push(tab(Icon::Grid, tr("Set"), here.is_none() && !emoji, Msg::SetsBack))
            .push(text(title).font(BOLD).wrapping(text::Wrapping::None));
    }
    let inner: Element<'_, Msg> = match here {
        _ if emoji => emoji_grid(),
        None => match &app.sets {
            None => text(tr("carico i set…")).color(style::p().muted).into(),
            Some(sets) => {
                let items = sets.iter().map(|s| {
                    button(text(s.title.as_str()))
                        .on_press(Msg::OpenSet(s.set_id))
                        .width(Fill)
                        .padding([6, 10])
                        .style(style::flat(false))
                        .into()
                });
                scrollable(Column::with_children(items).spacing(2)).height(Fill).into()
            }
        },
        Some(set_id) => {
            let grid: Element<'_, Msg> = match app.set_docs.get(&set_id) {
                None => text(tr("scarico gli sticker…")).color(style::p().muted).into(),
                Some(docs) if docs.is_empty() => text(tr("niente qui: aggiungi sticker ai preferiti da Telegram"))
                    .color(style::p().muted)
                    .into(),
                Some(docs) => {
                    let mut rows = Column::new().spacing(4);
                    for (r, chunk) in docs.chunks(GRID_COLS).enumerate() {
                        let mut line = Row::new().spacing(4);
                        for (c, media) in chunk.iter().enumerate() {
                            let face: Element<'_, Msg> = preview(app, media, 72.0).unwrap_or_else(|| {
                                let emoji = match media.emoji() {
                                    "" => "…".to_string(),
                                    e => e.to_string(),
                                };
                                container(text(emoji).size(36)).center(72).into()
                            });
                            line = line.push(
                                button(container(face).center(76))
                                    .on_press(Msg::SendSticker(r * GRID_COLS + c))
                                    .padding(2)
                                    .style(style::flat(false)),
                            );
                        }
                        rows = rows.push(line);
                    }
                    scrollable(rows).height(Fill).width(Fill).into()
                }
            };
            grid
        }
    };
    let inner: Element<'_, Msg> = column![head, inner].spacing(8).into();
    container(inner)
        .padding(10)
        .height(300)
        .width(Fill)
        .style(style::fill(style::p().sidebar))
        .into()
}

// ------------------------------------------------------------------ date

fn local(g: &Gui, secs: i64) -> Option<jiff::Zoned> {
    if secs == 0 {
        return None;
    }
    Some(jiff::Timestamp::from_second(secs).ok()?.to_zoned(g.tz.clone()))
}

fn day_label(d: jiff::civil::Date) -> String {
    let today = jiff::Zoned::now().date();
    if d == today {
        return tr("Oggi").into();
    }
    if today.yesterday().ok() == Some(d) {
        return tr("Ieri").into();
    }
    let mese = rondine::i18n::months()[(d.month() - 1) as usize];
    if d.year() == today.year() {
        format!("{} {mese}", d.day())
    } else {
        format!("{} {mese} {}", d.day(), d.year())
    }
}

// ------------------------------------------------------- inviti e impostazioni

/// Barra chiamata vocale in cima al pannello: in arrivo (Rispondi/Rifiuta),
/// in uscita/attiva (durata, Muto, Chiudi) o conclusa (motivo breve).
fn call_banner<'a>(g: &'a Gui, env: Env, call: &'a model::CallInfo) -> Element<'a, Msg> {
    let p = style::p();
    let green = iced::Color::from_rgb8(0x25, 0xa3, 0x5a);
    let subtitle = match &call.phase {
        model::CallPhase::Incoming => {
            if call.video {
                tr("Videochiamata in arrivo").to_string()
            } else {
                tr("Chiamata vocale in arrivo").to_string()
            }
        }
        model::CallPhase::Outgoing => tr("Chiamata in corso…").to_string(),
        model::CallPhase::Ringing => tr("Squilla…").to_string(),
        model::CallPhase::Active => {
            let secs = call.elapsed_secs();
            let clock = format!("{:02}:{:02}", secs / 60, secs % 60);
            let mut line = if call.muted {
                format!("{clock} · {}", tr("Microfono disattivato"))
            } else {
                clock
            };
            // le emoji di verifica: se coincidono con quelle dell'altro, la
            // chiamata è cifrata fra voi due soli
            if let Some(e) = &call.emojis {
                line = format!("{line} · {e}");
            }
            line
        }
        model::CallPhase::Ended(reason) => reason.clone(),
    };

    let dot_color = match &call.phase {
        model::CallPhase::Incoming | model::CallPhase::Active => green,
        model::CallPhase::Outgoing | model::CallPhase::Ringing => p.accent,
        model::CallPhase::Ended(_) => p.muted,
    };
    let badge = container(icon(Icon::Phone, iced::Color::WHITE, 16.0))
        .width(34)
        .height(34)
        .align_x(Center)
        .align_y(Center)
        .style(style::rounded(dot_color, 17));

    let mut title_row = Row::new().spacing(6).align_y(Center);
    title_row = title_row.push(
        text(call.peer_name.as_str())
            .font(BOLD)
            .size(style::fs(14.0))
            .color(p.text),
    );
    if g.two_envs() {
        title_row = title_row.push(env_pill(env, 10.0));
    }
    let info = column![
        title_row,
        text(subtitle)
            .font(if matches!(call.phase, model::CallPhase::Active) { MONO } else { iced::Font::DEFAULT })
            .size(style::fs(12.5))
            .color(if matches!(call.phase, model::CallPhase::Ended(_)) { p.muted } else { dot_color }),
    ]
    .spacing(2)
    .width(Fill);

    let mut controls = Row::new().spacing(8).align_y(Center);
    match &call.phase {
        model::CallPhase::Incoming => {
            let accept = button(
                row![
                    icon(if call.video { Icon::Video } else { Icon::Phone }, iced::Color::WHITE, 15.0),
                    text(tr("Rispondi")).size(style::fs(13.0)).color(iced::Color::WHITE),
                ]
                .spacing(6)
                .align_y(Center),
            )
            .on_press(Msg::CallAccept(env, call.id.clone(), call.video))
            .padding([7, 14])
            .style(style::soft(Some(green), iced::Color::WHITE, 18));

            let reject = button(
                row![
                    icon(Icon::PhoneOff, iced::Color::WHITE, 15.0),
                    text(tr("Rifiuta")).size(style::fs(13.0)).color(iced::Color::WHITE),
                ]
                .spacing(6)
                .align_y(Center),
            )
            .on_press(Msg::CallReject(env, call.id.clone()))
            .padding([7, 14])
            .style(style::soft(Some(p.danger), iced::Color::WHITE, 18));

            controls = controls.push(accept);
            if call.video {
                // rispondere senza accendere la webcam
                let voice = button(
                    row![icon(Icon::Phone, p.text, 15.0), text(tr("Solo voce")).size(style::fs(13.0)).color(p.text)]
                        .spacing(6)
                        .align_y(Center),
                )
                .on_press(Msg::CallAccept(env, call.id.clone(), false))
                .padding([7, 14])
                .style(style::soft(Some(p.hover), p.text, 18));
                controls = controls.push(voice);
            }
            controls = controls.push(reject);
        }
        model::CallPhase::Outgoing | model::CallPhase::Ringing | model::CallPhase::Active => {
            let mute_bg = if call.muted { p.danger } else { p.hover };
            let mute_fg = if call.muted { iced::Color::WHITE } else { p.text };
            let mute_label = if call.muted { tr("Riattiva") } else { tr("Muto") };
            let mute = button(
                row![
                    icon(if call.muted { Icon::MicOff } else { Icon::Mic }, mute_fg, 15.0),
                    text(mute_label).size(style::fs(13.0)).color(mute_fg),
                ]
                .spacing(6)
                .align_y(Center),
            )
            .on_press(Msg::CallMute(env))
            .padding([7, 12])
            .style(style::soft(Some(mute_bg), mute_fg, 18));

            let hangup = button(
                row![
                    icon(Icon::PhoneOff, iced::Color::WHITE, 15.0),
                    text(tr("Chiudi")).size(style::fs(13.0)).color(iced::Color::WHITE),
                ]
                .spacing(6)
                .align_y(Center),
            )
            .on_press(Msg::CallHangup(env))
            .padding([7, 14])
            .style(style::soft(Some(p.danger), iced::Color::WHITE, 18));

            controls = controls.push(mute);
            // il video, a chiamata connessa
            if call.phase == model::CallPhase::Active {
                let (label, bg, fg) = if call.video_asked {
                    (tr("Accetta video"), green, iced::Color::WHITE)
                } else if call.video_on {
                    (tr("Spegni video"), p.accent, iced::Color::WHITE)
                } else {
                    (tr("Video"), p.hover, p.text)
                };
                let video = button(
                    row![icon(Icon::Video, fg, 15.0), text(label).size(style::fs(13.0)).color(fg)]
                        .spacing(6)
                        .align_y(Center),
                )
                .on_press(Msg::CallVideo(env, !call.video_on))
                .padding([7, 12])
                .style(style::soft(Some(bg), fg, 18));
                controls = controls.push(video);
            }
            controls = controls.push(hangup);
        }
        model::CallPhase::Ended(_) => {}
    }
    let bar = row![badge, info, controls].spacing(12).align_y(Center);
    // il video: l'altro grande, la propria webcam piccola nell'angolo
    let remote = rondine::call_video::latest(rondine::call_video::Slot::Remote);
    let local = rondine::call_video::latest(rondine::call_video::Slot::Local);
    let mut body = Column::new().spacing(10).push(bar);
    if call.is_live() && (call.video_on || remote.is_some()) {
        let frame = |f: rondine::call_video::Frame, side: f32| -> Element<'a, Msg> {
            image(image::Handle::from_rgba(f.width, f.height, (*f.rgba).clone()))
                .width(side)
                .height(side)
                .content_fit(iced::ContentFit::Contain)
                .border_radius(10)
                .into()
        };
        let big: Element<'a, Msg> = match remote {
            Some(f) => frame(f, 420.0),
            None => container(text(tr("In attesa del video…")).color(p.muted)).center(420).into(),
        };
        let mut layers = iced::widget::stack![container(big).center_x(Fill)];
        if let Some(f) = local {
            layers = layers.push(container(frame(f, 120.0)).padding(8).align_right(Fill).align_bottom(Fill));
        }
        body = body.push(container(layers).width(Fill).height(420));
    }

    container(
        container(body)
            .padding([10, 16])
            .width(Fill)
            .style(style::rounded(p.header, style::PANEL_RADIUS)),
    )
    .padding(iced::Padding { top: 0.0, right: 0.0, bottom: PANEL_GAP, left: 0.0 })
    .width(Fill)
    .into()
}

fn invite<'a>(title: &str, members: i32) -> Element<'a, Msg> {
    let p = style::p();
    container(
        row![
            text(trf!("Invito a «{}» · {} membri", title, members)).color(p.link).width(Fill),
            button(text(tr("Unisciti")).size(style::fs(13.0))).on_press(Msg::Join).padding([5, 12]).style(style::primary),
            icon_btn(Icon::Close, p.muted, 16.0, false, Msg::Cancel),
        ]
        .spacing(8)
        .align_y(Center),
    )
    .padding([8, 16])
    .width(Fill)
    .style(style::fill(p.header))
    .into()
}

/// Le impostazioni: nella finestra larga l'elenco delle pagine sta accanto.
fn settings(g: &Gui) -> Element<'_, Msg> {
    iced::widget::responsive(move |size| {
        let wide = size.width >= SETTINGS_NAV_FROM;
        let body: Element<'_, Msg> = if !wide {
            settings_page(g, false)
        } else {
            row![settings_nav(g), settings_page(g, true)].into()
        };
        // la pagina entra scendendo appena (cambio di pagina o di servizio)
        let t = g.page_anim.interpolate(0.0_f32, 1.0, g.now);
        let body = container(body).padding(iced::Padding { top: 10.0 * (1.0 - t), ..Default::default() });
        container(column![settings_env_tabs(g), body])
            .width(Fill)
            .height(Fill)
            .style(style::panel(style::p().bg))
            .into()
    })
    .into()
}

/// Col feed unico e tutti e due i servizi in vista, una scheda in alto
/// sceglie di quale servizio sono le impostazioni; altrimenti niente.
fn settings_env_tabs(g: &Gui) -> Element<'_, Msg> {
    if !(g.feed() && g.rail_env.is_none()) {
        return space().height(0).into();
    }
    let tab = |env: Env, label: &'static str| -> Element<'_, Msg> {
        button(text(label).size(style::fs(13.0)).font(BOLD))
            .on_press(Msg::SettingsEnv(env))
            .padding([6, 16])
            .style(style::chip(g.env == env))
            .into()
    };
    container(row![tab(Env::Telegram, "Telegram"), tab(Env::WhatsApp, "WhatsApp")].spacing(8))
        .padding([10, 16])
        .width(Fill)
        .align_x(Center)
        .into()
}

/// Le pagine delle impostazioni in colonna.
fn settings_nav(g: &Gui) -> Element<'_, Msg> {
    let p = style::p();
    let mut pages = vec![
        (Icon::User, tr("Il mio account"), SettingsPage::Account),
        (Icon::Palette, tr("Aspetto"), SettingsPage::Appearance),
        (Icon::Bell, tr("Notifiche"), SettingsPage::Notifications),
        (Icon::Image, tr("Immagini e media"), SettingsPage::Media),
        (Icon::HardDrive, tr("Dati e archiviazione"), SettingsPage::Storage),
        (Icon::Monitor, tr("Dispositivi"), SettingsPage::Devices),
        (Icon::Globe, tr("Traduzione"), SettingsPage::Translation),
        (Icon::Download, tr("Librerie"), SettingsPage::Libraries),
    ];
    pages.insert(1, (Icon::Ban, tr("Privacy"), SettingsPage::Privacy));
    if g.env == Env::Telegram {
        pages.insert(2, (Icon::CheckCircle, tr("Sicurezza"), SettingsPage::Security));
        pages.push((Icon::Link, "Link", SettingsPage::Links));
    }
    let items = pages.into_iter().map(|(ic, label, page)| {
        let on = g.settings_page == page;
        let fg = if on { p.text } else { p.muted };
        button(
            row![icon(ic, if on { p.accent } else { p.muted }, 16.0), text(label).size(style::fs(14.0)).color(fg)]
                .spacing(10)
                .align_y(Center),
        )
        .on_press(Msg::Page(page))
        .padding([10, 12])
        .width(Fill)
        .style(style::soft(on.then_some(p.selected), fg, 8))
        .into()
    });
    let title = container(text(tr("Impostazioni")).size(style::fs(18.0)).font(BOLD)).padding([4, 12]);
    container(column![title, Column::with_children(items).spacing(2)].spacing(10))
        .padding([20, 12])
        .width(SETTINGS_NAV_W)
        .height(Fill)
        .style(style::rounded(p.sidebar, iced::border::left(style::PANEL_RADIUS)))
        .into()
}

fn settings_page(g: &Gui, nav: bool) -> Element<'_, Msg> {
    let p = style::p();
    let (title, body) = match g.settings_page {
        SettingsPage::Main => (tr("Impostazioni"), settings_main(g)),
        SettingsPage::Account => (tr("Il mio account"), settings_account(g)),
        SettingsPage::Appearance => (tr("Aspetto"), settings_appearance(g)),
        SettingsPage::Notifications => (tr("Notifiche"), settings_notifications(g)),
        SettingsPage::Media => (tr("Immagini e media"), settings_media(g)),
        SettingsPage::Storage => (tr("Dati e archiviazione"), settings_storage(g)),
        SettingsPage::Devices => (tr("Dispositivi"), settings_devices(g)),
        SettingsPage::Links => ("Link", settings_links(g)),
        SettingsPage::Translation => (tr("Traduzione"), settings_translation(g)),
        SettingsPage::Privacy if g.env == Env::Telegram => (tr("Privacy"), settings_tg_privacy(g)),
        SettingsPage::Privacy => (tr("Privacy"), settings_privacy(g)),
        SettingsPage::Security => (tr("Sicurezza"), settings_security(g)),
        SettingsPage::Libraries => (tr("Librerie"), settings_libraries(g)),
    };
    let mut head = Row::new().spacing(8).align_y(Center);
    if g.settings_page != SettingsPage::Main && !nav {
        head = head.push(icon_btn(Icon::Back, p.text, 18.0, false, Msg::Page(SettingsPage::Main)));
    }
    head = head
        .push(text(title).size(style::fs(22.0)).font(BOLD).width(Fill))
        .push(icon_btn(Icon::Close, p.muted, 17.0, false, Msg::ToggleSettings));
    let mut col = column![head, body].spacing(18).max_width(720);
    if !g.app.status.is_empty() {
        col = col.push(text(g.app.status.as_str()).size(style::fs(12.0)).color(p.muted));
    }
    container(vscroll(container(col).padding(28)).height(Fill))
        .width(Fill)
        .height(Fill)
        .style(style::panel(p.bg))
        .into()
}

pub(crate) fn section<'a>(title: &'static str) -> Element<'a, Msg> {
    text(title).size(style::fs(12.0)).font(BOLD).color(style::p().muted).into()
}

/// un pulsante di scelta fra alternative (tema, misura, tetto)
pub(crate) fn choice<'a>(label: String, on: bool, m: Msg) -> Element<'a, Msg> {
    button(text(label)).on_press(m).padding([8, 14]).style(style::flat(on)).into()
}

/// la mia foto profilo (o l'iniziale)
fn my_photo<'a>(g: &Gui, size: f32) -> Element<'a, Msg> {
    match g.app.profile.as_ref().and_then(|p| p.photo.as_ref()) {
        Some(path) => image(crate::imgcache::handle(path))
            .width(size)
            .height(size)
            .content_fit(iced::ContentFit::Cover)
            .border_radius(size / 2.0)
            .into(),
        None => initial(&g.app.me, size),
    }
}

/// La mia foto in basso a sinistra, secondo la scelta nelle impostazioni:
/// quella del servizio aperto (se è uguale a quella di Telegram vince
/// Telegram), oppure sempre una delle due; se manca, l'altra.
fn rail_photo<'a>(g: &Gui, size: f32) -> Element<'a, Msg> {
    let (pick, tg, wa) = rail_pick(g);
    let Some(pick) = pick else {
        return initial(&g.app.me, size);
    };
    // al cambio di servizio la foto di prima sfuma nella nuova, che entra
    // con un piccolo «pop»; tutte e due restano disegnate (la non scelta
    // trasparente): così stanno sulla scheda video e il cambio è immediato
    let t = g.swap.interpolate(0.0_f32, 1.0, g.now);
    let from = g.swap_from.as_ref().filter(|f| **f != pick && t < 1.0);
    let side = (size * 2.5) as u32;
    let photo = |path: &std::path::Path, alpha: f32, scale: f32| -> Element<'a, Msg> {
        let s = size * scale;
        container(
            image(crate::imgcache::thumb(path, side))
                .width(s)
                .height(s)
                .content_fit(iced::ContentFit::Cover)
                .border_radius(s / 2.0)
                .opacity(alpha),
        )
        .width(size)
        .height(size)
        .align_x(Center)
        .align_y(Center)
        .into()
    };
    let mut layers: Vec<Element<'a, Msg>> = [tg, wa]
        .into_iter()
        .flatten()
        .filter(|p| *p != pick && Some(p) != from)
        .map(|p| photo(&p, 0.0, 1.0))
        .collect();
    if let Some(f) = from {
        layers.push(photo(f, 1.0 - t, 1.0 - 0.15 * t));
    }
    // un rimbalzo appena accennato: 85% → 104% → 100%
    let pop = if t < 0.7 { 0.85 + 0.19 * (t / 0.7) } else { 1.04 - 0.04 * ((t - 0.7) / 0.3) };
    layers.push(photo(&pick, if from.is_some() { t } else { 1.0 }, if from.is_some() { pop } else { 1.0 }));
    iced::widget::Stack::with_children(layers).into()
}

/// La foto da mostrare in basso a sinistra, e le due dei servizi.
pub(crate) fn rail_pick(g: &Gui) -> (Option<std::path::PathBuf>, Option<std::path::PathBuf>, Option<std::path::PathBuf>) {
    let here = g.app.profile.as_ref().and_then(|p| p.photo.clone());
    let there = g.parked.as_ref().and_then(|k| k.app.profile.as_ref()).and_then(|p| p.photo.clone());
    let (tg, wa) = if g.env == Env::Telegram { (here, there) } else { (there, here) };
    // il servizio «in vista»: col feed unico quello scelto nella barra
    // (con tutti e due, Telegram), altrimenti quello aperto
    let shown = if g.feed() { g.rail_env.unwrap_or(Env::Telegram) } else { g.env };
    let (mine, other) = if shown == Env::Telegram { (tg.clone(), wa.clone()) } else { (wa.clone(), tg.clone()) };
    let pick = match g.settings.my_photo.as_str() {
        "telegram" => tg.clone().or(wa.clone()),
        "whatsapp" => wa.clone().or(tg.clone()),
        _ => match (&tg, &wa) {
            (Some(t), Some(w)) if shown == Env::WhatsApp && same_picture(t, w) => Some(t.clone()),
            _ => mine.or(other),
        },
    };
    (pick, tg, wa)
}

/// Due foto sono la stessa (anche a risoluzioni diverse)? Confronto
/// all'ingrosso 8×8 in grigi, calcolato una volta per coppia di file.
fn same_picture(a: &std::path::Path, b: &std::path::Path) -> bool {
    use std::collections::HashMap;
    use std::sync::Mutex;
    static SEEN: Mutex<Option<HashMap<(std::path::PathBuf, std::path::PathBuf), bool>>> = Mutex::new(None);
    let key = (a.to_path_buf(), b.to_path_buf());
    if let Some(v) = SEEN.lock().ok().and_then(|g| g.as_ref().and_then(|m| m.get(&key).copied())) {
        return v;
    }
    let hash = |p: &std::path::Path| -> Option<u64> {
        let img = ::image::open(p).ok()?.resize_exact(8, 8, ::image::imageops::FilterType::Triangle).to_luma8();
        let px = img.as_raw();
        let avg = px.iter().map(|&v| v as u32).sum::<u32>() / 64;
        Some(px.iter().enumerate().fold(0u64, |h, (i, &v)| if v as u32 > avg { h | 1 << i } else { h }))
    };
    let same = matches!((hash(a), hash(b)), (Some(x), Some(y)) if (x ^ y).count_ones() <= 6);
    if let Ok(mut g) = SEEN.lock() {
        g.get_or_insert_with(HashMap::new).insert(key, same);
    }
    same
}

/// La prima pagina: il mio profilo in alto e l'elenco delle sezioni.
fn settings_main(g: &Gui) -> Element<'_, Msg> {
    let p = style::p();
    let prof = g.app.profile.as_ref();
    let mut who = column![text(g.app.me.as_str()).size(style::fs(18.0)).font(BOLD)].spacing(2);
    if let Some(pr) = prof {
        if !pr.phone.is_empty() {
            who = who.push(text(pr.phone.as_str()).size(style::fs(13.0)).color(p.muted));
        }
        if !pr.username.is_empty() {
            who = who.push(text(format!("@{}", pr.username)).size(style::fs(13.0)).color(p.link));
        }
    }
    let card = button(
        row![
            my_photo(g, 60.0),
            who.width(Fill),
            icon(Icon::ChevronRight, p.muted, 18.0),
        ]
        .spacing(14)
        .align_y(Center),
    )
    .on_press(Msg::Page(SettingsPage::Account))
    .width(Fill)
    .padding(12)
    .style(style::flat(false));
    let entry = |ic: Icon, tint: iced::Color, label: &'static str, sub: &'static str, page: SettingsPage| -> Element<'_, Msg> {
        let badge = container(icon(ic, tint, 17.0))
            .center(34)
            .style(style::icon_badge(tint, false));
        button(
            row![
                badge,
                column![text(label).font(BOLD).size(style::fs(14.5)), text(sub).size(style::fs(12.0)).color(p.muted)]
                    .spacing(1)
                    .width(Fill),
                icon(Icon::ChevronRight, p.muted, 16.0),
            ]
            .spacing(12)
            .align_y(Center),
        )
        .on_press(Msg::Page(page))
        .width(Fill)
        .padding([9, 12])
        .style(style::flat(false))
        .into()
    };
    // account e dispositivi dell'ambiente in vista; i link t.me solo Telegram
    let telegram = g.env == Env::Telegram;
    let account_sub = if telegram { tr("nome, username, bio e foto") } else { tr("nome, info e foto") };
    let devices_sub = if telegram { tr("sessioni attive dell'account") } else { tr("questo PC collegato a WhatsApp") };
    let list = Column::new()
        .spacing(2)
        .push(entry(Icon::User, p.accent, tr("Il mio account"), account_sub, SettingsPage::Account))
        .push(entry(Icon::Palette, p.names[4], tr("Aspetto"), tr("lingua, tema, dimensione, accelerazione GPU"), SettingsPage::Appearance))
        .push(entry(Icon::Bell, p.names[0], tr("Notifiche"), tr("avvisi dei messaggi nuovi, online e «sta scrivendo»"), SettingsPage::Notifications))
        .push(entry(Icon::Image, p.names[1], tr("Immagini e media"), tr("download automatico, miniature, misura delle foto"), SettingsPage::Media))
        .push(entry(Icon::HardDrive, p.names[3], tr("Dati e archiviazione"), tr("cache e spazio su disco"), SettingsPage::Storage))
        .push(entry(Icon::Monitor, p.names[5], tr("Dispositivi"), devices_sub, SettingsPage::Devices));
    let mut list = list;
    list = list.push(entry(
        Icon::Ban,
        p.names[0],
        tr("Privacy"),
        tr("ultimo accesso, conferme di lettura, chiamate, bloccati"),
        SettingsPage::Privacy,
    ));
    if telegram {
        list = list.push(entry(
            Icon::CheckCircle,
            p.names[3],
            tr("Sicurezza"),
            tr("verifica in due passaggi, siti collegati, autodistruzione"),
            SettingsPage::Security,
        ));
    }
    list = list.push(entry(Icon::Globe, p.names[2], tr("Traduzione"), tr("traduzione dei messaggi con DeepL, Groq e altri"), SettingsPage::Translation));
    list = list.push(entry(Icon::Download, p.names[1], tr("Librerie"), tr("nuove versioni di quelle di Telegram e WhatsApp"), SettingsPage::Libraries));
    if telegram {
        list = list.push(entry(Icon::Link, p.names[6], "Link", tr("t.me e tg:// dentro Rondine"), SettingsPage::Links));
    }
    column![
        container(card).style(style::card(p.sidebar)),
        container(list).padding(6).style(style::card(p.sidebar)),
        text(format!("Rondine {}", env!("CARGO_PKG_VERSION"))).size(style::fs(12.0)).color(p.muted),
    ]
    .spacing(16)
    .into()
}

fn form_field<'a>(
    label: &'static str,
    placeholder: &'static str,
    value: &'a str,
    on: fn(String) -> Msg,
) -> Element<'a, Msg> {
    column![
        text(label).size(style::fs(12.0)).color(style::p().muted),
        text_input(placeholder, value).size(style::fs(style::BODY_PX)).on_input(on).on_submit(Msg::PfSave).style(style::input).padding(9),
    ]
    .spacing(4)
    .into()
}

/// Profilo: foto, nome, cognome, username e bio; il numero solo in lettura.
fn settings_account(g: &Gui) -> Element<'_, Msg> {
    let p = style::p();
    let Some(saved) = g.app.profile.as_ref() else {
        return text(tr("carico il profilo…")).color(p.muted).into();
    };
    let pf = &g.pf;
    let changed = saved.first != pf.first
        || saved.last != pf.last
        || saved.username != pf.username
        || saved.about != pf.about;
    let photo = column![
        my_photo(g, 96.0),
        button(text(tr("Cambia foto")).size(style::fs(13.0))).on_press(Msg::PfPhoto).style(style::flat(true)),
    ]
    .spacing(8)
    .align_x(Center)
    .width(Fill);
    // WhatsApp ha un nome solo, niente username, e al posto della bio l'«info»
    let wa = g.env == Env::WhatsApp;
    let about_label = if wa { tr("Info") } else { tr("Bio") };
    let mut bio = column![form_field(about_label, tr("Qualche parola su di te"), &pf.about, Msg::PfAbout)].spacing(2);
    bio = bio.push(
        text(trf!("{}/70 · la vedono tutti nel tuo profilo", pf.about.chars().count()))
            .size(style::fs(11.0))
            .color(p.muted),
    );
    let mut user = column![form_field(tr("Username"), tr("username"), &pf.username, Msg::PfUser)].spacing(2);
    user = user.push(
        text(if pf.username.is_empty() {
            tr("senza username ti trova solo chi ha il tuo numero").to_string()
        } else {
            trf!("link: t.me/{}", pf.username)
        })
        .size(style::fs(11.0))
        .color(p.muted),
    );
    let phone = if saved.phone.is_empty() { tr("nascosto").to_string() } else { saved.phone.clone() };
    let mut names = row![container(form_field(tr("Nome"), tr("Nome (obbligatorio)"), &pf.first, Msg::PfFirst)).width(Fill)].spacing(12);
    if !wa {
        names = names.push(container(form_field(tr("Cognome"), tr("Cognome"), &pf.last, Msg::PfLast)).width(Fill));
    }
    let user: Element<'_, Msg> = if wa { space().height(0).into() } else { user.into() };
    column![
        photo,
        names,
        user,
        bio,
        info_field(text(phone).into(), tr("telefono · si cambia dall'app ufficiale")),
        row![
            space().width(Fill),
            button(text(tr("Salva")))
                .on_press_maybe(changed.then_some(Msg::PfSave))
                .padding([8, 18])
                .style(style::primary),
        ],
        section(tr("FOTO IN BASSO A SINISTRA")),
        Row::with_children(
            [
                ("auto", tr("Del servizio aperto")),
                ("telegram", tr("Sempre quella di Telegram")),
                ("whatsapp", tr("Sempre quella di WhatsApp")),
            ]
            .into_iter()
            .map(|(code, label)| choice(label.to_string(), g.settings.my_photo == code, Msg::MyPhoto(code))),
        )
        .spacing(8)
        .wrap(),
        text(tr("«Del servizio aperto»: se la foto di WhatsApp è la stessa di Telegram, resta quella di Telegram."))
            .size(style::fs(12.0))
            .color(style::p().muted),
    ]
    .spacing(16)
    .into()
}

fn settings_appearance(g: &Gui) -> Element<'_, Msg> {
    let s = &g.settings;
    // con WhatsApp lo stile segue l'ambiente in vista; senza, si sceglie
    let separate = g.two_envs() && s.per_env();
    let langs = Row::with_children(
        std::iter::once(choice(
            tr("Automatica (sistema)").to_string(),
            s.lang.0.is_none(),
            Msg::Lang(None),
        ))
        .chain(rondine::i18n::Lang::ALL.into_iter().map(|l| {
            choice(l.name().to_string(), s.lang.0 == Some(l), Msg::Lang(Some(l)))
        })),
    )
    .spacing(8)
    .wrap();
    let mut items: Vec<Element<'_, Msg>> = vec![
        section(tr("LINGUA")),
        langs.into(),
        section(match (separate, s.style) {
            (false, _) => tr("TEMA"),
            (true, UiStyle::Telegram) => tr("TEMA DI TELEGRAM"),
            (true, UiStyle::WhatsApp) => tr("TEMA DI WHATSAPP"),
        }),
        theme_cards(g),
    ];
    // il tema vale per un servizio solo: si dice quale
    if let Some(hint) = theme_hint(s, separate) {
        items.push(hint);
    }
    items.extend([
        muted_line(tr("Con il tema Omarchy i colori seguono `omarchy theme set` mentre Rondine è aperta.")),
        low_power_card(s),
        env_rail_choice(g),
        section(tr("DIMENSIONE")),
        row![
            text(trf!("Interfaccia  {}%", format!("{:.0}", s.scale * 100.0))).width(style::fs(170.0)),
            iced::widget::slider(0.7..=1.6, s.scale, Msg::Scale).step(0.05_f32),
        ]
        .spacing(12)
        .align_y(Center)
        .into(),
        crate::font_view::view(g),
        section(tr("DISEGNO")),
        iced::widget::toggler(s.gpu)
            .label(tr("Accelerazione GPU: scorrimento fluido, ~115 MB invece di ~80 (al prossimo avvio)")).text_size(style::fs(style::BODY_PX))
            .on_toggle(Msg::Gpu)
            .into(),
    ]);
    Column::with_children(items).spacing(14).into()
}

/// I temi come schede con l'anteprima dei colori.
fn theme_cards(g: &Gui) -> Element<'_, Msg> {
    let omarchy_sub = match style::omarchy_name() {
        Some(n) => trf!("{} · dal vivo", n),
        None => tr("dal vivo").into(),
    };
    let options: [(ThemeChoice, &'static str, String); 5] = [
        (ThemeChoice::Omarchy, "Omarchy", omarchy_sub),
        (ThemeChoice::Rondine, tr("Rondine scuro"), tr("predefinito").into()),
        (ThemeChoice::TelegramLight, tr("Telegram chiaro"), "Day".into()),
        (ThemeChoice::Unigram, tr("Unigram chiaro"), tr("sfondo verde").into()),
        (ThemeChoice::WhatsApp, tr("Verde WhatsApp"), tr("scuro").into()),
    ];
    let now = g.settings.active_theme();
    Row::with_children(options.into_iter().map(|(c, label, sub)| theme_card(c, label, sub, c == now)))
        .spacing(12)
        .wrap()
        .vertical_spacing(12)
        .into()
}

fn theme_card<'a>(choice: ThemeChoice, label: &'static str, sub: String, on: bool) -> Element<'a, Msg> {
    let q = style::palette(choice);
    let bar = |w: Length, h: f32, c: iced::Color| container(space()).width(w).height(h).style(style::rounded(c, h / 2.0));
    let list = container(column![bar(Fill, 6.0, q.accent), bar(Fill, 6.0, q.bubble_in), bar(Fill, 6.0, q.bubble_in)].spacing(6))
        .padding([8, 6])
        .width(Length::FillPortion(3))
        .height(Fill)
        .style(style::rounded(q.sidebar, iced::border::left(8)));
    let chat = container(
        column![
            bar(Length::Fixed(50.0), 12.0, q.bubble_in),
            container(bar(Length::Fixed(46.0), 12.0, q.bubble_out)).align_right(Fill),
        ]
        .spacing(5),
    )
    .padding(8)
    .width(Length::FillPortion(7))
    .align_bottom(Fill);
    let preview = container(row![list, chat]).height(72).width(Fill).style(style::rounded(q.bg, 8));
    button(
        column![
            preview,
            container(
                column![
                    text(label).size(style::fs(13.0)),
                    text(sub).size(style::fs(11.0)).color(style::p().muted),
                ]
                .spacing(1),
            )
            .padding([0, 4]),
        ]
        .spacing(8),
    )
    .on_press(Msg::SetTheme(choice))
    .padding(iced::Padding { top: 6.0, right: 6.0, bottom: 10.0, left: 6.0 })
    .width(THEME_CARD_W)
    .style(style::theme_card(on))
    .into()
}

/// La modalità poche risorse e cosa comporta.
fn low_power_card(s: &Settings) -> Element<'_, Msg> {
    let p = style::p();
    let on = s.low_power;
    let head = row![
        column![
            text(tr("Modalità poche risorse")).size(style::fs(14.0)).font(BOLD),
            text(tr("Stesso aspetto, meno memoria e meno rete")).size(style::fs(12.0)).color(p.muted),
        ]
        .spacing(2)
        .width(Fill),
        iced::widget::toggler(on).on_toggle(Msg::LowPower),
    ]
    .spacing(16)
    .align_y(Center);
    let notes = [
        (tr("Disegno in software, dal prossimo avvio"), "tiny-skia"),
        (tr("Iniziali al posto delle foto profilo"), ""),
        (tr("Foto e miniature al clic"), ""),
        (tr("GIF ferme finché non le avvii"), ""),
        (tr("Cache di foto e sticker"), "32 MB"),
        (tr("Tema riletto al ritorno sulla finestra"), ""),
    ];
    let lines = notes.into_iter().map(|(label, note)| {
        row![
            icon(Icon::Check, if on { p.accent } else { style::line2() }, 14.0),
            text(label).size(style::fs(13.0)).color(if on { p.text } else { p.muted }).width(Fill),
            text(note).size(style::fs(11.0)).font(Font::MONOSPACE).color(p.muted),
        ]
        .spacing(12)
        .align_y(Center)
        .into()
    });
    container(column![container(head).padding([12, 16]), h_divider(), container(Column::with_children(lines).spacing(12)).padding([14, 16])])
        .style(style::card(p.sidebar))
        .into()
}

/// Il suggerimento sotto il tema: quando vale per tutte le chat, o per il solo
/// servizio in vista. Input: le impostazioni e se gli ambienti sono separati.
/// Output: la riga, se serve. Effetti: nessuno.
fn theme_hint<'a>(s: &Settings, separate: bool) -> Option<Element<'a, Msg>> {
    if !s.per_env() {
        return Some(muted_line(tr("Feed unico: il tema vale per tutte le chat.")));
    }
    if !separate {
        return None;
    }
    Some(muted_line(match s.style {
        UiStyle::Telegram => tr("Vale solo per Telegram: WhatsApp tiene il suo."),
        UiStyle::WhatsApp => tr("Vale solo per WhatsApp: Telegram tiene il suo."),
    }))
}

/// Una riga di testo piccolo e muto, sotto un titolo.
/// Input: il testo. Output: la riga. Effetti: nessuno.
fn muted_line<'a>(label: &'a str) -> Element<'a, Msg> {
    text(label).size(style::fs(12.0)).color(style::p().muted).into()
}

/// Con i due ambienti insieme: la barra per passare dall'uno all'altro
/// si può nascondere (restano le scorciatoie), o si aprono separati.
fn env_rail_choice(g: &Gui) -> Element<'_, Msg> {
    if g.parked.is_none() {
        return space().height(0).into();
    }
    let mixed = g.settings.mixed();
    let mut col = column![
        section(tr("TELEGRAM E WHATSAPP")),
        iced::widget::toggler(mixed)
            .label(tr("Feed unico: le chat di tutti e due in una lista sola")).text_size(style::fs(style::BODY_PX))
            .on_toggle(Msg::Unified),
    ]
    .spacing(14);
    if mixed {
        col = col.push(text(tr("Di che servizio è la chat aperta")).size(style::fs(14.0)));
        for m in EnvMark::ALL {
            let label = match m {
                EnvMark::Chip => tr("Etichetta col logo"),
                EnvMark::Halo => tr("Alone colorato intorno alla foto, al posto delle etichette"),
                EnvMark::Bar => tr("Barra colorata"),
                EnvMark::Bubbles => tr("Bolle colorate"),
                EnvMark::Theme => tr("Colori del servizio (ognuno il suo tema, come separati)"),
            };
            col = col.push(
                iced::widget::toggler(g.settings.has_mark(m)).label(label).text_size(style::fs(style::BODY_PX)).on_toggle(move |on| Msg::EnvMark(m, on)),
            );
            if m == EnvMark::Halo && g.settings.has_mark(m) {
                let s = g.settings.halo;
                col = col.push(
                    row![
                        text(trf!("Intensità  {}%", format!("{:.0}", s * 100.0))).width(style::fs(170.0)),
                        iced::widget::slider(crate::settings::HALO_MIN..=crate::settings::HALO_MAX, s, Msg::Halo).step(0.1_f32),
                    ]
                    .spacing(12)
                    .align_y(Center),
                );
            }
        }
    } else {
        col = col.push(
            iced::widget::toggler(g.settings.env_rail)
                .label(tr("Selettore rapido tra Telegram e WhatsApp")).text_size(style::fs(style::BODY_PX))
                .on_toggle(Msg::EnvRail),
        );
    }
    let hint = if mixed {
        tr("Nella lista il servizio si vede dalla foto (sigla o alone); nella chat aperta dai segni accesi qui sopra (celeste Telegram, verde WhatsApp). Account e dispositivi in queste impostazioni sono quelli dell'ultima chat aperta (Ctrl+1 Telegram, Ctrl+2 WhatsApp).")
    } else {
        tr("Senza selettore: Ctrl+1 Telegram, Ctrl+2 WhatsApp. Per averli come due app separate: rondine-gui --telegram e rondine-gui --whatsapp.")
    };
    col.push(text(hint).size(style::fs(12.0)).color(style::p().muted)).into()
}

/// Le notifiche predefinite di Telegram (nell'account, valgono su tutti i
/// dispositivi): se seguirle, e per ogni tipo di chat se suonano e se
/// mostrano l'anteprima.
fn tg_notify_defaults(g: &Gui) -> Element<'_, Msg> {
    let has_tg = g.env == Env::Telegram || g.parked.as_ref().is_some_and(|_| g.other_env() == Env::Telegram);
    if !has_tg {
        return space().height(0).into();
    }
    let s = &g.settings;
    let mut col = column![
        section(tr("NOTIFICHE PREDEFINITE DI TELEGRAM")),
        iced::widget::toggler(s.tg_notify)
            .label(tr("Segui le notifiche predefinite di Telegram (private, gruppi, canali)"))
            .text_size(style::fs(style::BODY_PX))
            .on_toggle(Msg::TgNotify),
        note(tr("Sono salvate nel tuo account e valgono su tutti i dispositivi. Le chat con una scelta loro restano come sono.")),
    ]
    .spacing(14);
    if !s.tg_notify {
        return col.into();
    }
    let tg_app = if g.env == Env::Telegram { Some(&g.app) } else { g.parked.as_ref().map(|k| &k.app) };
    let Some(n) = tg_app.and_then(|a| a.notify_defaults) else {
        return col.push(note(tr("carico le notifiche di Telegram…"))).into();
    };
    // si cambiano solo con Telegram in vista: le richieste vanno al suo servizio
    let editable = g.env == Env::Telegram;
    for (k, label) in [(0u8, tr("Chat private")), (1, tr("Gruppi")), (2, tr("Canali"))] {
        let t = n.kind(k);
        let mut on = iced::widget::toggler(!t.muted).label(tr("Notifiche")).text_size(style::fs(style::BODY_PX));
        let mut prev = iced::widget::toggler(t.previews).label(tr("Anteprima")).text_size(style::fs(style::BODY_PX));
        if editable {
            on = on.on_toggle(move |v| Msg::TgSet(model::TgSet::Notify(k, model::TypeNotify { muted: !v, ..t })));
            prev = prev.on_toggle(move |v| Msg::TgSet(model::TgSet::Notify(k, model::TypeNotify { previews: v, ..t })));
        }
        col = col.push(column![text(label).font(BOLD), row![on, prev].spacing(24)].spacing(6));
    }
    if !editable {
        col = col.push(note(tr("Per cambiarle passa a Telegram.")));
    }
    col.into()
}

fn settings_notifications(g: &Gui) -> Element<'_, Msg> {
    let s = &g.settings;
    column![
        iced::widget::toggler(s.notify)
            .label(tr("Notifiche dei messaggi nuovi (non per le chat silenziate)")).text_size(style::fs(style::BODY_PX))
            .on_toggle(Msg::Notify),
        iced::widget::toggler(s.notify_text)
            .label(tr("Mostra il testo del messaggio")).text_size(style::fs(style::BODY_PX))
            .on_toggle(Msg::NotifyText),
        text(tr("Una chat letta da un altro dispositivo toglie da sola la sua notifica."))
            .size(style::fs(12.0))
            .color(style::p().muted),
        tg_notify_defaults(g),
        section(tr("PRIVACY")),
        iced::widget::toggler(s.show_online)
            .label(tr("Fammi vedere online quando Rondine è in primo piano")).text_size(style::fs(style::BODY_PX))
            .on_toggle(Msg::ShowOnline),
        iced::widget::toggler(s.show_typing)
            .label(tr("Fai vedere «sta scrivendo» mentre scrivo")).text_size(style::fs(style::BODY_PX))
            .on_toggle(Msg::ShowTyping),
        text(tr("Su Telegram e WhatsApp. Su WhatsApp, senza online non arrivano nemmeno l'online e «sta scrivendo» degli altri (è il server a deciderlo)."))
            .size(style::fs(12.0))
            .color(style::p().muted),
    ]
    .spacing(14)
    .into()
}

/// Download automatico, miniature e misura delle foto in chat.
fn settings_media(g: &Gui) -> Element<'_, Msg> {
    let p = style::p();
    let s = &g.settings;
    let sizes = Row::with_children(crate::settings::PHOTO_SIZES.iter().map(|&(px, label)| {
        choice(format!("{label} · {px}px"), s.photo_px == px, Msg::PhotoSize(px))
    }))
    .spacing(8)
    .wrap();
    column![
        section(tr("DOWNLOAD AUTOMATICO")),
        iced::widget::toggler(s.auto_photos)
            .label(tr("Scarica da solo le foto e le GIF delle chat")).text_size(style::fs(style::BODY_PX))
            .on_toggle(Msg::AutoPhotos),
        text(tr("Spento: al posto della foto compare «Mostra la foto», e si scarica con un click."))
            .size(style::fs(12.0))
            .color(p.muted),
        iced::widget::toggler(s.video_thumbs)
            .label(tr("Miniature dei video")).text_size(style::fs(style::BODY_PX))
            .on_toggle(Msg::VideoThumbs),
        iced::widget::toggler(s.avatars)
            .label(tr("Foto profilo nella lista chat")).text_size(style::fs(style::BODY_PX))
            .on_toggle(Msg::Avatars),
        section(tr("MISURA DELLE FOTO IN CHAT")),
        sizes,
        text(tr("Gli sticker restano sempre visibili; i media condivisi nella scheda della chat si scaricano quando la apri."))
            .size(style::fs(12.0))
            .color(p.muted),
    ]
    .spacing(14)
    .into()
}

/// Una riga di scelte (pulsanti) sotto un titolo in grassetto.
fn choice_row<'a, T: Copy + PartialEq + 'a>(
    label: &'a str,
    options: &[(T, &'static str)],
    current: Option<T>,
    msg: impl Fn(T) -> Msg,
) -> iced::widget::Column<'a, Msg> {
    let chips = Row::with_children(options.iter().map(|&(v, l)| choice(l.to_string(), current == Some(v), msg(v))))
        .spacing(8)
        .wrap();
    column![text(label).font(BOLD), chips].spacing(6)
}

fn note<'a>(s: impl text::IntoFragment<'a>) -> Element<'a, Msg> {
    text(s).size(style::fs(12.0)).color(style::p().muted).into()
}

/// I contatti bloccati, ognuno con «Sblocca».
fn blocked_list<'a>(list: &'a [model::BlockedPeer]) -> Column<'a, Msg> {
    let mut col = Column::new().spacing(14).push(section(tr("CONTATTI BLOCCATI")));
    if list.is_empty() {
        col = col.push(text(tr("Nessun contatto bloccato")).color(style::p().muted));
    }
    for b in list {
        col = col.push(
            row![
                text(b.name.as_str()).width(Fill),
                button(text(tr("Sblocca")).size(style::fs(13.0)))
                    .on_press(Msg::Unblock(b.peer_ref, b.peer))
                    .style(style::flat(true)),
            ]
            .spacing(8)
            .align_y(Center),
        );
    }
    col
}

/// Privacy dell'account Telegram: chi vede cosa e chi può contattarti,
/// chat da sconosciuti, conferme di lettura e bloccati. Le eccezioni per
/// persone o gruppi scelte nell'app restano com'erano.
fn settings_tg_privacy(g: &Gui) -> Element<'_, Msg> {
    use model::TgSet;
    let Some(s) = g.app.tg_settings.as_ref() else {
        return text(tr("carico la privacy…")).color(style::p().muted).into();
    };
    let everyone = tr("Tutti");
    let contacts = tr("I miei contatti");
    let nobody = tr("Nessuno");
    let three: &[(&'static str, &'static str)] = &[("all", everyone), ("contacts", contacts), ("none", nobody)];
    let two: &[(&'static str, &'static str)] = &[("all", everyone), ("contacts", contacts)];
    let rows: [(&'static str, &'static str, &[(&'static str, &'static str)]); 11] = [
        ("status_timestamp", tr("Ultimo accesso e online"), three),
        ("phone_number", tr("Numero di telefono"), three),
        ("added_by_phone", tr("Chi può trovarti col numero"), two),
        ("profile_photo", tr("Foto profilo"), three),
        ("about", tr("Bio"), three),
        ("birthday", tr("Data di nascita"), three),
        ("forwards", tr("Link al tuo account negli inoltri"), three),
        ("phone_call", tr("Chi può chiamarti"), three),
        ("phone_p2p", tr("Chiamate dirette (P2P): con chi"), three),
        ("chat_invite", tr("Chi può invitarti nei gruppi"), two),
        ("voice_messages", tr("Chi può mandarti vocali e videomessaggi (Premium)"), three),
    ];
    let mut col = Column::new().spacing(14).push(section(tr("CHI PUÒ VEDERE E CONTATTARTI")));
    for (key, label, options) in rows {
        let current = s.privacy(key);
        let mut item = choice_row(label, options, current.map(|c| c.0), move |v| {
            Msg::TgSet(TgSet::Privacy(key.into(), v.into()))
        });
        if current.is_some_and(|c| c.1) {
            item = item.push(note(tr("con eccezioni per alcune persone o gruppi (restano, si cambiano dal telefono)")));
        }
        if key == "phone_p2p" {
            item = item.push(note(tr("Gli altri passano dai server di Telegram: più lento, ma non vedono il tuo IP.")));
        }
        col = col.push(item);
    }
    let toggle = |on: bool, label: &'static str, field: &'static str| -> Element<'_, Msg> {
        iced::widget::toggler(on)
            .label(label)
            .text_size(style::fs(style::BODY_PX))
            .on_toggle(move |v| Msg::TgSet(TgSet::Global(field.into(), v)))
            .into()
    };
    col = col
        .push(section(tr("CHAT E LETTURA")))
        .push(toggle(s.hide_read, tr("Nascondi quando leggo (e non vedo quando leggono gli altri)"), "hide_read"))
        .push(toggle(s.archive_new, tr("Archivia e silenzia le chat nuove da chi non è in rubrica"), "archive_new"))
        .push(toggle(s.keep_archived, tr("Le chat archiviate silenziate restano in archivio quando arriva un messaggio"), "keep_archived"));
    if let Some(on) = s.sensitive {
        col = col.push(
            iced::widget::toggler(on)
                .label(tr("Mostra i contenuti sensibili nei canali"))
                .text_size(style::fs(style::BODY_PX))
                .on_toggle(|v| Msg::TgSet(TgSet::Sensitive(v))),
        );
    }
    col.push(blocked_list(&s.blocked)).into()
}

/// Sicurezza dell'account Telegram: verifica in due passaggi (solo lo
/// stato), siti collegati, autodistruzione, scadenza delle sessioni e timer
/// predefinito dei messaggi.
fn settings_security(g: &Gui) -> Element<'_, Msg> {
    use model::TgSet;
    let p = style::p();
    let Some(s) = g.app.tg_settings.as_ref() else {
        return text(tr("carico la sicurezza…")).color(p.muted).into();
    };
    let mut col = Column::new().spacing(14).push(section(tr("VERIFICA IN DUE PASSAGGI")));
    if s.two_fa {
        col = col.push(text(tr("Attiva")).font(BOLD));
        if !s.two_fa_hint.is_empty() {
            col = col.push(note(trf!("suggerimento: {}", s.two_fa_hint)));
        }
        col = col.push(note(if s.recovery_email {
            tr("email di recupero impostata")
        } else {
            tr("nessuna email di recupero: se dimentichi la password non si recupera")
        }));
    } else {
        col = col.push(text(tr("Non attiva")).font(BOLD).color(p.danger));
    }
    if !s.login_email.is_empty() {
        col = col.push(note(trf!("email per l'accesso: {}", s.login_email)));
    }
    col = col.push(note(tr("Password e email si cambiano dall'app ufficiale.")));
    col = col.push(section(tr("SITI COLLEGATI")));
    if s.web.is_empty() {
        col = col.push(text(tr("Nessun sito collegato")).color(p.muted));
    }
    for w in &s.web {
        col = col.push(
            row![
                column![
                    text(w.domain.as_str()).font(BOLD),
                    note(format!("{} · {} · {} {}", w.browser, w.platform, w.ip, w.region)),
                    note(trf!("ultima attività: {}", list_time(g, w.active))),
                ]
                .spacing(2)
                .width(Fill),
                button(text(tr("Scollega")).size(style::fs(13.0)))
                    .on_press(Msg::TgSet(TgSet::ResetWeb(w.hash)))
                    .style(style::flat(true)),
            ]
            .spacing(8)
            .align_y(Center),
        );
    }
    let months: [(i32, &'static str); 4] =
        [(30, tr("1 mese")), (91, tr("3 mesi")), (182, tr("6 mesi")), (365, tr("1 anno"))];
    let ttl = months.iter().map(|m| m.0).min_by_key(|d| (d - s.account_ttl_days).abs());
    let sessions: [(i32, &'static str); 4] =
        [(7, tr("1 settimana")), (30, tr("1 mese")), (91, tr("3 mesi")), (182, tr("6 mesi"))];
    let sess = sessions.iter().map(|m| m.0).min_by_key(|d| (d - s.session_ttl_days).abs());
    let timers: [(i32, &'static str); 5] = [
        (0, tr("Disattivato")),
        (86_400, tr("24 ore")),
        (604_800, tr("7 giorni")),
        (2_678_400, tr("1 mese")),
        (31_536_000, tr("1 anno")),
    ];
    col.push(section(tr("ACCOUNT E SESSIONI")))
        .push(choice_row(tr("Cancella l'account se resto inattivo per"), &months, ttl, |d| {
            Msg::TgSet(TgSet::AccountTtl(d))
        }))
        .push(choice_row(tr("Chiudi le sessioni non usate da"), &sessions, sess.filter(|_| s.session_ttl_days > 0), |d| {
            Msg::TgSet(TgSet::SessionTtl(d))
        }))
        .push(section(tr("MESSAGGI A TEMPO")))
        .push(choice_row(tr("Timer predefinito per le chat nuove"), &timers, Some(s.default_ttl), |t| {
            Msg::TgSet(TgSet::DefaultTtl(t))
        }))
        .into()
}

/// Privacy dell'account WhatsApp: chi vede cosa, chi ti chiama e ti
/// aggiunge, timer predefinito dei messaggi effimeri e contatti bloccati.
fn settings_privacy(g: &Gui) -> Element<'_, Msg> {
    let p = style::p();
    let Some(pv) = g.app.privacy.as_ref() else {
        return text(tr("carico la privacy…")).color(p.muted).into();
    };
    let everyone = tr("Tutti");
    let contacts = tr("I miei contatti");
    let nobody = tr("Nessuno");
    let three: &[(&'static str, &'static str)] = &[("all", everyone), ("contacts", contacts), ("none", nobody)];
    let rows: [(&'static str, &'static str, &[(&'static str, &'static str)]); 9] = [
        ("last", tr("Ultimo accesso"), three),
        ("online", tr("Chi vede quando sei online"), &[("all", everyone), ("match_last_seen", tr("Come l'ultimo accesso"))]),
        ("profile", tr("Foto profilo"), three),
        ("status", tr("Info"), three),
        ("readreceipts", tr("Conferme di lettura"), &[("all", tr("Attive")), ("none", tr("Disattivate"))]),
        ("groupadd", tr("Chi può aggiungerti ai gruppi"), three),
        ("messages", tr("Chi può scriverti"), &[("all", everyone), ("contacts", contacts)]),
        ("calladd", tr("Chiamate"), &[("all", everyone), ("known", tr("Silenzia gli sconosciuti")), ("contacts", contacts)]),
        ("defense", tr("Impostazioni rigorose dell'account"), &[("off", tr("Spente")), ("on_standard", tr("Attive"))]),
    ];
    let mut col = Column::new().spacing(14).push(section(tr("CHI PUÒ VEDERE E CONTATTARTI")));
    for (cat, label, options) in rows {
        let current = pv.value(cat);
        let chips = Row::with_children(
            options.iter().map(|&(v, l)| choice(l.to_string(), current == Some(v), Msg::SetPrivacy(cat, v))),
        )
        .spacing(8)
        .wrap();
        let mut item = column![text(label).font(BOLD), chips].spacing(6);
        if current == Some("contact_blacklist") {
            item = item.push(
                text(tr("Ora: i miei contatti tranne alcuni (l'elenco si cambia dal telefono)"))
                    .size(style::fs(12.0))
                    .color(p.muted),
            );
        }
        col = col.push(item);
    }
    if pv.value("readreceipts") == Some("none") {
        col = col.push(
            text(tr("Senza conferme di lettura non vedi nemmeno quelle degli altri (nei gruppi restano)."))
                .size(style::fs(12.0))
                .color(p.muted),
        );
    }
    let timers: [(u32, &'static str); 4] =
        [(0, tr("Disattivato")), (86_400, tr("24 ore")), (604_800, tr("7 giorni")), (7_776_000, tr("90 giorni"))];
    let timer_chips = Row::with_children(
        timers.iter().map(|&(s, l)| choice(l.to_string(), pv.default_timer == Some(s), Msg::DefaultTimer(s))),
    )
    .spacing(8)
    .wrap();
    col = col
        .push(section(tr("MESSAGGI EFFIMERI")))
        .push(column![text(tr("Timer predefinito per le chat nuove")).font(BOLD), timer_chips].spacing(6));
    if pv.default_timer.is_none() {
        col = col.push(
            text(tr("WhatsApp non dice il valore attuale: si vede dopo averlo scelto da qui."))
                .size(style::fs(12.0))
                .color(p.muted),
        );
    }
    col = col.push(section(tr("CONTATTI BLOCCATI")));
    if pv.blocked.is_empty() {
        col = col.push(text(tr("Nessun contatto bloccato")).color(p.muted));
    }
    for b in &pv.blocked {
        col = col.push(
            row![
                text(b.name.as_str()).width(Fill),
                button(text(tr("Sblocca")).size(style::fs(13.0)))
                    .on_press(Msg::Unblock(b.peer_ref, b.peer))
                    .style(style::flat(true)),
            ]
            .spacing(8)
            .align_y(Center),
        );
    }
    col.into()
}

/// Spazio occupato dalla cache, svuotamento e tetto.
fn settings_storage(g: &Gui) -> Element<'_, Msg> {
    let p = style::p();
    let kinds = [
        (CacheKind::Media, tr("Foto, sticker e miniature")),
        (CacheKind::Avatars, tr("Foto profilo")),
        (CacheKind::Temp, tr("File temporanei (audio, video, appunti)")),
    ];
    let mut usage = Column::new().spacing(10);
    let mut total = 0u64;
    for (i, (kind, label)) in kinds.into_iter().enumerate() {
        let (n, bytes) = g.cache_usage[i];
        total += bytes;
        usage = usage.push(
            row![
                column![text(label), text(trf!("{} file · {}", n, model::fmt_size(bytes as f64))).size(style::fs(12.0)).color(p.muted)]
                    .spacing(1)
                    .width(Fill),
                button(text(tr("Svuota")).size(style::fs(13.0)))
                    .on_press_maybe((n > 0).then_some(Msg::AskClear(kind)))
                    .padding([5, 12])
                    .style(style::flat(true)),
            ]
            .align_y(Center),
        );
    }
    let limits = Row::with_children(crate::settings::CACHE_LIMITS.iter().map(|&mb| {
        let label = if mb >= 1024 { format!("{} GB", mb / 1024) } else { format!("{mb} MB") };
        choice(label, g.settings.cache_mb == mb, Msg::CacheLimit(mb))
    }))
    .spacing(8)
    .wrap();
    column![
        section(tr("SPAZIO USATO")),
        container(usage).padding(14).style(style::card(p.sidebar)),
        text(trf!("Totale: {}", model::fmt_size(total as f64))).font(BOLD),
        text(tr("La cronologia non resta sul disco: si salvano solo anteprime e foto profilo."))
            .size(style::fs(12.0))
            .color(p.muted),
        section(tr("TETTO DELLA CACHE")),
        limits,
        row![
            text(tr("A ogni avvio Rondine toglie i file più vecchi oltre il tetto."))
                .size(style::fs(12.0))
                .color(p.muted)
                .width(Fill),
            button(text(tr("Sfoltisci ora")).size(style::fs(13.0))).on_press(Msg::PruneNow).style(style::flat(true)),
        ]
        .spacing(8)
        .align_y(Center),
    ]
    .spacing(14)
    .into()
}

/// Le librerie dei servizi: versione in uso e ultima uscita.
fn settings_libraries(g: &Gui) -> Element<'_, Msg> {
    let p = style::p();
    let note = |s: String| text(s).size(style::fs(12.0)).color(p.muted);
    let rows = g.libs.libs.iter().map(|l| {
        let (state, color) = if l.latest.is_empty() {
            (tr("mai controllata").to_string(), p.muted)
        } else if l.outdated() {
            (trf!("uscita la {} ({})", l.latest, l.date), p.accent)
        } else {
            (tr("aggiornata").to_string(), p.muted)
        };
        row![
            column![text(l.label()).font(BOLD), note(format!("{} {}", l.name, l.current))].spacing(1).width(Fill),
            text(state).size(style::fs(13.0)).color(color),
            button(text(tr("Novità")).size(style::fs(13.0))).on_press(Msg::Link(l.url())).padding([5, 12]).style(style::flat(true)),
        ]
        .spacing(12)
        .align_y(Center)
        .into()
    });
    let mut col = column![
        container(Column::with_children(rows).spacing(12)).padding(14).style(style::card(p.sidebar)),
        button(text(if g.libs_busy { tr("Controllo…") } else { tr("Controlla ora") }).size(style::fs(13.0)))
            .on_press_maybe((!g.libs_busy).then_some(Msg::LibsCheck))
            .padding([7, 14])
            .style(style::flat(true)),
        iced::widget::toggler(g.settings.lib_updates)
            .label(tr("Controlla ogni giorno e avvisami"))
            .text_size(style::fs(style::BODY_PX))
            .on_toggle(Msg::LibsAuto),
    ]
    .spacing(14);
    if g.libs.outdated().next().is_some() {
        col = col.push(note(tr("Per prenderle, dalla cartella di Rondine: misc/librerie.py --pull tutte").to_string()));
    }
    col.into()
}

/// Le sessioni attive: questa in cima, le altre chiudibili una per una.
fn settings_devices(g: &Gui) -> Element<'_, Msg> {
    let p = style::p();
    let Some(list) = &g.app.sessions else {
        return text(tr("carico i dispositivi…")).color(p.muted).into();
    };
    let mut col = Column::new().spacing(10);
    for (i, s) in list.iter().enumerate() {
        if i == 1 {
            col = col.push(section(tr("ALTRE SESSIONI")));
        } else if i == 0 && s.current {
            col = col.push(section(tr("QUESTO DISPOSITIVO")));
        }
        let mut top = row![text(if s.device.is_empty() { tr("Dispositivo") } else { s.device.as_str() }).font(BOLD).width(Fill)]
            .spacing(8)
            .align_y(Center);
        if !s.current {
            top = top.push(
                button(text(tr("Disconnetti")).size(style::fs(12.0)))
                    .on_press(Msg::AskEndSession(Some(s.hash)))
                    .padding([4, 10])
                    .style(style::flat(true)),
            );
        }
        let place = [s.ip.as_str(), s.place.as_str()]
            .into_iter()
            .filter(|x| !x.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
        let when = if s.current {
            tr("online").to_string()
        } else {
            trf!("ultima attività: {}", list_time(g, s.active))
        };
        col = col.push(
            container(
                column![
                    top,
                    text(s.app.as_str()).size(style::fs(13.0)),
                    text(place).size(style::fs(12.0)).color(p.muted),
                    text(when).size(style::fs(12.0)).color(if s.current { p.link } else { p.muted }),
                ]
                .spacing(2),
            )
            .padding(12)
            .width(Fill)
            .style(style::card(p.sidebar)),
        );
    }
    if g.env == Env::WhatsApp {
        // gli altri dispositivi li mostra solo il telefono; da qui si scollega questo PC
        col = col
            .push(text(tr("Gli altri dispositivi collegati si vedono e si scollegano dal telefono.")).size(style::fs(12.0)).color(p.muted))
            .push(
                button(text(tr("Scollega questo PC")))
                    .on_press(Msg::AskEndSession(Some(0)))
                    .padding([8, 16])
                    .style(style::danger),
            );
    } else if list.iter().filter(|s| !s.current).count() > 0 {
        col = col.push(
            button(text(tr("Chiudi tutte le altre sessioni")))
                .on_press(Msg::AskEndSession(None))
                .padding([8, 16])
                .style(style::danger),
        );
    }
    col.into()
}

/// Servizio di traduzione: DeepL o compatibile OpenAI, chiavi, lingua, prova.
fn settings_translation<'a>(g: &'a Gui) -> Element<'a, Msg> {
    use rondine::translate::{Provider, PRESETS, TARGETS};
    let p = style::p();
    let c = &g.app.translate;
    let mut col = column![
        section(tr("SERVIZIO")),
        row![
            choice("DeepL".into(), c.provider == Provider::DeepL, Msg::TrProvider(Provider::DeepL)),
            choice(tr("Compatibile OpenAI (Groq…)").into(), c.provider == Provider::OpenAi, Msg::TrProvider(Provider::OpenAi)),
        ]
        .spacing(8),
    ]
    .spacing(14);
    let field = |label: &'static str, ph: &'static str, value: &'a str, secret: bool, on: fn(String) -> Msg| -> Element<'a, Msg> {
        column![
            text(label).size(style::fs(12.0)).color(p.muted),
            text_input(ph, value).size(style::fs(style::BODY_PX)).secure(secret).on_input(on).style(style::input).padding(9),
        ]
        .spacing(4)
        .into()
    };
    match c.provider {
        Provider::DeepL => {
            col = col
                .push(field(tr("Chiave API DeepL"), "xxxxxxxx-xxxx-…:fx", &c.deepl_key, true, Msg::TrDeeplKey))
                .push(
                    text(tr("La chiave si crea gratis su deepl.com (piano «DeepL API Free»); quelle gratuite finiscono con «:fx»."))
                        .size(style::fs(12.0))
                        .color(p.muted),
                );
        }
        Provider::OpenAi => {
            let presets = Row::with_children(PRESETS.iter().enumerate().map(|(i, (name, url, _))| {
                choice(name.to_string(), c.oa_url == *url, Msg::TrPreset(i))
            }))
            .spacing(8);
            col = col
                .push(presets)
                .push(field(tr("Indirizzo"), "https://api.groq.com/openai/v1", &c.oa_url, false, Msg::TrUrl))
                .push(field(tr("Chiave API"), "gsk_…", &c.oa_key, true, Msg::TrKey))
                .push(field(tr("Modello"), "llama-3.3-70b-versatile", &c.oa_model, false, Msg::TrModel))
                .push(
                    text(tr("La chiave di Groq si crea su console.groq.com; con Ollama in locale non serve."))
                        .size(style::fs(12.0))
                        .color(p.muted),
                );
        }
    }
    let ui_lang = rondine::i18n::lang();
    let targets = Row::with_children(
        std::iter::once(choice(
            trf!("Come l'interfaccia ({})", ui_lang.name()),
            c.target.is_none(),
            Msg::TrTarget(None),
        ))
        .chain(TARGETS.iter().map(|(code, name)| {
            choice(name.to_string(), c.target.as_deref() == Some(*code), Msg::TrTarget(Some(code.to_string())))
        })),
    )
    .spacing(8)
    .wrap();
    let mut test = row![
        button(text(tr("Prova")))
            .on_press_maybe(c.ready().then_some(Msg::TrTest))
            .padding([8, 16])
            .style(style::primary),
    ]
    .spacing(12)
    .align_y(Center);
    match &g.app.tr_test {
        Some(Ok(t)) => test = test.push(
            row![icon(Icon::Check, p.link, 15.0), text(t.as_str()).color(p.link).width(Fill)]
                .spacing(6)
                .align_y(Center),
        ),
        Some(Err(e)) => test = test.push(
            row![icon(Icon::Close, p.danger, 15.0), text(e.as_str()).color(p.danger).width(Fill)]
                .spacing(6)
                .align_y(Center),
        ),
        None if !c.ready() => test = test.push(text(tr("inserisci prima la chiave")).size(style::fs(12.0)).color(p.muted)),
        None => {}
    }
    col.push(section(tr("TRADURRE IN")))
        .push(targets)
        .push(test)
        .push(section(tr("PRIVACY")))
        .push(
            text(tr("I messaggi da tradurre vengono inviati al servizio scelto, solo quando premi «Traduci» o nelle chat a traduzione automatica (si attiva dalla scheda della chat). La chiave resta in ~/.config/rondine/translate.conf, leggibile solo da te."))
                .size(style::fs(12.0))
                .color(p.muted),
        )
        .into()
}

fn settings_links(g: &Gui) -> Element<'_, Msg> {
    let p = style::p();
    let handler_is_us = g.tg_handler == "rondine-gui.desktop";
    let handler_label = if g.tg_handler.is_empty() {
        tr("nessuna app").to_string()
    } else {
        g.tg_handler.trim_end_matches(".desktop").to_string()
    };
    let mut handler_row = row![text(trf!("Oggi li apre: {}", handler_label)).color(p.muted).width(Fill)]
        .spacing(8)
        .align_y(Center);
    if !handler_is_us {
        handler_row = handler_row.push(
            button(text(tr("Usa Rondine")).size(style::fs(13.0)))
                .on_press(Msg::TgHandler)
                .style(style::primary),
        );
    }
    column![
        iced::widget::toggler(g.settings.links_in_app)
            .label(tr("Apri i link t.me e tg:// dentro Rondine")).text_size(style::fs(style::BODY_PX))
            .on_toggle(Msg::LinksInApp),
        text(tr("Link tg:// da browser e altre app")).color(p.text),
        handler_row,
    ]
    .spacing(14)
    .into()
}

// ------------------------------------------------- messaggi importanti

/// La lista dei messaggi con la stella, dal più recente; click: apre la
/// chat su quel messaggio.
fn starred_view(g: &Gui) -> Element<'_, Msg> {
    let p = style::p();
    let mut list: Vec<&rondine::starred::Star> = g.app.starred.iter().collect();
    list.sort_by_key(|s| std::cmp::Reverse(s.date));
    let head = row![
        icon(Icon::StarFilled, p.names[3], 20.0),
        text(tr("Messaggi importanti")).size(style::fs(20.0)).font(BOLD).width(Fill),
        icon_btn(Icon::Close, p.muted, 17.0, false, Msg::ShowStarred(false)),
    ]
    .spacing(10)
    .align_y(Center);
    let body: Element<'_, Msg> = if list.is_empty() {
        text(tr("Nessun messaggio importante: aprine uno e premi «Importante» nelle sue azioni."))
            .color(p.muted)
            .into()
    } else {
        let items = list.into_iter().map(|s| {
            let when = local(g, s.date).map(|z| z.strftime("%d/%m/%y %H:%M").to_string()).unwrap_or_default();
            let card = column![
                row![
                    text(if s.from.is_empty() || s.from == s.chat_name { s.chat_name.clone() } else { format!("{} · {}", s.chat_name, s.from) }).size(style::fs(12.0)).font(BOLD).color(style::name_color(&s.chat_name)).width(Fill),
                    text(when).size(style::fs(11.0)).color(p.muted),
                ]
                .spacing(8),
                text(ellipsize(&s.text, 300)).wrapping(text::Wrapping::WordOrGlyph),
            ]
            .spacing(4)
            .width(Fill);
            row![
                button(container(card).padding([8, 12]).style(style::bubble(false, false, true, true)))
                    .on_press(Msg::OpenStarred(s.chat, s.id))
                    .padding(0)
                    .width(Fill)
                    .style(|_: &iced::Theme, _| button::Style::default()),
                icon_btn(Icon::Close, p.muted, 14.0, false, Msg::Unstar(s.chat, s.id)),
            ]
            .spacing(6)
            .align_y(Center)
            .into()
        });
        scrollable(Column::with_children(items).spacing(8).padding(iced::Padding::ZERO.right(12))).height(Fill).into()
    };
    container(column![head, body].spacing(16).max_width(720))
        .padding(24)
        .center_x(Fill)
        .height(Fill)
        .style(style::panel(p.bg))
        .into()
}

// ------------------------------------------------------ scheda della chat

/// La scheda della chat aperta: foto, nome, bio/descrizione, contatti,
/// blocco ed eliminazione, poi media, file, link e audio condivisi.
/// `side`: accanto alla cronologia (larghezza fissa) o al suo posto.
fn info_panel(g: &Gui, side: bool) -> Element<'_, Msg> {
    let app = &g.app;
    let p = style::p();
    let Some(chat) = app.current_chat() else {
        return space().into();
    };
    let info = app.peer_info.get(&chat.peer_id);
    let user = !chat.is_group;
    let title = if user {
        tr("Info utente")
    } else if chat.broadcast {
        tr("Info canale")
    } else {
        tr("Info gruppo")
    };
    let top = row![
        text(title).size(style::fs(16.0)).font(BOLD).width(Fill),
        icon_btn(Icon::Close, p.muted, 17.0, false, Msg::ToggleInfo),
    ]
    .align_y(Center);
    let face = column![
        avatar(app, chat, 72.0),
        text(chat.name.as_str()).size(style::fs(16.0)).font(BOLD).align_x(Center),
        subtitle(g, chat),
    ]
    .spacing(6)
    .align_x(Center)
    .width(Fill);

    let mut details = Column::new().spacing(12);
    match info {
        None => {
            details = details.push(text(tr("carico le informazioni…")).size(style::fs(12.0)).color(p.muted));
        }
        Some(i) => {
            if let Some(phone) = &i.phone {
                details = details.push(info_field(text(phone.as_str()).into(), tr("telefono")));
            }
            if let Some(u) = &i.username {
                let url = format!("https://t.me/{u}");
                details = details.push(info_field(
                    button(text(format!("@{u}")).color(p.link))
                        .on_press(Msg::Link(url))
                        .padding(0)
                        .style(|_: &iced::Theme, _| button::Style::default())
                        .into(),
                    tr("username"),
                ));
            }
            if !i.about.is_empty() {
                let label = if user { tr("bio") } else { tr("descrizione") };
                details = details.push(info_field(linked(&i.about), label));
            }
            if i.blocked {
                details = details.push(
                    row![
                        icon(Icon::Ban, p.danger, 14.0),
                        text(tr("Hai bloccato questo utente")).size(style::fs(13.0)).color(p.danger),
                    ]
                    .spacing(6)
                    .align_y(Center),
                );
            }
        }
    }

    // azioni: blocco (solo utenti veri, non i Messaggi salvati) ed eliminazione
    let act = |ic: Icon, label: &'static str, color: iced::Color, m: Msg| {
        button(
            row![icon(ic, color, 15.0), text(label).size(style::fs(14.0)).color(color)]
                .spacing(10)
                .align_y(Center),
        )
        .on_press(m)
        .width(Fill)
        .padding([8, 12])
        .style(style::flat(false))
    };
    let mut acts = Column::new().spacing(2);
    if let Some(i) = info.filter(|i| user && !i.me) {
        let (ic, label, m) = if i.blocked {
            (Icon::CheckCircle, tr("Sblocca utente"), Msg::AskBlock(false))
        } else {
            (Icon::Ban, tr("Blocca utente"), Msg::AskBlock(true))
        };
        acts = acts.push(act(ic, label, p.text, m));
    }
    let (del_icon, del_label) = if user {
        (Icon::Trash, tr("Elimina chat"))
    } else if chat.broadcast {
        (Icon::LogOut, tr("Abbandona canale"))
    } else {
        (Icon::LogOut, tr("Esci dal gruppo"))
    };
    acts = acts.push(act(del_icon, del_label, p.danger, Msg::AskDeleteChat));
    let auto_tr = row![
        icon(Icon::Globe, p.muted, 16.0),
        iced::widget::toggler(app.translate.is_auto(chat.peer_id))
            .label(tr("Traduci da solo i messaggi di questa chat"))
            .text_size(style::fs(14.0))
            .on_toggle(Msg::AutoTranslate)
            .width(Fill),
    ]
    .spacing(10)
    .align_y(Center);
    let mute = row![
        icon(if chat.muted { Icon::BellOff } else { Icon::Bell }, p.muted, 16.0),
        iced::widget::toggler(!chat.muted)
            .label(tr("Notifiche"))
            .text_size(style::fs(14.0))
            .on_toggle(|on| Msg::ChatDo(chat.peer_id, model::ChatAction::Mute(!on)))
            .width(Fill),
    ]
    .spacing(10)
    .align_y(Center);
    // messaggi effimeri: come i «messaggi temporanei» di WhatsApp
    let ttl_now = info.map_or(0, |i| i.ttl);
    let ttl_choice = |label: &'static str, secs: i32| -> Element<'_, Msg> {
        button(text(label).size(style::fs(12.0)))
            .on_press(Msg::ChatDo(chat.peer_id, model::ChatAction::Ttl(secs)))
            .padding([4, 10])
            .style(style::chip(ttl_now == secs))
            .into()
    };
    let ephemeral = column![
        row![
            icon(Icon::Clock, p.muted, 15.0),
            text(tr("Messaggi effimeri")).size(style::fs(14.0)),
        ]
        .spacing(8)
        .align_y(Center),
        row![
            ttl_choice(tr("Spenti"), 0),
            ttl_choice(tr("24 ore"), 86_400),
            ttl_choice(tr("7 giorni"), 604_800),
            ttl_choice(tr("90 giorni"), 7_776_000),
        ]
        .spacing(6)
        .wrap(),
        text(tr("I nuovi messaggi spariscono per tutti dopo il tempo scelto.")).size(style::fs(11.0)).color(p.muted),
    ]
    .spacing(6);

    let tabs = Row::with_children(model::SharedTab::ALL.iter().map(|&t| {
        button(text(t.label()).size(style::fs(13.0)))
            .on_press(Msg::InfoTab(t))
            .padding([5, 10])
            .style(if g.info_tab == t { style::soft(Some(style::tinted()), p.accent, 14) } else { style::soft(None, p.muted, 14) })
            .into()
    }))
    .spacing(4)
    .wrap();
    let shared: Element<'_, Msg> = match app.shared.get(&(chat.peer_id, g.info_tab)) {
        None => text(tr("carico…")).size(style::fs(12.0)).color(p.muted).into(),
        Some(items) if items.is_empty() => {
            let what = match g.info_tab {
                model::SharedTab::Media => tr("Nessuna foto o video"),
                model::SharedTab::Files => tr("Nessun file"),
                model::SharedTab::Links => tr("Nessun link"),
                model::SharedTab::Audio => tr("Nessun brano"),
                model::SharedTab::Voice => tr("Nessun messaggio vocale"),
                model::SharedTab::Pinned => "",
            };
            text(what).size(style::fs(12.0)).color(p.muted).into()
        }
        Some(items) => match g.info_tab {
            model::SharedTab::Media => shared_grid(app, items),
            model::SharedTab::Links => shared_links(g, items),
            _ => Column::with_children(items.iter().map(|it| shared_row(g, &it.row)))
                .spacing(4)
                .into(),
        },
    };

    let sep = || container(space()).width(Fill).height(1).style(style::fill(style::line()));
    let tile = |ic: Icon, label: &'static str, on: bool, m: Msg| -> Element<'_, Msg> {
        let fg = if on { p.accent } else { p.text };
        button(
            container(column![icon(ic, fg, 18.0), text(label).size(style::fs(11.0)).color(fg)].spacing(4).align_x(Center))
                .center_x(Fill)
                .center_y(56),
        )
        .on_press(m)
        .padding(0)
        .width(Fill)
        .style(style::soft(Some(style::field()), fg, 12))
        .into()
    };
    let (bell, bell_label) = if chat.muted { (Icon::BellOff, tr("Riattiva")) } else { (Icon::Bell, tr("Silenzia")) };
    let auto_on = app.translate.is_auto(chat.peer_id);
    let quick = row![
        tile(bell, bell_label, chat.muted, Msg::ChatDo(chat.peer_id, model::ChatAction::Mute(!chat.muted))),
        tile(Icon::Globe, tr("Traduci"), auto_on, Msg::AutoTranslate(!auto_on)),
        tile(Icon::More, tr("Altro"), g.info_more, Msg::InfoMore),
    ]
    .spacing(8);
    let mut body = column![top, face, quick, details].spacing(16).padding(16);
    if g.info_more {
        body = body.push(sep()).push(mute).push(auto_tr).push(ephemeral).push(acts);
    }
    if let Some(m) = app.members.get(&chat.peer_id).filter(|m| !m.list.is_empty()) {
        body = body.push(sep()).push(members(g, m));
    }
    body = body.push(sep()).push(tabs).push(shared);
    container(vscroll(body).height(Fill))
        .width(if side { Length::Fixed(INFO_W) } else { Length::Fill })
        .height(Fill)
        .style(style::panel(p.sidebar))
        .into()
}

/// i commenti di un post di canale, come il thread di Telegram Desktop
fn comments_panel(g: &Gui, side: bool) -> Element<'_, Msg> {
    let p = style::p();
    let Some((_, _, res)) = &g.app.comments else {
        return space().into();
    };
    let top = row![
        text(tr("Commenti")).size(style::fs(16.0)).font(BOLD).width(Fill),
        icon_btn(Icon::Close, p.muted, 17.0, false, Msg::CloseComments),
    ]
    .align_y(Center);
    let list: Element<'_, Msg> = match res {
        None => text(tr("carico i commenti…")).size(style::fs(12.0)).color(p.muted).into(),
        Some(Err(e)) => text(e.as_str()).size(style::fs(12.0)).color(p.danger).into(),
        Some(Ok(c)) if c.rows.is_empty() => text(tr("Ancora nessun commento")).size(style::fs(12.0)).color(p.muted).into(),
        Some(Ok(c)) => Column::with_children(c.rows.iter().map(|r| {
            let who = if r.outgoing { tr("Tu") } else { r.from.as_str() };
            let time = local(g, r.date).map(|z| z.strftime("%H:%M").to_string()).unwrap_or_default();
            container(
                column![
                    row![text(who).size(style::fs(13.0)).font(BOLD).color(p.link).width(Fill), text(time).size(style::fs(11.0)).color(p.muted)],
                    body(g, r),
                ]
                .spacing(2),
            )
            .width(Fill)
            .padding([6, 10])
            .style(style::bubble(r.outgoing, false, true, true))
            .into()
        }))
        .spacing(6)
        .into(),
    };
    let ready = matches!(res, Some(Ok(_)));
    let can_send = ready && !g.comment_draft.trim().is_empty();
    let mut input = iced::widget::text_input(tr("Scrivi un commento…"), &g.comment_draft)
        .size(style::fs(14.0))
        .style(style::input)
        .padding(8);
    let send_fg = if can_send { style::on_color(p.accent) } else { p.muted };
    let mut send = button(container(icon(Icon::Send, send_fg, 15.5)).center(34))
        .padding(0)
        .style(style::send_button(can_send));
    if ready {
        input = input.on_input(Msg::CommentDraft).on_submit(Msg::SendComment);
        send = send.on_press(Msg::SendComment);
    }
    let body = column![
        top,
        scrollable(container(list).padding(iced::Padding::ZERO.right(10.0))).anchor_bottom().height(Fill),
        row![input, send].spacing(6).align_y(Center),
    ]
    .spacing(12)
    .padding(14);
    container(body)
        .width(if side { Length::Fixed(INFO_W) } else { Length::Fill })
        .height(Fill)
        .style(style::panel(p.sidebar))
        .into()
}

/// un dato della scheda con la sua etichetta sotto, come Telegram
fn info_field<'a>(value: Element<'a, Msg>, label: &'static str) -> Element<'a, Msg> {
    column![value, text(label).size(style::fs(11.0)).color(style::p().muted)]
        .spacing(2)
        .into()
}

/// data breve sotto file e link condivisi
fn short_date(g: &Gui, secs: i64) -> String {
    local(g, secs)
        .map(|z| z.strftime("%d/%m/%y").to_string())
        .unwrap_or_default()
}

/// foto e video in una griglia di miniature quadrate (click: visore o player)
fn shared_grid<'a>(app: &'a App, items: &'a [model::SharedItem]) -> Element<'a, Msg> {
    let p = style::p();
    let mut rows = Column::new().spacing(6);
    for chunk in items.chunks(3) {
        let mut line = Row::new().spacing(6);
        for it in chunk {
            let r = &it.row;
            let (media, video) = match &r.kind {
                RowKind::Photo { media, .. } => (media, false),
                RowKind::Video { media, .. } => (media, true),
                _ => continue,
            };
            // decodificate piccole (la casella è di 78 px): l'originale intero
            // per ognuna riempie cache e scheda video e fa scattare tutto
            let side = (SHARED_PX * 3.0) as u32;
            let thumb: Element<'a, Msg> = match app.previews.get(media.key()).and_then(|p| crate::imgcache::ready(p, side)) {
                Some(h) => image(h)
                    .width(SHARED_PX)
                    .height(SHARED_PX)
                    .content_fit(iced::ContentFit::Cover)
                    .border_radius(10)
                    .into(),
                None => container(icon(if video { Icon::Video } else { Icon::Image }, p.muted, 24.0))
                    .center(SHARED_PX)
                    .style(style::pill(p.bubble_in))
                    .into(),
            };
            let cell: Element<'a, Msg> = if video {
                let play = container(icon(Icon::Play, iced::Color::WHITE, 14.0))
                    .center(32)
                    .style(style::avatar(iced::Color::from_rgba(0.0, 0.0, 0.0, 0.55)));
                iced::widget::stack![thumb, container(play).center(SHARED_PX)].into()
            } else {
                thumb
            };
            // poche risorse: la miniatura si scarica al primo click
            let missing = !app.previews.contains_key(media.key());
            let msg = match (video, missing) {
                (true, _) => Msg::Play(r.id),
                (false, true) => Msg::LoadPreview(r.id),
                (false, false) => Msg::View(r.id),
            };
            line = line.push(
                mouse_area(cell)
                    .on_press(msg)
                    .interaction(iced::mouse::Interaction::Pointer),
            );
        }
        rows = rows.push(line);
    }
    rows.into()
}

/// file, brani e vocali: icona, nome, dettagli e il pulsante giusto
fn shared_row<'a>(g: &'a Gui, r: &'a HistoryRow) -> Element<'a, Msg> {
    let p = style::p();
    let when = short_date(g, r.date);
    let (ic, name, extra, action): (Icon, String, String, Option<(Option<&str>, Msg)>) = match &r.kind {
        RowKind::Doc { name, size, .. } => (
            Icon::File,
            name.clone(),
            size.map(|s| model::fmt_size(s as f64)).unwrap_or_default(),
            Some((Some(tr("Salva")), Msg::Save(r.id))),
        ),
        RowKind::Audio { voice: true, seconds, .. } => (
            Icon::Mic,
            author(&g.app, r).to_string(),
            model::fmt_secs(*seconds),
            Some((None, Msg::Play(r.id))),
        ),
        RowKind::Audio { name, seconds, .. } => {
            (Icon::Music, name.clone(), model::fmt_secs(*seconds), Some((None, Msg::Play(r.id))))
        }
        RowKind::Video { round, seconds, .. } => (
            Icon::Video,
            if *round { author(&g.app, r).to_string() } else { tr("Video").into() },
            model::fmt_secs(*seconds),
            Some((None, Msg::Play(r.id))),
        ),
        RowKind::Photo { .. } => (Icon::Image, tr("Foto").into(), String::new(), Some((Some(tr("Apri")), Msg::View(r.id)))),
        other => (Icon::Comment, other.summary(), String::new(), None),
    };
    let sub = [extra, when].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
    let badge = container(icon(ic, p.accent, 17.0))
        .center(34)
        .style(style::icon_badge(p.accent, false));
    let mut line = row![
        badge,
        column![
            text(ellipsize(&name, scaled_chars(34))).size(style::fs(13.5)).wrapping(text::Wrapping::None),
            text(sub).size(style::fs(11.0)).color(p.muted),
        ]
        .spacing(2)
        .width(Fill),
    ]
    .spacing(10)
    .align_y(Center);
    if let Some((label, m)) = action {
        let btn: Element<'a, Msg> = match label {
            Some(l) => button(text(l).size(style::fs(12.0)).color(style::on_color(p.accent)))
                .on_press(m)
                .padding([4, 10])
                .style(style::primary)
                .into(),
            None => button(container(icon(Icon::Play, style::on_color(p.accent), 13.0)).center(28))
                .on_press(m)
                .padding(0)
                .style(style::send_round)
                .into(),
        };
        line = line.push(btn);
    }
    container(line).padding([4, 0]).into()
}

/// i link condivisi: l'indirizzo cliccabile e il messaggio che lo contiene
fn shared_links<'a>(g: &'a Gui, items: &'a [model::SharedItem]) -> Element<'a, Msg> {
    let p = style::p();
    let mut col = Column::new().spacing(10);
    for it in items {
        let mut entry = Column::new().spacing(2);
        for url in &it.links {
            entry = entry.push(
                button(text(ellipsize(url, scaled_chars(46))).size(style::fs(13.0)).color(p.link).wrapping(text::Wrapping::None))
                    .on_press(Msg::Link(url.clone()))
                    .padding(0)
                    .style(|_: &iced::Theme, _| button::Style::default()),
            );
        }
        let summary = it.row.kind.summary();
        let mut sub = short_date(g, it.row.date);
        if !summary.is_empty() && !it.links.iter().any(|u| summary.trim() == u.as_str()) {
            sub = format!("{sub} · {}", ellipsize(&summary, 60));
        }
        entry = entry.push(text(sub).size(style::fs(11.0)).color(p.muted));
        col = col.push(entry);
    }
    col.into()
}

/// Il popup di conferma per blocco ed eliminazione: velo scuro sopra
/// tutto, Esc o «Annulla» chiudono senza fare niente.
fn confirm_dialog(g: &Gui, what: Confirm) -> Element<'_, Msg> {
    let p = style::p();
    let chat = g.app.current_chat();
    if chat.is_none() && matches!(what, Confirm::Block(_) | Confirm::DeleteChat) {
        return space().into();
    }
    let name = chat.map_or("", |c| c.name.as_str());
    let user = chat.is_some_and(|c| !c.is_group);
    let broadcast = chat.is_some_and(|c| c.broadcast);
    let me = chat.and_then(|c| g.app.peer_info.get(&c.peer_id)).is_some_and(|i| i.me);
    let (title, body, yes, harmful) = match what {
        Confirm::EndSession(_) if g.env == Env::WhatsApp => (
            tr("Scollegare WhatsApp da questo PC?").to_string(),
            tr("Le chat salvate qui vengono cancellate; per usarlo di nuovo servirà un nuovo QR."),
            tr("Scollega"),
            true,
        ),
        Confirm::EndSession(Some(_)) => (
            tr("Chiudere questa sessione?").to_string(),
            tr("Il dispositivo viene disconnesso e per usarlo dovrà accedere di nuovo."),
            tr("Chiudi"),
            true,
        ),
        Confirm::EndSession(None) => (
            tr("Chiudere tutte le altre sessioni?").to_string(),
            tr("Tutti i dispositivi tranne questo vengono disconnessi."),
            tr("Chiudi tutte"),
            true,
        ),
        Confirm::ClearCache(CacheKind::Media) => (
            tr("Svuotare la cache dei media?").to_string(),
            tr("Foto, sticker e miniature salvati sul disco vengono cancellati; si riscaricano quando servono."),
            tr("Svuota"),
            true,
        ),
        Confirm::ClearCache(CacheKind::Avatars) => (
            tr("Svuotare le foto profilo?").to_string(),
            tr("Le foto profilo salvate vengono cancellate; si riscaricano quando servono."),
            tr("Svuota"),
            true,
        ),
        Confirm::ClearCache(CacheKind::Temp) => (
            tr("Cancellare i file temporanei?").to_string(),
            tr("Audio e video già riprodotti e immagini incollate dagli appunti."),
            tr("Cancella"),
            true,
        ),
        Confirm::Block(true) => (
            trf!("Bloccare {}?", name),
            tr("Non potrà più scriverti, chiamarti né vedere il tuo ultimo accesso. Puoi sbloccarlo quando vuoi."),
            tr("Blocca"),
            true,
        ),
        Confirm::Block(false) => (
            trf!("Sbloccare {}?", name),
            tr("Potrà di nuovo scriverti e chiamarti."),
            tr("Sblocca"),
            false,
        ),
        Confirm::DeleteChat if user => (
            trf!("Eliminare la chat con {}?", name),
            tr("La cronologia sparisce da tutti i tuoi dispositivi. Non si può annullare."),
            tr("Elimina"),
            true,
        ),
        Confirm::DeleteChat if broadcast => (
            trf!("Abbandonare «{}»?", name),
            tr("Il canale sparisce dalla lista e non riceverai più i suoi messaggi."),
            tr("Abbandona"),
            true,
        ),
        Confirm::DeleteChat => (
            trf!("Uscire da «{}»?", name),
            tr("Esci dal gruppo e la chat sparisce dalla lista. Per rientrare servirà un nuovo invito."),
            tr("Esci"),
            true,
        ),
    };
    let mut card = column![
        text(title).size(style::fs(18.0)).font(BOLD),
        text(body).color(p.muted),
    ]
    .spacing(12);
    if what == Confirm::DeleteChat && user && !me {
        card = card.push(
            iced::widget::checkbox(g.revoke)
                .label(trf!("Elimina anche per {}", name)).text_size(style::fs(style::BODY_PX))
                .on_toggle(Msg::Revoke),
        );
    }
    let confirm = button(text(yes)).on_press(Msg::ConfirmYes).padding([8, 16]);
    let confirm = if harmful { confirm.style(style::danger) } else { confirm.style(style::primary) };
    card = card.push(
        row![
            space().width(Fill),
            button(text(tr("Annulla"))).on_press(Msg::Cancel).padding([8, 16]).style(style::flat(false)),
            confirm,
        ]
        .spacing(8)
        .align_y(Center),
    );
    let card = container(card).padding(22).max_width(440).style(style::card(p.sidebar));
    // il velo prende tutti i click: sotto non si preme niente per sbaglio
    iced::widget::opaque(
        mouse_area(
            container(iced::widget::opaque(card))
                .center(Fill)
                .padding(16)
                .style(style::fill(iced::Color::from_rgba(0.0, 0.0, 0.0, 0.55))),
        )
        .on_press(Msg::Cancel),
    )
}

/// i puntini di «sta scrivendo» che si riempiono (uno ogni 400 ms)
fn dots(g: &Gui) -> &'static str {
    let step = g.now.duration_since(g.epoch).as_millis() / 400;
    ["", ".", "..", "..."][(step % 4) as usize]
}

fn forward_picker(g: &Gui) -> Element<'_, Msg> {
    let p = style::p();
    let app = &g.app;
    let needle = g.fwd_filter.to_lowercase();
    let items = app
        .contacts
        .iter()
        .filter(|d| !d.broadcast || app.open.is_some_and(|o| model::same_peer(o, d.peer_id)))
        .filter(|d| needle.is_empty() || d.name.to_lowercase().contains(&needle))
        .map(|d| {
            button(
                row![avatar(app, d, 36.0), text(d.name.as_str()).width(Fill)]
                    .spacing(12)
                    .align_y(Center),
            )
            .on_press(Msg::ForwardTo(d.peer_id))
            .padding([6, 10])
            .width(Fill)
            .style(style::flat(false))
            .into()
        });
    container(
        column![
            row![
                text(tr("Inoltra a…")).size(style::fs(20.0)).font(BOLD).width(Fill),
                icon_btn(Icon::Close, p.muted, 17.0, false, Msg::Cancel),
            ]
            .align_y(Center),
            text_input(tr("Cerca chat…"), &g.fwd_filter).size(style::fs(style::BODY_PX))
                .style(style::input)
                .id(FWD_SEARCH)
                .on_input(Msg::FwdFilter)
                .padding(9),
            scrollable(Column::with_children(items).spacing(2)).height(Fill),
        ]
        .spacing(12)
        .max_width(520),
    )
    .padding(24)
    .center_x(Fill)
    .height(Fill)
    .style(style::panel(p.bg))
    .into()
}

#[cfg(test)]
mod media_tests {
    use super::media_box;

    #[test]
    fn il_riquadro_segue_le_proporzioni() {
        let b = |w, h| {
            let s = media_box((w, h), 320.0);
            (s.width, s.height)
        };
        assert_eq!(b(1920, 1080), (320.0, 180.0));
        assert_eq!(b(1080, 1920), (225.0, 400.0));
        assert_eq!(b(1000, 1000), (320.0, 320.0));
        // piccola: al più il doppio; strettissima e bassissima: si tagliano
        assert_eq!(b(100, 100), (200.0, 200.0));
        assert_eq!(b(300, 3000), (130.0, 400.0));
        assert_eq!(b(4000, 200), (320.0, 90.0));
    }
}
