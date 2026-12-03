//! Lo sfondo della finestra: l'immagine scelta dall'utente, ridotta e sfocata
//! una volta sola, tenuta in cache perché `view` la chiede a ogni frame.

use std::path::{Path, PathBuf};
use std::sync::RwLock;

use iced::widget::image as widget_image;

/// lato massimo, in pixel, dell'immagine che finisce in memoria: più grande
/// della finestra più grande, più piccola di una foto intera
const MAX_W: u32 = 1600;

/// quanto è larga l'immagine ridotta da cui si riparte per la sfocatura
const SMALL_W: u32 = 120;

/// l'handle dell'ultima immagine caricata e da quale file viene
static CACHE: RwLock<Option<(PathBuf, widget_image::Handle)>> = RwLock::new(None);

/// L'immagine di sfondo pronta da disegnare: ridotta, sfocata e memorizzata.
/// Input: il percorso del file scelto. Output: l'handle, o `None` se il file
/// non c'è o non è un'immagine. Effetti: legge il disco la prima volta sola.
pub fn handle(path: &Path) -> Option<widget_image::Handle> {
    if let Ok(g) = CACHE.read() {
        if let Some((p, h)) = g.as_ref() {
            if p == path {
                return Some(h.clone());
            }
        }
    }
    let h = load(path)?;
    if let Ok(mut g) = CACHE.write() {
        *g = Some((path.to_path_buf(), h.clone()));
    }
    Some(h)
}

/// Sfoca di nuovo al cambio di file: la cache tiene un solo sfondo.
/// Input: nessuno. Output: nessuno. Effetti: svuota la cache.
pub fn forget() {
    if let Ok(mut g) = CACHE.write() {
        *g = None;
    }
}

/// Carica, rimpicciolisce e sfoca lo sfondo.
/// Input: il percorso del file. Output: l'handle RGBA, o `None`.
/// Effetti: nessuno sul disco.
fn load(path: &Path) -> Option<widget_image::Handle> {
    let img = ::image::open(path).ok()?;
    // ridurre a un francobollo e riallargare con un filtro morbido è il modo
    // più corto per una sfocatura che non costa niente a ogni avvio
    let small = img.thumbnail(SMALL_W, u32::MAX);
    let (w, h) = (img.width().max(1), img.height().max(1));
    let scale = (MAX_W as f32 / w as f32).min(1.0);
    let out = small.resize_exact(
        ((w as f32 * scale) as u32).max(1),
        ((h as f32 * scale) as u32).max(1),
        ::image::imageops::FilterType::Triangle,
    );
    let rgba = out.to_rgba8();
    Some(widget_image::Handle::from_rgba(rgba.width(), rgba.height(), rgba.into_raw()))
}
