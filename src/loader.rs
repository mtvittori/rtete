//! Filesystem helpers: asset cache (sticker/foto/gif) + conversioni.
//!
//! Obiettivo: non trattenere mai frame in heap più a lungo di una conversione;
//! ogni asset finisce come PNG (statico o APNG) su disco così kitty lo
//! decodifica solo quando lo piazza.

use std::path::{Path, PathBuf};

use crate::model::MediaRef;
use crate::paths::media_dir;

/// Spazio occupato dai file (non ricorsivo) di una cartella: (file, byte).
pub fn dir_usage(dir: &Path) -> (usize, u64) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return (0, 0);
    };
    rd.filter_map(|e| e.ok()?.metadata().ok())
        .filter(|m| m.is_file())
        .fold((0, 0), |(n, b), m| (n + 1, b + m.len()))
}

/// Svuota i file (non le sottocartelle) di una cartella della cache.
pub fn clear_dir(dir: &Path) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        if e.metadata().is_ok_and(|m| m.is_file()) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// Cache path for a given media key.
pub fn cache_png(key: &str) -> PathBuf {
    media_dir().join(format!("{key}.png"))
}

/// Cache path for the original raw bytes (convert once only).
pub fn cache_raw(key: &str, ext: &str) -> PathBuf {
    media_dir().join(format!("{key}.{ext}"))
}

/// La GUI mostra le JPEG così come sono; al terminale serve la copia PNG.
static SHOW_JPEG: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// oltre questa misura (foto intere mandate come file) serve comunque la
/// copia rimpicciolita
const JPEG_MAX_BYTES: u64 = 3 * 1024 * 1024;

/// Da qui in poi le anteprime delle foto sono le JPEG originali: la copia
/// PNG pesa il triplo e riempiva la cache.
pub fn show_jpeg() {
    SHOW_JPEG.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// L'anteprima di un media se è già su disco, senza passare dal backend.
pub fn cached_preview(key: &str) -> Option<PathBuf> {
    if SHOW_JPEG.load(std::sync::atomic::Ordering::Relaxed) {
        let jpg = cache_raw(key, "jpg");
        if is_small_jpeg(&jpg) {
            return Some(jpg);
        }
    }
    Some(cache_png(key)).filter(|p| p.exists())
}

fn is_small_jpeg(path: &Path) -> bool {
    use std::io::Read;
    let Ok(mut f) = std::fs::File::open(path) else { return false };
    let mut head = [0; 3];
    f.metadata().is_ok_and(|m| m.len() <= JPEG_MAX_BYTES) && f.read_exact(&mut head).is_ok() && head == [0xff, 0xd8, 0xff]
}

const CACHE_MAX_FILES: usize = 200;
const CACHE_MAX_BYTES: u64 = 512 * 1024 * 1024;

/// Sfoltisce la cache degli asset finché restano al massimo ~200 file e
/// ~512 MiB (vedi `prune_dir` per l'ordine). Da chiamare all'avvio, prima che
/// il terminale riceva qualunque immagine.
pub fn prune_cache() {
    prune_cache_to(CACHE_MAX_BYTES);
}

/// Come `prune_cache`, con un tetto scelto (la GUI lo legge dalle
/// impostazioni); i file ammessi crescono col tetto (~64 kB l'uno).
pub fn prune_cache_to(max_bytes: u64) {
    let max_files = ((max_bytes / (64 * 1024)) as usize).max(CACHE_MAX_FILES);
    prune_dir(&media_dir(), max_files, max_bytes);
}

fn prune_dir(dir: &Path, max_files: usize, max_bytes: u64) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<(std::time::SystemTime, u64, PathBuf)> = rd
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let md = e.metadata().ok()?;
            md.is_file()
                .then(|| (md.modified().unwrap_or(std::time::UNIX_EPOCH), md.len(), e.path()))
        })
        .collect();
    let (mut n, mut bytes) = (files.len(), files.iter().map(|f| f.1).sum::<u64>());
    if n <= max_files && bytes <= max_bytes {
        return;
    }
    // prima le anteprime PNG che hanno accanto l'originale (si rifanno dal
    // disco, senza rete), poi le altre PNG, per ultimi gli originali;
    // dentro ogni gruppo le più vecchie. Gli originali sono preziosi: su WhatsApp il link al file
    // scade, e uno cancellato non si riscarica più.
    let stems: std::collections::HashMap<String, usize> =
        files.iter().fold(Default::default(), |mut m, f| {
            if let Some(s) = f.2.file_stem().and_then(|s| s.to_str()) {
                *m.entry(s.to_string()).or_default() += 1;
            }
            m
        });
    let redoable = |p: &PathBuf| {
        p.extension().is_some_and(|e| e == "png")
            && p.file_stem().and_then(|s| s.to_str()).is_some_and(|s| stems.get(s).copied().unwrap_or(0) > 1)
    };
    let rank = |p: &PathBuf| match (redoable(p), p.extension().is_some_and(|e| e == "png")) {
        (true, _) => 0,
        (false, true) => 1,
        _ => 2, // gli originali per ultimi
    };
    files.sort_by_key(|f| (rank(&f.2), f.0));
    for (_, len, path) in files {
        if n <= max_files && bytes <= max_bytes {
            break;
        }
        if std::fs::remove_file(&path).is_ok() {
            n -= 1;
            bytes -= len;
        }
    }
}

