---
type: backend
title: Telegram backend (grammers)
description: How Rondine connects to Telegram with grammers 0.11 — API credentials, terminal and in-window sign-in, the private sqlite session, connection retries, the per-request dispatcher, live update translation, peer-id mapping, media download, and the settings and call-signaling modules.
tags: [telegram, grammers, mtproto, backend, login, session, live-updates, calls, settings]
sources:
  - id: openwiki-source-911ac49ed677c25780a954d6
    resource: repo://src/backend/tg/live.rs
  - id: openwiki-source-1317db6898e1cf0daa186e3d
    resource: repo://src/backend/tg/mod.rs
  - id: openwiki-source-52b2e9fac92c4d8e41db7b04
    resource: repo://src/backend/tg/worker.rs
  - id: openwiki-source-f57a68e955fb9bbaf4aac2fd
    resource: repo://src/gui/net.rs
  - id: openwiki-source-514af1f9d4353b80cbbf634c
    resource: repo://src/paths.rs
generated: { by: "openwiki/0.7.2", at: "2026-12-19T13:49:24.509Z" }
verified:
  - by: openwiki/0.7.2
    at: 2026-12-19T13:49:24.509Z
---

# Telegram backend (grammers)

Everything that touches grammers lives in `src/backend/tg/` and nothing else
in the crate imports grammers types (the module comment of `tg/mod.rs` states
this). The library re-exports the module as `rondine::tg`.

| File | Responsibility |
| --- | --- |
| `tg/mod.rs` | credentials, sign-in, connection, type conversion (grammers ↔ `model`), and one async function per server operation |
| `tg/worker.rs` | the request dispatcher (`run_worker`) and `send_job`; `start` wires dispatcher + live stream |
| `tg/live.rs` | translation of grammers `Update`s into neutral `Live` events and the update stream task |
| `tg/call.rs` | MTProto call signaling (`requestCall`, `acceptCall`, `confirmCall`, `sendSignalingData`, `discardCall`) driving the `rondine-tgcall` helper subprocess over JSON lines |
| `tg/settings.rs` | account settings: privacy rules, global privacy, 2FA status, web sessions, TTLs, blocked peers, notification defaults and chat folders |

It speaks the protocol described in
[Request/Response protocol](../architecture/request-response-protocol.md).

## Credentials and sign-in

Telegram requires an application API ID and API hash (from my.telegram.org).
They are stored in `<config>/rondine/credentials` as a single line
`"<api_id> <api_hash>"`. `save_credentials` creates the config directory with
`ensure_private_dir` (0700) and opens the file with `paths::private_file()`
so it is born 0600 on Unix — there is no window in which the hash is readable
by others. See [On-disk storage and paths](../concepts/storage-and-paths.md).

Two sign-in flows exist:

