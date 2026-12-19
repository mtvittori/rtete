---
type: backend
title: WhatsApp backend (whatsapp-rust)
description: The optional, unofficial WhatsApp backend built on whatsapp-rust 0.7 — QR or pair-code linking, the whatsapp.db session, the local JSON/JSONL archive with hot-chat cache and lid→phone merging, event translation, the request dispatcher, and the WaCalls call manager (voice/video calls over VoIP MLOW PCM).
tags: [whatsapp, whatsapp-rust, backend, pairing, local-archive, multi-device, presence, calls]
sources:
  - id: openwiki-source-36f054f1f38f2197a6af5bca
    resource: repo://build.rs
  - id: openwiki-source-651d1fb6c9e49916a916ab51
    resource: repo://Cargo.toml
  - id: openwiki-source-23775c3de52f3ab95a13cb8b
    resource: repo://README.md
  - id: openwiki-source-5282e29a55d4c3315601bfa7
    resource: repo://src/backend/wa/live.rs
  - id: openwiki-source-f8b6ed185c6e26f9b0242389
    resource: repo://src/backend/wa/mod.rs
  - id: openwiki-source-bc27099a99ce839206d235cb
    resource: repo://src/backend/wa/store.rs
  - id: openwiki-source-0a069b3906143584680c8e59
    resource: repo://src/backend/wa/worker.rs
generated: { by: "openwiki/0.7.2", at: "2026-12-19T13:49:24.509Z" }
verified:
  - by: openwiki/0.7.2
    at: 2026-12-19T13:49:24.509Z
---

# WhatsApp backend (whatsapp-rust)

Compiled only with `--features whatsapp` (`whatsapp = ["dep:whatsapp-rust",
"dep:whatsapp-rust-sqlite-storage", "dep:serde", "dep:qrcode"]` in
`Cargo.toml`). Rondine links to an account as a WhatsApp "linked device" using
the multi-device protocol of WhatsApp Web via the pure-Rust `whatsapp-rust`
crate. It is **not an official client**: the README warns that Meta may suspend
the account and recommends a secondary number. Like Telegram, it exposes only
the neutral types of [the protocol](../architecture/request-response-protocol.md).

The same manifest enables the crate's `voip-mlow` and `voip-libopus` features on
the `whatsapp-rust` dependency itself, so 1:1 voice and video calls are part of
the WhatsApp feature build (see below).

| File | Responsibility |
| --- | --- |
| `wa/mod.rs` | `Wa` handle (client + store + calls), protobuf → `StoredMsg`/`HistoryRow` conversion, media download/upload, pairing types, `start`/`start_with`, `has_session` |
| `wa/store.rs` | local archive of chats and messages |
| `wa/live.rs` | `Shared` event handler: stores events and emits `Live` / `Dialogs`; routes call events to `WaCalls` |
| `wa/call.rs` | `WaCalls` call manager: ringing/active state, outbound/inbound voice calls, Opus-in-MLOW decoding for foreign audio, webcam/decoder lifecycle and video upgrade tokens |
| `wa/worker.rs` | `run_worker` dispatcher and the `Wa` methods behind each request, including `CallStart`…`CallVideo` |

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
    M->>M: create WaCalls and Shared
    M->>B: builder with on_qr_code, on_event, optional pair code
    M->>B: spawn bot keep handle alive
    M->>S: wait on ready channel
    B->>S: Event::Connected plus prune lids and contacts
    S-->>M: ready Ok
    M->>W: run_worker(wa, req_rx, res_tx)
    M-->>TUI: dialogs and push name