/// Converte in PNG/APNG pronto per kitty l'originale che `fetch` porta in
/// cache (lo scarica il backend, se manca).
pub async fn convert_to_png(
    key: &str,
    fetch: impl std::future::Future<Output = Result<PathBuf, String>>,
) -> Result<PathBuf, String> {
    if let Some(ready) = cached_preview(key) {
        return Ok(ready);
    }
    let png_path = cache_png(key);
    let raw_path = fetch.await?;
    // appena scaricata, può andare già bene così
    if let Some(ready) = cached_preview(key) {
        return Ok(ready);
    }
    let src = raw_path.clone();
    // un nome provvisorio: una copia a metà non deve sembrare pronta
    let dst = png_path.with_extension("tmp.png");
    let files = (src.clone(), dst.clone());
    match tokio::task::spawn_blocking(move || {
        let (src, dst) = files;
        convert_sync(&src, &dst)
    })
    .await
    {
        // un errore a conversione partita lascia dietro un png monco:
        // rimuovilo, altrimenti esists() lo restituisce roto per sempre
        Ok(Ok(())) => tokio::fs::rename(&dst, &png_path).await.map(|()| png_path).map_err(|e| format!("cache: {e}")),
        Ok(Err(e)) => {
            let _ = tokio::fs::remove_file(&dst).await;
            Err(e)
        }
        Err(e) => {
            let _ = tokio::fs::remove_file(&dst).await;
            Err(format!("join: {e}"))
        }
    }
}

/// L'originale in cache (foto a piena risoluzione per il visore), se c'è
/// ed è un formato che si apre al volo (jpg/png).
pub fn original(media: &MediaRef) -> Option<PathBuf> {
    let ext = media.ext();
    if !matches!(ext, "jpg" | "png") {
        return None;
    }
    let path = cache_raw(media.key(), ext);
    path.exists().then_some(path)
}

/// Rileva il formato dal magic header.
fn sniff(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]) {
        "png"
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        "jpeg"
    } else if bytes.starts_with(b"GIF8") {
        "gif"
    } else if bytes.len() > 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        "webp"
    } else {
        ""
    }
}

/// APNG? (chunk `acTL` nei primi 1 kB).
fn is_apng(bytes: &[u8]) -> bool {
    let head = bytes.get(..1024.min(bytes.len()));
    head.is_some_and(|h| h.windows(4).any(|w| w == b"acTL"))
}

/// Dimensioni dichiarate nell'header PNG (IHDR): nessuna decodifica necessaria.
fn png_dims(bytes: &[u8]) -> Option<(u32, u32)> {
    let b = bytes.get(16..24)?;
    Some((
        u32::from_be_bytes(b[0..4].try_into().ok()?),
        u32::from_be_bytes(b[4..8].try_into().ok()?),
    ))
}

/// Dimensioni logiche dal GIF header (LE dopo la firma di 6 byte).
fn gif_dims(bytes: &[u8]) -> Option<(u32, u32)> {
    let b = bytes.get(6..10)?;
    Some((
        u16::from_le_bytes(b[0..2].try_into().ok()?) as u32,
        u16::from_le_bytes(b[2..4].try_into().ok()?) as u32,
    ))
}

