//! GIF e sticker animati nella chat: i fotogrammi si decodificano solo
//! mentre sono in vista (ffmpeg per mp4, .gif e sticker webm; tlottie per i
//! .tgs; `image` per i webp animati) e si tengono in memoria ridotti alla
//! larghezza a cui si vedono.

use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use iced::widget::image::Handle;

/// fotogrammi al massimo per GIF: oltre, si abbassa la cadenza
const MAX_FRAMES: f64 = 120.0;
const MAX_FPS: f64 = 20.0;
const MIN_FPS: f64 = 8.0;
/// durata assunta quando il file non la dichiara
const DEFAULT_SECS: f64 = 5.0;

#[derive(Debug)]
pub struct Anim {
    frames: Vec<Handle>,
    step: Duration,
}

impl Anim {
    /// il fotogramma da mostrare dopo `t` dall'inizio (il loop è continuo)
    pub fn frame_at(&self, t: Duration) -> &Handle {
        let step = self.step.as_millis().max(1);
        &self.frames[(t.as_millis() / step) as usize % self.frames.len()]
    }
}

/// larghezza, altezza e durata dichiarate dal file
fn probe(src: &Path) -> Result<(u32, u32, f64), String> {
    let out = Command::new("ffprobe")
        .args(["-v", "error", "-select_streams", "v:0"])
        .args(["-show_entries", "stream=width,height:format=duration", "-of", "default=nw=1"])
        .arg(src)
        .output()
        .map_err(|e| format!("ffprobe: {e}"))?;
    let text = String::from_utf8_lossy(&out.stdout);
    let field = |name: &str| {
        text.lines()
            .find_map(|l| l.strip_prefix(name)?.strip_prefix('='))
            .and_then(|v| v.trim().parse::<f64>().ok())
    };
    match (field("width"), field("height")) {
        (Some(w), Some(h)) if w >= 2.0 && h >= 2.0 => {
            Ok((w as u32, h as u32, field("duration").filter(|d| *d > 0.0).unwrap_or(DEFAULT_SECS)))
        }
        _ => Err("ffprobe: dimensioni mancanti".into()),
    }
}

/// fotogrammi al secondo per una durata, entro il tetto di memoria
fn rate(secs: f64) -> f64 {
    (MAX_FRAMES / secs).clamp(MIN_FPS, MAX_FPS).round()
}

/// Sticker .tgs: disegnato qui, alla misura giusta.
fn decode_tgs(src: &Path, side: u32) -> Result<Anim, String> {
    let mut t = rondine::loader::Tgs::open(&std::fs::read(src).map_err(|e| e.to_string())?)?;
    let secs = if t.secs > 0.0 { t.secs } else { 1.0 };
    let fps = rate(secs);
    let n = (secs * fps).round().clamp(1.0, MAX_FRAMES);
    let frames = (0..n as u32)
        .map(|i| t.frame(i as f64 / n, side).map(|px| Handle::from_rgba(side, side, px)))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Anim { frames, step: Duration::from_millis((1000.0 / fps) as u64) })
}

/// Sticker webp animato (WhatsApp): ogni fotogramma ha la sua durata, qui
/// si ricampiona a cadenza fissa.
fn decode_webp(src: &Path, max_w: u32) -> Result<Anim, String> {
    use image::AnimationDecoder;
    let file = std::fs::File::open(src).map_err(|e| e.to_string())?;
    let dec = image::codecs::webp::WebPDecoder::new(std::io::BufReader::new(file)).map_err(|e| format!("webp: {e}"))?;
    let mut shots: Vec<(f64, Handle)> = Vec::new();
    let mut end = 0.0;
    for f in dec.into_frames().take(MAX_FRAMES as usize * 2) {
        let f = f.map_err(|e| format!("webp: {e}"))?;
        let (num, den) = f.delay().numer_denom_ms();
        let mut img = f.into_buffer();
        if img.width() > max_w {
            let h = (img.height() * max_w / img.width()).max(1);
            img = image::imageops::resize(&img, max_w, h, image::imageops::FilterType::Triangle);
        }
        shots.push((end, Handle::from_rgba(img.width(), img.height(), img.into_raw())));
        end += (num as f64 / den.max(1) as f64).max(20.0) / 1000.0;
    }
    if shots.is_empty() {
        return Err("webp: nessun fotogramma".into());
    }
    // gli Handle sono condivisi: ripeterli non costa memoria
    let n = (end * MAX_FPS).round().max(1.0) as usize;
    let frames = (0..n)
        .map(|i| {
            let t = i as f64 / MAX_FPS;
            shots[shots.partition_point(|(at, _)| *at <= t).saturating_sub(1)].1.clone()
        })
        .collect();
    Ok(Anim { frames, step: Duration::from_millis((1000.0 / MAX_FPS) as u64) })
}

