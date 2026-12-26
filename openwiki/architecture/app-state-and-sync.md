---
type: architecture
title: App state and sync
description: How the backend-neutral `App` struct holds chats, history rings, previews, pending work and call state, and how `sync.rs` applies live events and worker responses to it identically for the TUI and the GUI.
tags: [state, sync, app, history, backoff, live-events, calls]
verified:
  - by: openwiki/0.7.2
    at: 2026-12-26T14:39:32.325Z
sources:
  - id: openwiki-source-9fec9d1af408501c9c455161
    resource: repo://src/app.rs
  - id: openwiki-source-497a94ba1603b43ed5429046
    resource: repo://src/backend/tg/call.rs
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
  - id: openwiki-source-5b1fad98f7b3082039d72750
    resource: repo://src/sync.rs
generated: { by: "openwiki/0.7.2", at: "2026-12-26T14:39:32.325Z" }
---

# App state and sync

`src/app.rs` owns the in-memory state of one messaging account (`App`), and
`src/sync.rs` is the only place where backend output mutates that state. Both
frontends feed their response channel through the same entry points
(`sync::handle_response`, which dispatches `Response::Call` to `handle_call`
and `Response::Live` to `handle_live`), so behaviour such as unread badges,
de-duplication, retry backoff and the call lifecycle is shared rather than
re-implemented per UI.

