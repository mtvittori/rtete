//! Le viste iced: lista chat a sinistra, cronologia a bolle a destra,
//! barra di scrittura e pannello sticker.

use std::collections::VecDeque;

use rondine::model::MediaRef;
use iced::font::Weight;
use iced::widget::text::{self, Span};
use iced::widget::{
    button, column, container, image, mouse_area, row, scrollable, space, span,
    text_input, Column, Row,
};
use iced::{Alignment, Center, Element, Fill, Font, Length};

use rondine::app::{App, TrState};
use rondine::model::{self, HistoryRow, RowKind};
use rondine::{tr, trf};

use crate::net::Env;
use crate::seltext::SelText;
use crate::settings::EnvMark;
use crate::style;
use crate::settings::{ThemeChoice, UiStyle};
use crate::{CacheKind, ChatFilter, Confirm, Gui, Msg, Phase, SettingsPage, COMPOSE, FWD_SEARCH, HISTORY};

const BOLD: Font = Font {
    weight: Weight::Bold,
    ..Font::DEFAULT
};
const BUBBLE_W: f32 = 520.0;
const STICKER_PX: f32 = 170.0;
pub const GRID_COLS: usize = 6;
/// l'altezza di una riga di sticker: 76 della cella + 2 + 2 del bottone
const STICKER_CELL: f32 = 80.0;
/// caratteri della citazione sopra una risposta
const QUOTE_CHARS: usize = 44;
const SIDEBAR_W: f32 = 310.0;
const COMPACT_W: f32 = 76.0;
/// sotto questa larghezza la lista chat mostra solo gli avatar
const COMPACT_BELOW: f32 = 760.0;
/// larghezza della scheda della chat accanto alla cronologia
const INFO_W: f32 = 360.0;
/// sotto questa larghezza la scheda prende il posto della cronologia
const INFO_SIDE_BELOW: f32 = 1050.0;
/// lato delle miniature nella griglia dei media condivisi
const SHARED_PX: f32 = 104.0;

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

pub fn view(g: &Gui) -> Element<'_, Msg> {
    style::set_out_tint(out_tint(g));
    let content: Element<'_, Msg> = match &g.phase {
        Phase::Connecting(step, s) => loading(g, *step, s),
        Phase::Failed(e) => failed(g, e),
        Phase::Linking => wa_linking(g),
        Phase::Login(l) => tg_login(g, l),
        Phase::Pairing { qr, code } => wa_pairing(qr.as_ref(), code.as_deref()),
        Phase::Ready => iced::widget::responsive(move |size| {
            let info = g.show_info && g.app.current_chat().is_some();
            let comments = g.app.comments.as_ref().is_some_and(|c| Some(c.0) == g.app.open);
            let right = if g.forwarding.is_some() {
                forward_picker(g)
            } else if g.show_settings {
                settings(g)
            } else if g.show_starred {
                starred_view(g)
            } else if comments && size.width < INFO_SIDE_BELOW {
                comments_panel(g, false)
            } else if comments {
                row![chat(g), comments_panel(g, true)].into()
            } else if info && size.width < INFO_SIDE_BELOW {
                info_panel(g, false)
            } else if info {
                row![chat(g), info_panel(g, true)].into()
            } else {
                chat(g)
            };
            let mut pane = Column::new();
            if let Some((_, title, members)) = &g.app.invite {
                pane = pane.push(invite(title, *members));
            }
            // finestra stretta: la lista diventa una colonna di avatar
            let compact = size.width < COMPACT_BELOW;
            let mut main = row![sidebar(g, compact)];
            // piatto: i pannelli si dividono con un filo, non col colore
            if style::flat_mode() {
                main = main.push(hairline());
            }
            let main: Element<'_, Msg> = main
                .push(container(pane.push(right)).width(Fill).height(Fill))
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
    };
    // con WhatsApp: a sinistra la barra per passare da un ambiente all'altro
    let content: Element<'_, Msg> = if g.parked.is_some() && g.settings.env_rail && !g.settings.mixed() {
        if style::flat_mode() {
            row![env_rail(g), hairline(), content].into()
        } else {
            row![env_rail(g), content].into()
        }
    } else {
        content
    };
    with_backdrop(g, content)
}

/// Lo sfondo scelto, sotto tutto il resto: l'immagine (già ridotta e sfocata da
/// `backdrop`), il velo che la scurisce perch\u00e9 il testo resti leggibile e la UI.
fn with_backdrop<'a>(g: &Gui, content: Element<'a, Msg>) -> Element<'a, Msg> {
    let Some(path) = &g.settings.sfondo else {
        return content;
    };
    let Some(handle) = crate::backdrop::handle(path) else {
        return content;
    };
    let p = style::p();
    let veil = iced::Color {
        a: g.settings.sfondo_scuro,
        ..p.bg
    };
    iced::widget::Stack::new()
        .push(image(handle).width(Fill).height(Fill).content_fit(iced::ContentFit::Cover))
        .push(container(space()).width(Fill).height(Fill).style(style::fill(veil)))
        .push(content)
        .into()
}

/// i colori dei due servizi, per la barra e le schermate d'avvio
const TELEGRAM_BLUE: iced::Color = iced::color!(0x2aabee);
const WHATSAPP_GREEN: iced::Color = iced::color!(0x25d366);

fn brand(env: Env) -> (iced::Color, &'static str) {
    match env {
        Env::Telegram => (TELEGRAM_BLUE, "Telegram"),
        Env::WhatsApp => (WHATSAPP_GREEN, "WhatsApp"),
    }
}

