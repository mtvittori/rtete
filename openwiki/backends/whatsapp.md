---
type: backend
title: WhatsApp backend (whatsapp-rust)
description: The optional, unofficial WhatsApp backend built on whatsapp-rust 0.7 — QR or pair-code linking, the whatsapp.db session, the local JSON/JSONL archive with hot-chat cache and id mapping, event handling, presence re-emission, the request dispatcher, and the 1:1 voice/video calls in wa/call.rs.
tags: [whatsapp, whatsapp-rust, backend, pairing, local-archive, multi-device, presence, voip-calls]
sources:
  - id: openwiki-source-36f054f1f38f2197a6af5bca
    resource: repo://build.rs
  - id: openwiki-source-651d1fb6c9e49916a916ab51
    resource: repo://Cargo.toml
  - id: openwiki-source-a0fd0d32b0edacde0abe4c70
    resource: repo://CHIAMATE.md
  - id: openwiki-source-23775c3de52f3ab95a13cb8b
    resource: repo://README.md
  - id: openwiki-source-a9945ce5fb83420d7891467c
    resource: repo://src/backend/wa/call.rs
  - id: openwiki-source-5282e29a55d4c3315601bfa7
    resource: repo://src/backend/wa/live.rs
  - id: openwiki-source-f8b6ed185c6e26f9b0242389
    resource: repo://src/backend/wa/mod.rs
  - id: openwiki-source-bc27099a99ce839206d235cb
    resource: repo://src/backend/wa/store.rs
  - id: openwiki-source-0a069b3906143584680c8e59
    resource: repo://src/backend/wa/worker.rs
  - id: openwiki-source-f57a68e955fb9bbaf4aac2fd
    resource: repo://src/gui/net.rs
  - id: openwiki-source-ed8bf05e307c6278442542c2
    resource: repo://src/lib.rs
generated: { by: "openwiki/0.7.2", at: "2026-12-26T14:39:32.325Z" }
verified:
  - by: openwiki/0.7.2
    at: 2026-12-26T14:39:32.325Z
---

# WhatsApp backend (whatsapp-rust)

Compiled only with `--features whatsapp` (`whatsapp = ["dep:whatsapp-rust",
"dep:whatsapp-rust-sqlite-storage", "dep:serde", "dep:qrcode"]` in
`Cargo.toml`). Rondine links to an account as a WhatsApp "linked device" using
the multi-device protocol of WhatsApp Web via the pure-Rust `whatsapp-rust`
crate. It is **not an official client**: the README warns that Meta may suspend
the account and recommends a secondary number — a risk the notes about calls
(`CHIAMATE.md`) explicitly carry over to calling. Like Telegram, it exposes only
the neutral types of [the protocol](../architecture/request-response-protocol.md).

| File | Responsibility |
| --- | --- |
| `wa/mod.rs` | `Wa` handle (client + store + calls), protobuf → `StoredMsg`/`HistoryRow` conversion, media download/upload, pairing types, `start`/`start_with`, `has_session` |
| `wa/store.rs` | local archive of chats and messages |
| `wa/live.rs` | `Shared` event handler: stores events and emits `Live` / `Dialogs` |
| `wa/worker.rs` | `run_worker` dispatcher and the `Wa` methods behind each request |
| `wa/call.rs` | `WaCalls`: 1:1 VoIP calls (voice and video) over whatsapp-rust's `voip` API |

## Linking and session

```mermaid
sequenceDiagram
    participant TUI as TUI or GUI
    participant M as wa mod start_with
    participant B as whatsapp-rust Bot
    participant S as wa live Shared
    participant W as wa worker run_worker

    TUI->>M: req_rx, res_tx, pair sink, phone
    M->>M: create data directory and open Store and SqliteStore
    M->>M: create WaCalls and register shutdown hook
    M->>B: builder with on_qr_code, on_event, optional pair code
    M->>B: spawn bot keep handle alive
    M->>S: wait on ready channel
    B->>S: Event::Connected plus prune lids and sync app state
    S-->>M: ready Ok
    M->>W: run_worker(wa, req_rx, res_tx)
    M-->>TUI: dialogs and push name
```

Startup sequence: `start_with(req_rx, res_tx, pair, phone)`

