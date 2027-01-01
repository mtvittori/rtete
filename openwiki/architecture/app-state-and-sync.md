---
type: architecture
title: App state and sync
description: How the backend-neutral `App` struct holds chats, history rings, previews, call state and pending work, and how `sync.rs` applies live events, worker responses and call events to it identically for the TUI and the GUI.
tags: [state, sync, app, history, backoff, live-events, calls]
verified:
  - by: openwiki/0.7.2
    at: 2027-01-01T16:20:42.512Z
sources:
  - id: openwiki-source-9fec9d1af408501c9c455161
    resource: repo://src/app.rs
  - id: openwiki-source-497a94ba1603b43ed5429046
    resource: repo://src/backend/tg/call.rs
  - id: openwiki-source-52b2e9fac92c4d8e41db7b04
    resource: repo://src/backend/tg/worker.rs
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
generated: { by: "openwiki/0.7.2", at: "2027-01-01T16:20:42.512Z" }
---

# App state and sync

`src/app.rs` owns the in-memory state of one messaging account (`App`), and
`src/sync.rs` is the only place where backend output mutates that state. Both
frontends — the ratatui TUI (`src/main.rs`) and the iced GUI
(`src/gui/main.rs`) — feed their response channel through the same entry point
`sync::handle_response`, which dispatches every variant, including
`Response::Live` (to `handle_live`) and `Response::Call` (to `handle_call`), so
behaviour such as unread badges, de-duplication, retry backoff and the call
banner is shared rather than re-implemented per UI.

```mermaid
flowchart TD
    W["Backend workers and live updates"] -->|"Response (one channel)"| HR["sync::handle_response"]
    HR -->|"Live"| HL["sync::handle_live"]
    HR -->|"Call(CallEvent)"| HC["sync::handle_call"]
    HL --> A["App mutations"]
    HC --> A
    HL -->|"MarkRead and Dialogs requests"| REQ["Request sender"]
    APPH["App helpers: request_older, request_quoted,<br/>flush_translations, refresh_preview_queue,<br/>request_avatars, read_open"] -->|Request| REQ
    REQ --> W
```

*How worker responses reach `App`: one entry point fans out to `handle_live`
and `handle_call`; the frontends' helpers turn state into new `Request`s.*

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
| Compose / edit | `compose`, `editing`, `replying`, `del_arm`, `del_id`, `pending_photo`, `pending_file`, `uploading`, `drafts` | TUI keys and GUI actions both drive these; leaving a chat stashes a half-written message as its draft |
| Stickers | `sets`, `set_docs`, `open_set`, `docs_failed` | `sets: None` means "still loading / failed, retry" |
| Previews | `previews`, `pending`, `failed` | media key → converted PNG path, in-flight set, backoff map |
| Paging | `older_busy`, `older_done`, `want_older`, `quoted`, `quoted_busy`, `quoted_failed` | backward scroll and quoted-reply lookups |
| Chat details | `peer_info`, `members`, `shared`, `shared_asked`, `avatars`, `avatar_asked`, `typing` | |
| Search / links | `show_search`, `search_q`, `search_results`, `link_open`, `invite`, `mouse_map`, `link_map`, `guests` | the last frame's row/link hit-testing maps live in state so clicks resolve to messages |
| Translation / ASR | `translate`, `translations`, `tr_queue`, `transcripts`, `tr_test` | per-message state machines (below) |
| Read marks | `read_mark`, `read_mark_pending`, `away`, `refreshing` | anti-storm throttle and visibility flags |
| Calls | `call: Option<model::CallInfo>` | one call banner at a time (see below) |
| Settings-backed | `media_prefs`, `starred`, `profile`, `sessions`, `people`, `found`, `comments`, `tg_settings`, `privacy`, `folders`, `notify_defaults` | |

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

