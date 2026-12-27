//! Aggiornamenti di stato indipendenti dall'interfaccia e dal backend:
//! eventi live e risposte dei worker applicati ad `App`. Li usano sia la
//! TUI sia la GUI.

use tokio::sync::mpsc;

use crate::app::{App, OLDER_PAGE};
use crate::clipboard::handle_clipboard;
use crate::i18n::tr;
use crate::model::{self, ChatId, Live, MediaRef};
use crate::send::{Request, Response, SendDone};
use crate::trf;

/// Segna la chat come letta con la richiesta fuori dal flusso eventi:
/// il worker la manda subito ma l'input non aspetta la rete.
pub fn mark_read(req: &mpsc::UnboundedSender<Request>, peer_ref: model::ChatRef) {
    let _ = req.send(Request::MarkRead(peer_ref));
}

/// La chat è stata letta altrove fino a un certo punto: restano `still`
/// messaggi non letti.
fn read_inbox(app: &mut App, chat: ChatId, still: i32) {
    if let Some(d) = app.contacts.iter_mut().find(|d| model::same_peer(d.peer_id, chat)) {
        d.unread = still.max(0) as usize;
    }
}

/// «sta scrivendo»: Telegram lo ripete ogni ~5s finché dura, quindi
/// scade da solo dopo 6s; nei gruppi col nome di chi scrive.
fn typing(app: &mut App, chat: ChatId, who: Option<ChatId>, what: Option<&'static str>) {
    let Some(what) = what else {
        app.typing.remove(&chat);
        return;
    };
    let label = match who {
        Some(w) => {
            let name = app
                .contacts
                .iter()
                .find(|d| model::same_peer(d.peer_id, w))
                .map(|d| d.name.split_whitespace().next().unwrap_or("").to_string())
                .unwrap_or_else(|| tr("qualcuno").into());
            format!("{name} {what}")
        }
        None => what.to_string(),
    };
    let until = std::time::Instant::now() + std::time::Duration::from_secs(6);
    app.typing.insert(chat, (until, label));
}

/// Una chat fuori lista ha scritto: conviene rileggere la lista? Sì la prima
/// volta; se poi non c'è ancora non è nostra (il gruppo dei commenti di un
/// canale), e non si rilegge a ogni suo messaggio.
fn ask_list_for(app: &mut App, chat: ChatId) -> bool {
    const AGAIN: std::time::Duration = std::time::Duration::from_secs(30 * 60);
    let now = std::time::Instant::now();
    if app.outsiders.get(&chat).is_some_and(|t| now.duration_since(*t) < AGAIN) {
        return false;
    }
    app.outsiders.insert(chat, now);
    true
}

/// il nome del dialogo (come in sidebar) quando il mittente non è
/// risolvibile dall'update (mappa peers mancante nel backend).
fn dialog_or(app: &App, pid: ChatId, fallback: String) -> String {
    if !fallback.is_empty() {
        return fallback;
    }
    app.contacts
        .iter()
        .find(|d| model::same_peer(d.peer_id, pid))
        .map(|d| d.name.clone())
        .unwrap_or(fallback)
}

