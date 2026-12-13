//! Impostazioni dell'account Telegram: privacy, bloccati, chat da
//! sconosciuti, sicurezza (verifica in due passaggi, siti collegati,
//! autodistruzione, scadenza delle sessioni), timer predefinito, contenuti
//! sensibili; e le cartelle delle chat, usate come filtri della lista.

use grammers_client::session::types::PeerId;
use grammers_client::{tl, Client};

use super::to_chat_id;
use crate::model::{BlockedPeer, ChatId, ChatRef, Folder, NotifyDefaults, TgSettings, TypeNotify, WebSession};

/// Le voci di privacy gestite, coi nomi usati fra backend e interfaccia.
pub const PRIVACY_KEYS: [&str; 11] = [
    "phone_number",
    "added_by_phone",
    "status_timestamp",
    "profile_photo",
    "about",
    "birthday",
    "forwards",
    "phone_call",
    "phone_p2p",
    "chat_invite",
    "voice_messages",
];

fn key(name: &str) -> Option<tl::enums::InputPrivacyKey> {
    use tl::enums::InputPrivacyKey as K;
    Some(match name {
        "phone_number" => K::PhoneNumber,
        "added_by_phone" => K::AddedByPhone,
        "status_timestamp" => K::StatusTimestamp,
        "profile_photo" => K::ProfilePhoto,
        "about" => K::About,
        "birthday" => K::Birthday,
        "forwards" => K::Forwards,
        "phone_call" => K::PhoneCall,
        "phone_p2p" => K::PhoneP2P,
        "chat_invite" => K::ChatInvite,
        "voice_messages" => K::VoiceMessages,
        _ => return None,
    })
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn user_id(id: i64) -> ChatId {
    PeerId::user(id).map(to_chat_id).unwrap_or(ChatId(id))
}

/// La regola di base («all», «contacts», «none») e se ci sono eccezioni
/// (persone o gruppi, amici stretti, Premium, bot).
pub fn classify(rules: &[tl::enums::PrivacyRule]) -> (&'static str, bool) {
    use tl::enums::PrivacyRule as R;
    let base = if rules.iter().any(|r| matches!(r, R::PrivacyValueAllowAll)) {
        "all"
    } else if rules.iter().any(|r| matches!(r, R::PrivacyValueAllowContacts)) {
        "contacts"
    } else {
        "none"
    };
    let extra = rules.iter().any(|r| {
        !matches!(r, R::PrivacyValueAllowAll | R::PrivacyValueAllowContacts | R::PrivacyValueDisallowAll | R::PrivacyValueDisallowContacts)
    });
    (base, extra)
}

/// Le regole da mandare: le eccezioni di prima (prima i divieti, poi i
/// permessi) e in fondo la nuova regola di base.
fn rebuild(
    old: &tl::types::account::PrivacyRules,
    base: &str,
) -> Result<Vec<tl::enums::InputPrivacyRule>, String> {
    use tl::enums::{InputPrivacyRule as I, PrivacyRule as R};
    let input_user = |id: i64| -> tl::enums::InputUser {
        let hash = old.users.iter().find_map(|u| match u {
            tl::enums::User::User(u) if u.id == id => u.access_hash,
            _ => None,
        });
        tl::types::InputUser { user_id: id, access_hash: hash.unwrap_or(0) }.into()
    };
    let mut deny = Vec::new();
    let mut allow = Vec::new();
    for r in &old.rules {
        match r {
            R::PrivacyValueDisallowUsers(u) => deny.push(I::InputPrivacyValueDisallowUsers(tl::types::InputPrivacyValueDisallowUsers {
                users: u.users.iter().map(|&id| input_user(id)).collect(),
            })),
            R::PrivacyValueDisallowChatParticipants(c) => deny.push(I::InputPrivacyValueDisallowChatParticipants(
                tl::types::InputPrivacyValueDisallowChatParticipants { chats: c.chats.clone() },
            )),
            R::PrivacyValueDisallowBots => deny.push(I::InputPrivacyValueDisallowBots),
            R::PrivacyValueAllowUsers(u) => allow.push(I::InputPrivacyValueAllowUsers(tl::types::InputPrivacyValueAllowUsers {
                users: u.users.iter().map(|&id| input_user(id)).collect(),
            })),
            R::PrivacyValueAllowChatParticipants(c) => allow.push(I::InputPrivacyValueAllowChatParticipants(
                tl::types::InputPrivacyValueAllowChatParticipants { chats: c.chats.clone() },
            )),
            R::PrivacyValueAllowCloseFriends => allow.push(I::InputPrivacyValueAllowCloseFriends),
            R::PrivacyValueAllowPremium => allow.push(I::InputPrivacyValueAllowPremium),
            R::PrivacyValueAllowBots => allow.push(I::InputPrivacyValueAllowBots),
            _ => {}
        }
    }
    let tail = match base {
        "all" => vec![I::InputPrivacyValueAllowAll],
        "contacts" => vec![I::InputPrivacyValueAllowContacts, I::InputPrivacyValueDisallowAll],
        "none" => vec![I::InputPrivacyValueDisallowAll],
        other => return Err(format!("valore sconosciuto: {other}")),
    };
    // con «tutti» i permessi in più non servono, con «nessuno» i divieti
    let mut out = Vec::new();
    if base != "none" {
        out.extend(deny);
    }
    if base != "all" {
        out.extend(allow);
    }
    out.extend(tail);
    Ok(out)
}

async fn privacy_rules(client: &Client, name: &str) -> Result<tl::types::account::PrivacyRules, String> {
    let k = key(name).ok_or_else(|| format!("voce sconosciuta: {name}"))?;
    let tl::enums::account::PrivacyRules::Rules(r) =
        client.invoke(&tl::functions::account::GetPrivacy { key: k }).await.map_err(err)?;
    Ok(r)
}

pub async fn set_privacy(client: &Client, name: &str, base: &str) -> Result<(), String> {
    let old = privacy_rules(client, name).await?;
    let rules = rebuild(&old, base)?;
    let k = key(name).ok_or_else(|| format!("voce sconosciuta: {name}"))?;
    client.invoke(&tl::functions::account::SetPrivacy { key: k, rules }).await.map_err(err)?;
    Ok(())
}

async fn global(client: &Client) -> Result<tl::types::GlobalPrivacySettings, String> {
    let tl::enums::GlobalPrivacySettings::Settings(g) =
        client.invoke(&tl::functions::account::GetGlobalPrivacySettings {}).await.map_err(err)?;
    Ok(g)
}

/// Chat da sconosciuti e conferme di lettura: si cambia solo il campo
/// chiesto, il resto (regali, messaggi a pagamento) resta com'è.
pub async fn set_global(client: &Client, field: &str, on: bool) -> Result<(), String> {
    let mut g = global(client).await?;
    match field {
        "archive_new" => g.archive_and_mute_new_noncontact_peers = on,
        "keep_archived" => g.keep_archived_unmuted = on,
        "hide_read" => g.hide_read_marks = on,
        other => return Err(format!("voce sconosciuta: {other}")),
    }
    client
        .invoke(&tl::functions::account::SetGlobalPrivacySettings { settings: g.into() })
        .await
        .map_err(err)?;
    Ok(())
}

pub async fn set_account_ttl(client: &Client, days: i32) -> Result<(), String> {
    client
        .invoke(&tl::functions::account::SetAccountTtl { ttl: tl::types::AccountDaysTtl { days }.into() })
        .await
        .map_err(err)?;
    Ok(())
}

pub async fn set_session_ttl(client: &Client, days: i32) -> Result<(), String> {
    client
        .invoke(&tl::functions::account::SetAuthorizationTtl { authorization_ttl_days: days })
        .await
        .map_err(err)?;
    Ok(())
}

pub async fn set_default_ttl(client: &Client, secs: i32) -> Result<(), String> {
    client.invoke(&tl::functions::messages::SetDefaultHistoryTtl { period: secs }).await.map_err(err)?;
    Ok(())
}

pub async fn set_sensitive(client: &Client, on: bool) -> Result<(), String> {
    client.invoke(&tl::functions::account::SetContentSettings { sensitive_enabled: on }).await.map_err(err)?;
    Ok(())
}

pub async fn reset_web(client: &Client, hash: i64) -> Result<(), String> {
    client.invoke(&tl::functions::account::ResetWebAuthorization { hash }).await.map_err(err)?;
    Ok(())
}

/// Tutte le impostazioni in una volta (le voci che non arrivano restano
/// vuote invece di far fallire la pagina).
pub async fn load(client: &Client) -> Result<TgSettings, String> {
    let mut s = TgSettings::default();
    for name in PRIVACY_KEYS {
        if let Ok(r) = privacy_rules(client, name).await {
            let (base, extra) = classify(&r.rules);
            s.privacy.push((name.to_string(), base.to_string(), extra));
        }
    }
    // il primo errore vero (rete) si riporta: senza privacy la pagina è vuota
    if s.privacy.is_empty() {
        privacy_rules(client, "status_timestamp").await?;
    }
    if let Ok(g) = global(client).await {
        s.archive_new = g.archive_and_mute_new_noncontact_peers;
        s.keep_archived = g.keep_archived_unmuted;
        s.hide_read = g.hide_read_marks;
    }
    if let Ok(tl::enums::account::Password::Password(p)) = client.invoke(&tl::functions::account::GetPassword {}).await {
        s.two_fa = p.has_password;
        s.two_fa_hint = p.hint.unwrap_or_default();
        s.recovery_email = p.has_recovery;
        s.login_email = p.login_email_pattern.unwrap_or_default();
    }
    if let Ok(tl::enums::account::WebAuthorizations::Authorizations(w)) =
        client.invoke(&tl::functions::account::GetWebAuthorizations {}).await
    {
        s.web = w
            .authorizations
            .into_iter()
            .map(|a| {
                let tl::enums::WebAuthorization::Authorization(a) = a;
                WebSession {
                    hash: a.hash,
                    domain: a.domain,
                    browser: a.browser,
                    platform: a.platform,
                    ip: a.ip,
                    region: a.region,
                    active: a.date_active as i64,
                }
            })
            .collect();
    }
    if let Ok(tl::enums::AccountDaysTtl::Ttl(t)) = client.invoke(&tl::functions::account::GetAccountTtl {}).await {
        s.account_ttl_days = t.days;
    }
    if let Ok(tl::enums::account::Authorizations::Authorizations(a)) =
        client.invoke(&tl::functions::account::GetAuthorizations {}).await
    {
        s.session_ttl_days = a.authorization_ttl_days;
    }
    if let Ok(tl::enums::DefaultHistoryTtl::Ttl(t)) = client.invoke(&tl::functions::messages::GetDefaultHistoryTtl {}).await {
        s.default_ttl = t.period;
    }
    if let Ok(tl::enums::account::ContentSettings::Settings(c)) =
        client.invoke(&tl::functions::account::GetContentSettings {}).await
    {
        s.sensitive = c.sensitive_can_change.then_some(c.sensitive_enabled);
    }
    s.blocked = blocked(client).await.unwrap_or_default();
    Ok(s)
}

/// I bloccati (persone e canali), coi riferimenti per sbloccarli.
async fn blocked(client: &Client) -> Result<Vec<BlockedPeer>, String> {
    let res = client
        .invoke(&tl::functions::contacts::GetBlocked { my_stories_from: false, offset: 0, limit: 200 })
        .await
        .map_err(err)?;
    let (list, users, chats) = match res {
        tl::enums::contacts::Blocked::Blocked(b) => (b.blocked, b.users, b.chats),
        tl::enums::contacts::Blocked::Slice(b) => (b.blocked, b.users, b.chats),
    };
    let mut out = Vec::new();
    for b in list {
        let tl::enums::PeerBlocked::Blocked(b) = b;
        match b.peer_id {
            tl::enums::Peer::User(p) => {
                let found = users.iter().find_map(|u| match u {
                    tl::enums::User::User(u) if u.id == p.user_id => Some(u),
                    _ => None,
                });
                let name = found
                    .map(|u| {
                        let n = format!("{} {}", u.first_name.clone().unwrap_or_default(), u.last_name.clone().unwrap_or_default());
                        let n = n.trim().to_string();
                        if n.is_empty() {
                            u.username.clone().map(|x| format!("@{x}")).unwrap_or_else(|| crate::tr("senza nome").into())
                        } else {
                            n
                        }
                    })
                    .unwrap_or_else(|| crate::tr("senza nome").into());
                let id = user_id(p.user_id);
                let auth = found.and_then(|u| u.access_hash).unwrap_or(0);
                out.push(BlockedPeer { peer: id, peer_ref: ChatRef { id, auth }, name });
            }
            tl::enums::Peer::Channel(p) => {
                let found = chats.iter().find_map(|c| match c {
                    tl::enums::Chat::Channel(c) if c.id == p.channel_id => Some(c),
                    _ => None,
                });
                let id = PeerId::channel(p.channel_id).map(to_chat_id).unwrap_or(ChatId(p.channel_id));
                out.push(BlockedPeer {
                    peer: id,
                    peer_ref: ChatRef { id, auth: found.and_then(|c| c.access_hash).unwrap_or(0) },
                    name: found.map(|c| c.title.clone()).unwrap_or_default(),
                });
            }
            tl::enums::Peer::Chat(_) => {}
        }
    }
    out.sort_by_cached_key(|b| b.name.to_lowercase());
    Ok(out)
}

fn notify_peer(kind: u8) -> tl::enums::InputNotifyPeer {
    match kind {
        0 => tl::enums::InputNotifyPeer::InputNotifyUsers,
        1 => tl::enums::InputNotifyPeer::InputNotifyChats,
        _ => tl::enums::InputNotifyPeer::InputNotifyBroadcasts,
    }
}

/// Le notifiche predefinite dei tre tipi di chat.
pub async fn notify_defaults(client: &Client) -> Result<NotifyDefaults, String> {
    let mut out = NotifyDefaults::default();
    let now = jiff::Timestamp::now().as_second();
    for k in 0..3u8 {
        let tl::enums::PeerNotifySettings::Settings(n) = client
            .invoke(&tl::functions::account::GetNotifySettings { peer: notify_peer(k) })
            .await
            .map_err(err)?;
        out.set(
            k,
            TypeNotify {
                muted: n.mute_until.is_some_and(|t| t as i64 > now),
                previews: n.show_previews.unwrap_or(true),
            },
        );
    }
    Ok(out)
}

pub async fn set_notify(client: &Client, kind: u8, t: TypeNotify) -> Result<(), String> {
    let settings = tl::types::InputPeerNotifySettings {
        show_previews: Some(t.previews),
        silent: None,
        mute_until: Some(if t.muted { i32::MAX } else { 0 }),
        sound: None,
        stories_muted: None,
        stories_hide_sender: None,
        stories_sound: None,
    };
    client
        .invoke(&tl::functions::account::UpdateNotifySettings { peer: notify_peer(kind), settings: settings.into() })
        .await
        .map_err(err)?;
    Ok(())
}

fn input_chat(p: &tl::enums::InputPeer) -> Option<ChatId> {
    use tl::enums::InputPeer as P;
    let id = match p {
        P::User(u) => PeerId::user(u.user_id),
        P::UserFromMessage(u) => PeerId::user(u.user_id),
        P::Chat(c) => PeerId::chat(c.chat_id),
        P::Channel(c) => PeerId::channel(c.channel_id),
        P::ChannelFromMessage(c) => PeerId::channel(c.channel_id),
        P::PeerSelf => Some(PeerId::self_user()),
        P::Empty => None,
    }?;
    Some(to_chat_id(id))
}

/// Le cartelle delle chat (senza quella «Tutte», che c'è già).
pub async fn folders(client: &Client) -> Result<Vec<Folder>, String> {
    let tl::enums::messages::DialogFilters::Filters(res) =
        client.invoke(&tl::functions::messages::GetDialogFilters {}).await.map_err(err)?;
    let peers = |v: &[tl::enums::InputPeer]| v.iter().filter_map(input_chat).collect::<Vec<_>>();
    let title = |t: &tl::enums::TextWithEntities| {
        let tl::enums::TextWithEntities::Entities(t) = t;
        t.text.clone()
    };
    Ok(res
        .filters
        .iter()
        .filter_map(|f| match f {
            tl::enums::DialogFilter::Filter(f) => Some(Folder {
                id: f.id,
                title: title(&f.title),
                include: peers(&f.include_peers),
                exclude: peers(&f.exclude_peers),
                pinned: peers(&f.pinned_peers),
                contacts: f.contacts,
                non_contacts: f.non_contacts,
                groups: f.groups,
                broadcasts: f.broadcasts,
                bots: f.bots,
                exclude_muted: f.exclude_muted,
                exclude_read: f.exclude_read,
                exclude_archived: f.exclude_archived,
            }),
            tl::enums::DialogFilter::Chatlist(f) => Some(Folder {
                id: f.id,
                title: title(&f.title),
                include: peers(&f.include_peers),
                pinned: peers(&f.pinned_peers),
                ..Default::default()
            }),
            tl::enums::DialogFilter::Default => None,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tl::enums::{InputPrivacyRule as I, PrivacyRule as R};

    #[test]
    fn base_ed_eccezioni() {
        assert_eq!(classify(&[R::PrivacyValueAllowAll]), ("all", false));
        assert_eq!(classify(&[R::PrivacyValueAllowContacts, R::PrivacyValueDisallowAll]), ("contacts", false));
        assert_eq!(classify(&[R::PrivacyValueDisallowAll]), ("none", false));
        let with_user = [
            R::PrivacyValueDisallowUsers(tl::types::PrivacyValueDisallowUsers { users: vec![5] }),
            R::PrivacyValueAllowAll,
        ];
        assert_eq!(classify(&with_user), ("all", true));
    }

    #[test]
    fn cambiare_la_base_tiene_le_eccezioni() {
        let old = tl::types::account::PrivacyRules {
            rules: vec![
                R::PrivacyValueDisallowUsers(tl::types::PrivacyValueDisallowUsers { users: vec![5] }),
                R::PrivacyValueAllowUsers(tl::types::PrivacyValueAllowUsers { users: vec![7] }),
                R::PrivacyValueAllowContacts,
            ],
            chats: vec![],
            users: vec![],
        };
        // contatti: divieto, permesso, poi la base
        let r = rebuild(&old, "contacts").unwrap();
        assert!(matches!(r[0], I::InputPrivacyValueDisallowUsers(_)));
        assert!(matches!(r[1], I::InputPrivacyValueAllowUsers(_)));
        assert!(matches!(r[2], I::InputPrivacyValueAllowContacts));
        assert!(matches!(r.last(), Some(I::InputPrivacyValueDisallowAll)));
        // tutti: restano i divieti, i permessi non servono
        let r = rebuild(&old, "all").unwrap();
        assert_eq!(r.len(), 2);
        assert!(matches!(r[0], I::InputPrivacyValueDisallowUsers(_)));
        // nessuno: restano i permessi
        let r = rebuild(&old, "none").unwrap();
        assert!(matches!(r[0], I::InputPrivacyValueAllowUsers(_)));
        assert!(matches!(r[1], I::InputPrivacyValueDisallowAll));
    }

    #[test]
    fn cartella_per_categorie_ed_eccezioni() {
        let f = Folder { groups: true, exclude_muted: true, exclude: vec![ChatId(-3)], ..Default::default() };
        let d = |id: i64, group: bool, muted: bool| crate::model::DialogInfo {
            name: String::new(),
            peer_ref: ChatRef { id: ChatId(id), auth: 0 },
            peer_id: ChatId(id),
            is_group: group,
            unread: 0,
            pinned: false,
            last: None,
            read_out: 0,
            contact: false,
            bot: false,
            mute_set: false,
            broadcast: false,
            muted,
            archived: false,
            unread_mark: false,
            photo_id: None,
            seen: crate::model::Seen::Unknown,
        };
        assert!(f.contains(&d(-1, true, false)));
        assert!(!f.contains(&d(-2, true, true)), "silenziata esclusa");
        assert!(!f.contains(&d(-3, true, false)), "esclusa a mano");
        assert!(!f.contains(&d(4, false, false)), "persona non richiesta");
    }

    #[test]
    fn predefiniti_per_tipo() {
        let mut n = NotifyDefaults::default();
        n.set(1, TypeNotify { muted: true, previews: false });
        let mut d = crate::model::DialogInfo {
            name: String::new(),
            peer_ref: ChatRef { id: ChatId(-1), auth: 0 },
            peer_id: ChatId(-1),
            is_group: true,
            unread: 0,
            pinned: false,
            last: None,
            read_out: 0,
            contact: false,
            bot: false,
            mute_set: false,
            broadcast: false,
            muted: false,
            archived: false,
            unread_mark: false,
            photo_id: None,
            seen: crate::model::Seen::Unknown,
        };
        assert!(n.for_dialog(&d).muted, "gruppo: silenziato");
        d.broadcast = true;
        assert!(!n.for_dialog(&d).muted, "canale: no");
        d.is_group = false;
        d.broadcast = false;
        assert_eq!(n.for_dialog(&d), TypeNotify::default());
    }
}
