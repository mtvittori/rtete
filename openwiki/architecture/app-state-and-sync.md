---
type: architecture
title: App state and sync
description: How the backend-neutral `App` struct holds chats, history rings, previews, pending work and the current call, and how `sync.rs` applies live events and worker responses to it identically for the TUI and the GUI.
tags: [state, sync, app, history, backoff, live-events, calls]
verified:
  - by: openwiki/0.7.2
    at: 2026-12-19T13:49:24.509Z
sources:
  - id: openwiki-source-9fec9d1af408501c9c455161
    resource: repo://src/app.rs
  - id: openwiki-source-497a94ba1603b43ed5429046
    resource: repo://src/backend/tg/call.rs
  - id: openwiki-source-911ac49ed677c25780a954d6
    resource: repo://src/backend/tg/live.rs
  - id: openwiki-source-52b2e9fac92c4d8e41db7b04
    resource: repo://src/backend/tg/worker.rs
  - id: openwiki-source-a9945ce5fb83420d7891467c
    resource: repo://src/backend/wa/call.rs
  - id: openwiki-source-f985e52353b94464277d2b2d
    resource: repo://src/gui/main.rs
  - id: openwiki-source-b55a21a31ede1b56cd31a6a6
    resource: repo://src/main.rs
  - id: openwiki-source-cc76cc07825d7eb399a2b402
    resource: repo://src/model.rs
  - id: openwiki-source-8b9177c16218108d4b93861c
    resource: repo://src/send.rs
  - id: openwiki-source-5b1fad98f7b3082039d72750
    resource: repo://src/sync.rs
generated: { by: "openwiki/0.7.2", at: "2026-12-19T13:49:24.509Z" }
---

# App state and sync

`src/app.rs` owns the in-memory state of one messaging account (`App`), and
`src/sync.rs` is the only place where backend output mutates that state. Both
frontends — the ratatui TUI (`src/main.rs`) and the iced GUI
(`src/gui/main.rs`) — feed their response channel through the same entry
point (`sync::handle_response`, which dispatches `Response::Call` to
`handle_call` and `Response::Live` to `handle_live`), so behaviour such as
unread badges, de-duplication, retry backoff and the call banner is shared
rather than re-implemented per UI.

```
backend worker ──Response──▶ sync::handle_response ──▶ App (mutations)
backend live   ──Response::Live──▶ sync::handle_live ─┤
backend calls  ──Response::Call──▶ sync::handle_call  ┘
App helpers (request_older / request_quoted / flush_translations /
             refresh_preview_queue / request_avatars / flush_read_mark)
             ──Request──▶ backend
```

The state never imports backend types: it only uses the neutral types of
`src/model.rs` and the `Request`/`Response` enums of `src/send.rs` (see
[Request/Response protocol](request-response-protocol.md)).

## The `App` struct

`App` is a `#[derive(Default)]` plain struct with public fields. The main
groups are:

| Group | Fields (selection) | Notes |
| --- | --- | --- |
| Chat list | `contacts: Vec<DialogInfo>`, `contact_cursor`, `open` | `open` is the `ChatId` of the open chat |
| Histories | `histories: HashMap<ChatId, VecDeque<HistoryRow>>` | one ring per loaded chat |
| Compose / edit | `compose`, `editing`, `replying`, `del_arm`, `del_id`, `pending_photo`, `pending_file`, `uploading` | TUI keys and GUI actions both drive these |
| Stickers | `sets`, `set_docs`, `open_set`, `docs_failed` | `sets: None` means "still loading / failed, retry" |
| Previews | `previews`, `pending`, `failed` | media key → converted PNG path, in-flight set, backoff map |
| Paging | `older_busy`, `older_done`, `want_older`, `quoted`, `quoted_busy`, `quoted_failed` | backward scroll and quoted-reply lookups |
| Chat details | `peer_info`, `members`, `shared`, `shared_asked`, `avatars`, `avatar_asked`, `typing` | |
| Search / links | `show_search`, `search_q`, `search_results`, `link_open`, `invite`, `mouse_map`, `link_map` | the last frame's row/link hit-testing maps live in state so clicks resolve to messages |
| Translation / ASR | `translate`, `translations`, `tr_queue`, `transcripts`, `tr_test` | per-message state machines (see below) |
| Call | `call: Option<model::CallInfo>` | the live call banner state (see below) |
| Settings-backed | `media_prefs`, `starred`, `profile`, `sessions`, `people`, `found`, `comments`, `privacy`, `tg_settings`, `folders`, `notify_defaults` | |