```
*Startup sequence: `start_with` opens the stores and the bot, waits for the first connection, then hands control to the dispatcher.*

Startup sequence: `start_with(req_rx, res_tx, pair, phone)`

1. creates `<data>/rondine/whatsapp/` (private dir, 0700) and opens the `Store` there;
2. opens the whatsapp-rust SQLite storage at `whatsapp/whatsapp.db`;
3. builds a `Bot` with `on_qr_code` and `on_event` callbacks; if a phone number
   is supplied (with at least one digit), configures pair-code linking (8-character
   code entered on the phone) instead of QR;
4. spawns the bot and keeps its handle alive for the app's lifetime;
5. waits for the first `Event::Connected` (signalled through a one-shot "ready"
   channel), or returns the pairing/connection error;
6. registers the call manager for shutdown, starts `worker::run_worker` and
   returns the stored dialogs and the push name.

Pairing progress goes to a `PairSink` (`Arc<dyn Fn(Pairing)>`) with variants
`Qr`, `Code`, `Paired`, `Status`. The TUI uses `terminal_sink`, which renders
the QR with Unicode half blocks (`qrcode` `Dense1x2`); `start` reads the phone
for code pairing from `RONDINE_WA_PHONE` (`WA_PHONE` env lookup). The GUI maps
the same events into its own `Pairing` enum and draws the QR in the window (see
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
 ├─ chats.json           Meta: chats[], names, lid→phone aliases, address-book names, state_synced, state_sync_ver, default_timer
 └─ msgs/<chat_id>.jsonl one StoredMsg per line, per chat
```

Key rules:

- **Chat ids**: `chat_id_of(jid)` = `2^41 + FNV-1a(jid) mod 2^50`, stable and
  outside Telegram's ranges. Message files are named by this numeric id.
- **Message ids**: WhatsApp's textual ids are stored in `StoredMsg.wa`; each
  chat assigns sequential `i32` ids from `ChatMeta.next_id`. `insert` skips
  messages whose WhatsApp id is already stored (history sync and live echo of
  the same message enter once).
- **Writes**: `chats.json` is written atomically (temp file + rename,
  `write_atomic`). New messages newer than the last stored one are appended to
  the JSONL file (opened with `private_file`, 0600); out-of-order inserts and
  updates (edit, revoke, reaction) rewrite the whole file atomically.
- **RAM bound**: only the messages of the last `HOT_CHATS = 8` chats touched are
  kept in memory (LRU in `order`); others are re-read from disk on demand.
- **Identity merging**: the same contact can appear as a phone JID
  (`…@s.whatsapp.net`) or an anonymous `…@lid`. `link(lid, pn)` records the
  alias and `merge` folds a duplicate chat into the phone-number chat
  (messages, unread counts, pinned/muted/unread flags). `canon(jid)` always
  returns the phone JID when known. `ContactUpdate` events, `sender_alt` /
  `recipient_alt` fields on messages, the history-sync mappings and the lid↔pn
  table whatsapp-rust learns all feed the same `link`. On reopen, `Store::open`
  replays the saved aliases and merges any leftover duplicates again.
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
  `prune_status` drops statuses older than 24 h on each connection. Its
  `ChatId` is exported as `model::WA_STATUS` so the GUI can show statuses
  separately from the chat list.
- **Stickers**: there are no browsable sticker sets; `recent_stickers` scans
  stored messages for stickers and serves them as the "recent" set.
- **Communities and channels**: a community parent group (`community` flag) is
  hidden from `dialogs()`; `@newsletter` JIDs are flagged as broadcast entries,
  and unnamed archived channels are fetched individually via
  `channel_jids()` during startup channel sync.

## Events (`live.rs`)

`Shared::handle` receives every whatsapp-rust `Event`; anything not listed here
falls through to a catch-all `_ => {}`:

| Event | Handling |
| --- | --- |
| `Connected` | prune old statuses, set presence "available" (needed to receive online/typing), resolve `@lid` chats to phone numbers, start the one-time full app-state sync, fill group/channel names, signal readiness to `start` |
| `PairSuccess` / `PairError` / `LoggedOut` / `TemporaryBan` | pairing sink or a failure (before readiness: returned by `start`; after: `Response::LiveErr`) |
| `Messages` | store each message; reactions and protocol messages (revoke, edit) update the stored message instead of creating a row; emit `Live` events |
| `Receipt` | whatsapp-rust 0.7 never sets `is_from_me` on receipts, so `receipt()` decides «mine» by the sender matching this account's own PN or LID. A read/played receipt from one of my devices (the phone) means I read incoming messages: the chat is the group in `source.chat`, or else the chat holding those message ids (`Store::chat_of_wa`, hot chats first, then unread chats on disk); the new unread count is the incoming messages after the last id read (`Store::unread_after`), emitted as `Live::ReadInbox`. A read/played receipt from others raises `read_out` on my messages (`Live::ReadOutbox`, double ticks) |
| `ArchiveUpdate`, `PinUpdate`, `MuteUpdate`, `MarkChatAsReadUpdate` | update `ChatMeta` and emit `Live::ChatChanged` (creating the entry first if needed, even under the anonymous `@lid` JID, so a flag never arrives before the chat) |
| `ChatPresence` | `Live::Typing` ("is typing" / "is recording a voice message"), re-emitted every 5 s for up to 30 s until paused or superseded, because WhatsApp sends it only once |
| `Presence` | `Live::Seen` (online is reported as valid for one hour) |
| `HistorySync`, `ContactUpdate`, `PushNameUpdate`, `PictureUpdate` | fill the archive, names and avatars |
| `IncomingCall`, `MissedCall`, `CallEndedElsewhere` | forwarded to `WaCalls` (see below) |
| `Disconnected` | `WaCalls::on_disconnected` drains pending ringing offers and reports them ended |