/// Decodifica `src` a larghezza al massimo `max_w`, in loop continuo.
/// Bloccante: da lanciare fuori dal thread della GUI.
pub fn decode(src: &Path, max_w: u32) -> Result<Anim, String> {
    match rondine::loader::sniff_file(src) {
        Some("tgs") => return decode_tgs(src, max_w),
        Some("webp-anim") => return decode_webp(src, max_w),
        _ => {}
    }
    let (sw, sh, secs) = probe(src)?;
    let w = sw.min(max_w) & !1;
    let h = ((sh as f64 * w as f64 / sw as f64).round() as u32) & !1;
    if w == 0 || h == 0 {
        return Err("dimensioni nulle".into());
    }
    let fps = rate(secs);
    let out = Command::new("ffmpeg")
        .args(["-v", "error"])
        .args(rondine::loader::alpha_decoder(src))
        .arg("-i")
        .arg(src)
        .args(["-an", "-vf", &format!("fps={fps},scale={w}:{h}:flags=bilinear")])
        .args(["-frames:v", &(MAX_FRAMES as u32).to_string()])
        .args(["-f", "rawvideo", "-pix_fmt", "rgba", "-"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|e| format!("ffmpeg: {e}"))?;
    let size = (w * h * 4) as usize;
    let frames: Vec<Handle> = out
        .stdout
        .chunks_exact(size)
        .map(|px| Handle::from_rgba(w, h, px.to_vec()))
        .collect();
    if frames.is_empty() {
        return Err("ffmpeg: nessun fotogramma".into());
    }
    Ok(Anim { frames, step: Duration::from_millis((1000.0 / fps) as u64) })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("rondine-anim-{}-{name}", std::process::id()));
        std::fs::write(&p, bytes).unwrap();
        p
    }

    fn rgba(h: &Handle) -> (u32, u32, Vec<u8>) {
        match h {
            Handle::Rgba { width, height, pixels, .. } => (*width, *height, pixels.to_vec()),
            _ => panic!("fotogramma non RGBA"),
        }
    }

    /// Un quadrato rosso che dopo mezzo secondo si sposta a destra.
    #[test]
    fn sticker_tgs_si_muove_e_resta_trasparente() {
        use std::io::Write;
        let json = r#"{"v":"5.5.2","fr":60,"ip":0,"op":60,"w":512,"h":512,"layers":[{"ty":4,"ip":0,"op":60,"st":0,
            "ks":{"o":{"a":0,"k":100},"r":{"a":0,"k":0},"a":{"a":0,"k":[0,0]},"s":{"a":0,"k":[100,100]},
            "p":{"a":1,"k":[{"t":0,"s":[128,256],"h":1},{"t":30,"s":[384,256],"h":1}]}},
            "shapes":[{"ty":"gr","it":[{"ty":"rc","p":{"a":0,"k":[0,0]},"s":{"a":0,"k":[200,200]},"r":{"a":0,"k":0}},
            {"ty":"fl","c":{"a":0,"k":[1,0,0,1]},"o":{"a":0,"k":100}},
            {"ty":"tr","p":{"a":0,"k":[0,0]},"a":{"a":0,"k":[0,0]},"s":{"a":0,"k":[100,100]},"r":{"a":0,"k":0},"o":{"a":0,"k":100}}]}]}]}"#;
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        gz.write_all(json.as_bytes()).unwrap();
        let p = tmp("a.bin", &gz.finish().unwrap());
        let a = decode(&p, 64).unwrap();
        assert_eq!(a.frames.len(), 20);
        let (w, _, first) = rgba(&a.frames[0]);
        let (_, _, last) = rgba(&a.frames[19]);
        let at = |px: &[u8], x: usize| px[(32 * w as usize + x) * 4..][..4].to_vec();
        assert_eq!((at(&first, 16), at(&first, 48)[3]), (vec![255, 0, 0, 255], 0));
        assert_eq!((at(&last, 16)[3], at(&last, 48)), (0, vec![255, 0, 0, 255]));
        let _ = std::fs::remove_file(p);
    }

    /// Un webm VP9 con mezza immagine trasparente, come gli sticker video.
    #[test]
    fn sticker_webm_tiene_la_trasparenza() {
        let p = tmp("b.webm", b"");
        let made = Command::new("ffmpeg")
            .args(["-v", "error", "-y", "-f", "lavfi", "-i", "color=red:s=128x128:r=20:d=0.5,format=yuva420p,geq=lum=lum(X\\,Y):a='if(lt(X,64),255,0)'"])
            .args(["-c:v", "libvpx-vp9", "-pix_fmt", "yuva420p", "-auto-alt-ref", "0"])
            .arg(&p)
            .status();
        if !made.is_ok_and(|s| s.success()) {
            return; // ffmpeg senza libvpx
        }
        assert_eq!(rondine::loader::sniff_file(&p), Some("webm"));
        let a = decode(&p, 64).unwrap();
        let (w, h, px) = rgba(&a.frames[0]);
        assert_eq!((w, h), (64, 64));
        let alpha = |x: usize| px[(32 * 64 + x) * 4 + 3];
        assert!(alpha(10) > 240 && alpha(54) < 15, "{} {}", alpha(10), alpha(54));
        let _ = std::fs::remove_file(p);
    }
}
