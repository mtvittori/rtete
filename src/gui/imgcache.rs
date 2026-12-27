//! Cache in memoria delle immagini già decodificate (miniature, foto
//! profilo, anteprime).
//!
//! Con `Handle::from_path` iced rilegge e ridecodifica il file ogni volta che
//! l'immagine torna a vedersi (scroll, cambio chat), e lo fa mentre disegna.
//! Qui la decodifica si fa una volta sola, su un thread a parte, e il
//! risultato (RGBA, lato massimo `MAX_SIDE`) resta in memoria finché ci sta
//! nel tetto; i meno usati di recente escono per primi.
//!
//! Finché un file non è decodificato si usa `from_path` come prima: niente
//! buchi, e alla vista dopo subentra la copia in cache.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Mutex, OnceLock};
use std::time::SystemTime;

use iced::widget::image::Handle;

/// lato massimo della copia in memoria: la bolla più larga (600 px) a scala 1,6
const MAX_SIDE: u32 = 1024;
/// tetto normale e con «poche risorse»
const BUDGET: u64 = 128 * 1024 * 1024;
const BUDGET_LOW: u64 = 32 * 1024 * 1024;

/// stesso file finché non cambiano data e misura (miniatura rimpiazzata)
/// percorso, data e misura del file, lato massimo della decodifica
type Key = (PathBuf, SystemTime, u64, u32);

struct Entry {
    handle: Handle,
    bytes: u64,
    used: u64,
}

#[derive(Default)]
struct Cache {
    map: HashMap<Key, Entry>,
    pending: HashSet<Key>,
    failed: HashSet<Key>,
    bytes: u64,
    clock: u64,
}

static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();
static QUEUE: OnceLock<mpsc::Sender<Key>> = OnceLock::new();
static LIMIT: AtomicU64 = AtomicU64::new(BUDGET);
/// avvisa l'interfaccia che una decodifica è finita (vedi `done`)
static DONE: Mutex<Option<tokio::sync::mpsc::Sender<()>>> = Mutex::new(None);

/// Un segnale ogni volta che finisce una decodifica: l'interfaccia si
/// ridisegna e le miniature in attesa compaiono (anche senza altri eventi).
pub fn done() -> impl iced::futures::Stream<Item = ()> {
    let (tx, rx) = tokio::sync::mpsc::channel(1);
    if let Ok(mut d) = DONE.lock() {
        *d = Some(tx);
    }
    iced::futures::stream::unfold(rx, |mut rx| async move { rx.recv().await.map(|()| ((), rx)) })
}

fn signal_done() {
    if let Some(tx) = DONE.lock().ok().and_then(|d| d.clone()) {
        // pieno vuol dire che un ridisegno è già in arrivo
        let _ = tx.try_send(());
    }
}

fn cache() -> &'static Mutex<Cache> {
    CACHE.get_or_init(Default::default)
}

/// Il tetto segue «poche risorse»; abbassandolo si sfoltisce subito.
pub fn set_low(low: bool) {
    LIMIT.store(if low { BUDGET_LOW } else { BUDGET }, Ordering::Relaxed);
    if let Ok(mut c) = cache().lock() {
        c.trim();
    }
}

/// Svuota tutto (p.es. dopo aver svuotato la cache su disco).
pub fn clear() {
    if let Ok(mut c) = cache().lock() {
        *c = Cache::default();
    }
}

/// L'immagine del file: dalla memoria se c'è, altrimenti dal disco come
/// prima, mettendola in coda per la decodifica.
pub fn handle(path: &Path) -> Handle {
    sized(path, MAX_SIDE)
}

/// Come `handle`, ma decodificata al più a `side` pixel: per le foto
/// piccole che cambiano spesso (la mia foto nella barra).
pub fn thumb(path: &Path, side: u32) -> Handle {
    sized(path, side.clamp(16, MAX_SIDE))
}

/// La miniatura a `side` pixel solo se è già decodificata (altrimenti la
/// mette in coda): per le griglie, dove caricare l'originale intero sul
/// filo dell'interfaccia fa scattare tutto. Finché manca, un segnaposto.
pub fn ready(path: &Path, side: u32) -> Option<Handle> {
    let side = side.clamp(16, MAX_SIDE);
    let key = key(path, side)?;
    let mut c = cache().lock().ok()?;
    c.clock += 1;
    let now = c.clock;
    if let Some(e) = c.map.get_mut(&key) {
        e.used = now;
        return Some(e.handle.clone());
    }
    if !c.failed.contains(&key) && c.pending.insert(key.clone()) {
        let _ = queue().send(key);
    }
    None
}

/// Larghezza e altezza di un'immagine su disco, lette dall'intestazione una
/// volta sola (le chiede ogni ridisegno).
pub fn dims(path: &Path) -> Option<(u32, u32)> {
    static SEEN: Mutex<Option<HashMap<PathBuf, Option<(u32, u32)>>>> = Mutex::new(None);
    let mut seen = SEEN.lock().ok()?;
    let seen = seen.get_or_insert_default();
    if let Some(d) = seen.get(path) {
        return *d;
    }
    let d = image::ImageReader::open(path).ok()?.with_guessed_format().ok()?.into_dimensions().ok();
    seen.insert(path.to_path_buf(), d);
    d
}

/// lato delle foto profilo nelle liste (quelle di Telegram sono già così)
pub const AVATAR_SIDE: u32 = 160;