/// Il logo vero del servizio (Simple Icons, CC0): `color` è quello a
/// tutto tondo, altrimenti il segno bianco da mettere sul suo colore.
fn service_logo<'a>(env: Env, size: f32, color: bool) -> Element<'a, Msg> {
    use iced::widget::svg;
    static HANDLES: std::sync::OnceLock<[svg::Handle; 4]> = std::sync::OnceLock::new();
    let handles = HANDLES.get_or_init(|| {
        let tg = include_str!("icons/telegram.path").trim();
        let wa = include_str!("icons/whatsapp.path").trim();
        let doc = |body: String| {
            svg::Handle::from_memory(format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">{body}</svg>"#).into_bytes())
        };
        [
            doc(format!(r##"<path fill="#fff" d="{tg}"/>"##)),
            doc(format!(r##"<circle cx="12" cy="12" r="11" fill="#fff"/><path fill="#2aabee" d="{tg}"/>"##)),
            doc(format!(r##"<path fill="#fff" d="{wa}"/>"##)),
            doc(format!(
                r##"<circle cx="12" cy="12" r="12" fill="#25d366"/><path fill="#fff" transform="translate(4.2 4.2) scale(.65)" d="{wa}"/>"##
            )),
        ]
    });
    let i = if env == Env::Telegram { 0 } else { 2 } + color as usize;
    svg(handles[i].clone()).width(size).height(size).into()
}

/// La barra a sinistra con i due ambienti: icona del servizio, nome e le
/// chat da leggere (quelle non silenziate né archiviate).
fn env_rail(g: &Gui) -> Element<'_, Msg> {
    let p = style::p();
    let unread = |app: &App| {
        app.contacts
            .iter()
            .filter(|d| (d.unread > 0 || d.unread_mark) && !d.muted && !d.archived && d.peer_id != model::WA_STATUS)
            .count()
    };
    let other = g.parked.as_ref().map_or(0, |p| unread(&p.app));
    let item = |env: Env| -> Element<'_, Msg> {
        let (color, name) = brand(env);
        let n = if env == g.env { unread(&g.app) } else { other };
        let mut face = iced::widget::Stack::new().push(container(service_logo(env, 44.0, true)).center(44));
        if n > 0 {
            face = face.push(
                container(
                    container(text(n.min(99).to_string()).size(style::fs(10.0)).color(iced::Color::WHITE))
                        .padding([0, 5])
                        .style(style::pill(p.danger)),
                )
                .width(48)
                .align_x(iced::Right),
            );
        }
        let active = env == g.env;
        // l'ambiente in vista ha la tacca a sinistra, come le app desktop
        let mark = container(space())
            .width(3)
            .height(32)
            .style(style::pill(if active { color } else { iced::Color::TRANSPARENT }));
        row![
            mark,
            button(column![face, text(name).size(style::fs(10.0)).color(if active { p.text } else { p.muted })].spacing(4).align_x(Center))
                .on_press(Msg::SwitchEnv(env))
                .padding([6, 4])
                .width(Fill)
                .style(style::flat(false)),
        ]
        .align_y(Center)
        .into()
    };
    container(column![item(Env::Telegram), item(Env::WhatsApp)].spacing(10).padding([12, 0]))
        .width(72)
        .height(Fill)
        // piatto: la barra resta del colore della lista, la stacca il filo
        .style(style::fill(if style::flat_mode() {
            p.sidebar
        } else {
            style::mix(p.sidebar, iced::Color::BLACK, 0.3)
        }))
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
/// Esc o ✕ per chiudere.
fn photo_viewer(path: &std::path::Path) -> Element<'_, Msg> {
    let p = style::p();
    let bar = row![
        space().width(Fill),
        button(text(tr("Apri fuori")).size(style::fs(13.0)))
            .on_press(Msg::Link(format!("file://{}", path.display())))
            .style(style::flat(false)),
        button(text("✕").size(18)).on_press(Msg::Cancel).style(style::flat(false)),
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

/// il marchio della schermata di avvio: una «R» sul colore d'accento
fn logo<'a>(c: iced::Color) -> Element<'a, Msg> {
    container(text("R").size(46).font(BOLD).color(iced::Color::WHITE))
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
        let (mark, color) = match (i as u8).cmp(&step) {
            std::cmp::Ordering::Less => ("✓", p.link),
            std::cmp::Ordering::Equal => ("●", p.text),
            std::cmp::Ordering::Greater => ("○", p.muted),
        };
        steps = steps.push(
            row![text(mark).size(13).color(color).width(18), text(*label).size(style::fs(14.0)).color(color)]
                .spacing(8)
                .align_y(Center),
        );
    }
    let card = container(steps).padding([14, 22]).style(style::pill(p.sidebar));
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
        container(text("!").size(46).font(BOLD).color(iced::Color::WHITE))
            .center(92)
            .style(style::avatar(p.danger)),
        text(title).size(style::fs(22.0)).font(BOLD),
        container(text(e).color(p.danger).align_x(Center)).max_width(520),
        text(hint).size(style::fs(12.0)).color(p.muted),
        space().height(6),
        buttons,
    ])
}

// ---------------------------------------------------------------- sidebar

fn sidebar(g: &Gui, compact: bool) -> Element<'_, Msg> {
    let app = &g.app;
    let p = style::p();
    let wa = style::wa();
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
            }
    };
    // le chat da mostrare con il loro ambiente: col feed unico anche
    // quelle dell'altro, tutte per data (le fissate in alto)
    let mut entries: Vec<(Env, &App, &model::DialogInfo)> = app.contacts.iter().map(|d| (g.env, app, d)).collect();
    let feed = g.feed();
    if let (true, Some(k)) = (feed, &g.parked) {
        entries.extend(k.app.contacts.iter().map(|d| (g.other_env(), &k.app, d)));
        entries.sort_by_key(|(_, _, d)| (!d.pinned, std::cmp::Reverse(d.last.as_ref().map_or(0, |l| l.date))));
    }
    // gli stati di WhatsApp non sono una chat: hanno la loro voce in cima
    let status = entries.iter().position(|e| e.2.peer_id == model::WA_STATUS).map(|i| entries.remove(i));
    let mut list = Column::new();
    if let (false, false, true, Some((env, _, d))) = (compact, g.show_archived, needle.is_empty(), status) {
        let mut line = row![text("◎").size(20).color(p.accent).width(46).align_x(Center), text(tr("Stati")).width(Fill)]
            .spacing(10)
            .align_y(Center);
        if d.unread > 0 {
            line = line.push(text(d.unread.min(999).to_string()).size(style::fs(12.0)).color(p.accent));
        }
        let open_it = Msg::Open(d.peer_id);
        list = list.push(
            button(line)
                .on_press(if env == g.env { open_it } else { Msg::InEnv(env, Box::new(open_it)) })
                .padding([9, 10])
                .width(Fill)
                .style(style::chat_item(env == g.env && open == Some(model::WA_STATUS))),
        );
    }
    if !compact && !g.show_archived && needle.is_empty() {
        let archived: Vec<&model::DialogInfo> = entries.iter().map(|e| e.2).filter(|d| d.archived).collect();
        // su WhatsApp la voce c'è sempre, come nell'app
        if !archived.is_empty() || g.env == Env::WhatsApp || feed {
            let unread = archived.iter().filter(|d| d.unread > 0 && !d.muted).count();
            let mut line = row![text("📦").size(18).width(46).align_x(Center), text(tr("Archiviate")).width(Fill)]
                .spacing(10)
                .align_y(Center);
            if unread > 0 {
                line = line.push(text(unread.to_string()).size(style::fs(12.0)).color(p.accent));
            }
            list = list.push(
                button(line)
                    .on_press(Msg::ShowArchived(true))
                    .padding([9, 10])
                    .width(Fill)
                    .style(style::chat_item(false)),
            );
        }
    }
    for &(env, app, d) in entries.iter().filter(|e| visible(&e.2)) {
        // un'azione su una chat dell'altro ambiente passa da lì
        let here = move |m: Msg| if env == g.env { m } else { Msg::InEnv(env, Box::new(m)) };
        let is_open = env == g.env && open.is_some_and(|o| model::same_peer(o, d.peer_id));
        let face_of = |size: f32| -> Element<'_, Msg> {
            if feed { env_badge(avatar(app, d, size), env, size) } else { avatar(app, d, size) }
        };
        let badge = |n: String| container(text(n).size(style::fs(if compact { 10.0 } else { 12.0 }))).padding([1, 7]).style(style::pill(p.accent));
        if compact {
            let mut face = iced::widget::Stack::new().push(face_of(46.0));
            if d.unread > 0 || d.unread_mark {
                let n = if d.unread > 0 { d.unread.min(999).to_string() } else { String::new() };
                face = face.push(container(badge(n)).width(style::fs(46.0)).align_x(iced::Right));
            }
            list = list.push(
                button(container(face).center_x(Fill))
                    .on_press(here(Msg::Open(d.peer_id)))
                    .padding([6, 4])
                    .width(Fill)
                    .style(style::chat_item(is_open)),
            );
            continue;
        }
        // spazio per il nome: larghezza fissa meno avatar, ora, icone
        let time = d.last.as_ref().map(|l| list_time(g, l.date)).unwrap_or_default();
        let mut room = SIDEBAR_W - 46.0 - 52.0 - time.chars().count() as f32 * 7.5;
        if d.last.as_ref().is_some_and(|l| l.outgoing) {
            room -= 20.0;
        }
        if d.is_group {
            room -= 20.0;
        }
        let name_max = (room / 8.6).max(4.0) as usize;
        let preview_max = ((SIDEBAR_W - 46.0 - 100.0) / 7.2) as usize;
        let unread = d.unread > 0 || d.unread_mark;
        // riga 1: (gruppo) nome … spunte e ora
        let mut top = Row::new().spacing(6).align_y(Center);
        if d.broadcast {
            top = top.push(text("📢").size(12));
        } else if d.is_group {
            top = top.push(text("👥").size(12));
        }
        top = top.push(
            container(text(ellipsize(&d.name, scaled_chars(name_max))).font(BOLD).wrapping(text::Wrapping::None))
                .width(Fill)
                .clip(true),
        );
        if let Some(last) = &d.last {
            if last.outgoing && !wa {
                top = top.push(ticks(last.id, d.read_out, 12.0));
            }
            // WhatsApp: l'ora diventa verde se ci sono messaggi da leggere
            let time_color = if wa && unread { p.accent } else { p.muted };
            top = top.push(text(time).size(style::fs(12.0)).color(time_color));
        }
        // riga 2: (spunte) anteprima o «sta scrivendo…» … icone e badge
        let (preview, color) = match app.typing_in(d.peer_id) {
            Some(t) => (format!("{t}{}", dots(g)), p.link),
            None => (
                d.last.as_ref().and_then(|l| l.text.lines().next()).unwrap_or("").to_string(),
                p.muted,
            ),
        };
        let mut bottom = Row::new().spacing(6).align_y(Center);
        if wa {
            if let Some(last) = d.last.as_ref().filter(|l| l.outgoing) {
                bottom = bottom.push(ticks(last.id, d.read_out, 12.0));
            }
        }
        bottom = bottom.push(
            container(text(ellipsize(&preview, scaled_chars(preview_max))).size(style::fs(13.0)).color(color).wrapping(text::Wrapping::None))
                .width(Fill)
                .clip(true),
        );
        // spillo e campana: vettoriali come le spunte, o le emoji del sistema
        if d.muted {
            bottom = bottom.push(if g.settings.vettoriali {
                crate::glyphs::bell_off(p.muted, 13.0)
            } else {
                text("🔕").size(11).into()
            });
        }
        if d.pinned {
            bottom = bottom.push(if g.settings.vettoriali {
                crate::glyphs::pin(p.muted, 13.0)
            } else {
                text("📌").size(11).into()
            });
        }
        if d.unread > 0 {
            bottom = bottom.push(badge(d.unread.to_string()));
        } else if d.unread_mark {
            bottom = bottom.push(badge(" ".into()));
        }
        let line = row![face_of(46.0), column![top, bottom].spacing(3).width(Fill)]
            .spacing(10)
            .align_y(Center);
        // click: apre; tasto destro: il menu della chat
        list = list.push(
            mouse_area(
                button(line)
                    .on_press(here(Msg::Open(d.peer_id)))
                    .padding([7, 10])
                    .width(Fill)
                    .style(style::chat_item(is_open || g.chat_menu == Some(d.peer_id))),
            )
            .on_right_press(Msg::ChatMenu(Some(d.peer_id))),
        );
        if g.chat_menu == Some(d.peer_id) {
            list = list.push(chat_menu(d, favorite(d), g.settings.vettoriali, here));
        }
    }
    let gear = button(text("⚙").size(18))
        .on_press(Msg::ToggleSettings)
        .padding([6, 10])
        .style(style::flat(g.show_settings));
    let star = button(text("⭐").size(16))
        .on_press(Msg::ShowStarred(!g.show_starred))
        .padding([6, 10])
        .style(style::flat(g.show_starred));
    let search = text_input(tr("Cerca chat…"), &g.filter).size(style::fs(style::BODY_PX))
        .style(if style::flat_mode() { style::input_bare } else { style::input })
        .on_input(Msg::Filter)
        .padding(9);
    let head: Element<'_, Msg> = if compact {
        container(column![gear, star].spacing(4).align_x(Center)).center_x(Fill).padding(10).into()
    } else if g.show_archived {
        container(
            row![
                button(text("←").size(18)).on_press(Msg::ShowArchived(false)).padding([2, 10]).style(style::flat(false)),
                text(tr("Archiviate")).size(style::fs(18.0)).font(BOLD).width(Fill),
            ]
            .spacing(8)
            .align_y(Center),
        )
        .padding(12)
        .into()
    } else {
        let chip = |label: &'static str, f: ChatFilter| -> Element<'_, Msg> {
            button(text(label).size(style::fs(12.0)))
                .on_press(Msg::ChatFilter(f))
                .padding([4, 8])
                .style(style::chip(g.chat_filter == f))
                .into()
        };
        let chips = row![
            chip(tr("Tutte"), ChatFilter::All),
            chip(tr("Non lette"), ChatFilter::Unread),
            chip(tr("Preferite"), ChatFilter::Favorites),
            chip(tr("Gruppi"), ChatFilter::Groups),
        ]
        .spacing(4)
        .wrap();
        let top: Element<'_, Msg> = if style::flat_mode() {
            // piatto: la ricerca è una riga nuda, con un filo sotto
            column![
                row![search, star, gear].spacing(4).align_y(Center),
                container(space()).height(1).style(style::fill(style::hairline())),
            ]
            .spacing(8)
            .into()
        } else if wa {
            // WhatsApp: il titolo grande e le icone a destra, la ricerca sotto
            column![
                row![text(tr("Chat")).size(style::fs(22.0)).font(BOLD).width(Fill), star, gear].spacing(2).align_y(Center),
                search,
            ]
            .spacing(10)
            .into()
        } else {
            row![gear, search, star].spacing(6).align_y(Center).into()
        };
        container(column![top, chips].spacing(10)).padding(10).into()
    };
    let empty = !compact && !entries.iter().any(|e| visible(&e.2));
    let mut body = Column::new().push(head);
    if empty {
        let what = if g.show_archived { tr("Nessuna chat archiviata") } else { tr("Nessuna chat qui") };
        body = body.push(container(text(what).size(style::fs(13.0)).color(p.muted)).center_x(Fill).padding(20));
    }
    container(body.push(scrollable(list.padding(iced::Padding::ZERO.right(10))).height(Fill)))
        .width(if compact { COMPACT_W } else { SIDEBAR_W })
        .height(Fill)
        .style(style::fill(p.sidebar))
        .into()
}