/// Primo fotogramma di un mp4 (le GIF di Telegram) come png.
fn mp4_poster(src: &Path, dst: &Path) -> Result<(), String> {
    let out = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-i"])
        .arg(src)
        .args(["-frames:v", "1", "-vf", "scale='min(iw,640)':-2", "-f", "image2", "-c:v", "png"])
        .arg(dst)
        .output()
        .map_err(|e| format!("ffmpeg: {e}"))?;
    if out.status.success() && dst.exists() {
        Ok(())
    } else {
        Err(format!("ffmpeg: {}", String::from_utf8_lossy(&out.stderr).trim()))
    }
}

fn convert_sync(src: &Path, dst: &Path) -> Result<(), String> {
    if src.extension().is_some_and(|e| e == "mp4") {
        return mp4_poster(src, dst);
    }
    let bytes = std::fs::read(src).map_err(|e| format!("read: {e}"))?;
    match (sniff(&bytes), is_apng(&bytes)) {
        // APNG: byte intatti, kitty anima in autonomia.
        ("png", true) => {
            std::fs::write(dst, &bytes).map_err(|e| format!("write: {e}"))?;
        }
        // PNG statico: se già piccolo, copia; se enorme, riscalalo.
        ("png", false) => {
            let (w, h) = png_dims(&bytes).unwrap_or((0, 0));
            if w > 0 && w.max(h) <= 1000 {
                std::fs::write(dst, &bytes).map_err(|e| format!("write: {e}"))?;
            } else {
                let img = decode_cap(&bytes)?;
                encode_png(&img, dst)?;
            }
        }
        // GIF: anima APNG solo se piccola; altrimenti primo frame riscalato.
        ("gif", _) => {
            let (w, h) = gif_dims(&bytes).unwrap_or((0, 0));
            if w > 0 && w.max(h) <= 700 {
                gif_to_apng(src, dst, 80)?;
            } else {
                let img = decode_cap(&bytes)?;
                encode_png(&img, dst)?;
            }
        }
        // tutto il resto: decodifica compatta → png
        _ => {
            let img = decode_cap(&bytes)?;
            encode_png(&img, dst)?;
        }
    }
    Ok(())
}

/// Decodifica con lato massimo limitato (bassa RAM; le foto di Telegram
/// rendono bene fino a ~900px).
fn decode_cap(bytes: &[u8]) -> Result<image::RgbaImage, String> {
    let img = image::load_from_memory(bytes).map_err(|e| format!("decode: {e}"))?;
    const MAX_SIDE: u32 = 1000;
    let img = if img.width().max(img.height()) > MAX_SIDE {
        img.thumbnail(MAX_SIDE, MAX_SIDE)
    } else {
        img
    };
    Ok(img.to_rgba8())
}

fn encode_png(img: &image::RgbaImage, dst: &Path) -> Result<(), String> {
    use image::ImageEncoder;
    let file = std::fs::File::create(dst).map_err(|e| format!("create: {e}"))?;
    let encoder = image::codecs::png::PngEncoder::new(std::io::BufWriter::new(file));
    encoder
        .write_image(
            img.as_raw(),
            img.width(),
            img.height(),
            image::ExtendedColorType::Rgba8,
        )
        .map_err(|e| format!("encode: {e}"))?;
    Ok(())
}