On `Connected`, three background jobs run: lid resolution (look up each linked-lid
counterpart via whatsapp-rust's learned lid↔pn table, also merging my own LID and
PN identities into one «You» chat), `sync_contacts` and `sync_channels`.

`sync_contacts` forces a full app-state snapshot **once per version** (`STATE_SYNC_VER = 2`,
stored in `chats.json`): unless already synced at that version, it clears the mutation MACs and hash
state in the SQLite backend for `CriticalUnblockLow` (address book, only when no contacts were seen
before), `RegularLow` (archive/pin) and `RegularHigh` (mute), then runs
`AppStateSync` for each patch, resolves lids again, and marks the store synced only if still connected.
This guarantees wacore does not skip the snapshot as "already seen". `sync_channels` fills in missing
names for groups (including community parents, which are marked and hidden from the list) and
subscribed newsletters/channels, fetching metadata one by one for unnamed archived channels.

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

## Calls (`call.rs`)

`WaCalls` is the 1:1 voice/video call manager shared between `live::Shared`
(incoming events) and `Wa`/the dispatcher (UI requests). State is minimal: an
optional `ActiveCall` (current or outgoing call), a map of `ringing` incoming
offers keyed by call id, and an atomic `starting` guard so only one start/accept
proceeds at a time. Everything surfaces to the app as `Response::Call(CallEvent)`
— see [Calls](../features/calls.md) for the neutral model and how the frontends use it.

- **Outgoing**: `start_call` refuses groups (`@g.us`) and status, refuses when a
  call is already active, starts the local PCM audio (`CallAudio`), and connects
  it to `client.voip().call(&jid).audio(mic_rx, spk_tx).start()`, emitting
  `CallEvent::Outgoing`. Accepting an offer works the same way through
  `client.voip().accept(...)`, removing the offer from `ringing` first (if gone,
  the call reports itself ended). `reject_call` rejects via the client and emits
  `Ended`; `hangup` drops the audio guard immediately (silencing mic/speaker),
  sends `<terminate>` to the peer and emits `Ended`.
- **Signalling events**: `on_incoming_event` handles `Offer` (skipping offline
  and group offers; resolves the caller JID through `Store::canon` and prefers
  the notification push name when the display name is just a masked number or
  `@lid`), `PreAccept`/`Accept` (mapped to `Ringing`/`Active` when they match our
  active call), `Reject` and `Terminate` (reason recorded on the active call for
  the watcher to report, mapped from busy/timeout/rejected). `on_missed` emits
  `CallEvent::Missed` (flagging whether we were still ringing), and
  `on_ended_elsewhere` reports answer-or-reject from another of my devices.
- **Watcher**: every started call gets a task following the `CallHandle` event
  stream until `wait_ended`, guaranteeing the audio guard is always released and
  exactly one `Ended` reaches the app (a second one is suppressed if `hangup()`
  already removed the call). Audio the *other side* sends in standard Opus — the
  official apps often do — arrives as `ForeignAudio` and is decoded by
  `decode_foreign`: first tried as Opus wrapped in an MLOW "escape" packet, then
  as plain Opus, and pushed to the speaker channel; success/error counters are
  logged periodically. Relay failures and audio-format mismatches become a
  diagnostic end reason shown on `Ended`.