/// Col feed unico: il servizio della chat nell'angolo della foto.
fn env_badge<'a>(face: Element<'a, Msg>, env: Env, size: f32) -> Element<'a, Msg> {
    // un filo del colore della lista intorno, per staccarlo dalla foto
    let dot = container(service_logo(env, 16.0, true)).center(18).style(style::avatar(style::p().sidebar));
    iced::widget::Stack::new()
        .push(face)
        .push(container(dot).width(size).height(size).align_x(iced::Right).align_y(iced::Bottom))
        .into()
}

/// Il menu di una chat della lista (tasto destro), aperto sotto la voce.
fn chat_menu<'a>(d: &model::DialogInfo, favorite: bool, vettoriali: bool, here: impl Fn(Msg) -> Msg) -> Element<'a, Msg> {
    let p = style::p();
    let pid = d.peer_id;
    // un'icona della colonna di sinistra: vettoriale dove c'è, emoji altrove
    let icon = |emoji: &'static str, vector: Option<fn(iced::Color, f32) -> Element<'a, Msg>>| -> Element<'a, Msg> {
        match (vettoriali, vector) {
            (true, Some(v)) => container(v(p.muted, 16.0))
                .width(24)
                .align_x(iced::Center)
                .into(),
            _ => text(emoji).size(style::BODY_PX).width(24).into(),
        }
    };
    let item = |ico: Element<'a, Msg>, label: &'static str, m: Msg| -> Element<'a, Msg> {
        button(row![ico, text(label).size(style::fs(14.0))].spacing(8).align_y(Center))
            .on_press(here(m))
            .width(Fill)
            .padding([6, 12])
            .style(style::flat(false))
            .into()
    };
    let unread = d.unread > 0 || d.unread_mark;
    let mut col = column![
        item(icon("📦", None), if d.archived { tr("Togli dall'archivio") } else { tr("Archivia") }, Msg::ChatDo(pid, model::ChatAction::Archive(!d.archived))),
        item(icon("📌", Some(crate::glyphs::pin)), if d.pinned { tr("Non fissare") } else { tr("Fissa in alto") }, Msg::ChatDo(pid, model::ChatAction::Pin(!d.pinned))),
        item(icon("🔕", Some(crate::glyphs::bell_off)), if d.muted { tr("Riattiva le notifiche") } else { tr("Silenzia le notifiche") }, Msg::ChatDo(pid, model::ChatAction::Mute(!d.muted))),
        item(icon("●", None), if unread { tr("Segna come letta") } else { tr("Segna come da leggere") }, Msg::ChatDo(pid, model::ChatAction::MarkUnread(!unread))),
        item(icon("⭐", None), if favorite { tr("Togli dalle preferite") } else { tr("Aggiungi alle preferite") }, Msg::ToggleFavorite(pid)),
    ]
    .spacing(1);
    col = col.push(
        button(row![text("🗑").size(style::BODY_PX).width(24), text(if d.is_group { tr("Esci ed elimina") } else { tr("Elimina chat") }).size(style::fs(14.0)).color(p.danger)].spacing(8))
            .on_press(here(Msg::MenuDelete(pid)))
            .width(Fill)
            .padding([6, 12])
            .style(style::flat(false)),
    );
    container(col)
        .padding(4)
        .width(Fill)
        .style(style::pill(style::mix(p.sidebar, p.text, 0.06)))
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
    let photo = d.photo_id.filter(|_| app.media_prefs.avatars);
    let face: Element<'a, Msg> = match photo.and_then(|id| app.avatars.get(&id)) {
        Some(path) => image(image::Handle::from_path(path))
            .width(size)
            .height(size)
            .content_fit(iced::ContentFit::Cover)
            .border_radius(style::rad(size / 2.0))
            .into(),
        None => initial(&d.name, size),
    };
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
                radius: style::rad(size * 0.14).into(),
                width: 2.0,
                color: p.sidebar,
            },
            ..Default::default()
        });
    iced::widget::stack![
        face,
        container(dot).width(size).height(size).align_x(iced::Right).align_y(iced::Bottom)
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
    let (color, label) = brand(g.env);
    let chip = container(
        row![service_logo(g.env, 11.0, false), text(label).size(style::fs(11.0)).color(iced::Color::WHITE)]
            .spacing(4)
            .align_y(Center),
    )
    .padding([1, 7])
    .style(style::pill(color));
    row![name, chip].spacing(8).align_y(Center).into()
}

/// la barra in alto della chat: col segno «barra» ha il colore del servizio
fn header_style(g: &Gui) -> impl Fn(&iced::Theme) -> container::Style {
    let bar = env_mark(g, EnvMark::Bar).then(|| match g.env {
        Env::Telegram => iced::color!(0x229ed9),
        Env::WhatsApp => iced::color!(0x008069),
    });
    move |t| match bar {
        Some(c) => container::Style {
            background: Some(iced::Background::Color(c)),
            text_color: Some(iced::Color::WHITE),
            ..Default::default()
        },
        None => {
            // piatto: la barra è lo stesso fondo della cronologia
            if style::flat_mode() {
                style::fill(style::p().bg)(t)
            } else {
                style::fill(style::p().header)(t)
            }
        }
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
    container(text(initial).size(size * 0.42).font(BOLD))
        .width(size)
        .height(size)
        .align_x(Center)
        .align_y(Center)
        .style(style::avatar(style::name_color(name)))
        .into()
}

// ------------------------------------------------------------------- chat

/// il filo di 1px tra due pannelli, nello stile piatto
fn hairline<'a>() -> Element<'a, Msg> {
    container(space())
        .width(1)
        .height(Fill)
        .style(style::fill(style::hairline()))
        .into()
}

fn chat(g: &Gui) -> Element<'_, Msg> {
    let app = &g.app;
    let Some(chat) = app.current_chat() else {
        return container(text(tr("Scegli una chat a sinistra")).color(style::p().muted))
            .center(Fill)
            .style(style::fill(style::p().bg))
            .into();
    };
    // click sul nome: la scheda con info, media, link, blocco
    let who = mouse_area(
        row![
            avatar(app, chat, 38.0),
            column![
                env_chip(g, text(chat.name.as_str()).font(BOLD).size(style::fs(16.0)).into()),
                subtitle(g, chat),
            ]
        ]
        .spacing(12)
        .align_y(Center),
    )
    .on_press(Msg::ToggleInfo)
    .interaction(iced::mouse::Interaction::Pointer);
    let header = container(
        row![
            container(who).width(Fill),
            button(text("ⓘ").size(18))
                .on_press(Msg::ToggleInfo)
                .padding([4, 10])
                .style(style::flat(g.show_info)),
        ]
        .align_y(Center),
    )
    .padding([10, 16])
    .width(Fill)
    .style(header_style(g));

    let mut body = column![header];
    // piatto: un filo al posto del cambio di colore sotto la barra
    if style::flat_mode() {
        body = body.push(container(space()).height(1).style(style::fill(style::hairline())));
    }
    body = body.push(history(g));
    // il pannello sale e scende: resta nel layout finché l'animazione corre
    let panel_h = g.panel.interpolate(0.0, 300.0, g.now);
    if panel_h > 0.5 {
        body = body.push(container(stickers(app, g.env == Env::WhatsApp)).height(panel_h).clip(true));
    }
    body = body.push(banners(app));
    // gli stati si guardano soltanto
    if chat.peer_id != model::WA_STATUS {
        body = body.push(composer(app, true));
    }
    if !app.status.is_empty() {
        body = body.push(
            container(text(app.status.as_str()).size(style::fs(12.0)).color(style::p().muted)).padding([4, 16]),
        );
    }
    container(body)
        .width(Fill)
        .height(Fill)
        .style(style::fill(style::p().bg))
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
    let members = g.app.peer_info.get(&chat.peer_id).and_then(|i| i.members);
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
    let mut col = Column::new().padding([12, 18]);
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
    for r in ring {
        let day = local(g, r.date).map(|z| z.date());
        let new_day = day.is_some() && day != last_day;
        if let Some(d) = day.filter(|_| new_day) {
            last_day = day;
            col = col.push(
                container(
                    container(text(day_label(d)).size(style::fs(12.0)))
                        .padding([3, 10])
                        // piatto: nessuna pillola, solo l'etichetta del giorno
                        .style(style::pill(if style::flat_mode() {
                            iced::Color::TRANSPARENT
                        } else {
                            style::p().bubble_in
                        })),
                )
                .center_x(Fill)
                .padding([10, 0]),
            );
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
        col = col.push(
            container(message(g, ring, r, first))
                .id(format!("msg-{}", r.id))
                // piatto: i gruppi respirano di più, le righe di meno
                .padding(iced::Padding::ZERO.top(match (style::flat_mode(), first) {
                    (true, true) => 16,
                    (true, false) => 3,
                    (false, true) => 10,
                    (false, false) => 2,
                })),
        );
        prev = Some(r);
    }
    scrollable(col)
        .id(HISTORY)
        .anchor_bottom()
        .on_scroll(Msg::Scrolled)
        .height(Fill)
        .into()
}

/// ora, «modificato» e spunte in fondo alla bolla
fn meta<'a>(g: &Gui, r: &HistoryRow) -> Row<'a, Msg> {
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
        m = m.push(text("⭐").size(10));
    }
    m = m.push(text(label).size(style::fs(11.0)).color(p.muted));
    if r.outgoing {
        let read_out = g.app.current_chat().map_or(0, |c| c.read_out);
        m = m.push(ticks(r.id, read_out, 11.0));
    }
    m
}

