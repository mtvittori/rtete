//! Le librerie che parlano con Telegram e WhatsApp escono spesso (i due
//! servizi cambiano le regole senza avvisare): qui si guarda se c'è una
//! versione più nuova di quella con cui è compilata Rondine.
//!
//! Le versioni in uso vengono dai Cargo.lock, quelle uscite dall'indice
//! pubblico di crates.io (un file di testo per libreria; non si manda
//! niente). Per prenderle: `misc/librerie.py --pull`.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use crate::i18n::tr;

/// Ogni quanto si riguarda da soli.
pub const EVERY: Duration = Duration::from_secs(24 * 3600);

/// Una libreria seguita: nome su crates.io e file con la versione
/// in uso.
struct Followed {
    name: &'static str,
    lock: &'static str,
}

const LOCK: &str = include_str!("../Cargo.lock");
const TGCALL_LOCK: &str = include_str!("../tgcall/Cargo.lock");

const FOLLOWED: [Followed; 3] = [
    Followed { name: "grammers-client", lock: LOCK },
    Followed { name: "whatsapp-rust", lock: LOCK },
    Followed { name: "ntgcalls", lock: TGCALL_LOCK },
];

#[derive(Debug, Clone, PartialEq)]
pub struct Library {
    pub name: &'static str,
    /// la versione con cui è compilata Rondine
    pub current: String,
    /// l'ultima uscita (vuota: mai controllato)
    pub latest: String,
    /// quando è uscita, `AAAA-MM-GG`
    pub date: String,
}

impl Library {
    pub fn outdated(&self) -> bool {
        newer(&self.latest, &self.current)
    }

    /// A cosa serve.
    pub fn label(&self) -> &'static str {
        match self.name {
            "grammers-client" => "Telegram",
            "whatsapp-rust" => "WhatsApp",
            _ => tr("Chiamate Telegram"),
        }
    }

    pub fn url(&self) -> String {
        format!("https://crates.io/crates/{}", self.name)
    }
}

/// Lo stato salvato: l'ultimo controllo e le versioni già annunciate.
#[derive(Debug, Clone, Default)]
pub struct State {
    pub libs: Vec<Library>,
    /// secondi Unix dell'ultimo controllo riuscito
    pub checked: u64,
    /// «nome versione» già notificati: ognuna si annuncia una volta
    told: Vec<String>,
}

impl State {
    /// Quello che si sapeva all'ultimo controllo, senza rete.
    pub fn load() -> Self {
        let raw = std::fs::read_to_string(path()).unwrap_or_default();
        Self::from_json(&serde_json::from_str(&raw).unwrap_or(Value::Null))
    }

    fn from_json(v: &Value) -> Self {
        let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
        let libs = FOLLOWED
            .iter()
            .map(|f| Library {
                name: f.name,
                current: locked(f.lock, f.name).unwrap_or_default(),
                latest: text(&v["uscite"][f.name]["versione"]),
                date: text(&v["uscite"][f.name]["data"]),
            })
            .collect();
        Self {
            libs,
            checked: v["controllato"].as_u64().unwrap_or(0),
            told: v["annunciate"].as_array().map(|a| a.iter().map(text).collect()).unwrap_or_default(),
        }
    }

    fn to_json(&self) -> Value {
        let out: serde_json::Map<String, Value> = self
            .libs
            .iter()
            .map(|l| (l.name.to_string(), json!({ "versione": l.latest, "data": l.date })))
            .collect();
        json!({ "controllato": self.checked, "annunciate": self.told, "uscite": out })
    }

    pub fn save(&self) {
        let _ = std::fs::write(path(), self.to_json().to_string());
    }

    /// È ora di riguardare? (anche se l'orologio è tornato indietro)
    pub fn due(&self) -> bool {
        now().abs_diff(self.checked) >= EVERY.as_secs()
    }

    pub fn outdated(&self) -> impl Iterator<Item = &Library> {
        self.libs.iter().filter(|l| l.outdated())
    }

    /// Le novità mai annunciate; da qui in poi lo sono.
    pub fn take_news(&mut self) -> Vec<Library> {
        let news: Vec<Library> =
            self.outdated().filter(|l| !self.told.contains(&format!("{} {}", l.name, l.latest))).cloned().collect();
        self.told.extend(news.iter().map(|l| format!("{} {}", l.name, l.latest)));
        news
    }
}