/// Un evento live del backend applicato allo stato.
pub fn handle_live(app: &mut App, live: Live, req: &mpsc::UnboundedSender<Request>) {
    match live {
        Live::NewMessage { chat: peer_id, mut row, dialog } => {
            let outgoing = row.outgoing;
            let known = app.contacts.iter().any(|d| model::same_peer(d.peer_id, peer_id));
            if known {
                app.outsiders.remove(&peer_id);
            } else if dialog.is_none() && ask_list_for(app, peer_id) {
                // chat mai vista e senza voce pronta: si rilegge la lista
                let _ = req.send(Request::Dialogs);
            }
            app.bump_chat(peer_id, if known { None } else { dialog });
            // il messaggio è arrivato: non sta più scrivendo
            if !outgoing {
                app.typing.remove(&peer_id);
            }
            row.from = dialog_or(app, peer_id, std::mem::take(&mut row.from));
            app.set_last(peer_id, &row);
            let open_id = app.current_chat().map(|c| c.peer_id);
            if !outgoing && app.translate.is_auto(peer_id) && app.histories.contains_key(&peer_id) {
                app.tr_queue.push((peer_id, row.id, true));
            }
            if Some(peer_id) == open_id {
                app.push_row(peer_id, row);
            }
            if Some(peer_id) == open_id && !app.away {
                if !outgoing {
                    // la chat aperta è a fuoco: i nuovi arrivati sono letti
                    // (prima mark_as_read partiva solo al load della storia);
                    // dentro la soglia la lettura si rimanda, non si perde
                    if app.read_mark_due() {
                        app.read_mark_pending = false;
                        if let Some(chat) = app.current_chat() {
                            mark_read(req, chat.peer_ref);
                        }
                    } else {
                        app.read_mark_pending = true;
                    }
                }
            } else if !outgoing {
                for d in app.contacts.iter_mut() {
                    if model::same_peer(d.peer_id, peer_id) {
                        d.unread += 1;
                        break;
                    }
                }
            }
        }
        Live::Edited { chat: peer_id, mut row } => {
            row.from = dialog_or(app, peer_id, std::mem::take(&mut row.from));
            let id = row.id;
            app.replace_row(peer_id, row);
            if app.editing == Some(id) {
                app.editing = None;
                app.compose.clear();
            }
        }
        Live::Deleted { chat, ids } => {
            // Gli id dei messaggi nei canali/supergroup sono per-canale e
            // collidono con quelli delle chat personali: il retain su tutte
            // le cronologie rimuoveva righe della chat sbagliata.
            match chat {
                Some(pid) => {
                    if let Some(ring) = app.histories.get_mut(&pid) {
                        ring.retain(|r| !ids.contains(&r.id));
                    }
                }
                None => {
                    // personali e piccoli gruppi: id unici per account, il
                    // retain su quelle cronologie è corretto; i canali no
                    for (pid, ring) in app.histories.iter_mut() {
                        if pid.own_msg_ids() {
                            continue;
                        }
                        ring.retain(|r| !ids.contains(&r.id));
                    }
                }
            }
            if !ids.is_empty() {
                app.status = trf!("· {} messaggi cancellati in chat", ids.len());
            }
        }
        Live::Reactions { chat, msg, items } => app.apply_reactions(chat, msg, items),
        // letti da un'altra sessione (telefono, web): il badge segue
        Live::ReadInbox { chat, still } => read_inbox(app, chat, still),
        Live::ChatChanged { chat, action } => app.apply_chat_action(chat, action),
        Live::Blocked { chat, blocked } => {
            if let Some(info) = app.peer_info.get_mut(&chat) {
                info.blocked = blocked;
            }
        }
        // le spunte doppie: l'altro ha letto fino a max_id
        Live::ReadOutbox { chat, max_id } => {
            if let Some(d) = app.contacts.iter_mut().find(|d| model::same_peer(d.peer_id, chat)) {
                d.read_out = d.read_out.max(max_id);
            }
        }
        Live::Seen { chat, seen } => {
            if let Some(d) = app.contacts.iter_mut().find(|d| model::same_peer(d.peer_id, chat)) {
                d.seen = seen;
            }
        }
        Live::Typing { chat, who, what } => typing(app, chat, who, what),
    }
}