fn message<'a>(
    g: &'a Gui,
    ring: &'a VecDeque<HistoryRow>,
    r: &'a HistoryRow,
    first: bool,
) -> Element<'a, Msg> {
    let app = &g.app;
    let p = style::p();
    if let RowKind::Service(s) = &r.kind {
        return container(text(s.as_str()).size(style::fs(12.0)).color(p.muted)).center_x(Fill).into();
    }
    let selected = app.msg_cursor == Some(r.id);
    let flashing = g.flash.is_some_and(|(id, _)| id == r.id);
    let group = app.current_chat().is_some_and(|c| c.is_group && !c.broadcast);
    let mut content = Column::new().spacing(4);
    if first && group && !r.outgoing && !r.from.is_empty() {
        content = content.push(
            text(r.from.as_str())
                .size(style::fs(13.0))
                .font(BOLD)
                .color(style::name_color(&r.from)),
        );
    }
    if let Some(f) = &r.fwd {
        // autore nascosto: solo «inoltrato»
        let label = if f.is_empty() { tr("↪ inoltrato").to_string() } else { trf!("↪ inoltrato da {}", f) };
        content = content.push(text(label).size(style::fs(12.0)).color(p.link));
    }
    if r.reply_to.is_some() {
        content = content.push(quote(app, ring, r));
    }
    let bare = matches!(r.kind, RowKind::Sticker { animated: false, .. } | RowKind::Video { round: true, .. });
    // testo: l'ora sta in fondo a destra accanto all'ultima riga e la
    // bolla è larga quanto il messaggio; media: l'ora va sotto
    content = match &r.kind {
        RowKind::Text(t) => content.push(
            row![container(bubble_text(t, r.id)).max_width(BUBBLE_W - 90.0), meta(g, r)]
                .spacing(10)
                .align_y(iced::Bottom),
        ),
        _ => content.push(column![body(g, r), meta(g, r)].spacing(4).align_x(Alignment::End)),
    };
    // la traduzione sotto il testo, con la lingua d'origine
    if let (RowKind::Text(_), Some(peer)) = (&r.kind, app.open) {
        match app.translations.get(&(peer, r.id)) {
            Some(TrState::Shown(t)) => {
                let label = match &t.source {
                    Some(src) => trf!("🌐 tradotto da {}", src.to_uppercase()),
                    None => tr("🌐 tradotto").to_string(),
                };
                let line = container(space()).width(Fill).height(1).style(style::fill(iced::Color { a: 0.25, ..p.text }));
                content = content.push(
                    column![line, text(label).size(style::fs(11.0)).color(p.link), container(bubble_text(&t.text, r.id)).max_width(BUBBLE_W - 30.0)]
                        .spacing(4),
                );
            }
            Some(TrState::Busy) => content = content.push(text(tr("🌐 traduco…")).size(style::fs(11.0)).color(p.muted)),
            _ => {}
        }
    }
    if !r.reactions.is_empty() {
        let chips = r.reactions.iter().map(|it| {
            let emoticon = model::QUICK_REACTIONS
                .iter()
                .find(|q| **q == it.emoticon)
                .copied();
            let b = button(text(format!("{} {}", it.emoticon, it.count)).size(style::fs(13.0)))
                .padding([2, 8])
                .style(style::flat(it.mine));
            match emoticon {
                Some(e) => b.on_press(Msg::React(r.id, e)),
                None => b,
            }
            .into()
        });
        content = content.push(Row::with_children(chips).spacing(4));
    }
    if let Some(n) = r.comments {
        let label = match n {
            0 => tr("💬 Commenta").to_string(),
            1 => tr("💬 1 commento").to_string(),
            n => trf!("💬 {} commenti", n),
        };
        let line = container(space()).width(Fill).height(1).style(style::fill(iced::Color { a: 0.25, ..p.text }));
        content = content.push(column![
            line,
            button(text(label).size(13).color(p.link))
                .on_press(Msg::OpenComments(r.id))
                .padding([2, 0])
                .style(|_: &iced::Theme, _| button::Style::default()),
        ]
        .spacing(4));
    }

    let bubble: Element<'a, Msg> = if bare {
        container(content).max_width(BUBBLE_W).padding(2).into()
    } else {
        container(content)
            .max_width(BUBBLE_W)
            .padding(if style::flat_mode() { [3, 7] } else { [7, 11] })
            .style(style::bubble(r.outgoing, selected || flashing, first))
            .into()
    };
    // click: azioni; doppio click: risposta al volo
    let bubble = mouse_area(bubble)
        .on_press(Msg::Select(r.id))
        .on_double_click(Msg::Reply(r.id));
    let align = if r.outgoing { Alignment::End } else { Alignment::Start };
    let mut col = column![bubble].align_x(align).width(Fill);
    if selected {
        // la barra si apre scendendo
        let h = g.bar.interpolate(0.0, 160.0, g.now);
        col = col.push(
            container(actions(g, r)).max_height(h).clip(true).padding(iced::Padding::ZERO.top(4)),
        );
    }
    col.into()
}

/// la riga «↱ Autore: inizio del messaggio» sopra una risposta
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
    // come Telegram: barretta colorata, autore sopra, inizio del testo
    // sotto; tutto tagliato con «…» e chiuso nella bolla (prima una
    // citazione lunga usciva dai bordi)
    let p = style::p();
    let what = r.reply_quote.clone().unwrap_or(what);
    let what = ellipsize(what.lines().next().unwrap_or(""), scaled_chars(QUOTE_CHARS));
    let tint = if who.is_empty() { p.link } else { style::name_color(&who) };
    let tint = style::mix(tint, iced::Color::WHITE, 0.2);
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
    // testo quasi pieno: il grigio «muted» sullo sfondo della bolla si perdeva
    let body = iced::Color { a: 0.85, ..p.text };
    lines = lines.push(text(what).size(style::fs(12.0)).color(body).wrapping(text::Wrapping::None));
    let bar = container(space())
        .width(3)
        .height(if who.is_empty() { 16 } else { 32 })
        .style(style::pill(tint));
    let boxed = container(row![bar, lines].spacing(7).align_y(Center))
        .padding([4, 8])
        .max_width(BUBBLE_W - 30.0)
        .clip(true)
        .style(style::quote_box(r.outgoing));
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
/// Le GIF piccole si ingrandiscono alla larghezza della bolla (`Contain`
/// scala anche in su), quelle alte si fermano a 1,25 volte la larghezza.
fn animated<'a>(
    g: &'a Gui,
    media: &MediaRef,
    src: std::path::PathBuf,
    px: f32,
    poster: Option<&std::path::PathBuf>,
) -> Element<'a, Msg> {
    let key = media.key().to_string();
    let handle = match (g.anims.get(&key), poster) {
        (Some(a), _) => Some(a.frame_at(g.now.saturating_duration_since(g.anim_t0)).clone()),
        (None, Some(path)) => Some(image::Handle::from_path(path)),
        (None, None) => None,
    };
    let shown: Element<'a, Msg> = match handle {
        Some(h) => container(
            image(h).width(px).content_fit(iced::ContentFit::Contain).border_radius(style::rad(8.0)),
        )
        .max_width(px)
        .max_height(px * 1.25)
        .into(),
        None => container(space()).width(px).height(px * 0.6).into(),
    };
    let hide = Msg::AnimHide(key.clone());
    iced::widget::sensor(shown)
        .on_show(move |_| Msg::AnimShow(key.clone(), src.clone()))
        .on_hide(hide)
        .into()
}