/// Ricodifica una GIF in APNG (kitty anima gli APNG da solo).
/// Frame cap e delay per frame; da chiamare solo su gif ≤ 700px.
///
/// RAM piatta: due giri — il primo conta i frame (serve il numero esatto
/// per l'header APNG), il secondo scrive ogni frame appena lo decodifica.
/// Prima si accumulavano in RAM fino a 80 frame RGBA 700×700 ≈ 150 MB.
pub fn gif_to_apng(src: &Path, dst: &Path, max_frames: usize) -> Result<(), String> {
    use image::AnimationDecoder;
    use png::{BitDepth, ColorType, Encoder as PngEnc};

    let open = || std::fs::File::open(src).map_err(|e| format!("open: {e}"));
    let count = {
        let file = open()?;
        let decoder = image::codecs::gif::GifDecoder::new(std::io::BufReader::new(file))
            .map_err(|e| format!("gif: {e}"))?;
        decoder.into_frames().take(max_frames).count()
    };
    if count == 0 {
        return Err("gif vuota".into());
    }

    // secondo giro: streaming, un frame alla volta
    let file = open()?;
    let decoder = image::codecs::gif::GifDecoder::new(std::io::BufReader::new(file))
        .map_err(|e| format!("gif: {e}"))?;
    let mut frames = decoder.into_frames();
    let first = match frames.next() {
        Some(Ok(f)) => f,
        Some(Err(e)) => return Err(format!("frame: {e}")),
        None => return Err("gif vuota".into()),
    };
    let w = first.buffer().width();
    let h = first.buffer().height();
    if w == 0 || h == 0 {
        return Err("gif vuota".into());
    }
    let (num, denom) = first.delay().numer_denom_ms();
    let first_delay = (num.max(1) / denom.max(1)).clamp(20, 600) as u16;

    let out = std::fs::File::create(dst).map_err(|e| format!("create: {e}"))?;
    let mut enc = PngEnc::new(std::io::BufWriter::new(out), w, h);
    enc.set_color(ColorType::Rgba);
    enc.set_depth(BitDepth::Eight);
    enc.set_animated(count as u32, 0)
        .map_err(|e| e.to_string())?;
    let mut writer = enc.write_header().map_err(|e| e.to_string())?;
    // il delay vale anche per il primo frame: senza, l'animazione partiva
    // sempre al massimo della velocità
    writer
        .set_frame_delay(first_delay, 1000)
        .map_err(|e| e.to_string())?;
    writer
        .write_image_data(first.buffer().as_raw())
        .map_err(|e| format!("write f0: {e}"))?;

    // dal secondo in poi, fino a completare il conteggio del primo giro
    let mut left = count - 1;
    while left > 0 {
        let item = match frames.next() {
            Some(i) => i,
            None => return Err("gif inattesa: frame finiti in anticipo".into()),
        };
        let frame = item.map_err(|e| format!("frame: {e}"))?;
        let (num, denom) = frame.delay().numer_denom_ms();
        let delay_ms = (num.max(1) / denom.max(1)).clamp(20, 600) as u16;
        let bw = frame.buffer().width();
        let bh = frame.buffer().height();
        if bw != w || bh != h {
            return Err(format!("frame inatteso {bw}x{bh} su {w}x{h}"));
        }
        writer
            .set_frame_delay(delay_ms, 1000)
            .map_err(|e| e.to_string())?;
        writer
            .write_image_data(frame.buffer().as_raw())
            .map_err(|e| format!("write f: {e}"))?;
        left -= 1;
    }
    Ok(())
}

#[cfg(test)]
mod preview_tests {
    use super::*;

    #[test]
    fn jpeg_buona_solo_se_intera_e_piccola() {
        let dir = std::env::temp_dir().join(format!("rondine-jpeg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let put = |name: &str, bytes: &[u8]| {
            let p = dir.join(name);
            std::fs::write(&p, bytes).unwrap();
            p
        };
        assert!(is_small_jpeg(&put("ok.jpg", &[0xff, 0xd8, 0xff, 0xe0])));
        assert!(!is_small_jpeg(&put("png.jpg", b"\x89PNG....")));
        assert!(!is_small_jpeg(&put("vuota.jpg", b"")));
        assert!(!is_small_jpeg(&dir.join("manca.jpg")));
        let mut big = vec![0u8; JPEG_MAX_BYTES as usize + 1];
        big[..3].copy_from_slice(&[0xff, 0xd8, 0xff]);
        assert!(!is_small_jpeg(&put("grande.jpg", &big)));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod prune_tests {
    use super::*;

    #[test]
    fn sfoltisce_prima_le_anteprime_rifacibili() {
        let dir = std::env::temp_dir().join(format!("rondine-prune-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let put = |name: &str, age: u64| {
            let p = dir.join(name);
            std::fs::write(&p, vec![0u8; 100]).unwrap();
            let t = std::time::SystemTime::now() - std::time::Duration::from_secs(age);
            std::fs::File::options().write(true).open(&p).unwrap().set_modified(t).unwrap();
        };
        put("vecchia.jpg", 500); // originale vecchio: si tiene
        put("vecchia.png", 10); // la sua anteprima, recente: si rifà
        put("sola.png", 400); // anteprima senza originale (sticker): no
        put("nuova.jpg", 5);
        // 4 file da 100 byte, tetto 250: ne vanno via due
        prune_dir(&dir, 100, 250);
        let left: std::collections::BTreeSet<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(left, ["nuova.jpg", "vecchia.jpg"].map(String::from).into());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
