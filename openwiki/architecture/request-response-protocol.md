---
type: architecture
title: Request/Response protocol and neutral model
description: The contract between Rondine's UI/state and its messaging backends — the Request, Response and SendJob enums in send.rs, the backend-neutral types in model.rs (ChatId, ChatRef, MediaRef, HistoryRow, Live, CallEvent), id-space rules, call-related requests, and how to extend the protocol or add a backend.
tags: [protocol, model, backend-contract, channels, calls, extension]
sources:
  - id: openwiki-source-9fec9d1af408501c9c455161
    resource: repo://src/app.rs
  - id: openwiki-source-f92cc81c6861b9d1940a67cc
    resource: repo://src/asr.rs
  - id: openwiki-source-497a94ba1603b43ed5429046
    resource: repo://src/backend/tg/call.rs
  - id: openwiki-source-911ac49ed677c25780a954d6
    resource: repo://src/backend/tg/live.rs
  - id: openwiki-source-1317db6898e1cf0daa186e3d
    resource: repo://src/backend/tg/mod.rs
  - id: openwiki-source-52b2e9fac92c4d8e41db7b04
    resource: repo://src/backend/tg/worker.rs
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
  - id: openwiki-source-0cf72d8af742ec949f01473b
    resource: repo://src/clipboard.rs
  - id: openwiki-source-cc76cc07825d7eb399a2b402
    resource: repo://src/model.rs
  - id: openwiki-source-8b9177c16218108d4b93861c
    resource: repo://src/send.rs
  - id: openwiki-source-5b1fad98f7b3082039d72750
    resource: repo://src/sync.rs
  - id: openwiki-source-89402e3f86a3a076c01e7039
    resource: repo://src/worker.rs
generated: { by: "openwiki/0.7.2", at: "2027-01-01T16:20:42.512Z" }
verified:
  - by: openwiki/0.7.2
    at: 2027-01-01T16:20:42.512Z
---

# Request/Response protocol and neutral model

Two files define everything a backend must speak:

- `src/send.rs` — the `Request` enum (UI → backend, including the six
call-related variants), the `Response` enum (backend → UI, including live
events and `Response::Call(CallEvent)`) and the
`SendJob`/`SendKind`/`SendDone` types for outgoing messages.
- `src/model.rs` — the neutral data types. The file's doc comment states the
  rule: no grammers (or WhatsApp) type appears here; each backend converts its
  objects into these and receives them back inside `Request`s.

[App state and sync](app-state-and-sync.md) consumes these types; the
[Telegram](../backends/telegram.md) and [WhatsApp](../backends/whatsapp.md)
backends produce them.

```mermaid
sequenceDiagram
    participant UI as Frontend (TUI or GUI)
    participant W as Backend dispatcher (run_worker)
    participant S as Messaging service
    UI->>W: Request over req channel
    W->>W: spawn one task per network job
    W->>S: API call
    S-->>W: result
    W->>UI: Response (Result) or Live over res channel
    UI->>UI: sync handle_response mutates App
```

*The whole protocol: one unbounded request channel and one unbounded response
channel per backend connection; every spawned task replies by sending on that
single response sender.*

## Channels

There is exactly one request channel and one response channel per backend
connection, both `tokio::sync::mpsc::unbounded_channel`. Comments in
`send.rs` and `main.rs` record the history: the app previously had ten channel
pairs and a hand-rolled `waiting_pick` with `.expect("servizio chiuso")` on
every receive.

Every `Response` that answers a `Request` carries a `Result<_, String>` —
including recent additions such as `Response::Transcribed` and
`Response::ChatActionDone` — so errors travel as values on the channel and the
UI can show them (for example a failed history load is not confused with an
empty chat). The exceptions carry data directly: live server events arrive as
`Response::Live(Live)`, stream errors as `Response::LiveErr(String)`, and the
clipboard probe (a UI-side thread, not the backend) replies with a plain
`Response::Clipboard(ClipboardHit)`. Several `Request`s are deliberately
fire-and-forget with no `Response` variant at all (see below).

## Identity types

| Type | Meaning |
| --- | --- |
| `ChatId(i64)` | Stable chat identity. For Telegram it is the "Bot API" dialog id (peer type packed into the number). Other backends must choose numbers outside Telegram's ranges. It is also persisted (auto-translate chat list, starred messages), so it must not change between runs. |
| `ChatRef { id, auth }` | What a backend needs to address a chat: identity plus server permission (`access_hash` on Telegram, `0` where unused). |
| `MsgId = i32` | Message id within a chat. WhatsApp maps its textual ids to per-chat sequential numbers. |

