//! Icone vettoriali dell'interfaccia: spillo e campana silenziata. Un solo
//! tratto, dello stesso spessore delle spunte (`marks`), così restano nitide a
//! 12-16 px invece di dipendere dall'emoji del sistema, che cambia forma e
//! colore da un computer all'altro.

use std::sync::OnceLock;

use iced::widget::svg;
use iced::Element;

/// Lato del viewBox comune a tutte le icone.
const VIEW: f32 = 24.0;

/// Spessore del tratto nel viewBox: a 12 px diventa 1 px, come le spunte.
const STROKE: f32 = 2.0;

/// Spillo da bacheca: testa a punta e gambo.
const PIN: &str = r#"<path d="M9 3h6v5l3 3v2H6v-2l3-3z"/><path d="M12 13v8"/>"#;

/// Campana sbarrata: notifiche spente.
const BELL_OFF: &str = r#"<path d="M6 16.5V11a6 6 0 0 1 12 0v5.5"/><path d="M4 16.5h16"/><path d="M10 20a2.2 2.2 0 0 0 4 0"/><path d="M3.5 3.5l17 17"/>"#;

/// I due documenti SVG, costruiti una volta sola.
struct Handles {
    pin: svg::Handle,
    bell_off: svg::Handle,
}

/// Restituisce i documenti di spillo e campana, creati alla prima chiamata.
/// Input: nessuno. Output: riferimento statico ai due handle.
/// Effetti: inizializza la `OnceLock` una sola volta.
fn handles() -> &'static Handles {
    static HANDLES: OnceLock<Handles> = OnceLock::new();
    HANDLES.get_or_init(|| Handles {
        pin: document(PIN),
        bell_off: document(BELL_OFF),
    })
}

/// Avvolge i percorsi in un documento SVG tinto dal colore del widget.
/// Input: i percorsi dell'icona. Output: handle del documento.
/// Effetti: nessuno.
fn document(paths: &str) -> svg::Handle {
    let xml = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {VIEW} {VIEW}"><g fill="none" stroke="#000" stroke-width="{STROKE}" stroke-linecap="round" stroke-linejoin="round">{paths}</g></svg>"##
    );
    svg::Handle::from_memory(xml.into_bytes())
}

/// Un'icona quadrata del lato dato, nel colore dato.
/// Input: handle del documento, colore, lato in pixel.
/// Output: l'elemento SVG. Effetti: nessuno.
fn icon<'a, Message: 'a>(handle: &svg::Handle, color: iced::Color, size: f32) -> Element<'a, Message> {
    svg(handle.clone())
        .width(size)
        .height(size)
        .style(move |_theme, _status| svg::Style { color: Some(color) })
        .into()
}

/// Lo spillo delle chat fissate.
/// Input: colore, lato in pixel. Output: l'elemento. Effetti: nessuno.
pub fn pin<'a, Message: 'a>(color: iced::Color, size: f32) -> Element<'a, Message> {
    icon(&handles().pin, color, size)
}

/// La campana sbarrata delle chat silenziate.
/// Input: colore, lato in pixel. Output: l'elemento. Effetti: nessuno.
pub fn bell_off<'a, Message: 'a>(color: iced::Color, size: f32) -> Element<'a, Message> {
    icon(&handles().bell_off, color, size)
}