**Terminal (TUI)** — `prompt_credentials` asks for API ID/hash on stdin the
first time; `connect_and_sign` then calls `sign_in`, which asks for the phone
number, the login code and, if required, the 2FA password read without echo via
`rpassword`. Invalid code or password abort with a message ("restart and try
again"). The phone number is logged only masked (first 4 chars) to stderr.

**Window (GUI)** — `src/gui/net.rs::run` asks the GUI for credentials through
`NetEvent::Login` (a first attempt is rejected unless the API ID parses and the
hash is at least 16 characters), and if the session is not authorised calls
`sign_in_steps(client, api_hash, ask, answers)`. That function loops on each
step, re-asking with an error message on `PHONE_NUMBER_INVALID`, invalid code
or invalid password; answers arrive from `net::answer` through an mpsc channel.
`SignUpRequired` is a hard error (the account must be created with an official
app first).

`normalize_phone` accepts spaces, dashes, parentheses and a `00` prefix; a bare
10-digit number starting with `3` is read as an Italian mobile (`+39…`), any
other bare number just gets `+` prepended, so foreign numbers need their
international prefix.

## Session

`connect` opens the grammers `SqliteSession` at `<data>/rondine/rondine.db`.
Because the database contains authorization keys:

- the data directory is created/repaired to 0700;
- if the db file does not exist it is pre-created 0600 before sqlite opens it;
- on Unix an existing file is chmod-ed to 0600 (repairing old installs);
  `-wal`/`-journal` files rely on the 0700 directory.

A `SenderPool` is built from the session and API ID; its runner is spawned as a
tokio task and its update receiver is returned for the live stream.

`connect_and_sign` (TUI) retries up to 5 attempts with waits of 2, 4, 8, 16 s,
but only for errors classified as network wobble by `net_wobble`
(`NetworkUnreachable`, `TimedOut`, `ConnectionRefused`, `UnexpectedEof`, …);
wrong numbers or codes are not retried. The GUI's `run` has its own loop that
doubles the wait from 2 s while it is ≤ 16 s and reports progress as
`NetEvent::Status`.

After connecting, both frontends call `load_dialogs` (iterating all dialogs and
filling unread count, pinned, archived = folder 1, muted, manual unread mark,
`read_outbox_max_id`, photo id and last seen) and `own_name`, then
`tg::worker::start`.

## Id and type mapping

- `to_chat_id` uses grammers' Bot-API dialog id; the self user (no numeric id)
  maps to the sentinel `1 << 40`. `to_chat_ref`/`to_peer_ref` carry the
  `access_hash` in `ChatRef.auth`.
- `to_media_ref` wraps a grammers `Media` into a `MediaRef` whose key is the
  hex MD5 of the server media id (`media_key`), with the original's extension
  and the sticker emoji.
- `row_from_message` / `row_kind` build `HistoryRow`s; only standard emoji
  reactions are kept (`reactions_from`).

## Dispatcher (`tg/worker.rs`)

`start` builds the shared `call::TgCalls` state, then spawns `run_worker` and
`live::run`; the three of them share one response channel. `run_worker` loops
over the request channel and spawns one task per request so network calls
overlap:

- `Conv` and `Avatar` share a `Semaphore(2)` — conversions keep RAM flat and
  the burst of avatar downloads at startup does not saturate the network.
  Before converting, a `Conv` whose media is a GIF-without-mp4 in cache
  (`wants_gif_file`) downloads the mp4 first.
- `Translate` uses a `Semaphore(3)` via the shared `worker::translate_job`.
- `Play` goes through a single `Player` owned by the dispatcher loop (a new
  playback stops the previous one); `Save` uses `worker::save_job`;
  `Transcribe` uses `worker::transcribe_job` with `download_media_to` as the
  download hook.
- `Hist` loads `MAX_HISTORY` (60) messages, `HistOlder` loads `OLDER_PAGE` (60)
  before an id, `Quoted` loads by id; errors are returned, not swallowed.
- `MarkRead`, `Presence` (`account.updateStatus`) and `Typing`
  (`messages.setTyping`) are fire-and-forget.
- `Star` is ignored: Telegram has no starred messages, stars stay local.
- `CallStart`, `CallAccept`, `CallReject`, `CallHangup`, `CallVideo` and
  `CallMute` all forward to the shared `TgCalls` state
  (see [Calls](#calls-tgcallrs)); `TgSettings`, `NotifyDefaults`, `Folders` and
  `TgSet` go to `tg/settings.rs` (see
  [Account settings](#account-settings-tgsettingsrs)).

`send_job` handles each `SendKind`: text, sticker, clipboard photo (temp file
deleted after a successful upload), file (photo if PNG/JPEG, otherwise
document), `Voice` (sent via `send_voice` as `audio/ogg` with the
`DocumentAttributeAudio` voice flag, duration and resampled 100-step waveform —
deliberately without a file name so it does not look like a music track — temp
file deleted after upload), and `EditText`, which returns a synthetic local row
with `date = 0` that `App::replace_row` merges with the original.

Sticker sets are fetched on demand: `Request::Sets` lists installed sets and
`Request::SetDocs` loads one set by `short_name` (`GetStickerSet`) or the
account's faved/recent stickers (`GetFavedStickers` / `GetRecentStickers` via
`fetch_special_docs`); failures are returned instead of caching an empty list,
so the grid retries after the backoff.

Chat-level operations map to raw TL calls in `tg/mod.rs`:
`ChatAction::Archive` → `folders.editPeerFolders` (folder 1),
`Pin` → `messages.toggleDialogPin`, `Mute` → `account.updateNotifySettings`
with `mute_until = i32::MAX` for "forever", `MarkUnread` →
`messages.markDialogUnread`, `Ttl` → `messages.setHistoryTTL`.
`delete_chat` leaves channels/supergroups, leaves small groups and clears their
history, and clears private chats (optionally `revoke` for both sides) by
looping `messages.deleteHistory` until `offset <= 0`.

## Voice transcription

Voice messages are transcribed locally, not by Telegram's Premium server-side
transcription: `Request::Transcribe` goes through `worker::transcribe_job`
(which runs one transcription at a time through a `Semaphore(1)` gate), which
first locates the local engine (`asr::find`), downloads the voice into a tmp
file via `download_media_to`, pipes it through `ffmpeg` (mono 16 kHz f32le) into
the `rondine-asr` program, and posts the result as
`Response::Transcribed` — the same `Request`/`Response` channel as every other
backend job. `asr::find` looks for `rondine-asr` next to the binary or in the
PATH and requires `model.tzf` and `vad.onnx` under `<data>/rondine/asr`,
otherwise transcription reports it is not installed. See the local-ASR docs for
the engine itself.

## Media download

`fetch_raw` downloads the original into the asset cache once
(`loader::cache_raw(key, ext)`). Exceptions: a GIF-with-mp4 (document with
`video/` mime, small enough for `GIF_MAX_BYTES`) downloads the full mp4 so it
can animate, and any other video downloads only its largest thumbnail as JPEG
(the static preview comes from the first frame). The
[media cache](../concepts/media-cache-and-conversion.md) then converts it to
PNG. `download_media_to` writes to a caller-supplied path (used by save,
playback and transcription).

## Live updates (`tg/live.rs`)

`run` calls `client.stream_updates` with `catch_up: false` and spawns a task.
The task routes each raw update: `Update::PhoneCall` and
`Update::PhoneCallSignalingData` (`TgCalls::is_call_update`) are handed to the
shared `TgCalls` call handler in a spawned task and never become `Live` events;
every other update is translated by `translate` and each resulting `Live` is
sent as `Response::Live`. Stream errors become `Response::LiveErr`. The task
ends when a send fails, i.e. when the response channel is closed by the app.

| grammers update | `Live` event |
| --- | --- |
| `NewMessage` | `NewMessage` (with a `DialogInfo` only if the peer is already in the update packet; otherwise the app reloads the dialog list) |
| `MessageEdited` | `Edited` |
| `MessageDeleted` | `Deleted` with the channel id if present, else `None` |
| raw `MessageReactions` | `Reactions` |
| raw `ReadHistoryInbox` (no topic) / `ReadChannelInbox` | `ReadInbox` |
| raw `ReadHistoryOutbox` / `ReadChannelOutbox` | `ReadOutbox` |
| raw `PeerBlocked` | `Blocked` |
| raw `DialogUnreadMark`, `DialogPinned`, `FolderPeers`, `NotifySettings`, `PeerHistoryTtl` | `ChatChanged` with the matching `ChatAction` |
| raw `UserStatus` | `Seen` |
| raw `UserTyping`, `ChatUserTyping`, `ChannelUserTyping` | `Typing` |

## Calls (`tg/call.rs`)

Private voice/video calls are split in two: `tg/call.rs` owns the MTProto
signaling (`requestCall`, `acceptCall`, `confirmCall`, `sendSignalingData`,
`discardCall` and the `updatePhoneCall*` updates), while the audio, DH
encryption and WebRTC transport run in the separate `rondine-tgcall` program,
which the backend drives over JSON lines (commands with an `id` on stdin get a
matching line on stdout; lines without an id are spontaneous engine events).
The media engine is found next to the Rondine binary or in the PATH; if it is
missing, starting a call reports that the call engine is not installed. Its
stderr is appended to `<data>/calls.log`. User-facing call behavior (UI,
permissions, video slots) is documented on the calls feature page.

`TgCalls` holds at most one call at a time behind a `Mutex<Option<Call>>` and
is shared between the request dispatcher and the live update stream (`start`
creates it once, `worker.rs` passes it to both). `Call` progresses through a
`Stage` machine:

```mermaid
stateDiagram-v2
    [*] --> Requested: start_call sends requestCall
    [*] --> Ringing: updatePhoneCall requested
    Requested --> Exchanging: phoneCallAccepted, caller runs exchange_keys then confirmCall
    Ringing --> Exchanging: accept_call sends acceptCall with g_b
    Exchanging --> Connected: phoneCall arrives, helper connects
    Requested --> [*]: discard Missed or Busy
    Ringing --> [*]: discard Busy
    Exchanging --> [*]: discard on error
    Connected --> [*]: hangup / discard / engine exit
```

The call-signaling state machine in `tg/call.rs`; the `rondine-tgcall`
subprocess is spawned when the local side first needs DH key exchange.

Key semantics:

- Both sides obtain DH parameters via `messages.getDhConfig` and hand them to
  the helper (`create` + `init_exchange`); the caller uses the returned
  `g_a_hash` in `requestCall`, the answering side sends `g_b` in `acceptCall`,
  and the final key exchange happens when the `phoneCall` object arrives.
- An incoming `phoneCall` requested while a call is already active is answered
  with `discardCall` reason `Busy` (occupied). `phoneCall` may arrive twice, so
  a `connecting` flag ensures the helper is connected only once.
- Signaling data travels both ways: engine `signaling` events are forwarded
  via `sendSignalingData`, and `updatePhoneCallSignalingData` updates are
  pushed back to the helper.
- Engine `state` events drive the lifecycle: `connected` emits
  `CallEvent::Active` and starts the call timer (and asks the engine for call
  emojis), `failed`/`timeout` discard with `Disconnect`, `closed` discards with
  `Hangup`; helper `exit` during a live call ends the call too. `video` events
  carry downscaled I420 frames into the `call_video` slots via
  `spawn_blocking`.
- The helper protocol is fixed by the backend, not configurable; unit tests
  pin the engine JSON shape (`server`, `proto`).

## Account settings (`tg/settings.rs`)

`Request::TgSettings` loads the whole account-settings page in one go
(`settings::load`): the 11 privacy keys of `PRIVACY_KEYS` (phone number, calls,
P2P, forwards, voice messages, …), global privacy toggles (archive non-contact
chats, keep archived unmuted, hide read marks), 2FA presence/hint, web sessions,
account/session/auto-delete TTLs, sensitive-content setting and blocked peers.
Individual privacy entries that fail to load are skipped, but if none load the
first real error is returned so the page does not silently appear empty.

Privacy edits use a base-rule + exceptions model: `classify` reduces the
current rules to a base (`all`, `contacts`, `none`) plus a flag for
exceptions, and `set_privacy` rebuilds the rule list keeping the exceptions
first (denies then allows) with the new base rule last — under base `all`
allow-exceptions are dropped, under `none` deny-exceptions are dropped
(covered by the `cambiare_la_base_tiene_le_eccezioni` unit test).
`Request::TgSet` dispatches each `TgSet` variant (`Privacy`, `Global`,
`AccountTtl`, `SessionTtl`, `DefaultTtl`, `Sensitive`, `ResetWeb`, `Notify`) to
the matching `settings` function. `Request::NotifyDefaults` / `Request::Folders`
read the per-type notification defaults and the chat folders
(`GetDialogFilters` minus the built-in "All" folder, used as list filters).

Note the split with the other backends: `Request::Privacy`, `SetPrivacy` and
`DefaultTimer` answer "only for WhatsApp" here — Telegram privacy lives in
`TgSettings`/`TgSet` above, not in the generic privacy request.

## Related

- [WhatsApp backend](whatsapp.md) — the second implementation of the same
  contract.
- [Desktop GUI](../frontends/gui.md) — the in-window login phases.
- [Terminal UI](../frontends/tui.md) — terminal startup.