Id-space rules:

- `ChatId::own_msg_ids()` is true for Telegram channels/supergroups, whose
  message ids are per-channel; a deletion event without a chat id must not touch
  them.
- WhatsApp ids are computed by `store::chat_id_of` as
  `2^41 + (FNV-1a(jid) mod 2^50)`, i.e. above Telegram user ids (up to 2^40) and
  positive, so they never collide with Telegram ids. `model::WA_STATUS` is the
  precomputed id of `status@broadcast`.
- The Telegram adapter maps grammers' self-user peer (no numeric id) to the
  sentinel `1 << 40`.

## `MediaRef`: type-erased backend media

`MediaRef` is an `Arc` around a cache key, the original file extension
(`jpg`, `png`, `webp`, `gif` or `bin`), a sticker emoji, optional declared
`dims`, and a `Box<dyn Any + Send + Sync>` holding the backend's own media
object. `with_dims` drops zero-sized dimensions so bubbles get the right shape
before the preview arrives. Only the backend that created it can download or
re-send it: Telegram stores a grammers `Media` and recovers it with
`m.get::<Media>()`; WhatsApp stores a `WaMedia` wrapping the message protobuf.
The key is what the [media cache](../concepts/media-cache-and-conversion.md)
uses for file names.

## Content types

- `DialogInfo` — one chat-list row: name, `peer_ref`, `peer_id`, unread count,
  pinned/archived/muted/broadcast flags, manual unread mark, last-message
  preview (`LastMsg`), `read_out` (double ticks), `photo_id`, `seen`.
- `HistoryRow` — one message: id, outgoing flag, sender name, `RowKind`,
  standard-emoji reactions, Unix date (0 for local rows), `reply_to`,
  `reply_quote`, forward origin, edited flag.
- `RowKind` — `Text`, `Sticker`, `Photo` (also GIF), `Doc`, `Audio`
  (voice or music, with the 5-bit waveform for vocals), `Video` (also round
  video notes and Telegram GIFs), `Note`, `Service`.
  `summary()` yields the one-line preview used in lists and quotes.
- Others: `ReactionItem`, `StickerSetInfo` (with fake ids `FAVED_SET = -1`,
  `RECENT_SET = -2`), `PeerInfo`, `Comments`, `SharedTab`/`SharedItem`,
  `MyProfile`, `Session`, `SearchHit`, `LinkHit`,
  `ChatAction` (`Archive`/`Pin`/`Mute`/`MarkUnread`/`Ttl`).

## Live events