fn path() -> std::path::PathBuf {
    crate::paths::data_dir().join("librerie.json")
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Chiede all'indice di crates.io le ultime versioni. Bloccante; o tutte o
/// nessuna, così un controllo a metà non passa per fatto.
pub fn check(mut state: State) -> Result<State, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .user_agent("cargo-index-check")
        .build()
        .into();
    for lib in &mut state.libs {
        let url = format!("https://index.crates.io/{}/{}/{}", &lib.name[..2], &lib.name[2..4], lib.name);
        let raw = agent
            .get(&url)
            .call()
            .and_then(|mut r| r.body_mut().read_to_string())
            .map_err(|e| format!("{}: {e}", lib.name))?;
        let (v, date) = latest(&raw, &lib.current).ok_or_else(|| format!("{}: indice illeggibile", lib.name))?;
        (lib.latest, lib.date) = (v, date);
    }
    state.checked = now();
    Ok(state)
}

/// La versione di `name` in un Cargo.lock.
fn locked(lock: &str, name: &str) -> Option<String> {
    let mut lines = lock.lines();
    lines.find(|l| *l == format!("name = \"{name}\""))?;
    Some(lines.next()?.strip_prefix("version = \"")?.strip_suffix('"')?.to_string())
}

/// L'ultima versione nel file dell'indice (una riga JSON per versione).
/// Quelle ritirate non contano, le anteprime solo se se ne usa già una.
fn latest(index: &str, current: &str) -> Option<(String, String)> {
    let pre = current.contains('-');
    index
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter(|v| v["yanked"] != true)
        .filter_map(|v| Some((v["vers"].as_str()?.to_string(), v["pubtime"].as_str().unwrap_or_default().to_string())))
        .filter(|(v, _)| pre || !v.contains('-'))
        .max_by_key(|(v, _)| key(v))
        .map(|(v, t)| (v, t.chars().take(10).collect()))
}

fn newer(a: &str, b: &str) -> bool {
    !a.is_empty() && key(a) > key(b)
}

/// La chiave per ordinare le versioni: numeri, poi le anteprime prima della
/// versione finale (`beta07` < `rc04` < finale).
fn key(v: &str) -> (Vec<u64>, bool, String, u64) {
    let v = v.split('+').next().unwrap_or_default();
    let (nums, pre) = v.split_once('-').map_or((v, ""), |(n, p)| (n, p));
    let word = pre.trim_end_matches(|c: char| c.is_ascii_digit());
    (
        nums.split('.').map(|n| n.parse().unwrap_or(0)).collect(),
        pre.is_empty(),
        word.trim_end_matches('.').to_string(),
        pre[word.len()..].parse().unwrap_or(0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versioni_in_ordine() {
        assert!(newer("0.12.0", "0.9.0"));
        assert!(newer("4.0.0-rc04", "4.0.0-beta07"));
        assert!(newer("4.0.0-rc10", "4.0.0-rc9"));
        assert!(newer("4.0.0", "4.0.0-rc04"));
        assert!(!newer("0.9.0", "0.9.0"));
        assert!(!newer("", "0.9.0"));
    }

    #[test]
    fn dall_indice_solo_quelle_buone() {
        let raw = r#"{"vers":"0.9.0","yanked":false,"pubtime":"2026-12-18T06:20:01Z"}
{"vers":"0.10.0-rc1","yanked":false}
{"vers":"0.11.0","yanked":true}"#;
        assert_eq!(latest(raw, "0.7.0"), Some(("0.9.0".into(), "2026-12-18".into())));
        assert_eq!(latest(raw, "0.10.0-beta1").unwrap().0, "0.10.0-rc1");
        assert_eq!(latest("<html>", "0.7.0"), None);
    }

    #[test]
    fn ogni_novita_si_annuncia_una_volta() {
        let mut s = State::from_json(&Value::Null);
        assert!(s.due());
        assert!(s.libs.iter().all(|l| !l.current.is_empty() && !l.outdated()), "versioni dai Cargo.lock");
        s.libs[0].latest = "999.0.0".into();
        assert_eq!(s.take_news().len(), 1);
        // anche dopo un riavvio
        let mut s = State::from_json(&s.to_json());
        assert_eq!((s.outdated().count(), s.take_news().len()), (1, 0));
        s.libs[0].latest = "999.0.1".into();
        assert_eq!(s.take_news().len(), 1);
    }

    /// Con la rete: `cargo test … -- --ignored indice_vero`.
    #[test]
    #[ignore = "vuole la rete"]
    fn indice_vero() {
        let s = check(State::from_json(&Value::Null)).unwrap();
        for l in &s.libs {
            println!("{} {} → {} ({})", l.name, l.current, l.latest, l.date);
            assert!(!newer(&l.current, &l.latest) && l.date.len() == 10);
        }
    }
}