Two per-message state machines hang off `App`:

- `translations: HashMap<(ChatId, i32), TrState>` — `Busy` while a
  `Request::Translate` is in flight, `Shown`/`Hidden` carrying the
  `Translated` payload (so hiding a translation never re-requests it), and
  `Same` when the text was already in the target language.
- `transcripts: HashMap<(ChatId, i32), AsrState>` — voice-message
  transcription with the same `Busy` / `Shown(String)` / `Hidden(String)`
  shape; `toggle_transcript` sends `Request::Transcribe` the first time and
  only flips visibility afterwards. `Response::Transcribed` stores the text
  as `Shown`, or removes the entry and shows an error on failure so a
  retry is possible.

The GUI keeps one `App` per environment (Telegram, WhatsApp): switching
environment swaps the parked `App` back in and sets the flag `away` on the
one being parked. While `away` is true, live updates for that environment's
open chat neither mark it read nor zero unread — those messages stay
legitimately unread until the environment comes back into view. The TUI has
a single `App` whose `away` is always false; see [Desktop
GUI](../frontends/gui.md).

## Memory limits

RAM is a design goal of the project, so history is bounded:

- `MAX_HISTORY = 60` — rows requested when a chat is first opened
  (`Request::Hist` uses it in the Telegram dispatcher).
- `OLDER_PAGE = 60` — page size of backward scrolling.
- `RING_CAP = 500` — hard cap of rows kept per chat. `push_each` drops from the
  front when the ring grows past it, `prepend_rows` refuses rows beyond the
  remaining room, and `request_older` marks the chat as done when the cap is
  reached.
- `SHARED_PAGE = 60` — items per tab in a chat's shared media.

`push_each` de-duplicates by message id because the same message can arrive
twice: once as the send confirmation (`Response::Sent`) and once as a live
update.

## Chat list ordering

- `pinned_first` sorts pinned dialogs to the top (stable sort on `!pinned`).
- `bump_chat` moves a chat that just received a message to the first position
  *below* the pinned block, never moves a pinned chat, inserts an unknown chat
  only if a ready `DialogInfo` is supplied, and keeps `contact_cursor` on the
  same chat.
- `apply_chat_action` applies archive/pin/mute/mark-unread flags (and the
  ephemeral `Ttl` timer to `peer_info`), re-sorting on pin changes.
- `forget_chat` removes a deleted/left chat and every per-chat cache entry,
  closing it if it was open.

## Retry backoff

A single exponential backoff (`backoff_secs`: 1, 2, 4 … capped at 60 s) guards
work that the render loop would otherwise retry every frame:

- failed preview conversions (`failed`, via `conversion_failed`);
- failed sticker-set downloads (`docs_failed`, checked by `docs_cooling`);
- failed quoted-message lookups (`quoted_failed`).

Without it, `refresh_preview_queue` (called whenever the visible assets change)
would re-download a broken asset forever. Avatars use a simpler rule: a photo id
stays in `avatar_asked` even after failure, so it is never re-requested in a
loop.

## Call state (`App.call`)

`App.call: Option<model::CallInfo>` is the single slot tracking the current
voice call: peer, backend call id, a `CallPhase` (`Incoming`, `Outgoing`,
`Ringing`, `Active`, `Ended(reason)`), timestamps for the call timer
(`connected_at`) and the ended-banner (`ended_at`), plus mute, encryption
emoji, and video flags. `CallInfo::is_live` is true for every phase except
`Ended`, and `uses_mic` (Outgoing/Ringing/Active) tells the GUI that recording
a voice note would collide with the microphone.

