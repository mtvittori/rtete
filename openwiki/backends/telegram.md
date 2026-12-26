---
type: backend
title: Telegram backend (grammers)
description: How Rondine connects to Telegram with grammers 0.11 — API credentials, terminal and in-window sign-in, the private sqlite session, the per-request dispatcher, live update translation, peer-id mapping, media download, account settings and folders, and the MTProto phone-call signaling that drives the rondine-tgcall side-car.
tags: [telegram, grammers, mtproto, backend, login, session, live-updates, calls, account-settings]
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
  - id: openwiki-source-f57a68e955fb9bbaf4aac2fd
    resource: repo://src/gui/net.rs
  - id: openwiki-source-514af1f9d4353b80cbbf634c
    resource: repo://src/paths.rs
generated: { by: "openwiki/0.7.2", at: "2026-12-26T14:39:32.325Z" }
verified:
  - by: openwiki/0.7.2
    at: 2026-12-26T14:39:32.325Z
---

# Telegram backend (grammers)

Everything that touches grammers lives in `src/backend/tg/` and nothing else
in the crate imports grammers types (the module comment of `tg/mod.rs` states
this). Only neutral `crate::model` types leave the module.

| File | Responsibility |
| --- | --- |
| `tg/mod.rs` | credentials, sign-in, connection, type conversion (grammers ↔ `model`), and one async function per server operation |
| `tg/worker.rs` | the request dispatcher (`run_worker`), `send_job`, the connection heartbeat, and `start` which wires dispatcher + live stream |
| `tg/live.rs` | translation of grammers `Update`s into neutral `Live` events and the update stream task |
| `tg/call.rs` | MTProto phone-call signaling (`TgCalls`): DH exchange, `requestCall`/`acceptCall`/`confirmCall`, and the JSON-lines bridge to the `rondine-tgcall` side-car process |
| `tg/settings.rs` | account settings: privacy keys, blocked peers, unknown-chat globals, security (2FA, web sessions, TTLs, sensitive content), notify defaults and chat folders |

It speaks the protocol described in
[Request/Response protocol](../architecture/request-response-protocol.md), and
its call half implements the behavior documented in
[Voice and video calls](../features/voice-and-video-calls.md).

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

## Startup: dispatcher, live stream, heartbeat

`worker::start` creates the shared `TgCalls` state, spawns the request
dispatcher (`run_worker`) **and** a connection heartbeat (`watch_net`), then
hands the grammers update receiver to `live::run`. Both streams write onto the
same unbounded response channel.

`watch_net` compensates for grammers reconnecting silently: every 12 s (3 s
while the connection is known down) it invokes `updates.getState` with an 8 s
timeout and, only on a *transition*, sends `Response::Net(Net::Connecting)`
when the ping starts failing or `Response::Net(Net::Updating)` when it recovers,
so the frontend can show "Connecting…" and trigger a dialog reload.

## Id and type mapping

- `to_chat_id` uses grammers' Bot-API dialog id; the self user (no numeric id)
  maps to the sentinel `1 << 40`. `to_chat_ref`/`to_peer_ref` carry the
  `access_hash` in `ChatRef.auth`.
- `to_media_ref` wraps a grammers `Media` into a `MediaRef` whose key is the
  hex MD5 of the server media id (`media_key`), with the original's extension
  and the sticker emoji.