/// L'intero ramo di risposte del ciclo eventi, estratto in funzione:
/// una ricezione sola sul canale (prima: dieci canali e un waiting_pick
/// che scartava a mano il primo che rispondeva).
pub fn handle_response(app: &mut App, resp: Response, req: &mpsc::UnboundedSender<Request>) {
    match resp {
        Response::Live(live) => handle_live(app, live, req),
        Response::LiveErr(e) => app.status = trf!("rete: {}", e),
        Response::Net(n) => {
            // tornata la rete: si ricarica la lista, poi si è in linea
            if n == crate::send::Net::Updating && app.net != n {
                let _ = req.send(Request::Dialogs);
            }
            app.net = n;
        }
        Response::Hist { peer, rows } => {
            let is_open = app.current_chat().map(|c| c.peer_id) == Some(peer);
            let refresh = app.refreshing.remove(&peer);
            let Ok(rows) = rows else {
                // una rilettura da sola non riuscita: si ritenta alla prossima
                if refresh {
                    return;
                }
                // storia vuota e storia guasta sono cose diverse: un errore
                // di rete non deve apparire come "nessun messaggio"
                if is_open {
                    app.status = trf!("cronologia: {}", rows.err().unwrap_or_default());
                }
                return;
            };
            let news = app.merge_page(peer, rows);
            app.auto_translate(peer, crate::app::AUTO_TRANSLATE_LAST);
            // riletta da sola e niente di nuovo: né letture da mandare né
            // segno «da leggere» da togliere (può averlo messo l'utente)
            let unread = app.current_chat().is_some_and(|c| c.unread > 0);
            if is_open && !refresh {
                app.status = String::new();
            }
            if is_open && !app.away && (!refresh || news || unread) {
                // la storia è arrivata e la chat è a fuoco: il badge
                // unread della barra sparisce, e anche il segno «da leggere»
                for d in app.contacts.iter_mut() {
                    if model::same_peer(d.peer_id, peer) {
                        d.unread = 0;
                        if std::mem::take(&mut d.unread_mark) {
                            let action = model::ChatAction::MarkUnread(false);
                            let _ = req.send(Request::ChatAction { peer_ref: d.peer_ref, peer, action });
                        }
                        break;
                    }
                }
                if let Some(chat) = app.current_chat() {
                    mark_read(req, chat.peer_ref);
                }
            }
            if is_open {
                let prefs = app.media_prefs;
                let medias: Vec<MediaRef> = app
                    .histories
                    .get(&peer)
                    .map(|ring| {
                        ring.iter()
                            .filter(|r| prefs.auto(&r.kind))
                            .filter_map(|r| crate::app::preview_media(&r.kind).cloned())
                            .collect()
                    })
                    .unwrap_or_default();
                app.ensure_previews(req, medias.iter());
            }
        }
        Response::HistOlder { peer, rows } => {
            app.older_busy.remove(&peer);
            let is_open = app.current_chat().map(|c| c.peer_id) == Some(peer);
            match rows {
                Ok(rows) => {
                    let got = rows.len();
                    let entered = app.prepend_rows(peer, rows);
                    // pagina corta = inizio della chat; ring pieno = tetto
                    if got < OLDER_PAGE || entered < got {
                        app.older_done.insert(peer);
                        if is_open {
                            app.status = tr("inizio della cronologia").into();
                        }
                    } else if is_open {
                        app.status.clear();
                    }
                }
                Err(e) => {
                    if is_open {
                        app.status = trf!("cronologia precedente: {}", e);
                    }
                }
            }
        }
        Response::Quoted { peer, rows } => {
            app.quoted_busy.remove(&peer);
            match rows {
                Ok(rows) => {
                    app.quoted_failed.remove(&peer);
                    app.quoted.entry(peer).or_default().extend(rows);
                }
                Err(e) => {
                    app.quoted_failed(peer);
                    if app.current_chat().map(|c| c.peer_id) == Some(peer) {
                        app.status = trf!("messaggi citati: {}", e);
                    }
                }
            }
        }
        Response::Sets(res) => match res {
            Ok(sets) => {
                let had_none = app.sets.is_none();
                app.sets = Some(sets);
                if had_none {
                    app.status = String::new();
                }
            }
            Err(err) => {
                // sets resta None: riaprendo il pannello con Tab ritenta
                app.status = trf!("set: {}", err);
            }
        },
        Response::Docs { set_id, docs } => match docs {
            Ok(docs) => {
                app.docs_fine(set_id);
                app.set_docs.insert(set_id, docs);
                if app.open_set == Some(set_id) && app.set_level {
                    app.status = String::new();
                }
            }
            Err(err) => {
                // senza la lista la griglia può ripartire al prossimo input:
                // non inserire il set in set_docs come "vuoto però caricato"
                app.docs_failed(set_id);
                if app.open_set == Some(set_id) {
                    app.status = trf!("set: {}", err);
                }
            }
        },
        Response::Converted((key, res)) => {
            app.pending.remove(&key);
            match res {
                Ok(path) => {
                    app.failed.remove(&key);
                    app.previews.insert(key, path);
                }
                Err(_why) => app.conversion_failed(key),
            }
        }
        Response::Sent(res) => {
            app.uploading = None;
            match res {
                Ok(SendDone::New(peer_id, row)) => {
                    app.set_last(peer_id, &row);
                    app.push_row(peer_id, row);
                    app.status = String::new();
                }
                Ok(SendDone::Edit(peer_id, row)) => {
                    app.replace_row(peer_id, row);
                    app.status = tr("modifica salvata").into();
                }
                Err(err) => app.status = trf!("invio: {}", err),
            }
        }
        Response::Deleted(res) => match res {
            Ok(()) => app.status = tr("cancellato").into(),
            Err(err) => app.status = trf!("cancellazione: {}", err),
        },
        // la chat è cambiata intanto: risultati di un'altra
        Response::Searched { peer, .. } if app.open != Some(peer) => {}
        Response::Searched { res, .. } => match res {
            Ok(hits) => {
                let n = hits.len();
                app.search_results = Some(hits);
                app.search_cursor = 0;
                app.status = trf!("ricerca: {} risultati (↓ per muoverti, Esc chiude)", n);
            }
            Err(err) => app.status = trf!("ricerca: {}", err),
        },
        Response::Saved(res) => match res {
            Ok(path) => app.status = trf!("salvato in {}", path),
            Err(err) => app.status = trf!("salvataggio: {}", err),
        },
        Response::Played(res) => match res {
            Ok(label) => app.status = label,
            Err(err) => app.status = trf!("riproduzione: {}", err),
        },
        Response::Reacted { peer, msg, res } => {
            app.settle_reaction(peer, msg, res.is_ok());
            app.status = match res {
                Ok(()) => tr("reazione salvata").into(),
                // la chat ammette solo alcune reazioni, o nessuna
                Err(err) if err.contains("REACTION_INVALID") => tr("reazione non ammessa in questa chat").into(),
                Err(err) => trf!("reazione: {}", err),
            };
        }
        Response::Clipboard(hit) => handle_clipboard(app, hit),
        Response::Link(res) => match res {
            Ok(model::LinkHit::Chat { dialog, post }) => {
                let pid = dialog.peer_id;
                if !app.contacts.iter().any(|d| model::same_peer(d.peer_id, pid)) {
                    let pinned_len = app.contacts.iter().take_while(|c| c.pinned).count();
                    if dialog.is_group {
                        app.guests.insert(dialog.peer_id);
                    }
                    app.contacts.insert(pinned_len, dialog);
                }
                app.link_open = Some((pid, post));
                app.status.clear();
            }
            Ok(model::LinkHit::Already(pid)) => {
                if !app.contacts.iter().any(|d| model::same_peer(d.peer_id, pid)) {
                    let _ = req.send(Request::Dialogs);
                }
                app.link_open = Some((pid, None));
                app.status.clear();
            }
            Ok(model::LinkHit::Invite { hash, title, members }) => {
                app.invite = Some((hash, title, members));
                app.status.clear();
            }
            Ok(model::LinkHit::Joined(pid)) => {
                let _ = req.send(Request::Dialogs);
                app.link_open = pid.map(|p| (p, None));
                app.status = tr("sei entrato nella chat").into();
            }
            Err(err) => app.status = trf!("link: {}", err),
        },
        Response::Avatar { photo_id, path } => {
            // in caso di errore resta in avatar_asked: niente ritenti a raffica
            if let Ok(p) = path {
                app.avatars.insert(photo_id, p);
            }
        }
        Response::Forwarded(res) => match res {
            Ok(to) => app.status = trf!("inoltrato a {}", to),
            Err(err) => app.status = trf!("inoltro: {}", err),
        },
        Response::Comments { peer, id, res } => {
            if let Some(c) = app.comments.as_mut().filter(|c| c.0 == peer && c.1 == id) {
                c.2 = Some(res);
            }
        }
        Response::Members { peer, res } => {
            // elenco nascosto o riservato agli admin: la sezione non c'è
            if let Ok(m) = res {
                if let Some(i) = app.peer_info.get_mut(&peer) {
                    i.members.get_or_insert(m.total as i32);
                }
                app.members.insert(peer, m);
            }
        }
        Response::People { query, res } => {
            let list = match res {
                Ok(l) => l,
                Err(err) => {
                    app.status = trf!("contatti: {}", err);
                    Vec::new()
                }
            };
            if query.is_empty() {
                app.people = Some(list);
            } else {
                app.found = Some((query, list));
            }
        }
        Response::Info { peer, info } => match info {
            Ok(info) => {
                app.peer_info.insert(peer, info);
            }
            Err(err) => app.status = trf!("info: {}", err),
        },
        Response::Shared { peer, tab, items } => match items {
            Ok(items) if tab == model::SharedTab::Pinned => {
                app.shared.insert((peer, tab), items);
            }
            // la barra dei fissati resta nascosta, senza disturbare
            Err(_) if tab == model::SharedTab::Pinned => {}
            Ok(items) => {
                let medias: Vec<MediaRef> = items
                    .iter()
                    .filter_map(|it| match &it.row.kind {
                        model::RowKind::Photo { media, .. } | model::RowKind::Video { media, .. } => {
                            Some(media.clone())
                        }
                        _ => None,
                    })
                    .collect();
                app.ensure_previews(req, medias.iter());
                app.shared.insert((peer, tab), items);
            }
            Err(err) => {
                // si potrà richiedere riaprendo la scheda
                app.shared_asked.remove(&(peer, tab));
                app.status = format!("{}: {err}", tab.label().to_lowercase());
            }
        },
        Response::Blocked { peer, res } => match res {
            Ok(blocked) => {
                if let Some(info) = app.peer_info.get_mut(&peer) {
                    info.blocked = blocked;
                }
                // sbloccato dall'elenco della privacy
                if let (false, Some(p)) = (blocked, app.privacy.as_mut()) {
                    p.blocked.retain(|b| !model::same_peer(b.peer, peer));
                }
                if let (false, Some(s)) = (blocked, app.tg_settings.as_mut()) {
                    s.blocked.retain(|b| !model::same_peer(b.peer, peer));
                }
                app.status = if blocked { tr("utente bloccato") } else { tr("utente sbloccato") }.into();
            }
            Err(err) => app.status = trf!("blocco: {}", err),
        },
        Response::ChatDeleted { peer, res } => match res {
            Ok(()) => {
                app.forget_chat(peer);
                app.status = tr("chat eliminata").into();
            }
            Err(err) => app.status = trf!("eliminazione chat: {}", err),
        },
        Response::Profile(res) => match res {
            Ok(p) => {
                // si può richiedere alla prossima lista, se è ancora incompleto
                app.profile_asked = false;
                app.me = format!("{} {}", p.first, p.last).trim().to_string();
                app.profile = Some(p);
            }
            Err(err) => {
                app.profile_asked = false;
                app.status = trf!("profilo: {}", err);
            }
        },
        Response::ProfileSaved(res) => match res {
            Ok(()) => {
                app.status = tr("profilo aggiornato").into();
                let _ = req.send(Request::Profile);
            }
            Err(err) => app.status = trf!("profilo: {}", err),
        },
        Response::TgSettings(res) => match res {
            Ok(s) => app.tg_settings = Some(s),
            Err(err) => app.status = trf!("impostazioni: {}", err),
        },
        Response::NotifyDefaults(res) => match res {
            Ok(n) => app.notify_defaults = n,
            Err(err) => app.status = trf!("notifiche: {}", err),
        },
        Response::Folders(res) => match res {
            Ok(list) => app.folders = list,
            Err(err) => app.status = trf!("cartelle: {}", err),
        },
        Response::TgSet(res) => match res {
            Ok(set) => {
                use model::TgSet as S;
                if let S::Notify(k, t) = set {
                    app.notify_defaults.get_or_insert_with(Default::default).set(k, t);
                    app.status = tr("impostazione salvata").into();
                    return;
                }
                if let Some(s) = app.tg_settings.as_mut() {
                    match set {
                        S::Privacy(k, v) => match s.privacy.iter_mut().find(|p| p.0 == k) {
                            Some(p) => p.1 = v,
                            None => s.privacy.push((k, v, false)),
                        },
                        S::Global(f, on) => match f.as_str() {
                            "archive_new" => s.archive_new = on,
                            "keep_archived" => s.keep_archived = on,
                            _ => s.hide_read = on,
                        },
                        S::AccountTtl(d) => s.account_ttl_days = d,
                        S::SessionTtl(d) => s.session_ttl_days = d,
                        S::DefaultTtl(t) => s.default_ttl = t,
                        S::Sensitive(on) => s.sensitive = Some(on),
                        S::ResetWeb(h) => s.web.retain(|w| w.hash != h),
                        S::Notify(..) => {}
                    }
                }
                app.status = tr("impostazione salvata").into();
            }
            Err(err) => app.status = trf!("impostazioni: {}", err),
        },
        Response::Sessions(res) => match res {
            Ok(list) => app.sessions = Some(list),
            Err(err) => app.status = trf!("dispositivi: {}", err),
        },
        Response::SessionEnded(res) => match res {
            Ok(hash) => {
                if let Some(list) = app.sessions.as_mut() {
                    list.retain(|s| s.current || hash.is_some_and(|h| h != s.hash));
                }
                app.status = match hash {
                    Some(_) => tr("sessione chiusa").into(),
                    None => tr("tutte le altre sessioni sono state chiuse").into(),
                };
            }
            Err(err) => app.status = trf!("dispositivi: {}", err),
        },
        Response::Transcribed { peer, id, res } => match res {
            Ok(t) => {
                app.transcripts.insert((peer, id), crate::app::AsrState::Shown(t));
            }
            Err(err) => {
                app.transcripts.remove(&(peer, id));
                app.status = trf!("trascrizione: {}", err);
            }
        },
        Response::Translated { peer, id, auto, target, res } => match res {
            Ok(t) if t.same_as(&target) => {
                app.translations.insert((peer, id), crate::app::TrState::Same);
                if !auto {
                    app.status = tr("il messaggio è già nella tua lingua").into();
                }
            }
            Ok(t) => {
                app.translations.insert((peer, id), crate::app::TrState::Shown(t));
            }
            Err(err) => {
                app.translations.remove(&(peer, id));
                app.status = trf!("traduzione: {}", err);
                if auto {
                    // niente raffiche di errori: la chat smette di tradursi
                    // da sola finché non la si riattiva
                    app.translate.set_auto(peer, false);
                }
            }
        },
        Response::ChatActionDone { peer, action, res } => match res {
            Ok(()) => {
                app.apply_chat_action(peer, action);
                app.status = match action {
                    model::ChatAction::Archive(true) => tr("chat archiviata"),
                    model::ChatAction::Archive(false) => tr("chat tolta dall'archivio"),
                    model::ChatAction::Pin(true) => tr("chat fissata in alto"),
                    model::ChatAction::Pin(false) => tr("chat non più fissata"),
                    model::ChatAction::Mute(true) => tr("notifiche silenziate"),
                    model::ChatAction::Mute(false) => tr("notifiche riattivate"),
                    model::ChatAction::MarkUnread(_) => "",
                    model::ChatAction::Ttl(0) => tr("messaggi effimeri disattivati"),
                    model::ChatAction::Ttl(_) => tr("messaggi effimeri attivati"),
                }
                .into();
            }
            Err(err) => app.status = trf!("azione sulla chat: {}", err),
        },
        Response::TranslateTest(res) => {
            app.tr_test = Some(res.map(|t| match t.source {
                Some(src) => format!("{} ({} → {})", t.text, src.to_uppercase(), app.translate.target_lang().to_uppercase()),
                None => t.text,
            }));
        }
        Response::Dialogs(res) => match res {
            Ok(mut list) => {
                if app.net == crate::send::Net::Updating {
                    app.net = crate::send::Net::Online;
                }
                // il mio profilo (nome e foto in basso a sinistra) appena connessi
                // prima volta: anche cartelle e notifiche predefinite
                if app.profile_tries == 0 {
                    let _ = req.send(Request::Folders);
                    let _ = req.send(Request::NotifyDefaults);
                }
                // la lista arriva anche dalla copia salvata, prima di essere
                // connessi: il profilo (con la foto) si richiede finché non
                // arriva intero, poche volte
                let incomplete = app.profile.as_ref().is_none_or(|p| p.photo.is_none() || p.phone.is_empty());
                if !app.profile_asked && incomplete && app.profile_tries < 4 {
                    app.profile_asked = true;
                    app.profile_tries += 1;
                    let _ = req.send(Request::Profile);
                }
                // chi è in lista è una chat nostra; quella aperta da un link
                // non c'è, ma resta finché la si guarda
                app.guests.retain(|g| !list.iter().any(|d| model::same_peer(d.peer_id, *g)));
                let open = app.open.filter(|o| app.guests.contains(o));
                app.guests.retain(|g| Some(*g) == open);
                if let Some(d) = open.and_then(|o| app.contacts.iter().find(|d| d.peer_id == o)) {
                    list.push(d.clone());
                }
                // la chat aperta, già letta fin qui: la lista può essere partita
                // prima della lettura e riportarne il contatore vecchio
                if let Some(c) = app.current_chat().filter(|c| c.unread == 0 && !app.away) {
                    let ring = app.histories.get(&c.peer_id);
                    if let Some(d) = list.iter_mut().find(|d| model::same_peer(d.peer_id, c.peer_id)) {
                        let seen = |l: &model::LastMsg| ring.is_some_and(|r| r.iter().any(|m| m.id == l.id));
                        if d.last.as_ref().is_some_and(seen) {
                            d.unread = 0;
                        }
                    }
                }
                crate::app::pinned_first(&mut list);
                let sel = app.contacts.get(app.contact_cursor).map(|c| c.peer_id);
                app.contacts = list;
                app.contact_cursor = sel
                    .and_then(|s| app.contacts.iter().position(|c| model::same_peer(c.peer_id, s)))
                    .unwrap_or(0);
            }
            Err(err) => {
                // il worker ha già ritentato: la testata non resta appesa
                if app.net == crate::send::Net::Updating {
                    app.net = crate::send::Net::Online;
                }
                app.status = trf!("lista chat: {}", err);
            }
        },
        Response::Call(ev) => handle_call(app, ev),
        Response::Privacy(res) => match res {
            Ok(p) => app.privacy = Some(p),
            Err(err) => app.status = trf!("privacy: {}", err),
        },
        Response::PrivacySet(res) => match res {
            Ok((category, value)) => {
                if let Some(p) = app.privacy.as_mut() {
                    match p.values.iter_mut().find(|(c, _)| *c == category) {
                        Some(slot) => slot.1 = value,
                        None => p.values.push((category, value)),
                    }
                }
                app.status = tr("privacy aggiornata").into();
            }
            Err(err) => app.status = trf!("privacy: {}", err),
        },
        Response::DefaultTimerSet(res) => match res {
            Ok(secs) => {
                if let Some(p) = app.privacy.as_mut() {
                    p.default_timer = Some(secs);
                }
                app.status = tr("timer predefinito aggiornato").into();
            }
            Err(err) => app.status = trf!("timer: {}", err),
        },
    }
}