fn preview<'a>(app: &App, media: &MediaRef, px: f32) -> Option<Element<'a, Msg>> {
    let path = app.previews.get(media.key())?;
    Some(
        image(image::Handle::from_path(path))
            .width(px)
            .content_fit(iced::ContentFit::ScaleDown)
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
            let px = g.settings.photo_px as f32;
            let src = rondine::loader::cache_raw(media.key(), "mp4");
            let badge = container(text("GIF").size(style::fs(11.0)).color(iced::Color::WHITE))
                .padding([1, 6])
                .style(style::pill(iced::Color::from_rgba(0.0, 0.0, 0.0, 0.55)));
            let clip = iced::widget::stack![
                animated(g, media, src, px, app.previews.get(media.key())),
                container(badge).padding(6).align_left(Fill).align_top(Fill),
            ];
            let mut c = column![mouse_area(clip)
                .on_press(Msg::Play(r.id))
                .interaction(iced::mouse::Interaction::Pointer)]
            .spacing(6);
            if !caption.is_empty() {
                c = c.push(bubble_text(caption, r.id));
            }
            c.into()
        }
        RowKind::Video { media, seconds, caption, round, .. } => {
            let p = style::p();
            let px = if *round { 220.0 } else { g.settings.photo_px as f32 };
            let thumb: Element<'a, Msg> = match app.previews.get(media.key()) {
                Some(path) => {
                    let img = image(image::Handle::from_path(path)).width(px);
                    if *round {
                        img.height(px)
                            .content_fit(iced::ContentFit::Cover)
                            .border_radius(style::rad(px / 2.0))
                            .into()
                    } else {
                        img.content_fit(iced::ContentFit::ScaleDown).border_radius(style::rad(8.0)).into()
                    }
                }
                None => container(text("🎥").size(40))
                    .width(px)
                    .height(px * 0.6)
                    .align_x(Center)
                    .align_y(Center)
                    .style(style::pill(p.bubble_in))
                    .into(),
            };
            let play = button(text("▶").size(22).color(iced::Color::WHITE))
                .on_press(Msg::Play(r.id))
                .padding([10, 16])
                .style(|_: &iced::Theme, _| button::Style {
                    background: Some(iced::Background::Color(iced::Color::from_rgba(0.0, 0.0, 0.0, 0.55))),
                    border: iced::border::rounded(style::rad(100.0)),
                    ..Default::default()
                });
            let dur = container(text(model::fmt_secs(*seconds)).size(style::fs(11.0)).color(iced::Color::WHITE))
                .padding([1, 6])
                .style(style::pill(iced::Color::from_rgba(0.0, 0.0, 0.0, 0.55)));
            let mut c = column![iced::widget::stack![
                thumb,
                container(play).center(Fill),
                container(dur).padding(6).align_left(Fill).align_bottom(Fill),
            ]]
            .spacing(6);
            if !caption.is_empty() {
                c = c.push(bubble_text(caption, r.id));
            }
            c.into()
        }
        RowKind::Text(t) => bubble_text(t, r.id),
        RowKind::Sticker { media, emoji, animated } => match (animated, preview(app, media, STICKER_PX)) {
            (false, Some(img)) => img,
            (true, _) => column![
                text(emoji.as_str()).size(64),
                text(tr("sticker animato")).size(style::fs(11.0)).color(style::p().muted)
            ]
            .into(),
            _ => text(emoji.as_str()).size(64).into(),
        },
        RowKind::Photo { media, caption, gif } => {
            let mut c = Column::new().spacing(6);
            // click sulla foto: visore a tutta finestra con zoom
            let px = g.settings.photo_px as f32;
            let pic = preview(app, media, px).map(|img| -> Element<'a, Msg> {
                let src = rondine::loader::cache_raw(media.key(), "gif");
                let img = if *gif && src.exists() {
                    animated(g, media, src, px, app.previews.get(media.key()))
                } else {
                    img
                };
                mouse_area(img)
                    .on_press(Msg::View(r.id))
                    .interaction(iced::mouse::Interaction::ZoomIn)
                    .into()
            });
            c = c.push(pic.unwrap_or_else(|| {
                // download automatico spento: la foto arriva con un click
                if !app.media_prefs.photos && !app.pending.contains(media.key()) {
                    return button(text(if *gif { tr("⬇ Mostra la GIF") } else { tr("⬇ Mostra la foto") }).size(style::fs(13.0)))
                        .on_press(Msg::LoadPreview(r.id))
                        .padding([10, 16])
                        .style(style::flat(true))
                        .into();
                }
                text(if *gif { tr("GIF in caricamento…") } else { tr("🖼 foto in caricamento…") })
                    .color(style::p().muted)
                    .into()
            }));
            if !caption.is_empty() {
                c = c.push(bubble_text(caption, r.id));
            }
            c.into()
        }
        RowKind::Doc { name, size, caption, .. } => {
            let mut info = name.clone();
            if let Some(s) = size {
                info.push_str(&format!(" · {}", model::fmt_size(*s as f64)));
            }
            let mut c = column![row![
                text("📄").size(28),
                text(info).width(Length::Shrink),
                button(text(tr("Salva")).size(style::fs(13.0))).on_press(Msg::Save(r.id)).style(style::primary),
            ]
            .spacing(10)
            .align_y(Center)]
            .spacing(6);
            if !caption.is_empty() {
                c = c.push(bubble_text(caption, r.id));
            }
            c.into()
        }
        RowKind::Audio { name, seconds, caption, voice, .. } => {
            let label = if *voice { tr("Messaggio vocale").to_string() } else { name.clone() };
            let mut c = column![row![
                button(text("▶").size(style::BODY_PX)).on_press(Msg::Play(r.id)).style(style::primary),
                column![
                    text(label),
                    text(model::fmt_secs(*seconds)).size(style::fs(12.0)).color(style::p().muted)
                ],
            ]
            .spacing(10)
            .align_y(Center)]
            .spacing(6);
            if !caption.is_empty() {
                c = c.push(bubble_text(caption, r.id));
            }
            c.into()
        }
        RowKind::Note(s) => text(s.as_str()).color(style::p().muted).into(),
        RowKind::Service(s) => text(s.as_str()).into(),
    }
}

/// testo con i link cliccabili (http/https, aperti con xdg-open), selezionabile
fn sel_text(t: &str) -> SelText<'_, Msg> {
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
    let p = style::p();
    SelText::new(spans, style::fs(style::BODY_PX), p.text, iced::Color { a: 0.28, ..p.text }, Msg::Link)
}

fn linked(t: &str) -> Element<'_, Msg> {
    sel_text(t).into()
}

/// Il testo di un messaggio: il click sul testo resta quello della bolla.
fn bubble_text(t: &str, id: i32) -> Element<'_, Msg> {
    sel_text(t).on_clicks(Msg::Select(id), Msg::Reply(id)).into()
}

/// la barra azioni sotto il messaggio selezionato
fn actions<'a>(g: &Gui, r: &'a HistoryRow) -> Element<'a, Msg> {
    let act = |label: &'static str, m: Msg| {
        button(text(label).size(style::fs(13.0))).on_press(m).padding([4, 8]).style(style::flat(false))
    };
    let mut bar = Row::new().spacing(2).align_y(Center);
    for e in model::QUICK_REACTIONS {
        let mine = r.reactions.iter().any(|it| it.mine && it.emoticon == e);
        bar = bar.push(
            button(text(e).size(16))
                .on_press(Msg::React(r.id, e))
                .padding([2, 6])
                .style(style::flat(mine)),
        );
    }
    bar = bar.push(space().width(8)).push(act(tr("↱ Rispondi"), Msg::Reply(r.id)));
    if r.outgoing && matches!(r.kind, RowKind::Text(_)) {
        bar = bar.push(act(tr("✎ Modifica"), Msg::Edit(r.id)));
    }
    if matches!(&r.kind, RowKind::Text(t) if !t.trim().is_empty()) {
        let shown = g
            .app
            .open
            .and_then(|p| g.app.translations.get(&(p, r.id)))
            .is_some_and(|s| matches!(s, TrState::Shown(_)));
        bar = bar.push(act(if shown { tr("🌐 Originale") } else { tr("🌐 Traduci") }, Msg::Translate(r.id)));
    }
    let starred = g.app.open.is_some_and(|peer| g.app.is_starred(peer, r.id));
    bar = bar.push(act(if starred { tr("☆ Non importante") } else { tr("⭐ Importante") }, Msg::Star(r.id)));
    bar = bar.push(act(tr("↪ Inoltra"), Msg::Forward(r.id)));
    bar = bar.push(act(tr("⧉ Copia"), Msg::Copy(r.id)));
    if r.outgoing {
        bar = bar.push(
            button(text(tr("🗑 Elimina")).size(style::fs(13.0)))
                .on_press(Msg::AskDelete(r.id))
                .padding([4, 8])
                .style(style::flat(false)),
        );
    }
    container(bar.wrap())
        .padding(4)
        .style(style::pill(style::p().sidebar))
        .into()
}

// ------------------------------------------------------ scrittura e pannelli

fn banners(app: &App) -> Element<'_, Msg> {
    let close = || button(text("✕").size(style::BODY_PX)).on_press(Msg::Cancel).style(style::flat(false));
    let bar = |label: String, extra: Option<Element<'static, Msg>>| -> Element<'static, Msg> {
        let mut r = row![text(label).color(style::p().link).width(Fill)].spacing(8).align_y(Center);
        if let Some(e) = extra {
            r = r.push(e);
        }
        container(r.push(close()))
            .padding([6, 16])
            .style(style::fill(style::p().sidebar))
            .into()
    };
    let mut col = Column::new();
    if app.del_arm {
        col = col.push(bar(
            tr("Eliminare il messaggio per tutti?").into(),
            Some(
                button(text(tr("Elimina")).size(style::fs(13.0)))
                    .on_press(Msg::ConfirmDelete)
                    .style(style::danger)
                    .into(),
            ),
        ));
    }
    if let Some(id) = app.replying {
        let what = app
            .open_history()
            .and_then(|ring| ring.iter().find(|r| r.id == id))
            .map(|r| format!("{}: {}", author(app, r), r.kind.summary()))
            .unwrap_or_else(|| tr("messaggio").into());
        let what: String = what.chars().take(100).collect();
        col = col.push(bar(trf!("↱ Rispondi a {}", what), None));
    }
    if app.editing.is_some() {
        col = col.push(bar(tr("✎ Modifica del messaggio — Invio salva").into(), None));
    }
    if let Some(e) = attachment(app) {
        col = col.push(e);
    }
    if let Some(name) = &app.uploading {
        col = col.push(
            container(
                text(trf!("⬆ Invio di «{}» in corso…", name)).size(style::fs(13.0)).color(style::p().muted),
            )
            .padding([6, 16])
            .width(Fill)
            .style(style::fill(style::p().sidebar)),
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
    let thumb: Element<'_, Msg> = if model::is_photo_file(&path) {
        image(image::Handle::from_path(&path)).height(72).into()
    } else {
        container(text("📄").size(36)).center(72).into()
    };
    let p = style::p();
    let info = column![
        text(ellipsize(&name, 60)).font(BOLD),
        text(trf!("{} · scrivi una didascalia e premi Invio", size)).size(style::fs(12.0)).color(p.muted),
    ]
    .spacing(2)
    .width(Fill);
    let close = button(text("✕").size(style::BODY_PX)).on_press(Msg::Cancel).style(style::flat(false));
    Some(
        container(row![thumb, info, close].spacing(12).align_y(Center))
            .padding([8, 16])
            .style(style::fill(p.sidebar))
            .into(),
    )
}