A third piece of call state hangs off `App` too: `call: Option<CallInfo>`,
updated exclusively by `sync::handle_call` from `Response::Call` events (see
[Calls](#calls-through-the-event-system) below).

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
- Unknown chats that write without a dialog entry trigger at most one
  `Request::Dialogs` refetch: `outsiders` records the peer and suppresses
  repeat fetches for 30 minutes (`ask_list_for`). This keeps a channel's
  comment group from flooding the list.
- `apply_chat_action` applies archive/pin/mute/mark-unread flags (and the
  ephemeral `Ttl` timer to `peer_info`), re-sorting on pin changes.
- `forget_chat` removes a deleted/left chat and every per-chat cache entry,
  closing it if it was open.

## Retry backoff

A single exponential backoff (`backoff_secs`: 1, 2, 4 … capped at 60 s,
implemented as `1 << min(prev, 6)` seconds) guards work that the render loop
would otherwise retry every frame:

- failed preview conversions (`failed`, via `conversion_failed`);
- failed sticker-set downloads (`docs_failed`, checked by `docs_cooling`);
- failed quoted-message lookups (`quoted_failed`).

Without it, `refresh_preview_queue` (called whenever the visible assets change)
would re-download a broken asset forever. Avatars use a simpler rule: a photo id
stays in `avatar_asked` even after failure, so it is never re-requested in a
loop.

## Work generated from state

These helpers are called by the frontends' loops and turn state into
`Request`s:

- `refresh_preview_queue` / `ensure_previews` — queue `Request::Conv` for
  visible stickers/photos/video thumbnails not yet converted, honouring
  `MediaPrefs` (animated video GIFs follow the photo preference, the sticker grid
  is truncated to `STICKER_COLS` columns).
- `request_older` — when `want_older` was set by scrolling past the oldest row,
  sends one `HistOlder` per chat at a time, stopping at `RING_CAP`.
- `request_quoted` — collects `reply_to` ids missing from the ring, at most 100
  per request (Telegram `GetMessages` limit), one request per chat at a time,
  skipping chats inside their backoff window.
- `flush_translations` — sends queued translations; if no provider is
  configured it clears the queue and sets a status hint. `auto_translate`
  queues the last `AUTO_TRANSLATE_LAST = 20` untranslated incoming text messages
  when a chat with history is opened (and again when its history reloads). See
  [Message translation](../features/translation.md).
- `toggle_transcript` — shows/hides the ASR transcription of a voice note,
  requesting it (`Request::Transcribe`) the first time; results arrive as
  `Response::Transcribed` (see the state machines above).
- `request_avatars` — one `Request::Avatar` per missing photo, reusing files
  already in the avatar cache; `avatars_hold` (GUI startup) restricts this to
  photos already on disk until the window is ready.
- `read_mark_due` / `flush_read_mark` — throttle `MarkRead` to one every 2 s
  during message bursts. A mark that falls inside that gap is deferred, not
  dropped: `read_mark_pending` is set, and the frontend loop calls
  `flush_read_mark` once the gap has passed (the TUI wakes every 500 ms while a
  mark is pending; the GUI also flushes immediately when the window regains
  focus with a pending mark).
- `read_open` — when the window comes back to the front (`Msg::Focus(true)`),
  zeroes the open chat's `unread` and sends `MarkRead` **regardless of `away`**.

## Applying live events (`handle_live`)

| `Live` variant | Effect |
| --- | --- |
| `NewMessage` | bump chat (or request `Dialogs` if the chat is unknown, no dialog was supplied, and it hasn't been asked within 30 min), clear typing, update preview line; if the chat is open and not `away`, push into its ring and mark it read (deferred when inside the 2 s `MarkRead` gap); otherwise increment `unread` (including for the parked/away environment); queue auto-translation for auto-translate chats whose history is already loaded |
| `Edited` | `replace_row`; cancels an in-progress local edit of the same id |
| `Deleted` | with a chat id: remove from that ring only; without: remove from every ring **except** channels/supergroups (`ChatId::own_msg_ids`), whose ids collide with private-chat ids |
| `Reactions` | replace reaction list |
| `ReadInbox` / `ReadOutbox` | set `unread` from the remote count / raise `read_out` (double ticks) |
| `ChatChanged`, `Blocked`, `Seen` | update flags in contacts or `peer_info` |
| `Typing` | store a 6 s expiring label (with the first name of the sender in groups) |

Note that a message arriving for the open chat of an `away` environment still
enters its history ring (`push_row` runs before the `away` check); only the
mark-read/unread-zeroing side effects are withheld.

## Applying worker responses (`handle_response`)

Every `Response` variant has one branch. Notable rules:

- A failed `Hist` sets a status message (only when that chat is open) instead of
  showing an empty chat: a network error and an empty history stay distinct. If
  the failed load was a background refresh (`refreshing`), nothing is touched —
  it simply retries later.
- When the open chat's history arrives successfully, it is merged into the ring
  (`merge_page` splices the page in and re-appends anything that arrived live
  during the round-trip), and then — unless the environment is `away` — the
  contact's `unread` is zeroed, a manual "mark as unread" flag is cleared via
  `ChatAction::MarkUnread(false)`, `MarkRead` is sent, and previews are queued.
  The zeroing fires on the initial load, or on a background refresh only when
  something new or unread was actually found.
- In the GUI, switching environment parks the current `App` (flagged `away`)
  and, when the chat that comes back into view has unread messages, sends
  `MarkRead` and zeroes its `unread` count directly in `switch_env`.
- `HistOlder` marks the chat done when the page is short (start of history) or
  when rows were rejected by `RING_CAP` (`entered < got` from `prepend_rows`).
- `Docs` errors do not insert an empty set (which would look "loaded" forever);
  they only bump the backoff.
- A failed automatic translation disables auto-translate for that chat to avoid
  an error storm.
- `ProfileSaved` re-requests `Profile`; `Dialogs` replaces the list but keeps
  the cursor on the same chat, retains link-opened "guest" chats while they are
  watched, and can re-zero the open chat's stale counter when the list was
  fetched before the read mark landed (only when not `away`).

Most outcomes surface as a one-line `app.status` string, localised through
`tr`/`trf!` (see [Interface languages](../features/i18n.md)).

## Calls through the event system

Call events travel through the same channel as everything else: each backend's
call service emits `model::CallEvent` values which the dispatcher wraps as
`Response::Call`, and `handle_response` routes them to `sync::handle_call`, the
only writer of `App::call`. The lifecycle guarded there:

- `Incoming` opens the banner (`CallPhase::Incoming`) unless a live outgoing
  call is already running — then it degrades to a status line instead of
  overwriting. Peer names missing from the update are resolved from the chat
  list (`name_of`).
- Phase transitions (`Ringing`, `Active`, `Ended`, `Missed`, `EndedElsewhere`,
  `Error`) all match on the call id (an empty id matches any call) and move
  `phase` to `CallPhase::Ended(reason)` with an `ended_at` timestamp; `Active`
  stamps `connected_at` once, feeding the on-screen duration timer.
- `Missed` must never open a ringing banner: if the call is not live locally
  (missed offline) it only becomes a status line. `EndedElsewhere` reports the
  answer/rejection decided on another device.
- Side state: `Muted`, `Video`/`VideoRequest` and `Emojis` update flags on the
  existing `CallInfo`; `uses_mic()` (a live phase other than `Incoming`) tells
  the rest of the app the microphone is taken.

The GUI consumes the same events at two levels: `active_call()` looks at both
environments (visible and parked) so a call in the parked environment still
drives the ringtone (`sync_ringtone` starts/stops the incoming or outgoing
ring) and desktop notifications, and an `Incoming` call received while the
window is unfocused raises a call notification. So yes — call events reach the
GUI state, but always indirectly: through `Response::Call` →
`sync::handle_call` → `App.call`, never around the shared pipeline.

## Multi-environment parking (GUI)

The GUI keeps one `App` per environment (Telegram, WhatsApp): switching
environment swaps the parked `App` (its `app`, worker `link` and `phase`) back
in and sets `away = true` on the one being parked; the returning `App` gets
`away = !focused`, so a swap while the window is unfocused also counts as away.
While `away` is set:

- `handle_live` neither marks the parked chat read nor skips the unread bump —
  new arrivals keep incrementing `unread` (guarded by `!app.away`), while the
  history ring still receives them;
- `Response::Hist` withholds the unread-zeroing / `MarkUnread(false)` /
  `MarkRead` cascade;
- `flush_read_mark` refuses to send a deferred mark.

When the environment comes back into view the reads catch up:
`Msg::Focus(on=true)` sets `away = false` and calls `read_open`, which zeroes
the open chat's `unread` and sends `MarkRead` unconditionally (even if `away`
was set mid-transition), and `switch_env` separately does the same for the chat
returning to view if it had unread messages. The `starred` list is shared across
environments (taken from the parked app on every switch), while each environment
keeps its own chat list, theme and link. The TUI has a single `App` whose
`away` is always false; see [Desktop GUI](../frontends/gui.md). Focus handling,
notifications and the mixed-feed feature are documented in
[Voice and video calls](../features/voice-and-video-calls.md) and the GUI page.

## Tests

`src/app.rs` has unit tests for `pinned_first` and for `bump_chat` leaving
pinned chats in place. `src/sync.rs` covers the shared semantics with unit
tests: a message for a window that is behind stays unread until it returns
(`letto_solo_con_la_finestra_davanti`: `away = true` increments `unread` and
sends no `MarkRead`; after `away = false`, `read_open` zeroes it once), a
channel comment group triggers exactly one dialog-list refetch
(`gruppo_dei_commenti_non_diventa_una_chat`), and `call_tests` walks the full
outgoing-call cycle plus the "missed offline never rings" and
"answered elsewhere ends the call" rules.