/// Decodifica in anticipo le foto profilo della cartella, dalle più recenti,
/// senza prendersi più di un quarto della memoria. Su un thread suo: chi è
/// già a schermo non aspetta.
pub fn preload(dir: PathBuf) {
    let _ = std::thread::Builder::new().name("imgpreload".into()).spawn(move || {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        let mut keys: Vec<Key> =
            rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "jpg")).filter_map(|p| key(&p, AVATAR_SIDE)).collect();
        keys.sort_unstable_by_key(|k| std::cmp::Reverse(k.1));
        let (room, mut used) = (LIMIT.load(Ordering::Relaxed) / 4, 0);
        for key in keys {
            if used >= room {
                break;
            }
            let known = cache().lock().map_or(true, |c| c.map.contains_key(&key) || c.pending.contains(&key));
            if known {
                continue;
            }
            if let Some((w, h, px)) = decode(&key.0, key.3) {
                used += px.len() as u64;
                store(key, w, h, px);
            }
        }
        signal_done();
    });
}

/// Mette in memoria un'immagine decodificata (se non c'è già).
fn store(key: Key, w: u32, h: u32, px: Vec<u8>) {
    let Ok(mut c) = cache().lock() else { return };
    c.pending.remove(&key);
    if c.map.contains_key(&key) {
        return;
    }
    let bytes = px.len() as u64;
    c.clock += 1;
    let used = c.clock;
    c.bytes += bytes;
    c.map.insert(key, Entry { handle: Handle::from_rgba(w, h, px), bytes, used });
    c.trim();
}

fn sized(path: &Path, side: u32) -> Handle {
    let Some(key) = key(path, side) else {
        return Handle::from_path(path);
    };
    let Ok(mut c) = cache().lock() else {
        return Handle::from_path(path);
    };
    c.clock += 1;
    let now = c.clock;
    if let Some(e) = c.map.get_mut(&key) {
        e.used = now;
        return e.handle.clone();
    }
    if !c.failed.contains(&key) && c.pending.insert(key.clone()) {
        let _ = queue().send(key);
    }
    Handle::from_path(path)
}

fn key(path: &Path, side: u32) -> Option<Key> {
    let md = std::fs::metadata(path).ok()?;
    Some((path.to_path_buf(), md.modified().unwrap_or(SystemTime::UNIX_EPOCH), md.len(), side))
}

fn queue() -> &'static mpsc::Sender<Key> {
    QUEUE.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<Key>();
        let _ = std::thread::Builder::new()
            .name("imgcache".into())
            .spawn(move || {
                for key in rx {
                    let decoded = decode(&key.0, key.3);
                    match decoded {
                        Some((w, h, px)) => {
                            store(key, w, h, px);
                            signal_done();
                        }
                        None => {
                            let Ok(mut c) = cache().lock() else { break };
                            c.pending.remove(&key);
                            c.failed.insert(key);
                        }
                    }
                }
            });
        tx
    })
}

/// Decodifica e, se serve, rimpicciolisce a `MAX_SIDE`.
fn decode(path: &Path, side: u32) -> Option<(u32, u32, Vec<u8>)> {
    use image::ImageDecoder;
    let mut dec = image::ImageReader::open(path).ok()?.with_guessed_format().ok()?.into_decoder().ok()?;
    // le JPEG originali possono essere girate (EXIF)
    let turn = dec.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut img = image::DynamicImage::from_decoder(dec).ok()?;
    img.apply_orientation(turn);
    let img = if img.width().max(img.height()) > side {
        img.resize(side, side, image::imageops::FilterType::Triangle)
    } else {
        img
    };
    let rgba = img.into_rgba8();
    let (w, h) = rgba.dimensions();
    Some((w, h, rgba.into_raw()))
}

impl Cache {
    /// Via le meno usate di recente finché si sta nel tetto.
    fn trim(&mut self) {
        let limit = LIMIT.load(Ordering::Relaxed);
        if self.bytes <= limit {
            return;
        }
        let mut by_age: Vec<(u64, Key)> = self.map.iter().map(|(k, e)| (e.used, k.clone())).collect();
        by_age.sort_unstable_by_key(|(used, _)| *used);
        for (_, k) in by_age {
            if self.bytes <= limit * 3 / 4 {
                break;
            }
            if let Some(e) = self.map.remove(&k) {
                self.bytes -= e.bytes;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preload_tiene_pronte_le_foto_profilo() {
        let dir = std::env::temp_dir().join(format!("rondine-preload-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("1.jpg");
        image::RgbImage::from_pixel(320, 320, image::Rgb([10, 20, 30])).save(&path).unwrap();
        preload(dir.clone());
        let k = key(&path, AVATAR_SIDE).unwrap();
        for _ in 0..200 {
            if cache().lock().unwrap().map.contains_key(&k) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        // già alla prima richiesta arriva dalla memoria
        assert!(matches!(thumb(&path, AVATAR_SIDE), Handle::Rgba { width: 160, height: 160, .. }));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn decode_downscales_and_caches() {
        let dir = std::env::temp_dir().join(format!("rondine-imgcache-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("big.png");
        image::RgbaImage::from_pixel(2048, 1024, image::Rgba([10, 20, 30, 255])).save(&path).unwrap();

        let (w, h, px) = decode(&path, MAX_SIDE).unwrap();
        assert_eq!((w, h), (1024, 512));
        assert_eq!(px.len(), 1024 * 512 * 4);

        // prima volta dal disco, poi dalla memoria (Handle RGBA)
        let first = handle(&path);
        assert!(matches!(first, Handle::Path(..)));
        for _ in 0..200 {
            if matches!(handle(&path), Handle::Rgba { .. }) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(matches!(handle(&path), Handle::Rgba { .. }));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