1. creates `<data>/rondine/whatsapp/` (private dir, 0700) and opens the `Store` there;
2. opens the whatsapp-rust SQLite storage at `whatsapp/whatsapp.db`;
3. creates `call::WaCalls` (shared between event handling and call requests)
   and the `live::Shared` handler;
4. builds a `Bot` with `on_qr_code` and `on_event` callbacks; if a phone number
   is supplied, configures pair-code linking (8-character code entered on the
   phone) instead of QR;
5. spawns the bot and keeps its handle alive for the app's lifetime;
6. waits for the first `Event::Connected` (signalled through a one-shot "ready"
   channel), or returns the pairing/connection error;
7. registers the call manager's shutdown hook (`register_shutdown`) so an open
   call is hung up cleanly at exit, starts `worker::run_worker` and returns the
   stored dialogs and the push name.

Pairing progress goes to a `PairSink` (`Arc<dyn Fn(Pairing)>`) with variants
`Qr`, `Code`, `Paired`, `Status`. The TUI uses `terminal_sink`, which renders
the QR with Unicode half blocks (`qrcode` `Dense1x2`); `start` reads the phone
for code pairing from `RONDINE_WA_PHONE` (`env_var("WA_PHONE")`, legacy
`RTETE_WA_PHONE` also accepted). The GUI maps the same events into its own
`Pairing` enum and draws the QR in the window (see
[Desktop GUI](../frontends/gui.md)).

`has_session()` is simply "`whatsapp/whatsapp.db` exists"; the GUI uses it to
decide whether to connect at startup or show the linking page.

### One SQLite in the binary

grammers (via libsql) already links a static SQLite. The WhatsApp storage
crate is pulled in with default features off so it does not bring a second
copy (two static copies would not link). On Windows the `libsqlite3-sys`
bindings still ask the linker for `sqlite3.lib`, so `build.rs` compiles an
empty C file into a stub `sqlite3.lib` when the target is Windows and the
`whatsapp` feature is on. A unit test
(`lo_storage_sqlite_si_apre_accanto_a_libsql`) checks that the storage opens,
migrates and reopens on that shared SQLite. See
[Build, features and platforms](../operations/build-and-platforms.md).

## Local archive (`store.rs`)

WhatsApp servers keep no chat history: messages arrive once (history sync at
pairing, then new messages), so Rondine stores everything locally:

```
<data>/rondine/whatsapp/
 ├─ whatsapp.db          whatsapp-rust session (keys, device)
 ├─ chats.json           Meta: chats[], names, lid→phone aliases, address-book names, state_synced
 └─ msgs/<chat_id>.jsonl one StoredMsg per line, per chat
```

Key rules:

- **Chat ids**: `chat_id_of(jid)` = `2^41 + FNV-1a(jid) mod 2^50`, stable and
  outside Telegram's ranges: above Telegram users (up to 2^40), never negative
  (Telegram groups and channels are negative) and always outside
  `own_msg_ids()`. Message files are named by this numeric id.
- **Message ids**: WhatsApp's textual ids are stored in `StoredMsg.wa`; each
  chat assigns sequential `i32` ids from `ChatMeta.next_id`. `insert` skips
  messages whose WhatsApp id is already stored (history sync and live echo of
  the same message enter once).
- **Writes**: `chats.json` is written atomically (temp file + rename,
  `write_atomic`, with `sync_all` before the rename). New messages newer than
  the last stored one are appended to the JSONL file (opened with
  `private_file`, 0600); out-of-order inserts and updates (edit, revoke,
  reaction) rewrite the whole file atomically.
- **RAM bound**: only the messages of the last `HOT_CHATS = 8` chats touched are
  kept in memory (LRU in `order`); others are re-read from disk on demand.
- **Identity merging**: the same contact can appear as a phone JID
  (`…@s.whatsapp.net`) or an anonymous `…@lid`. `link(lid, pn)` accepts either
  order, records the alias (also pointing the alias's chat-id map entry at the
  phone JID) and merges a duplicate chat into the phone-number chat (messages,
  unread counts added, pinned/unread flags OR-ed, mute extended);
  `canon(jid)` always returns the phone JID when known. On every reopen the
  saved alias table is replayed, folding duplicates left from before the link
  was known. `ContactUpdate` events, `sender_alt` / `recipient_alt` fields on
  messages, the history-sync mappings and the lid↔pn table whatsapp-rust learns
  all feed the same `link`.