Backend call workers (`src/backend/tg/call.rs`, `src/backend/wa/call.rs`)
translate service signalling into `model::CallEvent` values delivered as
`Response::Call`; the Telegram live-event loop even diverts call updates
before normal translation so they never become `Live` events. `sync::handle_response`
routes `Response::Call` to `handle_call`, whose rules:

- `Outgoing` unconditionally replaces the slot with a fresh `CallInfo` in
  phase `Outgoing`; `Incoming` does the same with phase `Incoming` (resolving
  an empty peer name from the chat list) but is *ignored with a status hint*
  when a call is already live, so a second incoming call never clobbers the
  current one.
- `Ringing` advances only a call that is still `Outgoing` and id-matches;
  `Active` sets the phase and stamps `connected_at` on first connection.
- `Ended`, `Missed`, `EndedElsewhere` and `Error` end the call: they set phase
  `Ended` with a human-readable reason and stamp `ended_at`, but only on an
  id-matching live call (or any live call, when the id is empty). A `Missed`
  with no live call just sets a status line and never opens the banner; an
  `Error` always surfaces in `status` and additionally ends a live call.
- `Muted`, `Video`, `VideoRequest` and `Emojis` patch the existing call in
  place (a `Video` event also clears `video_asked`).

The ended call is transient UI state: `App::prune_ended_call` clears `call`
four seconds after `ended_at`. The GUI runs it on every tick for both the
visible and the parked environment, and `Gui::active_call` checks the
visible `App` first and then the parked one, so a call banner, its ringtone
(`sync_ringtone` matches the phase to incoming/outgoing tones) and the
desktop notification follow a call even while the other environment is on
screen. See [Calls](../features/calls.md).

## Work generated from state

These helpers are called by the frontends' loops and turn state into
`Request`s:

- `refresh_preview_queue` / `ensure_previews` — queue `Request::Conv` for
  visible stickers/photos/video thumbnails not yet converted, honouring
  `MediaPrefs` (animated stickers are never auto-converted; the sticker grid is
  truncated to 24 items).
- `request_older` — when `want_older` was set by scrolling past the oldest row,
  sends one `HistOlder` per chat at a time.
- `request_quoted` — collects `reply_to` ids missing from the ring, at most 100
  per request (Telegram `GetMessages` limit), one request per chat at a time.
- `flush_translations` — sends queued translations; if no provider is
  configured it clears the queue and sets a status hint. `auto_translate`
  queues the last `AUTO_TRANSLATE_LAST = 20` incoming text messages when a
  chat with history is opened. See
  [Message translation](../features/translation.md).
- `toggle_transcript` — shows/hides the ASR transcription of a voice note,
  requesting it (`Request::Transcribe`) the first time; results arrive as
  `Response::Transcribed` (see the state machines above).
- `request_avatars` — one `Request::Avatar` per missing photo, reusing files
  already in the avatar cache.
- `read_mark_due` / `flush_read_mark` — throttle `MarkRead` to one every 2 s
  during message bursts. A mark that falls inside that gap is deferred, not
  dropped: `read_mark_pending` is set, and the frontend loop calls
  `flush_read_mark` once the gap has passed (the TUI wakes every 500 ms while a
  mark is pending; the GUI re-checks on its tick). `flush_read_mark` also
  refuses to send while `away` is set.

## Applying live events (`handle_live`)

| `Live` variant | Effect |
| --- | --- |
| `NewMessage` | bump chat (or request `Dialogs` if the chat is unknown and no dialog was supplied), clear typing, update preview line; if the chat is open and not `away`, push into its ring and mark it read (deferred when inside the 2 s `MarkRead` gap); otherwise increment `unread`; queue auto-translation for auto chats whose history is already loaded |
| `Edited` | `replace_row`; cancels an in-progress local edit of the same id |
| `Deleted` | with a chat id: remove from that ring only; without: remove from every ring **except** channels/supergroups (`ChatId::own_msg_ids`), whose ids collide with private-chat ids |
| `Reactions` | replace reaction list |
| `ReadInbox` / `ReadOutbox` | set `unread` from the remote count / raise `read_out` (double ticks) |
| `ChatChanged`, `Blocked`, `Seen` | update flags in contacts or `peer_info` |
| `Typing` | store a 6 s expiring label (with the first name of the sender in groups) |