```
backend worker ──Response──▶ sync::handle_response ──▶ App (mutations)
       │                     ├─ Response::Live   → sync::handle_live
       │                     └─ Response::Call   → sync::handle_call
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
| Read marks | `read_mark`, `read_mark_pending`, `away` | mark-read throttle plus the parked-environment flag |
| Calls | `call: Option<model::CallInfo>` | voice call currently up, incoming or just ended |
| Settings-backed | `privacy`, `tg_settings`, `folders`, `notify_defaults`, `sessions`, `media_prefs`, `starred`, `profile` | Telegram/WA panels read from here |
| Live extras | `outsiders`, `guests`, `typing`, `link_open`, `invite`, `comments`, `shared`, `mouse_map`, `link_map` | see the sections below |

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

Unknown chats that keep posting without ever appearing in the dialog list —
typically a channel's comment group — are handled by `ask_list_for` in
`handle_live`: an unseen peer without a ready `DialogInfo` triggers exactly one
`Request::Dialogs`, and further messages from the same peer are suppressed for
30 minutes unless it joined the list. A unit test asserts that five messages
from an outsider group produce one list reload and nothing else.

## Retry backoff

A single exponential backoff (`backoff_secs`: 1, 2, 4 … capped at 60 s) guards
work that the render loop would otherwise retry every frame:

- failed preview conversions (`failed`, via `conversion_failed`);
- failed sticker-set downloads (`docs_failed`, checked by `docs_cooling`);
- failed quoted-message lookups (`quoted_failed`).

Without it, `refresh_preview_queue` (called whenever the visible assets change)
would re-download a broken asset forever. Avatars use a simpler rule: a photo id
stays in `avatar_asked` even after failure, so it is never re-requested in a
loop. Failed shared-media tabs go further: `Response::Shared`'s error branch
removes the `(chat, tab)` pair from `shared_asked`, so reopening the tab
re-issues the request immediately.

## Work generated from state

These helpers are called by the frontends' loops and turn state into
`Request`s:

- `refresh_preview_queue` / `ensure_previews` — queue `Request::Conv` for
  visible stickers/photos/video thumbnails not yet converted, honouring
  `MediaPrefs` (animated stickers are never auto-converted).
- `request_older` — when `want_older` was set by scrolling past the oldest row,
  sends one `HistOlder` per chat at a time.
- `request_quoted` — collects `reply_to` ids missing from the ring, at most 100
  per request (Telegram `GetMessages` limit), one request per chat at a time.
- `flush_translations` — sends queued translations; if no provider is
  configured it clears the queue and sets a status hint. `auto_translate`
  queues the last `AUTO_TRANSLATE_LAST = 20` incoming text messages when a
  chat with history is opened. See
  [Message translation](../features/translation.md). In the GUI, saving the
  translation settings (`save_translate`) resets `tr_test` and persists the
  config, so the next flush picks the new provider.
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
  refuses to send while `away` is set, mirroring the live-event guard.

## Applying live events (`handle_live`)

| `Live` variant | Effect |
| --- | --- |
| `NewMessage` | bump chat (or ask `Dialogs` once if the chat is unknown and no dialog was supplied), clear typing, update preview line; if the chat is open and not `away`, push into its ring and mark it read (deferred when inside the 2 s `MarkRead` gap); otherwise increment `unread`; queue auto-translation for auto chats whose history is already loaded |
| `Edited` | `replace_row`; cancels an in-progress local edit of the same id |
| `Deleted` | with a chat id: remove from that ring only; without: remove from every ring **except** channels/supergroups (`ChatId::own_msg_ids`), whose per-channel ids collide with private-chat ids |
| `Reactions` | replace reaction list |
| `ReadInbox` / `ReadOutbox` | set `unread` from the remote count / raise `read_out` (double ticks) |
| `ChatChanged`, `Blocked`, `Seen` | update flags in contacts or `peer_info` |
| `Typing` | store a 6 s expiring label (with the first name of the sender in groups) |

## Applying worker responses (`handle_response`)

Every `Response` variant has one branch. Notable rules:

- A failed `Hist` load sets a one-line status error instead of showing an empty
  chat, but only when that chat is still open; "network error" and "no
  messages" are kept distinct.
- When the open chat's history arrives and the chat is not `away`, unread is
  zeroed, a manual "mark as unread" flag is cleared via
  `ChatAction::MarkUnread(false)`, `MarkRead` is sent, auto-translations are
  queued and previews for the loaded ring are queued.
- In the GUI, `switch_env` parks the current `App` (flagged `away`) and, when
  the chat that comes back into view had unread messages, sends `MarkRead` and
  zeroes its unread count. The starred-messages list is moved along (taken
  from the parked app's copy); each environment keeps its own chat list, link,
  phase and theme.
- `Net::Updating` on reconnect re-sends `Request::Dialogs`, then the badge goes
  back to online once `Response::Dialogs` succeeds while `net` is still
  `Updating`.
- `HistOlder` marks the chat done when the page is short (start of history) or
  when rows were rejected by `RING_CAP` (`entered < got` from `prepend_rows`).
- `Docs` errors do not insert an empty set (which would look "loaded" forever);
  they only bump the backoff.
- A failed automatic translation disables auto-translate for that chat to avoid
  an error storm.
- `ProfileSaved` re-requests `Profile`; `Dialogs` replaces the list but keeps
  the cursor on the same chat and keeps guest chats (opened from a link) that
  are still being viewed.

Most outcomes surface as a one-line `app.status` string, localised through
`tr`/`trf!` (see [Interface languages](../features/i18n.md)).

## Voice-call state (`App.call` and `handle_call`)

Both backends emit call events as `Response::Call(CallEvent)`
(`src/backend/tg/call.rs`, `src/backend/wa/call.rs`); `handle_response`
dispatches them straight to `handle_call`, which is the sole writer of
`App.call: Option<CallInfo>` (fields defined in `src/model.rs`). Phases are
captured by `CallPhase`: `Incoming` (banner waiting for accept/reject),
`Outgoing` (invitation sent), `Ringing` (the other device is ringing),
`Active` (audio flowing, `connected_at` stamped for the timer) and
`Ended(reason)` (shown briefly, pruned by `App::prune_ended_call` four seconds
after `ended_at`).

The single-live-call invariant lives in `handle_call`:

- `CallEvent::Outgoing` unconditionally installs a fresh `CallInfo`.
- `CallEvent::Incoming` is ignored (downgraded to a status line) when
  `CallInfo::is_live()` is already true, so an incoming offer never
  overwrites a live outgoing/incoming call.
- Later events (`Ringing`, `Active`, `Ended`, `Missed`, `EndedElsewhere`) are
  applied only to the matching id that is still live, so late or duplicated
  events cannot resurrect or hijack a finished call. A missed call arriving
  with no live banner stays a status message only — it must never start
  ringing.
- Side effects ride along: mute state, verification emojis, video-on flags and
  `video_asked` all mutate the stored `CallInfo`. Call control flows back as
  plain requests (`Request::CallStart` / `CallAccept` / `CallReject` /
  `CallHangup` / `CallMute`), which the GUI sends through whichever
  environment owns the call (`in_env`); starting one is itself refused while
  another live call exists.

```mermaid
stateDiagram-v2
    [*] --> Outgoing: CallEvent Outgoing
    [*] --> Incoming: CallEvent Incoming (no live call)
    Outgoing --> Ringing: CallEvent Ringing
    Ringing --> Active: CallEvent Active
    Outgoing --> Active: CallEvent Active
    Incoming --> Active: accepted elsewhere then Active
    Outgoing --> Ended: Missed or Ended or Error
    Ringing --> Ended: Missed or Ended or Error
    Active --> Ended: Ended or Error or EndedElsewhere
    Incoming --> Ended: EndedElsewhere
    Ended --> [*]: prune_ended_call after 4 s