- `row_from_message` / `row_kind` build `HistoryRow`s; reactions come from
  `collect_reactions` (the raw TL message's `reactions` field), which delegates
  to `reactions_from` — only standard emoji reactions with counts are kept
  (`ReactionCount::Count` + `Reaction::Emoji`; custom reactions without an
  entity are dropped today). `reactions_from` is also the entry point for the
  raw `MessageReactions` live update.

## Dispatcher (`tg/worker.rs`)

`run_worker` loops over the request channel and spawns one task per request so
network calls overlap:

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
  before an id, `Quoted` loads by id; errors are returned, not swallowed
  (a network failure must not look like an empty chat).
- `MarkRead`, `Presence` (`account.updateStatus`) and `Typing`
  (`messages.setTyping`) are fire-and-forget.
- `Star` is ignored: Telegram has no starred messages, stars stay local.
- Call requests (`CallStart`, `CallAccept`, `CallReject`, `CallHangup`,
  `CallVideo`, `CallMute`) are thin dispatches into the shared `TgCalls` state
  (see below); generic `Privacy`, `SetPrivacy` and `DefaultTimer` requests
  answer "WhatsApp only".
- Account-settings requests map straight into `settings.rs`: `TgSettings` →
  `settings::load` → `Response::TgSettings`, `TgSet(set)` → the matching
  setter → `Response::TgSet`, `NotifyDefaults` → `settings::notify_defaults`,
  `Folders` → `settings::folders`.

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
(`loader::cache_raw(key, ext)`). Exceptions: a Telegram GIF (document with the
`Animated` attribute, `video/` mime, size ≤ `GIF_MAX_BYTES` = 8 MiB) downloads
the full mp4 so it can animate; any other video downloads only its largest
thumbnail as JPEG (the static preview comes from the first frame). The
[media cache](../concepts/media-cache-and-conversion.md) then converts it to
PNG. `wants_gif_file` tells the dispatcher when a cached GIF thumbnail still
lacks its mp4. `download_media_to` writes to a caller-supplied path (used by
save, playback and transcription).

## Live updates (`tg/live.rs`)

`run` subscribes with `catch_up: false` (no missed-update replay) and spawns a
task that reads the stream forever:

- **Call updates are diverted.** Raw updates that satisfy
  `TgCalls::is_call_update` (only `updatePhoneCall` and
  `updatePhoneCallSignalingData`) never reach `translate`; they are handed to
  `TgCalls::on_update` in a spawned task so call signaling stays out of the
  neutral `Live` event vocabulary.
- Everything else is translated by `translate` and each resulting `Live` is
  sent as `Response::Live`.
- Stream errors become `Response::LiveErr`.
- The task ends when the response channel closes (send fails).

| grammers update | `Live` event |
| --- | --- |
| `NewMessage` | `NewMessage` (with a `DialogInfo` only for a private peer whose entry is inside the update packet; groups/channels never query, so the app reloads the dialog list) |
| `MessageEdited` | `Edited` |
| `MessageDeleted` | `Deleted` carrying the channel id when present (channel message ids collide with personal-chat ids) plus the deleted message ids |
| raw `MessageReactions` | `Reactions` (via `reactions_from`) |
| raw `ReadHistoryInbox` (no topic) / `ReadChannelInbox` | `ReadInbox` |
| raw `ReadHistoryOutbox` / `ReadChannelOutbox` | `ReadOutbox` |
| raw `PeerBlocked` | `Blocked` |
| raw `DialogUnreadMark`, `DialogPinned`, `FolderPeers`, `NotifySettings`, `PeerHistoryTtl` | `ChatChanged` with the matching `ChatAction` |
| raw `UserStatus` | `Seen` |
| raw `UserTyping`, `ChatUserTyping`, `ChannelUserTyping` | `Typing` |

Anything unmatched translates to no events at all.

## Phone calls (`tg/call.rs`)

Only MTProto *signaling* lives here: audio, DH encryption and the actual
connection are done by NTgCalls inside the separate `rondine-tgcall` program
(repo folder `tgcall/`), which this module talks to as a JSON-lines child
process.

### State and ownership

`TgCalls` holds exactly one optional `Call` at a time (`Mutex<Option<Call>>`),
shared between the request dispatcher and the update stream (both reach it
through `Arc`). `start_call` refuses peers that are not plain users and refuses
to start when a call is already in flight. Each call moves through
`Stage::Ringing` (incoming), `Stage::Requested` (outgoing, waiting),
`Stage::Exchanging` (keys traded) and `Stage::Connected`, and emits
`CallEvent`s (`Incoming`, `Outgoing`, `Ringing`, `Active`, `Missed`, `Video`,
`Muted`, `Emojis`, `Ended`, `Error`) on the response channel. An incoming
`phoneCallRequested` while another call exists is discarded server-side with
reason `Busy`; acknowledging it with `phone.receivedCall` makes it ring locally.

### Signaling flow

`helper_path` locates the side-car `rondine-tgcall` beside the current
executable, falling back to the PATH (via `crate::worker::which`); if it is
missing, starting a call fails with an "engine not installed" message. Every
helper command carries a monotonically increasing `id` and awaits a matching
oneshot reply with a 20 s timeout; spontaneous lines (no `id`) are events fed
to `on_engine`. The child is `kill_on_drop` and killed on `Drop`, so an orphaned
helper cannot survive the call. The helper's stderr is appended to
`<data>/calls.log`, and non-signaling commands plus `ev`/`err` events are written
to the call log through `call_audio::call_log` — signaling payloads themselves
are deliberately not logged.

Both roles run the same Diffie-Hellman recipe driven by the side-car:
`messages.getDhConfig` supplies `g`, `p` and randomness; the engine's
`op protocol`, `op create` and `op init_exchange` produce either `g_a_hash`
(caller) or `g_b` (callee). The caller sends `phone.requestCall(g_a_hash)`;
on `phoneCallAccepted` it feeds the received `g_b` to `op exchange_keys`,
getting back `g_a` plus a key fingerprint it sends in `phone.confirmCall`. The
callee computes `g_b` in advance, sends `phone.acceptCall(g_b)`, and on the
final `phoneCall` update runs `op exchange_keys` with `g_a_or_b`/fingerprint
and then `op connect` with the TL connection list (UDP peer_tag or WebRTC TURN/STUN
credentials encoded per-server by `server`). Once the engine reports
`state: connected`, `on_engine` stamps the start time, emits
`CallEvent::Active` and fetches the call's emoji reactions. Teardown always
pairs `phone.discardCall` (reason mapped by stage: `Missed` for an unanswered
outgoing call, `Busy` while ringing or rejecting, `Hangup` otherwise) with the
engine's `op stop`; an engine crash (`"exit"` event) or a `failed`/`timeout`
state discards with `Disconnect`. `updatePhoneCallSignalingData` and engine
`signaling` events are relayed in both directions via
`phone.sendSignalingData`. Video frames arrive as downsized I420 events and are
converted off the event loop into the shared `call_video` local/remote slots.

Sequence diagram of the outgoing-caller signaling against the side-car and the
Telegram servers (the callee mirrors the middle steps with `acceptCall`):

```mermaid
sequenceDiagram
    participant APP as App and TgCalls
    participant HLP as rondine-tgcall sidecar
    participant SRV as Telegram servers

    APP->>SRV: getDhConfig
    APP->>HLP: op protocol, op create, op init_exchange
    HLP-->>APP: g_a_hash
    APP->>SRV: requestCall(g_a_hash)
    APP-->>APP: CallEvent Outgoing, stage Requested
    SRV-->>APP: phoneCallAccepted with g_b
    APP->>HLP: op exchange_keys with g_b
    HLP-->>APP: g_a and key fingerprint
    APP->>SRV: confirmCall(g_a, fingerprint)
    SRV-->>APP: phoneCall with connection list
    APP->>HLP: op connect(servers, versions)
    Note over HLP: audio, encryption and P2P happen here
    HLP-->>APP: ev state connected
    APP-->>APP: CallEvent Active, start time stamped
    HLP-->>APP: signaling events relayed by sendSignalingData
```

*Each numbered step matches one JSON-line command or one TL invocation in
`call.rs`; the side-car owns everything after `op connect`.*

Unit tests pin the wire format: `server()` encodes TURN/WebRTC credentials and
base64 peer tags, and `proto()` builds a `PhoneCallProtocol` advertising
udp_p2p/udp_reflector with the engine's layer bounds and library versions.

## Account settings (`tg/settings.rs`)

The settings page is assembled client-side from many small account calls:

- **Privacy.** Eleven keys (`PRIVACY_KEYS`: `phone_number`, `added_by_phone`,
  `status_timestamp`, `profile_photo`, `about`, `birthday`, `forwards`,
  `phone_call`, `phone_p2p`, `chat_invite`, `voice_messages`) are exposed with
  a base rule — `classify` reduces the rule list to `all`/`contacts`/`none`
  plus an "has exceptions" flag. `set_privacy` keeps the exceptions and swaps
  only the base rule: `rebuild` orders denies first, then allows, then the new
  base rule last; with base `all` the allow-extras are redundant and dropped,
  with base `none` the disallow-extras are dropped (covered by unit tests).
- **Globals.** `set_global` toggles exactly one field of
  `GlobalPrivacySettings` (archive/mute unknown chats, keep archived unmuted,
  hide read marks) leaving gifts and paid-message flags untouched.
- **Security and TTLs.** Direct setters for account auto-delete
  (`set_account_ttl`), session expiry (`set_session_ttl`), default history
  timer (`set_default_ttl`), sensitive-content filtering (`set_sensitive`) and
  terminating a web session (`reset_web` via `account.resetWebAuthorization`).
- **Blocked peers.** `blocked` resolves users and channels behind
  `contacts.getBlocked` into `BlockedPeer` rows (name, `ChatRef` with
  access hash) sorted case-insensitively, so the UI can unblock directly.
- **Notify defaults.** Per chat class (users/chats/broadcasts): mute and
  preview flags read from `account.getNotifySettings`, written with
  `mute_until = i32::MAX` for mute.
- **Folders.** `folders` maps `messages.getDialogFilters` into the neutral
  `Folder` model (include/exclude/pinned peers, contact filters, mute/read/
  archive exclusions), skipping the built-in "All" filter; these double as the
  chat-list filters used by `ChatAction::Archive`.

`settings::load` aggregates all of this into one `TgSettings` for
`Response::TgSettings`: individual fetch failures leave that section empty
rather than failing the page, but if *no* privacy key could be read the first
real error is propagated, so a network outage does not render as "everything
default". Writes arrive as `Request::TgSet(TgSet::…)` and mirror the setters
one-for-one (`Response::TgSet` echoes the setting back on success).

## Related

- [WhatsApp backend](whatsapp.md) — the second implementation of the same
  contract.
- [Voice and video calls](../features/voice-and-video-calls.md) — the
  cross-backend call feature whose Telegram half is `tg/call.rs`.
- [Desktop GUI](../frontends/gui.md) — the in-window login phases.
- [Terminal UI](../frontends/tui.md) — terminal startup.
