---
type: backend
title: Telegram backend (grammers)
description: How Rondine connects to Telegram with grammers 0.11 — API credentials, terminal and in-window sign-in, the private sqlite session, connection retries, the per-request dispatcher, live update translation, peer-id mapping, media download, account settings, and call signaling via the external tgcall helper.
tags: [telegram, grammers, mtproto, backend, login, session, live-updates, calls]
sources:
  - id: openwiki-source-497a94ba1603b43ed5429046
    resource: repo://src/backend/tg/call.rs
  - id: openwiki-source-911ac49ed677c25780a954d6
    resource: repo://src/backend/tg/live.rs
  - id: openwiki-source-1317db6898e1cf0daa186e3d
    resource: repo://src/backend/tg/mod.rs
  - id: openwiki-source-25d2ea0da75fe281c2b01572
    resource: repo://src/backend/tg/settings.rs
  - id: openwiki-source-52b2e9fac92c4d8e41db7b04
    resource: repo://src/backend/tg/worker.rs
  - id: openwiki-source-ad99572f7cef762aa709bf14
    resource: repo://src/call_audio.rs
  - id: openwiki-source-f57a68e955fb9bbaf4aac2fd
    resource: repo://src/gui/net.rs
  - id: openwiki-source-514af1f9d4353b80cbbf634c
    resource: repo://src/paths.rs
generated: { by: "openwiki/0.7.2", at: "2027-01-01T16:20:42.512Z" }
verified:
  - by: openwiki/0.7.2
    at: 2027-01-01T16:20:42.512Z
---

# Telegram backend (grammers)

Everything that touches grammers lives in `src/backend/tg/` and nothing else
in the crate imports grammers types (the module comment of `tg/mod.rs` states
this; only neutral `crate::model` types leave the module). The library
re-exports the module as `rondine::tg`.

| File | Responsibility |
| --- | --- |
| `tg/mod.rs` | credentials, sign-in, connection, type conversion (grammers ↔ `model`), and one async function per server operation |
| `tg/worker.rs` | the request dispatcher (`run_worker`) and `send_job`; `start` wires dispatcher + network watch + live stream |
| `tg/live.rs` | translation of grammers `Update`s into neutral `Live` events and the update stream task |
| `tg/call.rs` | MTProto call signaling for voice/video calls (`TgCalls`) |
| `tg/settings.rs` | account privacy/security settings, blocked list and chat folders |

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
`NetEvent::Login`, and if the session is not authorised calls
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
tokio task and its update receiver is returned for the live stream. `connect`
also registers two process-wide handles used later: `DROP_CONNECTIONS` (which
disconnects all five Telegram data centers after a suspend/resume cycle) and
`POOL`, kept for `renew_dc` below.

`connect_and_sign` (TUI) retries up to 5 attempts with waits of 2, 4, 8, 16 s,
but only for errors classified as network wobble by `net_wobble`
(`NetworkUnreachable`, `TimedOut`, `ConnectionRefused`, `UnexpectedEof`, …);
wrong numbers or codes are not retried. The GUI's `run` has its own loop that
doubles the wait from 2 s while it is ≤ 16 s and reports progress as
`NetEvent::Status`.