/// `stickers`: il pannello dei set di sticker (solo Telegram).
fn composer(app: &App, stickers: bool) -> Element<'_, Msg> {
    let attached = app.pending_photo.is_some() || app.pending_file.is_some();
    let placeholder = if attached { tr("Didascalia…") } else { tr("Scrivi un messaggio…") };
    if style::flat_mode() {
        // piatto: nessun riquadro, solo un filo sopra e il campo nudo;
        // l'invio tondo compare quando c'è qualcosa da mandare
        let p = style::p();
        let mut left = Row::new().spacing(2).align_y(Center);
        left = left.push(
            button(text("📎").size(18))
                .on_press(Msg::Attach)
                .padding(6)
                .style(style::flat(false)),
        );
        if stickers {
            left = left.push(
                button(text("😊").size(18))
                    .on_press(Msg::Stickers)
                    .padding(6)
                    .style(style::flat(app.show_sticker)),
            );
        }
        let can_send = !app.compose.trim().is_empty() || attached;
        let send = if can_send {
            container(text("➤").size(15).color(iced::Color::WHITE))
                .center(30)
                .style(style::pill(p.accent))
        } else {
            container(text("➤").size(15).color(p.muted)).center(30)
        };
        return column![
            container(space())
                .height(1)
                .style(style::fill(style::hairline())),
            container(
                row![
                    left,
                    text_input(placeholder, &app.compose)
                        .size(style::fs(style::BODY_PX))
                        .style(style::input_bare)
                        .id(COMPOSE)
                        .on_input(Msg::Compose)
                        .on_paste(Msg::Pasted)
                        .on_submit(Msg::Submit)
                        .padding([8, 10])
                        .width(Fill),
                    button(send)
                        .on_press(Msg::Submit)
                        .padding(0)
                        .style(style::flat(false)),
                ]
                .spacing(6)
                .align_y(Center),
            )
            .padding([8, 16]),
        ]
        .into();
    }
    if style::wa() {
        // WhatsApp: emoji e allegato a sinistra, campo tondo, invio verde tondo
        let mut left = Row::new().spacing(8).align_y(Center);
        if stickers {
            left = left.push(button(text("😊").size(20)).on_press(Msg::Stickers).style(style::flat(app.show_sticker)));
        }
        left = left.push(button(text("📎").size(20)).on_press(Msg::Attach).style(style::flat(false)));
        return container(
            row![
                left,
                text_input(placeholder, &app.compose).size(style::fs(style::BODY_PX))
                    .style(style::input)
                    .id(COMPOSE)
                    .on_input(Msg::Compose)
                    .on_paste(Msg::Pasted)
                    .on_submit(Msg::Submit)
                    .padding([10, 16])
                    .width(Fill),
                button(container(text("➤").size(18)).center(24))
                    .on_press(Msg::Submit)
                    .padding(8)
                    .style(style::send_round),
            ]
            .spacing(8)
            .align_y(Center),
        )
        .padding([8, 12])
        .style(style::fill(style::p().header))
        .into();
    }
    container(
        row![
            button(text("📎").size(18))
                .on_press(Msg::Attach)
                .style(style::flat(false)),
            button(text("😊").size(18))
                .on_press(Msg::Stickers)
                .style(style::flat(app.show_sticker)),
            text_input(placeholder, &app.compose).size(style::fs(style::BODY_PX))
                .style(style::input)
                .id(COMPOSE)
                .on_input(Msg::Compose)
                .on_paste(Msg::Pasted)
                .on_submit(Msg::Submit)
                .padding(10)
                .width(Fill),
            button(text(tr("Invia"))).on_press(Msg::Submit).padding([8, 16]).style(style::primary),
        ]
        .spacing(8)
        .align_y(Center),
    )
    .padding([10, 14])
    .style(style::fill(style::p().header))
    .into()
}

/// `wa`: WhatsApp, che non ha set né preferiti: solo gli sticker recenti.
fn stickers(app: &App, wa: bool) -> Element<'_, Msg> {
    // schede in alto come Telegram: preferiti, recenti, tutti i set
    let here = app.open_set.filter(|_| app.set_level);
    let tab = |label: &'static str, on: bool, m: Msg| {
        button(text(label).size(style::fs(13.0))).on_press(m).padding([4, 10]).style(style::flat(on))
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
    if !wa {
        head = head.push(tab(tr("⭐ Preferiti"), here == Some(model::FAVED_SET), Msg::OpenSet(model::FAVED_SET)));
    }
    head = head.push(tab(tr("🕘 Recenti"), here == Some(model::RECENT_SET), Msg::OpenSet(model::RECENT_SET)));
    if !wa {
        head = head
            .push(tab(tr("☰ Set"), here.is_none(), Msg::SetsBack))
            .push(text(title).font(BOLD).wrapping(text::Wrapping::None));
    }
    let inner: Element<'_, Msg> = match here {
        None => match &app.sets {
            None => text(tr("carico i set…")).color(style::p().muted).into(),
            Some(sets) => {
                // ogni set con i suoi primi sticker, scaricati quando entra in vista
                let items = sets.iter().map(|s| {
                    let id = s.set_id;
                    let faces: Element<'_, Msg> = match app.set_docs.get(&id) {
                        Some(docs) => sticker_line(app, id, 0, &docs[..docs.len().min(GRID_COLS)]).into(),
                        None => space().height(STICKER_CELL).into(),
                    };
                    let title = button(row![text(s.title.as_str()).size(style::fs(13.0)).font(BOLD), text("›").size(style::fs(13.0))].spacing(6))
                        .on_press(Msg::OpenSet(id))
                        .padding([4, 6])
                        .style(style::flat(false));
                    iced::widget::sensor(column![title, faces].spacing(2))
                        .on_show(move |_| Msg::SetShown(id))
                        .on_hide(Msg::SetHidden(id))
                        .into()
                });
                scrollable(Column::with_children(items).spacing(8)).height(Fill).width(Fill).into()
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
                        rows = rows.push(sticker_line(app, set_id, r * GRID_COLS, chunk));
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

/// Una riga di sticker del set: `first` è l'indice del primo; il click lo manda.
fn sticker_line<'a>(app: &App, set_id: i64, first: usize, medias: &[MediaRef]) -> Row<'a, Msg> {
    let mut line = Row::new().spacing(4);
    for (c, media) in medias.iter().enumerate() {
        let face: Element<'a, Msg> = preview(app, media, 72.0).unwrap_or_else(|| {
            let emoji = match media.emoji() {
                "" => "…".to_string(),
                e => e.to_string(),
            };
            container(text(emoji).size(36)).center(72).into()
        });
        line = line.push(
            button(container(face).center(76))
                .on_press(Msg::SendSticker(set_id, first + c))
                .padding(2)
                .style(style::flat(false)),
        );
    }
    line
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

fn invite<'a>(title: &str, members: i32) -> Element<'a, Msg> {
    let p = style::p();
    container(
        row![
            text(trf!("Invito a «{}» · {} membri", title, members)).color(p.link).width(Fill),
            button(text(tr("Unisciti")).size(style::fs(13.0))).on_press(Msg::Join).style(style::primary),
            button(text("✕").size(style::BODY_PX)).on_press(Msg::Cancel).style(style::flat(false)),
        ]
        .spacing(8)
        .align_y(Center),
    )
    .padding([8, 16])
    .width(Fill)
    .style(style::fill(p.header))
    .into()
}

fn settings(g: &Gui) -> Element<'_, Msg> {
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
    };
    let mut head = Row::new().spacing(8).align_y(Center);
    if g.settings_page != SettingsPage::Main {
        head = head.push(
            button(text("←").size(18))
                .on_press(Msg::Page(SettingsPage::Main))
                .padding([2, 10])
                .style(style::flat(false)),
        );
    }
    head = head
        .push(text(title).size(style::fs(22.0)).font(BOLD).width(Fill))
        .push(button(text("✕").size(style::BODY_PX)).on_press(Msg::ToggleSettings).style(style::flat(false)));
    let mut col = column![head, body].spacing(18).max_width(620);
    if !g.app.status.is_empty() {
        col = col.push(text(g.app.status.as_str()).size(style::fs(12.0)).color(p.muted));
    }
    container(scrollable(container(col).padding(28)).height(Fill))
        .width(Fill)
        .height(Fill)
        .style(style::fill(p.bg))
        .into()
}

pub(crate) fn section<'a>(title: &'static str) -> Element<'a, Msg> {
    text(title).size(style::fs(13.0)).font(BOLD).color(style::p().link).into()
}

/// un pulsante di scelta fra alternative (tema, misura, tetto)
pub(crate) fn choice<'a>(label: String, on: bool, m: Msg) -> Element<'a, Msg> {
    button(text(label)).on_press(m).padding([8, 14]).style(style::flat(on)).into()
}

