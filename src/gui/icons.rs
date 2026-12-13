//! Icone vettoriali SVG per la GUI, costruite una volta sola in `OnceLock`
//! e tinte col colore del tema attivo. Sostituiscono emoji e simboli Unicode
//! sparsi nell'interfaccia, con tratto uniforme e allineamento ottico pulito.

use iced::widget::svg;
use iced::{Color, Element};
use std::sync::OnceLock;

/// Dimensione del viewBox quadrato comune a tutte le icone.
const VIEWBOX: f32 = 24.0;

/// Spessore del tratto nel viewBox 24x24 (stile Lucide/Phosphor).
const STROKE: f32 = 1.85;

/// Tutte le icone vettoriali usate nell'interfaccia.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum Icon {
    Settings = 0,
    Search,
    Star,
    StarFilled,
    Info,
    Close,
    Back,
    ChevronRight,
    Archive,
    Status,
    Group,
    Channel,
    Pin,
    Bell,
    BellOff,
    Paperclip,
    Smile,
    Send,
    Play,
    Image,
    Video,
    File,
    Mic,
    Music,
    Download,
    Upload,
    Clock,
    Reply,
    Forward,
    Edit,
    Copy,
    Globe,
    Trash,
    Comment,
    Unread,
    Ban,
    CheckCircle,
    Check,
    LogOut,
    User,
    Palette,
    HardDrive,
    Monitor,
    Link,
    Grid,
    MapPin,
    BarChart,
    Contact,
    Alert,
    Chats,
    Sliders,
    Panel,
    ArrowUp,
    More,
    Phone,
    PhoneOff,
    MicOff,
}

impl Icon {
    /// Numero totale di icone nell'enum (usato per la tabella statica).
    const COUNT: usize = 57;

    /// Tutte le varianti nell'ordine dell'indice `repr(usize)`.
    const ALL: [Icon; Self::COUNT] = [
        Icon::Settings,
        Icon::Search,
        Icon::Star,
        Icon::StarFilled,
        Icon::Info,
        Icon::Close,
        Icon::Back,
        Icon::ChevronRight,
        Icon::Archive,
        Icon::Status,
        Icon::Group,
        Icon::Channel,
        Icon::Pin,
        Icon::Bell,
        Icon::BellOff,
        Icon::Paperclip,
        Icon::Smile,
        Icon::Send,
        Icon::Play,
        Icon::Image,
        Icon::Video,
        Icon::File,
        Icon::Mic,
        Icon::Music,
        Icon::Download,
        Icon::Upload,
        Icon::Clock,
        Icon::Reply,
        Icon::Forward,
        Icon::Edit,
        Icon::Copy,
        Icon::Globe,
        Icon::Trash,
        Icon::Comment,
        Icon::Unread,
        Icon::Ban,
        Icon::CheckCircle,
        Icon::Check,
        Icon::LogOut,
        Icon::User,
        Icon::Palette,
        Icon::HardDrive,
        Icon::Monitor,
        Icon::Link,
        Icon::Grid,
        Icon::MapPin,
        Icon::BarChart,
        Icon::Contact,
        Icon::Alert,
        Icon::Chats,
        Icon::Sliders,
        Icon::Panel,
        Icon::ArrowUp,
        Icon::More,
        Icon::Phone,
        Icon::PhoneOff,
        Icon::MicOff,
    ];

