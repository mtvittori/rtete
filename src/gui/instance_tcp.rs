//! Istanza unica dove non ci sono socket Unix (Windows): un socket TCP su
//! 127.0.0.1 con porta e segreto scritti in un file della cartella temporanea
//! dell'utente. Il segreto tiene fuori gli altri processi locali e dice se la
//! porta di un file rimasto da un'uscita brusca è ancora nostra.

use std::hash::{BuildHasher, Hasher};
use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::time::Duration;

fn port_file(app_id: &str) -> PathBuf {
    std::env::temp_dir().join(format!("{app_id}.port"))
}

/// Passa `link` (o niente) all'istanza già aperta; false se non ce n'è una.
pub fn hand_off(app_id: &str, link: Option<&str>) -> bool {
    send(app_id, link).is_some()
}

fn send(app_id: &str, link: Option<&str>) -> Option<()> {
    let info = std::fs::read_to_string(port_file(app_id)).ok()?;
    let (port, secret) = info.trim().split_once(' ')?;
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port.parse::<u16>().ok()?));
    let mut s = TcpStream::connect_timeout(&addr, Duration::from_millis(300)).ok()?;
    s.set_read_timeout(Some(Duration::from_millis(1000))).ok()?;
    writeln!(s, "{secret}\n{}", link.unwrap_or("")).ok()?;
    let mut reply = String::new();
    BufReader::new(s).read_line(&mut reply).ok()?;
    (reply.trim() == "ok").then_some(())
}

/// Ascolta le istanze successive: `on_line` riceve ogni riga, anche vuota
/// (l'istanza nuova vuole solo la finestra). Si ferma se torna false.
pub fn listen(app_id: &str, mut on_line: impl FnMut(&str) -> bool + Send + 'static) {
    let Ok(listener) = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)) else {
        return;
    };
    let Ok(addr) = listener.local_addr() else {
        return;
    };
    // RandomState è inizializzato dal generatore del sistema
    let hash = || std::collections::hash_map::RandomState::new().build_hasher().finish();
    let secret = format!("{:016x}{:016x}", hash(), hash());
    if std::fs::write(port_file(app_id), format!("{} {secret}", addr.port())).is_err() {
        return;
    }
    std::thread::spawn(move || {
        for conn in listener.incoming().flatten() {
            let Ok(mut reply) = conn.try_clone() else { continue };
            // un client che si pianta non deve bloccare gli altri
            let _ = conn.set_read_timeout(Some(Duration::from_millis(1000)));
            let mut lines = BufReader::new(conn).lines();
            if lines.next().and_then(Result::ok).as_deref() != Some(secret.as_str()) {
                continue;
            }
            let line = lines.next().and_then(Result::ok).unwrap_or_default();
            let _ = writeln!(reply, "ok");
            if !on_line(line.trim()) {
                break;
            }
        }
    });
}
