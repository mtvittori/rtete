---
type: backend
title: WhatsApp backend (whatsapp-rust)
description: The optional, unofficial WhatsApp backend built on whatsapp-rust 0.7 — QR or pair-code linking, the whatsapp.db session, the local JSON/JSONL archive with hot-chat cache and id mapping, event handling, presence re-emission, and the request dispatcher. Calls are documented as future work behind disabled voip features.
tags: [whatsapp, whatsapp-rust, backend, pairing, local-archive, multi-device, presence]
sources:
  - id: openwiki-source-36f054f1f38f2197a6af5bca
    resource: repo://build.rs
  - id: openwiki-source-651d1fb6c9e49916a916ab51
    resource: repo://Cargo.toml
  - id: openwiki-source-a0fd0d32b0edacde0abe4c70
    resource: repo://CHIAMATE.md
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
generated: { by: "openwiki/0.7.2", at: "2026-12-12T01:08:11.487Z" }
verified:
  - by: openwiki/0.7.2
    at: 2026-12-12T01:08:11.487Z
---

# WhatsApp backend (whatsapp-rust)

Compiled only with `--features whatsapp` (`whatsapp = ["dep:whatsapp-rust",
"dep:whatsapp-rust-sqlite-storage", "dep:serde", "dep:qrcode"]` in
`Cargo.toml`). Rondine links to an account as a WhatsApp "linked device" using
the multi-device protocol of WhatsApp Web via the pure-Rust `whatsapp-rust`
crate. It is **not an official client**: the README warns that Meta may suspend
the account and recommends a secondary number. Like Telegram, it exposes only
the neutral types of [the protocol](../architecture/request-response-protocol.md).

| File | Responsibility |
| --- | --- |
| `wa/mod.rs` | `Wa` handle (client + store), protobuf → `StoredMsg`/`HistoryRow` conversion, media download/upload, pairing types, `start`/`start_with`, `has_session` |
| `wa/store.rs` | local archive of chats and messages |
| `wa/live.rs` | `Shared` event handler: stores events and emits `Live` / `Dialogs` |
| `wa/worker.rs` | `run_worker` dispatcher and the `Wa` methods behind each request |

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
    M->>B: builder with on_qr_code, on_event, optional pair code
    M->>B: spawn bot keep handle alive
    M->>S: wait on ready channel
    B->>S: Event::Connected plus prune lids and contacts
    S-->>M: ready Ok
    M->>W: run_worker(wa, req_rx, res_tx)
    M-->>TUI: dialogs and push name
```

Startup sequence: `start_with(req_rx, res_tx, pair, phone)`

1. creates `<data>/rondine/whatsapp/` (private dir, 0700) and opens the `Store` there;
2. opens the whatsapp-rust SQLite storage at `whatsapp/whatsapp.db`;
3. builds a `Bot` with `on_qr_code` and `on_event` callbacks; if a phone number
   is supplied, configures pair-code linking (8-character code entered on the
   phone) instead of QR;
4. spawns the bot and keeps its handle alive for the app's lifetime;
5. waits for the first `Event::Connected` (signalled through a one-shot "ready"
   channel), or returns the pairing/connection error;
6. starts `worker::run_worker` and returns the stored dialogs and the push name.

Pairing progress goes to a `PairSink` (`Arc<dyn Fn(Pairing)>`) with variants
`Qr`, `Code`, `Paired`, `Status`. The TUI uses `terminal_sink`, which renders
the QR with Unicode half blocks (`qrcode` `Dense1x2`); `start` reads the phone
for code pairing from `RONDINE_WA_PHONE`. The GUI maps the same events into its
own `Pairing` enum and draws the QR in the window (see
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
  table whatsapp-rust learns all feed the same `link`.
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

## Events (`live.rs`)

`Shared::handle` receives every whatsapp-rust `Event`; anything not listed here
falls through to a catch-all `_ => {}`:

| Event | Handling |
| --- | --- |
| `Connected` | prune old statuses, set presence "available" (needed to receive online/typing), resolve `@lid` chats to phone numbers, request a one-time full app-state sync of contacts and archive/pin/mute state (`CriticalUnblockLow` + `RegularLow`), signal readiness to `start` |
| `PairSuccess` / `PairError` / `LoggedOut` / `TemporaryBan` | pairing sink or a failure (before readiness: returned by `start`; after: `Response::LiveErr`) |
| `Messages` | store each message; reactions and protocol messages (revoke, edit) update the stored message instead of creating a row; emit `Live` events |
| `Receipt` | whatsapp-rust 0.7 never sets `is_from_me` on receipts, so `receipt()` decides «mine» by the sender matching this account's own PN or LID. A read/played receipt from one of my devices (the phone) means I read incoming messages: the chat is the group in `source.chat`, or else the chat holding those message ids (`Store::chat_of_wa`, hot chats first, then unread chats on disk); the new unread count is the incoming messages after the last id read (`Store::unread_after`), emitted as `Live::ReadInbox`. A read/played receipt from others raises `read_out` on my messages (`Live::ReadOutbox`, double ticks) |
| `ArchiveUpdate`, `PinUpdate`, `MuteUpdate`, `MarkChatAsReadUpdate` | update `ChatMeta` and emit `Live::ChatChanged` |
| `ChatPresence` | `Live::Typing` ("is typing" / "is recording a voice message"), re-emitted every 5 s for up to 30 s until paused or superseded, because WhatsApp sends it only once |
| `Presence` | `Live::Seen` (online is reported as valid for one hour) |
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

## Dispatcher (`worker.rs`)

`run_worker` mirrors the Telegram dispatcher (see
[Telegram backend](telegram.md)) with these differences:

- `Hist`, `HistOlder`, `Quoted`, `Search`, `Shared`, `Info` and `Dialogs` are
  answered synchronously from the local store. Opening a private chat also
  subscribes to the contact's presence.
- Conversions use `Semaphore(2)`, translations `Semaphore(3)`, avatar lookups
  a separate `Semaphore(4)`.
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
- Media download decrypts from the CDN; previews of videos use the JPEG
  thumbnail embedded in the message. Uploads send PNG/JPEG as images and other
  files as documents.

## Focus tests

`store.rs` carries targeted unit tests worth running when touching the archive:
`chat_id_stabile_e_fuori_da_telegram` (id range vs Telegram),
`lid_e_numero_diventano_una_chat_sola` (alias merge across reopen),
`insert_assegna_id_salta_i_doppi_e_rilegge_dal_disco` (dedup, ids, append order),
`mentions_by_name` and `stati_vecchi_via_dopo_24_ore`. `wa/mod.rs` adds the
protobuf round-trips (`la_foto_porta_il_media_e_torna_indietro`,
`testo_e_risposta`, `reazioni_e_protocollo_non_sono_righe`) and the shared-SQLite
check described above.

## Future work: calls

Calls and video calls are **not implemented** in Rondine today, though
`CHIAMATE.md` verified that the whatsapp-rust 0.7 already vendored contains VoIP
code behind two cargo features that are currently disabled: `voip-mlow` and
`voip-libopus` (`voip` enables both). Adding them pulls `webrtc-dtls`,
`webrtc-sctp` and friends, which are not in the cargo cache, so the first build
needs network access. Planned order of work: WhatsApp voice first, then
Telegram voice, then video. Treat calling as unverified-not-implemented, not a
current capability.

## README drift

The README's WhatsApp section lists forwarding, blocking, chat deletion,
profile photo and the GUI as not yet available, but `worker.rs` implements
`Forward`, `Block`, `DeleteChat`, `ProfilePhoto` and the GUI has a full
WhatsApp environment. Treat the source as authoritative.