    /// Corpo SVG interno (`<path>`, `<circle>`, …) e se l'icona è piena (`true`)
    /// oppure a tratto (`false`).
    fn spec(self) -> (&'static str, bool) {
        match self {
            Icon::Settings => (
                r#"<circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06A1.65 1.65 0 0 0 4.68 15a1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06A1.65 1.65 0 0 0 9 4.68a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06A1.65 1.65 0 0 0 19.4 9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z"/>"#,
                false,
            ),
            Icon::Search => (
                r#"<circle cx="11" cy="11" r="7.5"/><path d="M20.5 20.5l-4.2-4.2"/>"#,
                false,
            ),
            Icon::Star => (
                r#"<polygon points="12 2.6 14.9 8.5 21.4 9.4 16.7 14 17.8 20.5 12 17.4 6.2 20.5 7.3 14 2.6 9.4 9.1 8.5 12 2.6"/>"#,
                false,
            ),
            Icon::StarFilled => (
                r#"<polygon points="12 2.6 14.9 8.5 21.4 9.4 16.7 14 17.8 20.5 12 17.4 6.2 20.5 7.3 14 2.6 9.4 9.1 8.5 12 2.6"/>"#,
                true,
            ),
            Icon::Info => (
                r##"<circle cx="12" cy="12" r="9.5"/><path d="M12 16v-4.5"/><circle cx="12" cy="8" r="0.6" fill="#000"/>"##,
                false,
            ),
            Icon::Close => (r#"<path d="M18 6L6 18"/><path d="M6 6l12 12"/>"#, false),
            Icon::Back => (r#"<path d="M19 12H5"/><path d="M11 6l-6 6 6 6"/>"#, false),
            Icon::ChevronRight => (r#"<path d="M9 6l6 6-6 6"/>"#, false),
            Icon::Archive => (
                r#"<rect x="3" y="4" width="18" height="4.5" rx="1.2"/><path d="M5 8.5V19a1.5 1.5 0 0 0 1.5 1.5h11A1.5 1.5 0 0 0 19 19V8.5"/><path d="M10 13h4"/>"#,
                false,
            ),
            Icon::Status => (
                r#"<path d="M12 3a9 9 0 0 1 7.8 4.5"/><path d="M21 12a9 9 0 0 1-4.5 7.8"/><path d="M12 21a9 9 0 0 1-7.8-4.5"/><path d="M3 12a9 9 0 0 1 4.5-7.8"/><circle cx="12" cy="12" r="3"/>"#,
                false,
            ),
            Icon::Group => (
                r#"<path d="M16.5 20v-1.5a3.5 3.5 0 0 0-3.5-3.5H7a3.5 3.5 0 0 0-3.5 3.5V20"/><circle cx="10" cy="8" r="3.5"/><path d="M21 20v-1.5a3.5 3.5 0 0 0-2.5-3.35"/><path d="M15.5 4.7a3.5 3.5 0 0 1 0 6.6"/>"#,
                false,
            ),
            Icon::Channel => (
                r#"<path d="M3 11v2a1 1 0 0 0 1 1h2.5l6.5 4.5V5.5L6.5 10H4a1 1 0 0 0-1 1z"/><path d="M16.5 8.5a4.5 4.5 0 0 1 0 7"/><path d="M19.2 6a8 8 0 0 1 0 12"/>"#,
                false,
            ),
            Icon::Pin => (
                r#"<path d="M12 17v5"/><path d="M9 10.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-.76a2 2 0 0 0-1.11-1.79l-1.78-.9A2 2 0 0 1 15 10.76V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H8a2 2 0 0 0 0 4 1 1 0 0 1 1 1z"/>"#,
                false,
            ),
            Icon::Bell => (
                r#"<path d="M6 9a6 6 0 0 1 12 0c0 4.5 1.8 6 2.5 7H3.5C4.2 15 6 13.5 6 9z"/><path d="M9.7 20a2.5 2.5 0 0 0 4.6 0"/>"#,
                false,
            ),
            Icon::BellOff => (
                r#"<path d="M8.7 4A6 6 0 0 1 18 9c0 2.7.7 4.4 1.4 5.5"/><path d="M6.3 6.3A6 6 0 0 0 6 9c0 4.5-1.8 6-2.5 7h12.5"/><path d="M9.7 20a2.5 2.5 0 0 0 4.6 0"/><path d="M3 3l18 18"/>"#,
                false,
            ),
            Icon::Paperclip => (
                r#"<path d="M21 11.5l-8.8 8.8a5.2 5.2 0 0 1-7.4-7.4l9.2-9.2a3.5 3.5 0 0 1 5 5l-9.2 9.2a1.8 1.8 0 0 1-2.5-2.5l8.1-8.1"/>"#,
                false,
            ),
            Icon::Smile => (
                r##"<circle cx="12" cy="12" r="9.5"/><path d="M8.5 14.5a4.5 4.5 0 0 0 7 0"/><circle cx="9" cy="9.8" r="0.9" fill="#000"/><circle cx="15" cy="9.8" r="0.9" fill="#000"/>"##,
                false,
            ),
            Icon::Send => (
                r#"<path d="M21.4 3.4a.8.8 0 0 0-.9-.2L3.2 10.3a.8.8 0 0 0 .1 1.5l6.6 2.2 2.2 6.6a.8.8 0 0 0 1.5.1l7.1-17.3a.8.8 0 0 0-.3-.9zM10.8 13.2l7.4-7.4-5.2 12.6-2.2-5.2z"/>"#,
                true,
            ),
            Icon::Play => (
                r#"<path d="M7.5 5.4a1.2 1.2 0 0 1 1.8-1l10.6 6.6a1.2 1.2 0 0 1 0 2L9.3 19.6a1.2 1.2 0 0 1-1.8-1V5.4z"/>"#,
                true,
            ),
            Icon::Image => (
                r#"<rect x="3" y="4" width="18" height="16" rx="2.5"/><circle cx="8.8" cy="9.2" r="1.4"/><path d="M21 15.5l-4.5-4.5a1.5 1.5 0 0 0-2.1 0L6.5 19"/>"#,
                false,
            ),
            Icon::Video => (
                r#"<rect x="2.5" y="6" width="13.5" height="12" rx="2.2"/><path d="M16 10.2l4.8-2.8a.8.8 0 0 1 1.2.7v7.8a.8.8 0 0 1-1.2.7L16 13.8"/>"#,
                false,
            ),
            Icon::File => (
                r#"<path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z"/><path d="M14 3v5h5"/><path d="M9 13h6"/><path d="M9 17h4"/>"#,
                false,
            ),
            Icon::Mic => (
                r#"<rect x="9" y="3" width="6" height="10.5" rx="3"/><path d="M5.5 11.5a6.5 6.5 0 0 0 13 0"/><path d="M12 18v3"/><path d="M9 21h6"/>"#,
                false,
            ),
            Icon::Music => (
                r#"<path d="M9 18V6l11-2v12"/><circle cx="6.5" cy="18" r="2.5"/><circle cx="17.5" cy="16" r="2.5"/>"#,
                false,
            ),
            Icon::Download => (
                r#"<path d="M12 4v11"/><path d="M7.5 10.5L12 15l4.5-4.5"/><path d="M4 19h16"/>"#,
                false,
            ),
            Icon::Upload => (
                r#"<path d="M12 15V4"/><path d="M7.5 8.5L12 4l4.5 4.5"/><path d="M4 19h16"/>"#,
                false,
            ),
            Icon::Clock => (
                r#"<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3.2 2"/>"#,
                false,
            ),
            Icon::Reply => (
                r#"<path d="M9 14L4 9l5-5"/><path d="M20 20v-6a5 5 0 0 0-5-5H4"/>"#,
                false,
            ),
            Icon::Forward => (
                r#"<path d="M15 14l5-5-5-5"/><path d="M4 20v-6a5 5 0 0 1 5-5h11"/>"#,
                false,
            ),
            Icon::Edit => (
                r#"<path d="M16.5 3.5a2.1 2.1 0 0 1 3 3L7 19l-4 1 1-4z"/>"#,
                false,
            ),
            Icon::Copy => (
                r#"<rect x="9" y="9" width="11" height="11" rx="2"/><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/>"#,
                false,
            ),
            Icon::Globe => (
                r#"<circle cx="12" cy="12" r="9"/><path d="M3 12h18"/><path d="M12 3a13.5 13.5 0 0 1 0 18"/><path d="M12 3a13.5 13.5 0 0 0 0 18"/>"#,
                false,
            ),
            Icon::Trash => (
                r#"<path d="M4 7h16"/><path d="M9 7V4.5A1.5 1.5 0 0 1 10.5 3h3A1.5 1.5 0 0 1 15 4.5V7"/><path d="M6 7l1 12.5A1.5 1.5 0 0 0 8.5 21h7a1.5 1.5 0 0 0 1.5-1.5L18 7"/><path d="M10 11v6"/><path d="M14 11v6"/>"#,
                false,
            ),
            Icon::Comment => (
                r#"<path d="M20 14a2 2 0 0 1-2 2H8l-4 4V6a2 2 0 0 1 2-2h12a2 2 0 0 1 2 2z"/>"#,
                false,
            ),
            Icon::Unread => (r#"<circle cx="12" cy="12" r="5"/>"#, true),
            Icon::Ban => (
                r#"<circle cx="12" cy="12" r="9"/><path d="M5.6 5.6l12.8 12.8"/>"#,
                false,
            ),
            Icon::CheckCircle => (
                r#"<circle cx="12" cy="12" r="9"/><path d="M8.5 12.3l2.3 2.3 4.7-5"/>"#,
                false,
            ),
            Icon::Check => (r#"<path d="M5 12.5l4.5 4.5L19 7.5"/>"#, false),
            Icon::LogOut => (
                r#"<path d="M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4"/><path d="M16 17l5-5-5-5"/><path d="M21 12H9"/>"#,
                false,
            ),
            Icon::User => (
                r#"<circle cx="12" cy="8" r="4"/><path d="M4.5 20a7.5 7.5 0 0 1 15 0"/>"#,
                false,
            ),
            Icon::Palette => (
                r##"<path d="M12 3a9 9 0 1 0 0 18h1.5a2.5 2.5 0 0 0 0-5H12a2 2 0 0 1 0-4h4.5A4.5 4.5 0 0 0 21 7.5 9 9 0 0 0 12 3z"/><circle cx="7.5" cy="10.5" r="1" fill="#000"/><circle cx="10.5" cy="7" r="1" fill="#000"/><circle cx="15" cy="7.5" r="1" fill="#000"/>"##,
                false,
            ),
            Icon::HardDrive => (
                r##"<rect x="3" y="13" width="18" height="7" rx="2"/><path d="M5.5 13L7.8 6a2 2 0 0 1 1.9-1.4h4.6a2 2 0 0 1 1.9 1.4l2.3 7"/><circle cx="16.5" cy="16.5" r="0.8" fill="#000"/><circle cx="13" cy="16.5" r="0.8" fill="#000"/>"##,
                false,
            ),
            Icon::Monitor => (
                r#"<rect x="3" y="4" width="18" height="12.5" rx="2"/><path d="M8.5 20.5h7"/><path d="M12 16.5v4"/>"#,
                false,
            ),
            Icon::Link => (
                r#"<path d="M10 13a5 5 0 0 0 7.1 0l2.2-2.2a5 5 0 0 0-7.1-7.1l-1.2 1.2"/><path d="M14 11a5 5 0 0 0-7.1 0L4.7 13.2a5 5 0 0 0 7.1 7.1l1.2-1.2"/>"#,
                false,
            ),
            Icon::Grid => (
                r#"<rect x="3.5" y="3.5" width="7" height="7" rx="1.5"/><rect x="13.5" y="3.5" width="7" height="7" rx="1.5"/><rect x="3.5" y="13.5" width="7" height="7" rx="1.5"/><rect x="13.5" y="13.5" width="7" height="7" rx="1.5"/>"#,
                false,
            ),
            Icon::MapPin => (
                r#"<path d="M12 21s-6.5-5.6-6.5-11a6.5 6.5 0 1 1 13 0c0 5.4-6.5 11-6.5 11z"/><circle cx="12" cy="10" r="2.2"/>"#,
                false,
            ),
            Icon::BarChart => (
                r#"<path d="M6 20v-7"/><path d="M12 20V5"/><path d="M18 20v-11"/>"#,
                false,
            ),
            Icon::Contact => (
                r#"<rect x="4" y="3" width="16" height="18" rx="2"/><circle cx="12" cy="9.5" r="2.5"/><path d="M8 17a4 4 0 0 1 8 0"/>"#,
                false,
            ),
            Icon::Chats => (r#"<path d="M20 12a8 8 0 0 1-11.6 7.1L4 20l1-4.2A8 8 0 1 1 20 12z"/>"#, false),
            Icon::Sliders => (
                r#"<path d="M4 7h9M17 7h3M4 17h3M11 17h9"/><circle cx="15" cy="7" r="2"/><circle cx="9" cy="17" r="2"/>"#,
                false,
            ),
            Icon::Panel => (r#"<rect x="3" y="4" width="18" height="16" rx="3"/><path d="M15 4v16"/>"#, false),
            Icon::ArrowUp => (r#"<path d="M12 19V5"/><path d="M6 11l6-6 6 6"/>"#, false),
            Icon::More => (
                r#"<circle cx="5" cy="12" r="1.8"/><circle cx="12" cy="12" r="1.8"/><circle cx="19" cy="12" r="1.8"/>"#,
                true,
            ),
            Icon::Alert => (
                r##"<path d="M12 8v5"/><circle cx="12" cy="16.5" r="0.9" fill="#000"/>"##,
                false,
            ),
            Icon::Phone => (
                r#"<path d="M22 16.92v3a2 2 0 0 1-2.18 2 19.79 19.79 0 0 1-8.63-3.07 19.5 19.5 0 0 1-6-6 19.79 19.79 0 0 1-3.07-8.67A2 2 0 0 1 4.11 2h3a2 2 0 0 1 2 1.72 12.84 12.84 0 0 0 .7 2.81 2 2 0 0 1-.45 2.11L8.09 9.91a16 16 0 0 0 6 6l1.27-1.27a2 2 0 0 1 2.11-.45 12.84 12.84 0 0 0 2.81.7A2 2 0 0 1 22 16.92z"/>"#,
                false,
            ),
            Icon::PhoneOff => (
                r#"<path d="M10.68 13.31a16 16 0 0 0 3.41 2.6l1.27-1.27a2 2 0 0 1 2.11-.45 12.84 12.84 0 0 0 2.81.7 2 2 0 0 1 1.72 2v3a2 2 0 0 1-2.18 2 19.79 19.79 0 0 1-8.63-3.07 19.42 19.42 0 0 1-3.33-2.67m-2.67-3.34a19.79 19.79 0 0 1-3.07-8.63A2 2 0 0 1 4.11 2h3a2 2 0 0 1 2 1.72 12.84 12.84 0 0 0 .7 2.81 2 2 0 0 1-.45 2.11L8.09 9.91"/><path d="M22 2L2 22"/>"#,
                false,
            ),
            Icon::MicOff => (
                r#"<path d="M2 2l20 20"/><path d="M18.89 13.23A7.12 7.12 0 0 0 19 12v-2"/><path d="M5 10v2a7 7 0 0 0 12 5"/><path d="M15 9.34V5a3 3 0 0 0-5.68-1.33"/><path d="M9 9v3a3 3 0 0 0 5.12 2.12"/><path d="M12 19v3"/><path d="M9 22h6"/>"#,
                false,
            ),
        }
    }
}

/// Costruisce il documento SVG per una singola icona.
fn build_svg(kind: Icon) -> String {
    let (body, filled) = kind.spec();
    if filled {
        format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {VIEWBOX} {VIEWBOX}"><g fill="#000">{body}</g></svg>"##
        )
    } else {
        format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {VIEWBOX} {VIEWBOX}"><g fill="none" stroke="#000" stroke-width="{STROKE}" stroke-linecap="round" stroke-linejoin="round">{body}</g></svg>"##
        )
    }
}

/// Tabella statica degli handle SVG, inizializzata una sola volta.
fn handles() -> &'static [svg::Handle] {
    static HANDLES: OnceLock<Vec<svg::Handle>> = OnceLock::new();
    HANDLES.get_or_init(|| {
        Icon::ALL
            .iter()
            .map(|&kind| svg::Handle::from_memory(build_svg(kind).into_bytes()))
            .collect()
    })
}

/// Elemento vettoriale quadrato `size × size`, tinto con `color`.
/// Input: icona, colore, dimensione in pixel. Output: `Element` pronto per la UI.
/// Effetti: inizializza la cache statica alla prima chiamata.
pub fn icon<'a, Message: 'a>(kind: Icon, color: Color, size: f32) -> Element<'a, Message> {
    let handle = handles()[kind as usize].clone();
    svg(handle)
        .width(size)
        .height(size)
        .style(move |_theme, _status| svg::Style { color: Some(color) })
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_icons_produce_valid_svg_and_match_indices() {
        assert_eq!(Icon::ALL.len(), Icon::COUNT);
        for (idx, kind) in Icon::ALL.into_iter().enumerate() {
            assert_eq!(kind as usize, idx);
            let xml = build_svg(kind);
            assert!(xml.starts_with("<svg "));
            assert!(xml.ends_with("</svg>"));
            assert!(xml.contains("viewBox=\"0 0 24 24\""));
        }
    }
}