Secondary data centers can reject a previously saved auth key
(`SESSION_REVOKED` / `SESSION_EXPIRED` / `AUTH_KEY_INVALID` — common on the DCs
holding stickers and photos after a new login, and *not* fixed by grammers,
which only self-heals `AUTH_KEY_UNREGISTERED`). When such an error hits a
download — both `fetch_to` (cache path) and `download_media_to` (save/playback/
transcription path) retry once after calling `renew_dc`, which clears the DC's
key, disconnects it, exports the home DC's authorization via
`auth.exportAuthorization` and re-imports it with `auth.importAuthorization`;
one renewal per DC per 60 s, and the home DC (the user's own login) is never
touched.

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

`start` creates the shared `TgCalls` state, spawns `run_worker` and the
connection watcher `watch_net`, then runs `live::run`; both feed results into
the same unbounded `Response` channel. `run_worker` loops over the request
channel and spawns one task per request so network calls overlap:

- `Conv` conversions are limited to two in flight by a `Semaphore(2)` (RAM
  stays flat). Profile pictures have their **own** `Semaphore(2)` — the
  hundreds of avatar downloads at startup cannot make the open chat's photos
  wait. Before converting, a `Conv` whose media is a GIF-without-mp4 in cache
  (`wants_gif_file`) downloads the mp4 first.
- `Translate` uses a `Semaphore(3)` via the shared `worker::translate_job`.
- `Play` goes through a single `Player` owned by the dispatcher loop (a new
  playback stops the previous one); `Save` uses `worker::save_job`;
  `Transcribe` uses `worker::transcribe_job` with `download_media_to` as the
  download hook.
- `Hist` loads `MAX_HISTORY` (60) messages, `HistOlder` loads `OLDER_PAGE` (60)
  before an id, `Quoted` loads by id; errors travel through the response
  channel rather than being swallowed (a network fault is not an empty chat).
- `Dialogs` retries `load_dialogs` with waits of 2, 5 and 10 s because the
  network may still be settling right after a reconnect.
- `MarkRead`, `Presence` (`account.updateStatus`) and `Typing`
  (`messages.setTyping`) are fire-and-forget.
- `Star` is ignored: Telegram has no starred messages, stars stay local.
- `CallStart`, `CallAccept`, `CallReject`, `CallHangup`, `CallVideo` and
  `CallMute` delegate to the shared `TgCalls` state (see Calls below).
- `Privacy`, `SetPrivacy` and `DefaultTimer` answer "WhatsApp only"; the
  Telegram equivalents go through `Request::TgSettings`, `Request::NotifyDefaults`,
  `Request::Folders` and `Request::TgSet` into `tg/settings.rs`.

`watch_net` is the connection pulse: grammers reconnects silently, so every
12 s (four 3 s ticks) it invokes `updates.getState` with an 8 s timeout and
emits `Response::Net(Net::Connecting)` when a probe fails, `Response::Net(Net::Updating)`
when the link comes back. It also compares wall-clock against monotonic clock
time between ticks to detect a system suspend, and reacts by dropping all
connections via `drop_connections()` (grammers can otherwise block for minutes
on dead sockets).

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
(`loader::cache_raw(key, ext)`), skipping the network entirely when the cached
file already exists. Exceptions: a GIF-with-mp4 (document with `video/` mime
and the `Animated` attribute, at most `GIF_MAX_BYTES` = 8 MB) downloads the full
mp4 so it can animate, and any other video downloads only its largest
thumbnail as JPEG (the static preview comes from the first frame). A failed
sticker download is retried with a fresh reference fetched from the sticker's
set (`sticker_from_set`), because the reference that arrived with the message
may be stale. Downloads go through `fetch_to`, which writes to a `.part` file
and renames it into place so an app killed mid-download never leaves a truncated
file in cache, and rejects zero-byte results (an empty file would look cached
and healthy forever). `download_media_to` writes to a caller-supplied path
(used by save, playback and transcription). The
[media cache](../concepts/media-cache-and-conversion.md) then converts it to
PNG.

## Live updates (`tg/live.rs`)

`run` calls `client.stream_updates` with `catch_up: false` and spawns a task
that translates each update with `translate` and sends every resulting `Live`
as `Response::Live`; stream errors become `Response::LiveErr`. Updates matching
`updatePhoneCall` / `updatePhoneCallSignalingData` are diverted away from
translation to the call manager (they never become `Live` events). The task ends
when the response channel closes or a send fails.

For `NewMessage` the attached dialog entry (`cached_dialog`) is built only for
private chats and only from data already in the update packet — no extra network
round trip — because Telegram also sends updates for channel discussion groups
the user never joined; for those the app reloads the dialog list instead.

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

Private voice and video calls are handled by `TgCalls`, one instance shared
between the request dispatcher and the update stream. It owns all MTProto call
signaling (`requestCall`, `acceptCall`, `confirmCall`, `sendSignalingData`,
`discardCall`, and the `updatePhoneCall*` updates); audio capture/playback,
DH encryption and WebRTC transport belong to NTgCalls running inside the
separate `rondine-tgcall` program (repository folder `tgcall/`), which Rondine
spawns and talks to over JSON lines (commands with ids get responses through a
oneshot map, spontaneous events stream over an mpsc channel; commands time out
after 20 s). The helper binary is looked up next to the Rondine executable or in
the PATH, the engine needs installing (`tgcall/install.sh`), its stderr lands in
`<data>/calls.log`, and the child is `kill_on_drop`. At most one call runs at a
time (an incoming request while busy is answered with `Busy`), only person peers
can be called, and everything surfaces to the UI as `Response::Call(CallEvent)`
on the same response channel. See
[voice and video calls](../features/voice-and-video-calls.md) for the feature
view and [Telegram call helper](../integrations/telegram-call-helper.md) for the
engine itself.

The DH handshake interleaves MTProto calls with the helper (layer 92 advertised,
`udp_p2p` and `udp_reflector` enabled):

```mermaid
sequenceDiagram
    participant TG as Telegram server
    participant TC as TgCalls
    participant HE as rondine-tgcall
    Note over TC,HE: Outgoing call
    TC->>TG: getDhConfig
    TC->>HE: create, init_exchange
    HE-->>TC: g_a_hash
    TC->>TG: requestCall(g_a_hash)
    TG-->>TC: phoneCallWaiting or Accepted (g_b)
    TC->>HE: exchange_keys(g_b)
    HE-->>TC: g_a plus fingerprint
    TC->>TG: confirmCall(g_a, fingerprint)
    TG-->>TC: phoneCall(connections)
    TC->>HE: connect(servers)
    Note over TC,HE: Incoming call
    TG-->>TC: updatePhoneCall(requested)
    TC->>TG: receivedCall
    TC->>HE: getDhConfig, create, init_exchange
    HE-->>TC: g_b
    TC->>TG: acceptCall(g_b)
    TG-->>TC: phoneCall(g_a, fingerprint)
    TC->>HE: exchange_keys(g_a_or_b), connect
```

Call signaling flow: MTProto steps in the middle column pair, helper round trips on the sides.

Once connected, engine→Rondine events are relayed: `"signaling"` payloads go
out via `phone.sendSignalingData`, `phoneCallSignalData` updates the other way
go into the helper as `{"op": "signaling"}`; engine state changes drive
`CallEvent::Active` (plus reaction emojis fetched from the engine), failure/timeout
teardowns (`DiscardCall` with `Disconnect`), and downscaled I420 frames are put
into the `call_video` slots on a blocking thread. Teardown (`hangup`, `reject`,
server `phoneCall.discard`, engine exit) always discards server-side with a
context-appropriate reason (`Missed`, `Busy`, `Hangup`, `Disconnect`) and stops
the helper with `{"op": "stop"}`. While a call is up, a PipeWire `EchoCancel`
filter provides virtual `rondine_mic`/`rondine_spk` devices pointed at the
helper through `RONDINE_TGCALL_MIC_TARGET`/`RONDINE_TGCALL_SPK_TARGET` env vars;
without PipeWire the call proceeds unfiltered.

## Account settings (`tg/settings.rs`)

`Request::TgSettings` loads the whole settings page in one pass (`settings::load`):
privacy rules for the eleven managed keys (`PRIVACY_KEYS`: phone number, calls,
P2P sharing, voice messages, status, profile photo, about, birthday, forwards,
invites, added-by-phone), each reduced by `classify` to a base value
("all"/"contacts"/"none") plus a flag saying whether exceptions exist; unknown
individual entries leave their slot empty instead of failing the page, but a
total privacy failure is reported. Global flags (`archive_new`, `keep_archived`,
`hide_read`), 2FA presence, web sessions (`account.getWebAuthorizations`),
account/session/history TTLs, sensitive-content setting and the blocked list
follow.

Changing a base rule (`set_privacy`) rebuilds the rule list, preserving the
existing exceptions: deny-lists first (unless base is "none"), allow-lists next
(unless base is "all"), and the new base rule last; with "all" the allow
exceptions become redundant and are dropped, and vice versa for "none". Per-chat-type
notification defaults use the same `mute_until = i32::MAX` trick as chat-level
muting. Chat folders come from `messages.getDialogFilters` and are exposed as
filters for the dialog list.

## Related

- [WhatsApp backend](whatsapp.md) — the second implementation of the same
  contract.
- [Desktop GUI](../frontends/gui.md) — the in-window login phases.
- [Terminal UI](../frontends/tui.md) — terminal startup.