/// Aggiorna lo stato della chiamata in `App` in base all'evento del backend.
pub fn handle_call(app: &mut App, ev: model::CallEvent) {
    use model::{CallEvent, CallInfo, CallPhase};
    let now = std::time::Instant::now();
    match ev {
        CallEvent::Incoming { id, peer, peer_ref, peer_name, video } => {
            // Telegram manda solo l'id: il nome dalla lista chat
            let peer_name = if peer_name.is_empty() { name_of(app, peer) } else { peer_name };
            // se c'è già una chiamata attiva/in uscita, non la sovrascriviamo
            if app.call.as_ref().is_some_and(CallInfo::is_live) {
                app.status = trf!("chiamata in arrivo da {}", peer_name);
                return;
            }
            app.call = Some(CallInfo {
                id,
                peer,
                peer_ref,
                peer_name,
                video,
                phase: CallPhase::Incoming,
                connected_at: None,
                ended_at: None,
                muted: false,
                emojis: None,
                video_on: false,
                video_asked: false,
            });
        }
        CallEvent::Outgoing { id, peer, peer_ref, peer_name } => {
            app.status.clear();
            app.call = Some(CallInfo {
                id,
                peer,
                peer_ref,
                peer_name,
                video: false,
                phase: CallPhase::Outgoing,
                connected_at: None,
                ended_at: None,
                muted: false,
                emojis: None,
                video_on: false,
                video_asked: false,
            });
        }
        CallEvent::Ringing { id } => {
            if let Some(c) = app.call.as_mut().filter(|c| c.id == id && c.phase == CallPhase::Outgoing) {
                c.phase = CallPhase::Ringing;
            }
        }
        CallEvent::Active { id } => {
            if let Some(c) = app.call.as_mut().filter(|c| c.id == id && c.is_live()) {
                c.phase = CallPhase::Active;
                if c.connected_at.is_none() {
                    c.connected_at = Some(now);
                }
            }
        }
        CallEvent::Muted { id, muted } => {
            if let Some(c) = app.call.as_mut().filter(|c| c.id == id || id.is_empty()) {
                c.muted = muted;
            }
        }
        CallEvent::Ended { id, reason } => {
            if let Some(c) = app.call.as_mut().filter(|c| (c.id == id || id.is_empty()) && c.is_live()) {
                c.phase = CallPhase::Ended(reason);
                c.ended_at = Some(now);
            }
        }
        CallEvent::Video { id, on } => {
            if let Some(c) = app.call.as_mut().filter(|c| c.id == id) {
                c.video_on = on;
                c.video_asked = false;
            }
        }
        CallEvent::VideoRequest { id } => {
            if let Some(c) = app.call.as_mut().filter(|c| c.id == id && c.is_live()) {
                c.video_asked = true;
            }
        }
        CallEvent::Emojis { id, text } => {
            if let Some(c) = app.call.as_mut().filter(|c| c.id == id) {
                c.emojis = Some(text);
            }
        }
        CallEvent::Missed { id, peer, peer_name, .. } => {
            let peer_name = if peer_name.is_empty() { name_of(app, peer) } else { peer_name };
            if let Some(c) = app.call.as_mut().filter(|c| c.id == id && c.is_live()) {
                c.phase = CallPhase::Ended(tr("Chiamata persa").into());
                c.ended_at = Some(now);
            } else {
                // chiamata persa offline o già chiusa: non deve mai squillare
                app.status = trf!("Chiamata persa da {}", peer_name);
            }
        }
        CallEvent::EndedElsewhere { id, accepted } => {
            if let Some(c) = app.call.as_mut().filter(|c| c.id == id && c.is_live()) {
                let reason = if accepted {
                    tr("Risposta su un altro dispositivo")
                } else {
                    tr("Rifiutata su un altro dispositivo")
                };
                c.phase = CallPhase::Ended(reason.into());
                c.ended_at = Some(now);
            }
        }
        CallEvent::Error(err) => {
            app.status = trf!("chiamata: {}", err);
            if let Some(c) = app.call.as_mut().filter(|c| c.is_live()) {
                c.phase = CallPhase::Ended(err);
                c.ended_at = Some(now);
            }
        }
    }
}