- **Video**: `set_video(true)` starts the local `Camera` and a remote-frame
  `Decoder` plus a bridge task that forwards frames without ever queueing behind
  backlog (dropping stale frames beats accumulating latency). If the peer sent a
  `VideoState::UpgradeRequest`, turning video on is accepting that request: the
  stored `VideoUpgradeToken` is consumed via `accept_video`; otherwise plain
  `start_video`. Peer-side state changes emit `VideoRequest`/`Video`/`Error`, and
  the peer stopping their camera clears the remote slot. Dropping the video parts
  (turning video off, call end) aborts the bridge and releases camera/decoder.
- **Shutdown**: `register_shutdown` stores weak references to the active manager
  and client; `hangup_active()` (called at app exit) hangs up any open call cleanly.
- **Group and conference calls are not supported** (`le chiamate di gruppo non sono ancora supportate`).

A small unit test (`opus_dentro_mlow_diventa_audio` in `call.rs`) round-trips a
tone through an MLOW-escape Opus encoder/decoder to keep the foreign-audio path honest.

## Dispatcher (`worker.rs`)

`run_worker` mirrors the Telegram dispatcher (see
[Telegram backend](telegram.md)) with these differences:

- `Hist`, `HistOlder`, `Quoted`, `Search`, `Shared`, `Info` and `Dialogs` are
  answered synchronously from the local store. Opening a private chat also
  subscribes to the contact's presence.
- Conversions use `Semaphore(4)` (`Conv` first emits the tiny JPEG preview that
  travels inside the message via `inline_preview`, then converts the original
  under the permit), translations `Semaphore(3)` and profile-avatar downloads
  `Semaphore(4)`. One task per network request.
- Outgoing messages are archived immediately (`keep_sent`): the sent protobuf
  is stored with the server-assigned id, falling back to the live echo if the
  server already delivered it. Sticker resends reuse the original CDN reference.
- `Del` revokes the message and then emits `Live::Edited` so the row stays as
  "message deleted"; deleting someone else's message is rejected.
- `Sets` returns an empty list; `SetDocs` returns recent stickers only for
  `RECENT_SET`.
- `Comments` answers "comments only on Telegram"; `Link`/`Join` return "non
  disponibile su WhatsApp". Telegram-only requests (`NotifyDefaults`, `Folders`,
  `TgSettings`, `TgSet`) answer empty/errors.
- `Sessions` returns a single synthetic entry for this PC (other linked devices
  are visible only on the phone); `EndSession` logs the device out and deletes
  the whole `whatsapp/` directory (session and local archive).
- `Star` is synced to the phone via `star_message`/`unstar_message`; Telegram
  keeps stars only locally. Privacy settings, the block list, disappearing-timer
  defaults, forwarding, blocking, chat deletion, profile editing and the profile
  photo are implemented against the server.
- Media download decrypts from the CDN; previews of videos use the JPEG
  thumbnail embedded in the message rather than downloading the video. Uploads send PNG/JPEG as images and other
  files as documents.
- `CallStart`, `CallAccept`, `CallReject`, `CallHangup`, `CallMute` and
  `CallVideo` delegate straight to `WaCalls` (spawning tasks except the synchronous mute toggle).

## Focus tests

`store.rs` carries targeted unit tests worth running when touching the archive:
`chat_id_stabile_e_fuori_da_telegram` (id range vs Telegram),
`lid_e_numero_diventano_una_chat_sola` (alias merge across reopen),
`insert_assegna_id_salta_i_doppi_e_rilegge_dal_disco` (dedup, ids, append order),
`update_cambia_il_messaggio_e_l_anteprima` (edit/revoke rewrite preview),
`mentions_by_name`, `stati_vecchi_via_dopo_24_ore`,
`dialogs_fissate_poi_recenti_e_nomi` ordering, and `rubrica_e_chat_nuova`
(address-book search opening a not-yet-existing chat). `wa/mod.rs` adds the
protobuf round-trips (`la_foto_porta_il_media_e_torna_indietro`,
`testo_e_risposta`, `reazioni_e_protocollo_non_sono_righe`) and the shared-SQLite
check described above. `wa/call.rs` adds the Opus/MLOW decode round-trip. See
[Unit tests](../testing/unit-tests.md).

## README drift

The README's WhatsApp section lists forwarding, blocking, chat deletion,
profile photo and the GUI as not yet available, but `worker.rs` implements
`Forward`, `Block`, `DeleteChat`, `ProfilePhoto` and the GUI has a full
WhatsApp environment. Treat the source as authoritative.