- **Names**: `display_name` resolves in order — group/channel subject, then the
  phone address-book name (`contacts`, looked up under the JID, its phone alias
  or its `@lid` alias), then the push name (`names`), then a non-masked chat
  name; a masked WhatsApp name like `+39 •••• 61` (containing `•`) is never
  used, and the fallback is `+<number>` or the JID user part.
- **Mentions**: WhatsApp sends mentions as `@<number>`, usually the anonymous
  `@lid` number. `Store::with_mentions` rewrites an `@` followed by at least six
  digits (and not glued to a letter, so e-mail addresses are left alone) into the
  contact's name when one is known; unknown ones stay as they are. It is applied
  to the last-message preview in the chat list (`Store::dialogs`) and to message
  text when history rows are built (`wa/mod.rs`).
- **Media**: no whatsapp-rust types in the store; the media-bearing protobuf is
  kept base64-encoded in `StoredMsg.media` and decoded back into a `WaMedia`
  inside a `MediaRef`.
- **Status updates**: `status@broadcast` (`STATUS_JID`) is stored like a chat;
  `prune_status` drops statuses older than 24 h (called on connection and
  whenever a status message arrives). Its `ChatId` is exported as
  `model::WA_STATUS` so the GUI can show statuses separately from the chat list.
- **Channels**: `@newsletter` chats are marked as broadcast entries (`is_channel`),
  listed under «Canali»; their unnamed entries get names from the subscribed
  newsletter list on connect.
- **Stickers**: there are no browsable sticker sets; `recent_stickers` scans
  stored messages for stickers and serves them as the "recent" set.

## Events (`live.rs`)

`Shared::handle` receives every whatsapp-rust `Event`; anything not listed here
falls through to a catch-all `_ => {}`:

| Event | Handling |
| --- | --- |
| `Connected` | prune old statuses, set presence "available" (needed to receive online/typing), resolve `@lid` chats to phone numbers, request a full app-state sync of contacts and archive/pin/mute state (version-gated by `state_sync_ver`; resets wacore's MACs/version so the snapshot is not skipped), fetch group and channel names, signal readiness to `start`; after a drop it also emits `Net::Updating` |
| `PairSuccess` / `PairError` / `LoggedOut` / `TemporaryBan` | pairing sink or a failure (before readiness: returned by `start`; after: `Response::LiveErr`) |
| `Messages` | store each message; reactions and protocol messages (revoke, edit) update the stored message instead of creating a row; emit `Live` events |
| `Receipt` | whatsapp-rust 0.7 never sets `is_from_me` on receipts, so `receipt()` decides «mine» by the sender matching this account's own PN or LID. A read/played receipt from one of my devices (the phone) means I read incoming messages: the chat is the group in `source.chat`, or else the chat holding those message ids (`Store::chat_of_wa`, hot chats first, then unread chats on disk); the new unread count is the incoming messages after the last id read (`Store::unread_after`), emitted as `Live::ReadInbox`. A read/played receipt from others raises `read_out` on my messages (`Live::ReadOutbox`, double ticks) |
| `ArchiveUpdate`, `PinUpdate`, `MuteUpdate`, `MarkChatAsReadUpdate` | update `ChatMeta` (creating the chat entry if needed so a state arriving before history — possibly under `@lid` — is not lost; the later merge moves it onto the phone chat) and emit `Live::ChatChanged` |
| `ChatPresence` | `Live::Typing` ("is typing" / "is recording a voice message"), re-emitted every 5 s for up to 30 s until paused or superseded, because WhatsApp sends it only once |
| `Presence` | `Live::Seen` (online is reported as valid for one hour) |
| `IncomingCall`, `MissedCall`, `CallEndedElsewhere` | forwarded to `WaCalls` (see below) |
| `Disconnected` | marks the account down (`WA_DOWN`), emits `Net::Connecting` and drains ringing offers |
| `HistorySync`, `ContactUpdate`, `PushNameUpdate`, `PictureUpdate` | fill the archive, names and avatars |

Typing re-emission is generation-based: each `ChatPresence` increments a
per-chat counter, and a background task re-sends the last state every 5 seconds
at most six times, aborting as soon as the counter moves (a `paused` state, or
an actual message arriving, cancels it). Incoming messages also clear the
indicator immediately.

Bursts of list-affecting events (contacts and photos arrive by the hundreds)
are coalesced by `refresh_soon`: one save and one `Response::Dialogs` 1.5 s
after the first event. Failures before readiness go to `start`'s one-shot
channel; afterwards every error becomes `Response::LiveErr`. History sync only
accepts `@g.us`, `@s.whatsapp.net` and `@lid` conversations (statuses, channels
and broadcast lists are skipped).

## Calls (`wa/call.rs`)

`WaCalls` — created in `start_with`, carried inside `Wa`, wired to `live.rs` —
owns 1:1 voice and video calls on top of whatsapp-rust's `client.voip()` API.
Only one call runs at a time (`active`), incoming offers wait in `ringing`
keyed by call id, and a `starting` flag with a RAII guard makes concurrent
start/accept attempts harmless.

```mermaid
sequenceDiagram
    participant PEER as Peer phone
    participant B as whatsapp-rust voip
    participant C as wa call WaCalls
    participant UI as App via Response::Call

    PEER->>B: Offer
    B->>C: Event::IncomingCall
    C->>UI: CallEvent::Incoming with resolved name
    UI->>C: CallAccept
    C->>B: accept with CallAudio PCM channels
    B-->>C: CallHandle plus watch task
    Note over C,B: MLOW PCM plus Opus escape decoding
    opt Video requested by peer
        B->>C: VideoStateChanged UpgradeRequest with token
        C->>UI: CallEvent::VideoRequest
        UI->>C: CallVideo true accepts with the token
        C->>B: start_video with camera frames
    end
    PEER->>B: Terminate
    B->>C: watch task ends
    C->>UI: CallEvent::Ended with reason
```

Mechanisms worth knowing:

- **Audio paths**: the engine speaks raw MLOW PCM; audio the official apps send
  as standard Opus (or Opus wrapped in an MLOW "escape") arrives as
  `CallEvent::ForeignAudio` and is decoded by Rondine itself — `decode_foreign`
  tries `decode_mlow_escape` first, then plain `decode` (both cargo features
  `voip-mlow` and `voip-libopus` are enabled in `Cargo.toml`; without them
  ForeignAudio is dropped and the call is silent, the bug found in the first
  real-call trial recorded in `CHIAMATE.md`). Frames pushed late are dropped
  rather than queued.
- **Lifetime guards**: the `CallAudio` guard lives inside `ActiveCall`, so
  microphone and speaker switch off exactly when the call entry is dropped —
  including in the watcher task when the `CallHandle` reports the call ended,
  which guarantees exactly one `CallEvent::Ended` even if `hangup()` raced it.
  Dropping `VideoParts` aborts the frame bridge and turns the webcam/decoder
  off the same way.
- **Video upgrade tokens**: when the peer asks for video
  (`VideoState::UpgradeRequest`), the `VideoUpgradeToken` carried in the event
  is stashed in `ActiveCall.video_token`; turning video on then *accepts that
  specific request* via `accept_video(token, …)`, otherwise `start_video`
  begins a new offer. Cancels drop the token; rejects surface an error; a peer
  who stops their camera clears the remote slot.
- **Clean hangup at exit**: `ACTIVE_MGR`, a global `OnceLock<Mutex<Option<(Weak<WaCalls>, Weak<Client>)>>>`,
  holds weak references registered by `register_shutdown`; `hangup_active()`
  (called by the GUI at exit) upgrades them and terminates any open call, while
  the weak refs mean a dead manager is a no-op.
- **Signalling coverage**: reject reasons (`busy`) and terminate reasons are
  mapped to localized end reasons; missed calls and calls answered on another
  device produce `CallEvent::Missed` / `EndedElsewhere`; a WebSocket disconnect
  drains pending ring offers with "connection lost". Group and status targets
  are refused up front ("group calls not supported yet"). Caller names fall back
  to the notification name when the address book has nothing better.

## Dispatcher (`worker.rs`)

`run_worker` mirrors the Telegram dispatcher (see
[Telegram backend](telegram.md)) with these differences:

- `Hist`, `HistOlder`, `Quoted`, `Search`, `Shared`, `Info` and `Dialogs` are
  answered synchronously from the local store. Opening a private chat also
  subscribes to the contact's presence.
- Conversions are gated by `Semaphore(4)`, translations by `Semaphore(3)` and
  avatar lookups by `Semaphore(4)`. For videos, `Conv` first caches the JPEG
  thumbnail embedded in the message as an immediate small preview, then
  downloads the original with `fetch_raw`.
- Outgoing messages are archived immediately (`keep_sent`): the sent protobuf
  is stored with the server-assigned id, falling back to the live echo if the
  server already delivered it. Sticker resends reuse the original CDN reference.
- `Del` revokes the message and then emits `Live::Edited` so the row stays as
  "message deleted"; deleting someone else's message is rejected.
- `Sets` returns an empty list; `SetDocs` returns recent stickers only for
  `RECENT_SET`.
- `Comments` answers "comments only on Telegram"; `Link`/`Join` return "non
  disponibile su WhatsApp".
- `Sessions` returns a single synthetic entry for this PC (other linked devices
  are visible only on the phone); `EndSession` logs the device out and deletes
  the whole `whatsapp/` directory (session and local archive).
- `Star` is synced to the phone via `star_message`/`unstar_message`; Telegram
  keeps stars only locally.
- `Privacy`/`SetPrivacy` proxy whatsapp-rust privacy settings, with blocked
  peers named from the local address book, plus the remembered disappearing-message
  timer (`DefaultTimer`). `NotifyDefaults`, `Folders`, `TgSettings` and `TgSet`
  are Telegram-only and answer accordingly.
- Media download decrypts from the CDN; previews of videos use the JPEG
  thumbnail embedded in the message. Uploads send PNG/JPEG as images and other
  files as documents; voice notes are uploaded as Ogg/Opus with `ptt` and a
  64-level waveform resampled from the recording.
- `CallStart`, `CallAccept`, `CallReject`, `CallHangup`, `CallMute` and
  `CallVideo` forward straight to `WaCalls`; everything else on `Response::Call`
  comes from the call watcher tasks.

## Focus tests

`store.rs` carries targeted unit tests worth running when touching the archive:
`chat_id_stabile_e_fuori_da_telegram` (id range vs Telegram),
`id_degli_stati_come_nel_modello` (`WA_STATUS` export),
`stati_vecchi_via_dopo_24_ore` (24-hour status pruning),
`lid_e_numero_diventano_una_chat_sola` (alias merge across reopen, name
precedence), `rubrica_e_chat_nuova` (contact list, opening ids without chats),
`insert_assegna_id_salta_i_doppi_e_rilegge_dal_disco` (dedup, ids, append order),
`update_cambia_il_messaggio_e_l_anteprima`, `mentions_by_name`,
`dialogs_fissate_poi_recenti_e_nomi` and
`pin_su_lid_sopravvive_al_link_e_salvataggio`. `wa/mod.rs` adds the protobuf
round-trips (`la_foto_porta_il_media_e_torna_indietro`, `testo_e_risposta`,
`reazioni_e_protocollo_non_sono_righe`) and the shared-SQLite check described
above; `wa/call.rs` tests `opus_dentro_mlow_diventa_audio` (an MLOW-escaped Opus
frame round-trips back to audible PCM).

## Known limits

- Unofficial client: Meta may suspend the account (README); calling has the same
  exposure and the notes say to tell the user before the first trial.
- whatsapp-rust 0.7 carries upstream issue
  [#1917](https://github.com/oxidezap/whatsapp-rust/issues/1917): outgoing 1:1
  video may not be decodable on Android (fixed in 0.8). No real call had been
  performed against WhatsApp at the time `CHIAMATE.md` was updated.
- An incoming video WhatsApp call can only be answered voice-only.
- No group calls (refused by `start_call`), no echo cancellation (use headphones),
  no Telegram video on the WhatsApp side of course.

## README drift

The README's WhatsApp section lists forwarding, blocking, chat deletion,
profile photo and the GUI as not yet available, but `worker.rs` implements
`Forward`, `Block`, `DeleteChat`, `ProfilePhoto` and the GUI has a full
WhatsApp environment. Treat the source as authoritative.