/// Il nome di una persona dalla lista chat (o «sconosciuto»).
fn name_of(app: &App, peer: model::ChatId) -> String {
    app.contacts
        .iter()
        .find(|d| model::same_peer(d.peer_id, peer))
        .map(|d| d.name.clone())
        .unwrap_or_else(|| tr("sconosciuto").into())
}

#[cfg(test)]
mod list_tests {
    use super::*;

    fn message(chat: ChatId) -> Live {
        let row = model::HistoryRow {
            id: 1,
            outgoing: false,
            from: "Anna".into(),
            face: None,
            kind: model::RowKind::Text("ciao".into()),
            reactions: Vec::new(),
            date: 1,
            reply_to: None,
            reply_quote: None,
            fwd: None,
            edited: false,
            comments: None,
        };
        Live::NewMessage { chat, row, dialog: None }
    }

    /// Finestra dietro: il messaggio si vede ma resta da leggere finché non
    /// si torna; davanti, è letto subito.
    #[test]
    fn letto_solo_con_la_finestra_davanti() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let chat = ChatId(5);
        let Live::NewMessage { row, .. } = message(chat) else { unreachable!() };
        let dialog = model::DialogInfo {
            name: "Anna".into(),
            peer_ref: model::ChatRef { id: chat, auth: 0 },
            peer_id: chat,
            is_group: false,
            unread: 0,
            pinned: false,
            last: Some(model::LastMsg::from_row(&row)),
            read_out: 0,
            photo_id: None,
            seen: model::Seen::Unknown,
            broadcast: false,
            contact: false,
            bot: false,
            mute_set: false,
            muted: false,
            archived: false,
            unread_mark: false,
        };
        let mut app = App { contacts: vec![dialog], open: Some(chat), away: true, ..App::default() };
        handle_live(&mut app, message(chat), &tx);
        assert_eq!((app.contacts[0].unread, app.histories[&chat].len()), (1, 1));
        assert!(rx.try_recv().is_err(), "nessuna lettura mandata");
        app.away = false;
        app.read_open(&tx);
        assert_eq!(app.contacts[0].unread, 0);
        assert!(matches!(rx.try_recv(), Ok(Request::MarkRead(_))));
        app.read_open(&tx);
        assert!(rx.try_recv().is_err(), "una volta sola");
    }

    /// Il gruppo dei commenti di un canale scrive di continuo: non entra in
    /// lista e la lista si rilegge una volta sola.
    #[test]
    fn gruppo_dei_commenti_non_diventa_una_chat() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let mut app = App::default();
        let group = ChatId(-1001234567890);
        for _ in 0..5 {
            handle_live(&mut app, message(group), &tx);
        }
        assert!(app.contacts.is_empty());
        assert!(matches!(rx.try_recv(), Ok(Request::Dialogs)));
        assert!(rx.try_recv().is_err(), "la lista si rilegge una volta sola");
    }
}