/// la mia foto profilo (o l'iniziale)
fn my_photo<'a>(g: &Gui, size: f32) -> Element<'a, Msg> {
    match g.app.profile.as_ref().and_then(|p| p.photo.as_ref()) {
        Some(path) => image(image::Handle::from_path(path))
            .width(size)
            .height(size)
            .content_fit(iced::ContentFit::Cover)
            .border_radius(style::rad(size / 2.0))
            .into(),
        None => initial(&g.app.me, size),
    }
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
    let card = button(row![my_photo(g, 64.0), who.width(Fill), text("›").size(20).color(p.muted)].spacing(14).align_y(Center))
        .on_press(Msg::Page(SettingsPage::Account))
        .width(Fill)
        .padding(12)
        .style(style::flat(false));
    let entry = |icon: &'static str, label: &'static str, sub: &'static str, page: SettingsPage| -> Element<'_, Msg> {
        button(
            row![
                text(icon).size(20).width(30),
                column![text(label), text(sub).size(style::fs(12.0)).color(p.muted)].spacing(1).width(Fill),
                text("›").size(18).color(p.muted),
            ]
            .spacing(10)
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
        .push(entry("👤", tr("Il mio account"), account_sub, SettingsPage::Account))
        .push(entry("🎨", tr("Aspetto"), tr("lingua, tema, dimensione, accelerazione GPU"), SettingsPage::Appearance))
        .push(entry("🔔", tr("Notifiche"), tr("avvisi dei messaggi nuovi, online e «sta scrivendo»"), SettingsPage::Notifications))
        .push(entry("🖼", tr("Immagini e media"), tr("download automatico, miniature, misura delle foto"), SettingsPage::Media))
        .push(entry("💾", tr("Dati e archiviazione"), tr("cache e spazio su disco"), SettingsPage::Storage))
        .push(entry("💻", tr("Dispositivi"), devices_sub, SettingsPage::Devices));
    let mut list = list;
    list = list.push(entry("🌐", tr("Traduzione"), tr("traduzione dei messaggi con DeepL, Groq e altri"), SettingsPage::Translation));
    if telegram {
        list = list.push(entry("🔗", "Link", tr("t.me e tg:// dentro Rondine"), SettingsPage::Links));
    }
    column![
        container(card).style(style::pill(p.sidebar)),
        container(list).padding(4).style(style::pill(p.sidebar)),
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
    ]
    .spacing(16)
    .into()
}

fn settings_appearance(g: &Gui) -> Element<'_, Msg> {
    let p = style::p();
    let s = &g.settings;
    let omarchy_label = match style::omarchy_name() {
        Some(n) => trf!("Tema Omarchy · {}", n),
        None => tr("Tema Omarchy").into(),
    };
    // con WhatsApp lo stile segue l'ambiente in vista; senza, si sceglie
    let separate = g.two_envs() && s.per_env();
    let style_choice: Element<'_, Msg> = if separate {
        space().height(0).into()
    } else {
        column![
            section(tr("STILE")),
            row![
                choice("Telegram".into(), s.layout() == UiStyle::Telegram, Msg::SetStyle(UiStyle::Telegram)),
                choice("WhatsApp".into(), s.layout() == UiStyle::WhatsApp, Msg::SetStyle(UiStyle::WhatsApp)),
            ]
            .spacing(8),
        ]
        .spacing(14)
        .into()
    };
    column![
        section(tr("LINGUA")),
        Row::with_children(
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
        .wrap(),
        style_choice,
        section(match (separate, s.style) {
            (false, _) => tr("TEMA"),
            (true, UiStyle::Telegram) => tr("TEMA DI TELEGRAM"),
            (true, UiStyle::WhatsApp) => tr("TEMA DI WHATSAPP"),
        }),
        row![
            choice(omarchy_label, s.active_theme() == ThemeChoice::Omarchy, Msg::SetTheme(ThemeChoice::Omarchy)),
            choice(tr("Rondine scuro").into(), s.active_theme() == ThemeChoice::Rondine, Msg::SetTheme(ThemeChoice::Rondine)),
            choice(tr("Verde WhatsApp").into(), s.active_theme() == ThemeChoice::WhatsApp, Msg::SetTheme(ThemeChoice::WhatsApp)),
            choice(tr("Telegram chiaro").into(), s.active_theme() == ThemeChoice::TelegramLight, Msg::SetTheme(ThemeChoice::TelegramLight)),
            choice(tr("Nero").into(), s.active_theme() == ThemeChoice::Black, Msg::SetTheme(ThemeChoice::Black)),
            choice(tr("Grafite").into(), s.active_theme() == ThemeChoice::Graphite, Msg::SetTheme(ThemeChoice::Graphite)),
            choice(tr("Sepia").into(), s.active_theme() == ThemeChoice::Sepia, Msg::SetTheme(ThemeChoice::Sepia)),
        ]
        .spacing(8)
        .wrap(),
        section(tr("COLORE D'ACCENTO")),
        accent_choice(s.active_accent()),
        section(tr("ANGOLI")),
        row![
            choice(tr("Stondati").into(), !s.square, Msg::SetSquare(false)),
            choice(tr("Squadrati").into(), s.square, Msg::SetSquare(true)),
        ]
        .spacing(8),
        section(match (separate, s.style) {
            (false, _) => tr("DISPOSIZIONE DEI MESSAGGI"),
            (true, UiStyle::Telegram) => tr("DISPOSIZIONE DI TELEGRAM"),
            (true, UiStyle::WhatsApp) => tr("DISPOSIZIONE DI WHATSAPP"),
        }),
        row![
            choice(tr("A bolle").into(), !s.active_flat(), Msg::SetFlat(false)),
            choice(tr("Piatto").into(), s.active_flat(), Msg::SetFlat(true)),
        ]
        .spacing(8),
        section(tr("ICONE")),
        row![
            choice(tr("Vettoriali").into(), s.vettoriali, Msg::SetVectorIcons(true)),
            choice(tr("Emoji").into(), !s.vettoriali, Msg::SetVectorIcons(false)),
        ]
        .spacing(8),
        text(tr("Piatto: niente bolle, i messaggi stanno sul fondo della cronologia e i pannelli si dividono con un filo."))
            .size(style::fs(12.0))
            .color(p.muted),
        text(tr("Vettoriali: spillo e campana disegnati come le spunte, uguali su ogni sistema; Emoji: quelli del sistema."))
            .size(style::fs(12.0))
            .color(p.muted),
        text(match (separate, s.layout()) {
            _ if !s.per_env() => tr("Feed unico: stile e tema valgono per tutte le chat."),
            (false, UiStyle::Telegram) => tr("Il tema scelto vale solo per lo stile Telegram."),
            (false, UiStyle::WhatsApp) => tr("Il tema scelto vale solo per lo stile WhatsApp."),
            (true, UiStyle::Telegram) => tr("Vale solo per Telegram: WhatsApp tiene il suo."),
            (true, UiStyle::WhatsApp) => tr("Vale solo per WhatsApp: Telegram tiene il suo."),
        })
        .size(style::fs(12.0))
        .color(p.muted),
        text(tr("Con il tema Omarchy i colori seguono `omarchy theme set` mentre Rondine è aperta."))
            .size(style::fs(12.0))
            .color(p.muted),
        env_rail_choice(g),
        section(tr("SFONDO")),
        {
            let remove: Element<'_, Msg> = if s.sfondo.is_some() {
                button(text(tr("Togli")).size(style::fs(14.0)))
                    .on_press(Msg::BackdropPicked(None))
                    .padding([7, 14])
                    .style(style::flat(false))
                    .into()
            } else {
                space().into()
            };
            row![
                button(text(tr("Scegli immagine…")).size(style::fs(14.0)))
                    .on_press(Msg::PickBackdrop)
                    .padding([7, 14])
                    .style(style::primary),
                remove,
            ]
            .spacing(8)
            .align_y(Center)
        },
        row![
            text(trf!("Scurisci  {}%", format!("{:.0}", s.sfondo_scuro * 100.0))).width(style::fs(170.0)),
            iced::widget::slider(0.0..=0.85, s.sfondo_scuro, Msg::BackdropDim).step(0.05_f32),
        ]
        .spacing(12)
        .align_y(Center),
        iced::widget::toggler(s.trasparente)
            .label(tr("Trasparente: il desktop si vede sotto i pannelli (dal prossimo avvio)"))
            .text_size(style::fs(style::BODY_PX))
            .on_toggle(Msg::Trasparente),
        text(tr("Con lo sfondo i pannelli diventano traslucidi da soli. Hyprland: `windowrule = blur, class:^(rondine-gui)$` se il vetro resta netto."))
            .size(style::fs(12.0))
            .color(p.muted),
        section(tr("DIMENSIONE")),
        row![
            text(trf!("Interfaccia  {}%", format!("{:.0}", s.scale * 100.0))).width(style::fs(170.0)),
            iced::widget::slider(0.7..=1.6, s.scale, Msg::Scale).step(0.05_f32),
        ]
        .spacing(12)
        .align_y(Center),
        crate::font_view::view(g),
        section(tr("DISEGNO")),
        iced::widget::toggler(s.gpu)
            .label(tr("Accelerazione GPU: scorrimento fluido, ~115 MB invece di ~80 (al prossimo avvio)")).text_size(style::fs(style::BODY_PX))
            .on_toggle(Msg::Gpu),
    ]
    .spacing(14)
    .into()
}

/// I colori d'accento proposti (come i cerchi dei temi di Telegram)
const ACCENTS: [(u32, &str); 8] = [
    (0x3390ec, "Azzurro"),
    (0x4fae4e, "Verde"),
    (0xe5534b, "Rosso"),
    (0xf2994a, "Arancio"),
    (0xe5b800, "Giallo"),
    (0x8e6cef, "Viola"),
    (0xe56a9f, "Rosa"),
    (0x20b2aa, "Turchese"),
];