## Applying worker responses (`handle_response`)

Every `Response` variant has one branch. Notable rules:

- A failed `Hist` sets a status message (only when that chat is open) instead of
  showing an empty chat: "network error" and "no messages" are kept distinct.
- When the open chat's history arrives, unread is zeroed, a manual
  "mark as unread" flag is cleared via `ChatAction::MarkUnread(false)`,
  `MarkRead` is sent and previews are queued — but only when `!app.away`.
- In the GUI, switching environment parks the current `App` (flagged `away`)
  and, when the chat that comes back into view has unread messages, sends
  `MarkRead` and zeroes its unread count. The `starred` list is not swapped:
  it is carried over from the parked `App`, so one list is shared by both
  environments.
- `HistOlder` marks the chat done when the page is short (start of history) or
  when rows were rejected by `RING_CAP` (`entered < got` from `prepend_rows`).
- `Docs` errors do not insert an empty set (which would look "loaded" forever);
  they only bump the backoff.
- A failed automatic translation disables auto-translate for that chat to avoid
  an error storm.
- `ProfileSaved` re-requests `Profile`; `Dialogs` replaces the list but keeps
  the cursor on the same chat.

Most outcomes surface as a one-line `app.status` string, localised through
`tr`/`trf!` (see [Interface languages](../features/i18n.md)).

## Frontend loops

The GUI handles backend events in `Gui::on_net`. Its `NetEvent::Response`
branch does UI bookkeeping *before and after* the shared call — clipboard
undo of pasted text, comment refresh after a `Sent`, the WhatsApp
"session ended → back to linking" reset — then hands the response to
`sync::handle_response`, and afterwards drives call UI (incoming-call
notification when the window is unfocused or in the background, dismissing
the call notification when no `Incoming` phase remains, and
`sync_ringtone`). Its `NetEvent::Response(Response::Live(..))` branch calls
`handle_live` directly (live events bypass the rest of `handle_response`) and
then raises/dismisses desktop notifications around it. The TUI does the
same in one `tokio::select!`: responses go through `handle_response`, and
every frame it re-arms the state-derived requests listed above
(`refresh_preview_queue`, `request_older`, `request_quoted`,
`flush_translations`, `flush_read_mark`), with a 500 ms wake-up armed only
while a read mark is pending.

```mermaid
sequenceDiagram
    participant BE as Backend worker or live loop
    participant FE as Frontend loop (TUI or GUI)
    participant SY as sync::handle_response
    participant AP as App
    BE->>FE: Response on the single channel
    FE->>FE: UI bookkeeping (notify, clipboard, reset)
    FE->>SY: handle_response(app, resp)
    alt Response::Call
        SY->>AP: handle_call updates App.call
    else Response::Live
        SY->>AP: handle_live (unread, rings, typing)
    else other variant
        SY->>AP: one state update per variant
    end
    FE->>FE: render with updated App
```

The call path: backend call workers emit `Response::Call(CallEvent)`, which
becomes `App.call` state; the GUI derives the banner, ringtone and
notification from it and sends `Request::CallStart` / `CallAccept` /
`CallReject` / `CallHangup` / `CallMute` / `CallVideo` back.

## Tests

`src/app.rs` has unit tests for `pinned_first` and for `bump_chat` leaving
pinned chats in place. `src/sync.rs` has unit tests for the call state
machine (`call_tests`): the outgoing lifecycle Outgoing → Ringing → Active →
Muted → Ended including `connected_at` stamping, and the rule that an offline
missed call must not open a banner while `EndedElsewhere` closes an incoming
one with the right reason.