`model::Live` is what a backend emits for server-side changes:
`NewMessage` (optionally with a ready `DialogInfo` for an unseen chat),
`Edited`, `Deleted` (chat optional), `Reactions`, `ReadInbox`, `ReadOutbox`,
`Blocked`, `ChatChanged`, `Seen`, `Typing`. How each is applied is described in
[App state and sync](app-state-and-sync.md#applying-live-events-handle_live).
Call signaling is deliberately *not* a `Live` event: it travels as
`Response::Call` (see [Calls](#calls-callstartcallaccept-and-responsecall)).

## Requests

| Area | Requests |
| --- | --- |
| History | `Hist`, `HistOlder { before }`, `Quoted { ids }`, `MarkRead`, `Search`, `Shared { tab }` |
| Sending | `Send(SendJob)`, `Del`, `React`, `Forward`, `Typing`, `Presence` |
| Stickers / media | `Sets`, `SetDocs`, `Conv(MediaRef)`, `Save`, `Play`, `Transcribe { peer, id, media }`, `Avatar` |
| Chats | `Dialogs`, `Info`, `Members`, `People { query }`, `Comments`, `Block`, `DeleteChat { revoke }`, `ChatAction`, `Star`, `Link(TgLink)`, `Join(hash)` |
| Account | `Profile`, `SaveProfile`, `ProfilePhoto`, `Sessions`, `EndSession(Option<i64>)` |
| Privacy / settings | `Privacy`, `SetPrivacy { category, value }`, `DefaultTimer(u32)`, `TgSettings`, `TgSet`, `Folders`, `NotifyDefaults` |
| Translation | `Translate { auto }`, `TranslateTest` |
| Calls | `CallStart { video }`, `CallAccept { id, video }`, `CallReject { id }`, `CallHangup`, `CallMute(bool)`, `CallVideo(bool)` |

`SendJob` bundles the target (`peer`, `peer_id`), an optional `reply_to` and a
`SendKind`: `Text`, `Sticker(MediaRef)`, `Photo { path, caption }` (a
clipboard temp file, deleted after a successful upload by both backends —
Telegram unconditionally, WhatsApp when the path lives under the tmp dir),
`File { path, caption }` (user file; PNG/JPEG go as photos, everything else as
documents, the file is kept), `Voice { path, seconds, wave }` (a recorded
Ogg/Opus temp file with its duration and waveform levels 0..`WAVE_MAX`; both
backends delete the temp file after upload) or `EditText { id, text }`. The
answer is `Response::Sent(Result<SendDone, _>)` with `SendDone::New` or
`SendDone::Edit`, each carrying the chat id and the rendered `HistoryRow`.

Some `Request`s intentionally have **no** `Response` variant. The Telegram
dispatcher drops the results of `MarkRead`, `Presence` and `Typing` on the
floor — the input never waits for the network, and the server-side effects
(reads, online state, the ~6 s typing flag) are what matters — and ignores
`Request::Star` because Telegram has no stars. WhatsApp, which keeps its own
bookkeeping, instead reports `MarkRead` and `Star` failures as
`Response::LiveErr` rather than adding dedicated variants. The six call
requests are the largest such family, with a dedicated `Response::Call`
stream instead (see [Calls](#calls-callstartcallaccept-and-responsecall)).

## Dispatcher pattern

Both backends implement `run_worker(…, req_rx, out)` the same shape: a spawned
loop receives each `Request` and usually spawns one task per network job, so
calls run in parallel. Shared limits:

- preview conversions: `Semaphore::new(2)` on Telegram (its avatar downloads
  get their own `Semaphore::new(2)` so the hundreds at startup don't starve
  the open chat), `Semaphore::new(4)` on WhatsApp, which downloads full
  encrypted photos;
- avatars: WhatsApp also has its own `Semaphore::new(4)`;
- translations: `Semaphore::new(3)` (in `worker::translate_job`);
- transcription: a global `Semaphore::new(1)` in `worker::transcribe_job` —
  local speech-to-text already saturates the cores.

The Telegram dispatcher spawns a task for every request; the WhatsApp
dispatcher only spawns for work that touches the network — requests served by
its local archive (`Search`, `Shared`, `Info`, `Dialogs`, history reads) are
answered inline in the loop, where the cost is a store lookup. The Telegram
dispatcher also answers `Star` with nothing at all (Telegram has no stars) and
replies `Privacy`/`SetPrivacy`/`DefaultTimer` with a "WhatsApp only" error,
while WhatsApp rejects `TgSettings`/`TgSet` with the mirror-image "Telegram
only" error.

WhatsApp stores every sent message locally via `keep_sent`, so
`SendDone::New` reflects the archive rather than a server round-trip, and
returns `"non disponibile su WhatsApp"` (via `unsupported()`) for Telegram-only
features such as link resolution and invite joins; channel comments come back
as a dedicated `"commenti solo su Telegram"` error. It also fakes the Telegram
sticker sets (`Sets` returns empty, `SetDocs` only serves the local recent
stickers) and reports a single "this PC" session, since other devices are only
visible from the phone; `EndSession` there means unlinking the device
(`client.logout()`) and wiping the saved WhatsApp data directory.

The job bodies that both backends share live in `src/worker.rs`:
`save_job` (download to a `.part` temp, rename to a unique name), `Player`
(one audio/video at a time, a new `Ctrl-P` advances a generation counter on a
`watch` channel so the old child is killed without posthumous responses),
`translate_job`/`translate_test_job` and `transcribe_job`. Each dispatcher
passes its own download closure so the helpers never touch grammers or
whatsapp-rust.

### Voice transcription, end to end

`Request::Transcribe` / `Response::Transcribed` is the most recent addition and
a good template for an async, backend-agnostic job:

1. `App::toggle_transcript` sends `Request::Transcribe` only on the first
   press of a vocal (subsequent presses just toggle `AsrState::Shown`/`Hidden`)
   and parks `AsrState::Busy` in `app.transcripts`.
2. Each dispatcher delegates to the shared `worker::transcribe_job` with a
   backend-specific download closure; the helper locates the local
   `rondine-asr` program (and its models) *before* downloading anything.
3. The result comes back as `Response::Transcribed { peer, id, res }`;
   `sync::handle_response` inserts the text as `AsrState::Shown`, or on error
   removes the entry and shows the failure in the status line.

## Calls: `CallStart`/`CallAccept` and `Response::Call`

Voice and video calls do not follow the request/response pairing of ordinary
operations. The six call requests (`CallStart`, `CallAccept`, `CallReject`,
`CallHangup`, `CallMute`, `CallVideo`) are fire-and-forget commands: they have
**no** dedicated `Response` variant. Every state change travels the other way
as `Response::Call(model::CallEvent)`, a backend-pushed stream that the GUI
sends and `sync::handle_call` folds into a single `App.call: Option<CallInfo>`
(`CallPhase::Incoming/Outgoing/Ringing/Active/Ended`).

Both backends own a call engine shared between the request dispatcher and the
live-update stream:

- Telegram (`tg/call.rs`): `TgCalls` holds one `Call` under a `Mutex` (one at
  a time, 1:1 users only) and speaks the MTProto signaling itself —
  `requestCall` → `acceptCall`/`confirmCall`/`discardCall` plus the
  `updatePhoneCall*` updates. The live loop diverts call updates *before*
  translating them into `Live` events, so a call never appears as a message.
  The DH exchange and WebRTC are done by the separate NTgCalls engine process
  (`Helper`), fed over an internal channel; its events become `CallEvent::Active`,
  `Emojis` (encryption-check emojis), `Video` and `Ended`.
- WhatsApp (`wa/call.rs`): `WaCalls` translates `whatsapp-rust`'s event bus
  (`Event::IncomingCall`, `MissedCall`, `CallEndedElsewhere`) into the same
  `CallEvent` stream and wires local PCM audio (`CallAudio`) to the engine.
  `Request::CallStart` is answered by resolving the JID; an unknown chat emits
  `CallEvent::Error` on the same channel.

Failure semantics live in `handle_call`: `CallEvent::Error` lands in the status
line and ends a live call; `Missed` never rings if no call is open;
`EndedElsewhere` closes the banner with a "handled on another device" reason;
an `Incoming` arriving while a call is already live is demoted to a status-line
notice instead of overwriting `App.call`. The backend also refuses to start a
second call (`"c'è già una chiamata in corso"`).

```mermaid
sequenceDiagram
    participant GUI
    participant W as Backend dispatcher
    participant C as Call engine (TgCalls / WaCalls)
    participant S as Messaging service
    GUI->>W: Request::CallAccept (id, video)
    W->>C: accept_call (spawned task)
    C->>S: signaling (acceptCall / DH exchange)
    S-->>C: phoneCall active (updates)
    C-->>GUI: Response::Call (CallEvent::Outgoing, earlier)
    C-->>GUI: Response::Call (CallEvent::Ringing)
    C-->>GUI: Response::Call (CallEvent::Active)
    GUI->>GUI: handle_call builds App.call (CallPhase::Active)
    GUI->>W: Request::CallVideo(on)
    W->>C: set_video
    C-->>GUI: Response::Call (CallEvent::Video)
    GUI->>W: Request::CallHangup
    W->>C: hangup (discardCall / terminate)
    C-->>GUI: Response::Call (CallEvent::Ended with reason)
    GUI->>GUI: handle_call sets CallPhase::Ended
```

*One full round trip: commands go in as bare `Request`s, while every call state
change comes back as `Response::Call(CallEvent)` on the same response channel
as chat traffic.*

## Extending the protocol

To add an operation:

1. add the `Request` variant (and, if it returns data, a `Response` variant)
   in `src/send.rs`, using only `model` types;
2. handle it in **every** backend's `run_worker` match — the match is
   exhaustive, so a backend compiled without a branch fails to build
   (`tg::worker` always; `wa::worker` with `--features whatsapp`);
3. apply the response in `sync::handle_response`;
4. send it from the TUI (`src/events.rs`) and/or GUI (`src/gui/main.rs`).

If the operation is the same on both services (like transcription or
translation), put the shared body in `src/worker.rs` taking a download
closure, and let each dispatcher just supply its own fetcher — that is how
`Transcribe` avoids duplicating the ASR plumbing twice.

To add a backend: create `src/backend/<name>/`, convert its objects to
`model` types, choose a `ChatId` range that cannot collide with existing ones,
implement a `start`-style function returning `(Vec<DialogInfo>, String)` (chats
and own name) after spawning the dispatcher, and wire it into the frontends.
