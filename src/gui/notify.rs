//! Notifiche desktop con `notify-send`: una per chat (la nuova sostituisce
//! la vecchia), con la foto del contatto; il click apre la chat.

use std::collections::HashMap;
use std::io::BufRead;
use std::process::{Command, Stdio};
use std::sync::Mutex;

use rondine::model::ChatId;

use crate::net;

/// id della notifica aperta per chat: la successiva la rimpiazza
static OPEN: Mutex<Option<HashMap<ChatId, u32>>> = Mutex::new(None);
/// id della notifica di chiamata in arrivo
static CALL_NOTIF: Mutex<Option<u32>> = Mutex::new(None);

pub fn show(env: net::Env, peer: ChatId, title: &str, body: &str, icon: Option<&std::path::Path>) {
    let replace = OPEN
        .lock()
        .ok()
        .and_then(|g| g.as_ref().and_then(|m| m.get(&peer).copied()));
    let mut cmd = Command::new("notify-send");
    // il nome dell'app dice da quale ambiente arriva
    let app_name = match env {
        net::Env::Telegram => "Rondine · Telegram",
        net::Env::WhatsApp => "Rondine · WhatsApp",
    };
    cmd.args(["-a", app_name, "-p", "-A"]);
    cmd.arg(format!("default={}", rondine::tr("Apri")));
    match icon {
        Some(p) => cmd.arg("-i").arg(p),
        None => cmd.args(["-i", if env == net::Env::WhatsApp { "whatsapp" } else { "telegram" }]),
    };
    if let Some(id) = replace {
        cmd.arg("-r").arg(id.to_string());
    }
    cmd.arg("--").arg(title).arg(body);
    cmd.stdout(Stdio::piped()).stderr(Stdio::null());
    let Ok(mut child) = cmd.spawn() else {
        return;
    };
    // notify-send con un'azione resta in attesa finché la notifica vive:
    // un thread leggero per notifica (una per chat al massimo)
    std::thread::spawn(move || {
        let Some(out) = child.stdout.take() else {
            return;
        };
        let mut lines = std::io::BufReader::new(out).lines();
        if let Some(Ok(id)) = lines.next() {
            if let (Ok(id), Ok(mut g)) = (id.trim().parse::<u32>(), OPEN.lock()) {
                g.get_or_insert_with(HashMap::new).insert(peer, id);
            }
        }
        if let Some(Ok(action)) = lines.next() {
            if action.trim() == "default" {
                net::open_peer(env, peer);
                focus_window();
            }
        }
        let _ = child.wait();
        if let Ok(mut g) = OPEN.lock() {
            if let Some(m) = g.as_mut() {
                m.remove(&peer);
            }
        }
    });
}

/// Toglie la notifica della chat appena la si apre.
pub fn dismiss(peer: ChatId) {
    let id = OPEN
        .lock()
        .ok()
        .and_then(|mut g| g.as_mut().and_then(|m| m.remove(&peer)));
    if let Some(id) = id {
        close_id(id);
    }
}

/// Notifica urgente per una chiamata in arrivo: il click porta la finestra a fuoco.
pub fn show_call(env: net::Env, peer: ChatId, title: &str, body: &str, icon: Option<&std::path::Path>) {
    let replace = CALL_NOTIF.lock().ok().and_then(|g| *g);
    let mut cmd = Command::new("notify-send");
    let app_name = match env {
        net::Env::Telegram => "Rondine · Telegram",
        net::Env::WhatsApp => "Rondine · WhatsApp",
    };
    cmd.args(["-a", app_name, "-u", "critical", "-p", "-A"]);
    cmd.arg(format!("default={}", rondine::tr("Apri")));
    match icon {
        Some(p) => cmd.arg("-i").arg(p),
        None => cmd.args(["-i", if env == net::Env::WhatsApp { "whatsapp" } else { "telegram" }]),
    };
    if let Some(id) = replace {
        cmd.arg("-r").arg(id.to_string());
    }
    cmd.arg("--").arg(title).arg(body);
    cmd.stdout(Stdio::piped()).stderr(Stdio::null());
    let Ok(mut child) = cmd.spawn() else {
        return;
    };
    std::thread::spawn(move || {
        let Some(out) = child.stdout.take() else {
            return;
        };
        let mut lines = std::io::BufReader::new(out).lines();
        if let Some(Ok(id)) = lines.next() {
            if let (Ok(id), Ok(mut g)) = (id.trim().parse::<u32>(), CALL_NOTIF.lock()) {
                *g = Some(id);
            }
        }
        if let Some(Ok(action)) = lines.next() {
            if action.trim() == "default" {
                net::open_peer(env, peer);
                focus_window();
            }
        }
        let _ = child.wait();
    });
}

/// Un avviso dell'app, senza chat: il click porta Rondine davanti.
pub fn info(title: &str, body: &str) {
    let mut cmd = Command::new("notify-send");
    cmd.args(["-a", "Rondine", "-i", "rondine", "-A"]);
    cmd.arg(format!("default={}", rondine::tr("Apri")));
    cmd.arg("--").arg(title).arg(body).stdout(Stdio::piped()).stderr(Stdio::null());
    if let Ok(child) = cmd.spawn() {
        std::thread::spawn(move || {
            if child.wait_with_output().is_ok_and(|o| o.stdout.starts_with(b"default")) {
                focus_window();
            }
        });
    }
}

/// Chiude la notifica di chiamata in arrivo appena si risponde o si chiude.
pub fn dismiss_call() {
    let id = CALL_NOTIF.lock().ok().and_then(|mut g| g.take());
    if let Some(id) = id {
        close_id(id);
    }
}

fn close_id(id: u32) {
    let _ = Command::new("gdbus")
        .args([
            "call",
            "--session",
            "--dest=org.freedesktop.Notifications",
            "--object-path=/org/freedesktop/Notifications",
            "--method=org.freedesktop.Notifications.CloseNotification",
        ])
        .arg(id.to_string())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

fn focus_window() {
    crate::focus_existing(crate::app_id());
}