#[cfg(test)]
mod call_tests {
    use super::*;
    use crate::model::{CallEvent, CallPhase, ChatId, ChatRef};

    #[test]
    fn ciclo_chiamata_in_uscita_e_muto() {
        let mut app = App::default();
        let peer = ChatId(10);
        handle_call(&mut app, CallEvent::Outgoing {
            id: "c1".into(),
            peer,
            peer_ref: ChatRef { id: peer, auth: 0 },
            peer_name: "Anna".into(),
        });
        assert_eq!(app.call.as_ref().unwrap().phase, CallPhase::Outgoing);
        assert!(app.call.as_ref().unwrap().uses_mic());

        handle_call(&mut app, CallEvent::Ringing { id: "c1".into() });
        assert_eq!(app.call.as_ref().unwrap().phase, CallPhase::Ringing);

        handle_call(&mut app, CallEvent::Active { id: "c1".into() });
        assert_eq!(app.call.as_ref().unwrap().phase, CallPhase::Active);
        assert!(app.call.as_ref().unwrap().connected_at.is_some());

        handle_call(&mut app, CallEvent::Muted { id: "c1".into(), muted: true });
        assert!(app.call.as_ref().unwrap().muted);

        handle_call(&mut app, CallEvent::Ended { id: "c1".into(), reason: "Chiamata terminata".into() });
        assert!(matches!(app.call.as_ref().unwrap().phase, CallPhase::Ended(_)));
        assert!(!app.call.as_ref().unwrap().is_live());
    }

    #[test]
    fn persa_offline_non_squilla_e_altrove_chiude() {
        let mut app = App::default();
        handle_call(&mut app, CallEvent::Missed {
            id: "old".into(),
            peer: ChatId(1),
            peer_name: "Luca".into(),
            was_ringing: false,
        });
        assert!(app.call.is_none(), "una chiamata persa offline non deve aprire il banner");

        handle_call(&mut app, CallEvent::Incoming {
            id: "c2".into(),
            peer: ChatId(2),
            peer_ref: ChatRef { id: ChatId(2), auth: 0 },
            peer_name: "Sara".into(),
            video: false,
        });
        assert_eq!(app.call.as_ref().unwrap().phase, CallPhase::Incoming);
        assert!(!app.call.as_ref().unwrap().uses_mic());

        handle_call(&mut app, CallEvent::EndedElsewhere { id: "c2".into(), accepted: true });
        assert_eq!(
            app.call.as_ref().unwrap().phase,
            CallPhase::Ended(tr("Risposta su un altro dispositivo").into())
        );
    }
}