```

Caption: `CallPhase` transitions driven by backend `CallEvent`s in `handle_call`; terminal `Ended` banners are pruned four seconds later.

The GUI builds on this in two ways. `Gui::active_call` looks at the current
environment first and the parked one second, so a call started before an
environment switch keeps ringing (and the ringtone follows, via
`sync_ringtone`). And since the parked environment keeps receiving its
worker's responses, `handle_call` updates it even while it is hidden — the
phase machine does not depend on which environment is on screen. See
[Voice and video calls](../features/voice-and-video-calls.md).

## Frontend integration points

The GUI receives everything wrapped in `NetEvent` from `src/gui/net.rs`. Its
handler matches `NetEvent::Response(Response::Live(u))` separately from the
generic `NetEvent::Response(r)`: the live branch extracts the sender of an
incoming message and a "read elsewhere" chat *before* calling
`handle_live`, because notifications need that detail and the event is about
to be consumed. It then feeds the same `handle_live` / `handle_response` used
by the TUI. `Msg::Tick` drives the periodic duties: expiring typing labels,
`prune_ended_call` for both environments, ringtone alignment and
`flush_read_mark` (the subscription runs faster — 400 ms — while a read mark
is pending or someone is typing). The TUI instead selects on the response
channel in its `tokio::select!` loop, waking additionally every 500 ms while a
read mark is pending.

Esc handling is layered: `Gui::cancel` closes the topmost overlay first
(media viewer, confirm dialog, chat menu, starred panel, "new chat", recorder,
chat search, forwarding picker, settings, info panel) and only then walks
in-chat state (invite prompt, sticker panel, armed delete, editing, replying,
pending attachment) before clearing the selection and status. Row-level media
lookups (`row_media`) resolve a message id against the open chat's history
ring first and fall back to that chat's shared-media tabs, so older photos
not present in the ring still open from the info sheet.

## Tests

- `src/app.rs`: unit tests for `pinned_first` and for `bump_chat` leaving
  pinned chats in place.
- `src/sync.rs` (`list_tests`): a comment-group outsider triggers exactly one
  `Request::Dialogs` for repeated messages and never enters the contact list.
- `src/sync.rs` (`call_tests`): the outgoing lifecycle
  (Outgoing → Ringing → Active → Ended, microphone in use while live) and the
  guarantee that a missed offline call opens no banner while
  `EndedElsewhere` ends a live call with the reason "answered on another
  device".
- `src/model.rs`: `own_msg_ids` distinguishes Bot-API channel/supergroup ids
  (`-100…`) from personal chats — the guard behind the `Deleted` rule above.