/// «Del tema» più una pastiglia per colore; quella scelta ha un segno
fn accent_choice<'a>(current: Option<u32>) -> Element<'a, Msg> {
    let p = style::p();
    let dot = |fill: Option<u32>, label: String| -> Element<'a, Msg> {
        let on = current == fill;
        let color = fill.map_or(p.muted, |c| iced::Color::from_rgb8((c >> 16) as u8, (c >> 8) as u8, c as u8));
        let mark = if on { "✓" } else { "" };
        let swatch = container(text(mark).size(style::fs(15.0)).color(iced::Color::WHITE))
            .width(32)
            .height(32)
            .align_x(Center)
            .align_y(Center)
            .style(move |_: &iced::Theme| iced::widget::container::Style {
                background: fill.map(|_| iced::Background::Color(color)),
                border: iced::Border {
                    radius: style::rad(16.0).into(),
                    width: if fill.is_none() || on { 2.0 } else { 0.0 },
                    color: if on { style::p().text } else { color },
                },
                ..Default::default()
            });
        iced::widget::tooltip(
            button(swatch).on_press(Msg::SetAccent(fill)).padding(3).style(style::flat(false)),
            container(text(label).size(style::fs(12.0))).padding([3, 8]).style(style::pill(p.sidebar)),
            iced::widget::tooltip::Position::Bottom,
        )
        .into()
    };
    Row::with_children(
        std::iter::once(dot(None, tr("Del tema").to_string()))
            .chain(ACCENTS.into_iter().map(|(c, name)| dot(Some(c), tr(name).to_string()))),
    )
    .spacing(6)
    .align_y(Center)
    .into()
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
                EnvMark::Bar => tr("Barra colorata"),
                EnvMark::Bubbles => tr("Bolle colorate"),
                EnvMark::Theme => tr("Colori del servizio (ognuno il suo tema, come separati)"),
            };
            col = col.push(
                iced::widget::toggler(g.settings.has_mark(m)).label(label).text_size(style::fs(style::BODY_PX)).on_toggle(move |on| Msg::EnvMark(m, on)),
            );
        }
        // con i colori del servizio, la disposizione si sceglie a parte
        if g.settings.has_mark(EnvMark::Theme) {
            let fixed = g.settings.layout_fixed;
            col = col.push(text(tr("Disposizione degli elementi")).size(style::fs(14.0))).push(
                row![
                    choice(tr("Come il servizio").into(), fixed.is_none(), Msg::LayoutFixed(None)),
                    choice(
                        tr("Sempre Telegram").into(),
                        fixed == Some(UiStyle::Telegram),
                        Msg::LayoutFixed(Some(UiStyle::Telegram)),
                    ),
                    choice(
                        tr("Sempre WhatsApp").into(),
                        fixed == Some(UiStyle::WhatsApp),
                        Msg::LayoutFixed(Some(UiStyle::WhatsApp)),
                    ),
                ]
                .spacing(8)
                .wrap(),
            );
        }
    } else {
        col = col.push(
            iced::widget::toggler(g.settings.env_rail)
                .label(tr("Barra a sinistra per passare da uno all'altro")).text_size(style::fs(style::BODY_PX))
                .on_toggle(Msg::EnvRail),
        );
    }
    let hint = if mixed {
        tr("Nella lista il servizio si vede dal logo sulla foto; nella chat aperta dai segni accesi qui sopra (celeste Telegram, verde WhatsApp). Account e dispositivi in queste impostazioni sono quelli dell'ultima chat aperta (Ctrl+1 Telegram, Ctrl+2 WhatsApp).")
    } else {
        tr("Senza barra: Ctrl+1 Telegram, Ctrl+2 WhatsApp. Per averli come due app separate: rondine-gui --telegram e rondine-gui --whatsapp.")
    };
    col.push(text(hint).size(style::fs(12.0)).color(style::p().muted)).into()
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
        iced::widget::toggler(s.background)
            .label(tr("Resta attiva nella barra quando chiudi la finestra")).text_size(style::fs(style::BODY_PX))
            .on_toggle(Msg::Background),
        text(tr("Una chat letta da un altro dispositivo toglie da sola la sua notifica."))
            .size(style::fs(12.0))
            .color(style::p().muted),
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
        container(usage).padding(14).style(style::pill(p.sidebar)),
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
            .style(style::pill(p.sidebar)),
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
        Some(Ok(t)) => test = test.push(text(format!("✓ {t}")).color(p.link).width(Fill)),
        Some(Err(e)) => test = test.push(text(format!("✕ {e}")).color(p.danger).width(Fill)),
        None if !c.ready() => test = test.push(text(tr("inserisci prima la chiave")).size(style::fs(12.0)).color(p.muted)),
        None => {}
    }
    col.push(section(tr("TRADURRE IN")))
        .push(targets)
        .push(test)
        .push(section(tr("PRIVACY")))
        .push(
            text(tr("I messaggi da tradurre vengono inviati al servizio scelto, solo quando premi «🌐 Traduci» o nelle chat a traduzione automatica (si attiva dalla scheda della chat). La chiave resta in ~/.config/rondine/translate.conf, leggibile solo da te."))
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
        text(tr("⭐ Messaggi importanti")).size(style::fs(20.0)).font(BOLD).width(Fill),
        button(text("✕").size(style::BODY_PX)).on_press(Msg::ShowStarred(false)).style(style::flat(false)),
    ]
    .align_y(Center);
    let body: Element<'_, Msg> = if list.is_empty() {
        text(tr("Nessun messaggio importante: aprine uno e premi «⭐ Importante» nelle sue azioni."))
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
                button(container(card).padding([8, 12]).style(style::bubble(false, false, true)))
                    .on_press(Msg::OpenStarred(s.chat, s.id))
                    .padding(0)
                    .width(Fill)
                    .style(|_: &iced::Theme, _| button::Style::default()),
                button(text("✕").size(12)).on_press(Msg::Unstar(s.chat, s.id)).style(style::flat(false)),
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
        .style(style::fill(p.bg))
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
        button(text("✕").size(style::BODY_PX)).on_press(Msg::ToggleInfo).style(style::flat(false)),
    ]
    .align_y(Center);
    let face = column![
        avatar(app, chat, 96.0),
        text(chat.name.as_str()).size(style::fs(20.0)).font(BOLD).align_x(Center),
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
                details = details.push(text(tr("🚫 Hai bloccato questo utente")).size(style::fs(13.0)).color(p.danger));
            }
        }
    }

    // azioni: blocco (solo utenti veri, non i Messaggi salvati) ed eliminazione
    let act = |label: String, color: iced::Color, m: Msg| {
        button(text(label).color(color))
            .on_press(m)
            .width(Fill)
            .padding([8, 12])
            .style(style::flat(false))
    };
    let mut acts = Column::new().spacing(2);
    if let Some(i) = info.filter(|i| user && !i.me) {
        let (label, m) = if i.blocked {
            (tr("✅ Sblocca utente"), Msg::AskBlock(false))
        } else {
            (tr("🚫 Blocca utente"), Msg::AskBlock(true))
        };
        acts = acts.push(act(label.into(), p.text, m));
    }
    let del_label = if user {
        tr("🗑 Elimina chat")
    } else if chat.broadcast {
        tr("🚪 Abbandona canale")
    } else {
        tr("🚪 Esci dal gruppo")
    };
    acts = acts.push(act(del_label.into(), p.danger, Msg::AskDeleteChat));
    let auto_tr = iced::widget::toggler(app.translate.is_auto(chat.peer_id))
        .label(tr("🌐 Traduci da solo i messaggi di questa chat")).text_size(style::fs(style::BODY_PX))
        .on_toggle(Msg::AutoTranslate);
    let mute = iced::widget::toggler(!chat.muted)
        .label(tr("🔔 Notifiche"))
        .on_toggle(|on| Msg::ChatDo(chat.peer_id, model::ChatAction::Mute(!on)));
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
        text(tr("⏱ Messaggi effimeri")).size(style::fs(14.0)),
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
            .padding([4, 10])
            .style(style::flat(g.info_tab == t))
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

    let sep = || container(space()).width(Fill).height(1).style(style::fill(p.selected));
    let body = column![top, face, details, sep(), mute, acts, auto_tr, ephemeral, sep(), tabs, shared]
        .spacing(14)
        .padding(iced::Padding::new(18.0).right(24.0));
    container(scrollable(body).height(Fill))
        .width(if side { Length::Fixed(INFO_W) } else { Length::Fill })
        .height(Fill)
        .style(style::fill(p.sidebar))
        .into()
}

/// i commenti di un post di canale, come il thread di Telegram Desktop
fn comments_panel(g: &Gui, side: bool) -> Element<'_, Msg> {
    let p = style::p();
    let Some((_, _, res)) = &g.app.comments else {
        return space().into();
    };
    let top = row![
        text(tr("Commenti")).size(16).font(BOLD).width(Fill),
        button(text("✕")).on_press(Msg::CloseComments).style(style::flat(false)),
    ]
    .align_y(Center);
    let list: Element<'_, Msg> = match res {
        None => text(tr("carico i commenti…")).size(12).color(p.muted).into(),
        Some(Err(e)) => text(e.as_str()).size(12).color(p.danger).into(),
        Some(Ok(c)) if c.rows.is_empty() => text(tr("Ancora nessun commento")).size(12).color(p.muted).into(),
        Some(Ok(c)) => Column::with_children(c.rows.iter().map(|r| {
            let who = if r.outgoing { tr("Tu") } else { r.from.as_str() };
            let time = local(g, r.date).map(|z| z.strftime("%H:%M").to_string()).unwrap_or_default();
            container(
                column![
                    row![text(who).size(13).font(BOLD).color(p.link).width(Fill), text(time).size(11).color(p.muted)],
                    body(g, r),
                ]
                .spacing(2),
            )
            .width(Fill)
            .padding([6, 10])
            .style(style::bubble(r.outgoing, false, true))
            .into()
        }))
        .spacing(6)
        .into(),
    };
    let ready = matches!(res, Some(Ok(_)));
    let mut input = iced::widget::text_input(tr("Scrivi un commento…"), &g.comment_draft).padding(8);
    let mut send = button(text("➤")).style(style::flat(false));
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
        .style(style::fill(p.sidebar))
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
    let mut rows = Column::new().spacing(3);
    for chunk in items.chunks(3) {
        let mut line = Row::new().spacing(3);
        for it in chunk {
            let r = &it.row;
            let (media, video) = match &r.kind {
                RowKind::Photo { media, .. } => (media, false),
                RowKind::Video { media, .. } => (media, true),
                _ => continue,
            };
            let thumb: Element<'a, Msg> = match app.previews.get(media.key()) {
                Some(path) => image(image::Handle::from_path(path))
                    .width(SHARED_PX)
                    .height(SHARED_PX)
                    .content_fit(iced::ContentFit::Cover)
                    .border_radius(style::rad(4.0))
                    .into(),
                None => container(text(if video { "🎥" } else { "🖼" }).size(28))
                    .center(SHARED_PX)
                    .style(style::pill(p.bubble_in))
                    .into(),
            };
            let cell: Element<'a, Msg> = if video {
                let play = container(text("▶").size(16).color(iced::Color::WHITE))
                    .padding([4, 9])
                    .style(style::pill(iced::Color::from_rgba(0.0, 0.0, 0.0, 0.55)));
                iced::widget::stack![thumb, container(play).center(SHARED_PX)].into()
            } else {
                thumb
            };
            let msg = if video { Msg::Play(r.id) } else { Msg::View(r.id) };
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
    let (icon, name, extra, action): (&str, String, String, Option<(&str, Msg)>) = match &r.kind {
        RowKind::Doc { name, size, .. } => (
            "📄",
            name.clone(),
            size.map(|s| model::fmt_size(s as f64)).unwrap_or_default(),
            Some((tr("Salva"), Msg::Save(r.id))),
        ),
        RowKind::Audio { voice: true, seconds, .. } => (
            "🎤",
            author(&g.app, r).to_string(),
            model::fmt_secs(*seconds),
            Some(("▶", Msg::Play(r.id))),
        ),
        RowKind::Audio { name, seconds, .. } => {
            ("🎵", name.clone(), model::fmt_secs(*seconds), Some(("▶", Msg::Play(r.id))))
        }
        RowKind::Video { round, seconds, .. } => (
            if *round { "📹" } else { "🎥" },
            if *round { author(&g.app, r).to_string() } else { tr("Video").into() },
            model::fmt_secs(*seconds),
            Some(("▶", Msg::Play(r.id))),
        ),
        RowKind::Photo { .. } => ("🖼", tr("Foto").into(), String::new(), Some((tr("Apri"), Msg::View(r.id)))),
        other => ("💬", other.summary(), String::new(), None),
    };
    let sub = [extra, when].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
    let mut line = row![
        text(icon).size(22),
        column![
            text(ellipsize(&name, scaled_chars(34))).wrapping(text::Wrapping::None),
            text(sub).size(style::fs(11.0)).color(p.muted),
        ]
        .spacing(2)
        .width(Fill),
    ]
    .spacing(10)
    .align_y(Center);
    if let Some((label, m)) = action {
        line = line.push(button(text(label).size(style::fs(12.0))).on_press(m).padding([4, 10]).style(style::primary));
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
    let card = container(card).padding(22).max_width(440).style(move |_: &iced::Theme| {
        iced::widget::container::Style {
            background: Some(iced::Background::Color(p.sidebar)),
            text_color: Some(p.text),
            border: iced::border::rounded(style::rad(14.0)),
            ..Default::default()
        }
    });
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
                button(text("✕").size(style::BODY_PX)).on_press(Msg::Cancel).style(style::flat(false)),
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
    .style(style::fill(p.bg))
    .into()
}
