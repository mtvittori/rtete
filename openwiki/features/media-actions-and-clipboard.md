---
type: feature
title: Downloads, playback, clipboard and links
description: Backend-neutral user actions in Rondine — saving media to Downloads, audio/video playback through an external player, clipboard copy and paste of text, images and files, Telegram link recognition and resolution, and locally stored starred messages.
tags: [downloads, player, mpv, clipboard, wl-clipboard, arboard, links, starred, transcription, reactions]
sources:
  - id: openwiki-source-651d1fb6c9e49916a916ab51
    resource: repo://Cargo.toml
  - id: openwiki-source-9fec9d1af408501c9c455161
    resource: repo://src/app.rs
  - id: openwiki-source-f92cc81c6861b9d1940a67cc
    resource: repo://src/asr.rs
  - id: openwiki-source-1317db6898e1cf0daa186e3d
    resource: repo://src/backend/tg/mod.rs
  - id: openwiki-source-52b2e9fac92c4d8e41db7b04
    resource: repo://src/backend/tg/worker.rs
  - id: openwiki-source-0a069b3906143584680c8e59
    resource: repo://src/backend/wa/worker.rs
  - id: openwiki-source-0cf72d8af742ec949f01473b
    resource: repo://src/clipboard.rs
  - id: openwiki-source-5cbf00031a9c6425a5db3350
    resource: repo://src/events.rs
  - id: openwiki-source-f985e52353b94464277d2b2d
    resource: repo://src/gui/main.rs
  - id: openwiki-source-f57a68e955fb9bbaf4aac2fd
    resource: repo://src/gui/net.rs
  - id: openwiki-source-1e36210a5b2a6b320c184aec
    resource: repo://src/gui/popover.rs
  - id: openwiki-source-f49ad8bfdc46902545ddf2aa
    resource: repo://src/gui/ui.rs
  - id: openwiki-source-2d54f64140ade8c180921259
    resource: repo://src/links.rs
  - id: openwiki-source-38251fdb0c9989d14c9dda87
    resource: repo://src/starred.rs
  - id: openwiki-source-5b1fad98f7b3082039d72750
    resource: repo://src/sync.rs
  - id: openwiki-source-89402e3f86a3a076c01e7039
    resource: repo://src/worker.rs
generated: { by: "openwiki/0.7.2", at: "2026-12-26T14:39:32.325Z" }
verified:
  - by: openwiki/0.7.2
    at: 2026-12-26T14:39:32.325Z
---

# Downloads, playback, clipboard and links

These features are implemented once in the shared library and used by both
backends and both frontends. Backends only supply a "download to this path"
closure; everything else lives in `src/worker.rs`, `src/clipboard.rs`,
`src/links.rs` and `src/starred.rs`. The GUI adds two interaction layers on
top of the same primitives: a hover popover for reactions
(`src/gui/popover.rs`) and a two-click flow for armed deletes.

## Saving media (`worker::save_job`)

Triggered by `Request::Save { media, name }` (TUI `Ctrl-O`, GUI "save"):
the backend dispatcher wraps its own download helper as the closure —
`save_job(name, |tmp| tg::download_media_to(&cl, &media, tmp))` on Telegram,
`wa::download_to` on WhatsApp — so the shared job never touches backend types:

1. `paths::sanitize_file_name(name)`; an unusable name is an error.
2. Download into `<downloads>/.rondine-<ms>.part` via the backend closure
   (`tg::download_media_to` creates the destination directory first, then
   hands the path to `client.download_media`).
3. On success, rename to `paths::unique_save_path(dir, name)` — never
   overwrites, appends ` (1)`, ` (2)` …
4. Always remove the `.part` (a download that never completed should not
   litter the folder even under its final name's directory).

The result is `Response::Saved(Ok(path))`, shown as "salvato in …". See
[On-disk storage and paths](../concepts/storage-and-paths.md).

## Playback (`worker::Player`, `play_job`)

There is no audio library in the binary: playback spawns an external player in
its own process (README: "0 extra RAM").

- The player is `RONDINE_PLAYER` (or legacy `RTETE_PLAYER`) if set, otherwise
  the first of `mpv`, `ffplay` found on `PATH` (`worker::which`, which handles
  `.exe` and path separators per OS). The env lookup is `lib::env_var`, which
  reads `RONDINE_<key>` first and falls back to the old `RTETE_<key>` name.
- Arguments: mpv `--no-video --no-terminal --really-quiet` for audio,
  `--no-terminal --really-quiet --title=Rondine` for video; ffplay
  `-nodisp -autoexit -loglevel quiet` for audio, `-autoexit -loglevel quiet`
  for video. The mpv-specific flags are chosen by the binary's *file stem*
  being `mpv`, not by the `video` flag alone.
- The file is first downloaded to `<data>/rondine/tmp/play-<gen>-<name>` and
  deleted when playback ends or is replaced. The generation in the temp name
  keeps two close Ctrl-P presses from clobbering each other's file.
- **One track at a time**: each `Player::play` increments a global generation
  counter (`worker::NEXT_PLAY`) and signals the previous job through a
  `tokio::sync::watch` channel; `play_job` races `child.wait()` against
  `stop_rx.changed()` in a `tokio::select!` — the old job kills its child
  (`kill_on_drop` as a safety net), deletes its temp file and does *not* send
  a late "finished" status. The natural exit counts only while the generation
  is still current. A code comment notes this replaced killing by PID, which
  could hit an unrelated reused PID.

## Voice transcription (`worker::transcribe_job`)

Voice messages take the same backend-closure shape: `Request::Transcribe`
dispatches to `worker::transcribe_job`, whose spawned task first acquires a
**one-permit `tokio::sync::Semaphore`** ("una alla volta" — transcription is
CPU-heavy, so jobs queue instead of fighting for cores), then checks that the
`rondine-asr` program and models exist (`asr::find`, before any network work),
downloads the voice to `<data>/rondine/tmp/asr-<chat>-<id>.ogg`, runs the
engine off the async runtime with `tokio::task::spawn_blocking(move || asr.run(&audio))`,
deletes the temp file and reports the result as
`Response::Transcribed { peer, id, res }`. Engine internals, recording and
per-message state live on the dedicated page:
[Speech recording and transcription](speech-recording-and-transcription.md).

## Clipboard (`clipboard.rs`)

`clipboard.rs` is backend-agnostic: both frontends call the same
`ctrl_copy` / `ctrl_paste` / `handle_clipboard` entry points, which is what
makes copy and paste identical across the TUI and the GUI.

| Platform | Copy | Paste probe |
| --- | --- | --- |
| Linux | `wl-copy` with text on **stdin** (an argument starting with `-` would be parsed as an option) | `wl-paste --list-types`; then `text/uri-list` (files), then `image/png`/`image/jpeg`, then text |
| other OS | `arboard` | image (converted RGBA → PNG), then text; files copied in a file manager are not read |

`arboard` is a dependency only for `cfg(not(target_os = "linux"))`
(see [Build, features and platforms](../operations/build-and-platforms.md)).

Paste never blocks the UI loop: `ctrl_paste` runs `probe_clipboard` on a
separate thread and returns the result as `Response::Clipboard(ClipboardHit)`;
`handle_clipboard` re-reads UI state at delivery time (the chat may have
changed while the probe ran). `handle_clipboard` is the shared dispatcher
used by the TUI (`src/sync.rs`) and the GUI alike:

- **Image** → written to `<data>/rondine/tmp/appunti-<ms>.{png,jpg}` with 0600
  permissions inside the 0700 data dir (created via `paths::private_file()`,
  never a 644 default), set as `pending_photo`; Enter sends it as a photo with
  the compose text as caption, and the temp file is deleted after upload
  (`send_job` removes the photo path on success).
- **Files** (uri-list, `file://` with percent-decoding, host part skipped) →
  the first file becomes `pending_file` (kept on disk after sending); if more
  than one file was copied the status says so. `attach_file` rejects
  non-files and replaces any pending photo.
- **Text** → into the search box (newlines become spaces, max 200 chars) or the
  compose box (newlines kept, capped to the remaining compose limit — 4096 for
  text, 1024 when a photo or file is pending — control characters dropped).

The GUI additionally handles iced's own paste event: when `Msg::Pasted`
delivers text iced has already inserted it, so the async probe result for the
same paste is dropped (via a `paste_undo` snapshot); only non-text hits (image,
files) are acted on from `Response::Clipboard`.

`ctrl_copy` copies the selected message's text (or caption, sticker emoji,
note, via `clipboard::copy_text`) — or the last message with text if nothing is
selected — on a spawned thread, so `wl-copy`/`arboard` never block the event
loop. The GUI's per-row "Copy" action reuses the same `copy_text` extractor.

## Reactions and per-message actions

Both frontends share one reaction model and one optimistic-update rule, then
differ only in how the target is picked.

- **Model**: `Request::React { peer_ref, msg_id, emoticon }` with
  `emoticon: None` meaning "remove my reaction" — the Telegram backend maps it
  to `send_reaction`, which calls `InputReactions::emoticon(e)` or
  `InputReactions::remove()`. The server confirms via `Live::Reactions`, and
  `App::apply_reactions` replaces the row's items.
- **Optimistic toggle**: `App::optimistic_react` applies the toggle
  immediately at the message cursor before the server answers. Telegram
  without Premium allows a single reaction per message, so the local rule is:
  if my vote is already on this emoji, remove it; if it is on another emoji,
  move it (the old item is retracted, dropped when its count hits zero); the
  vote is never on two items at once.
- **TUI**: a quick-reaction bar (`react_open`, digits 1–8 pick from
  `model::QUICK_REACTIONS`, ←/→ move) toggles the cursor message on Enter.
- **GUI**: hovering a message row reveals a reaction button in a reserved slot
  (`react_button` in `src/gui/ui.rs`); the button renders the first quick
  reaction as its face, and `Msg::StripOpen` (enter or press) opens the strip.
  The strip itself is drawn by the **generic overlay widget**
  `src/gui/popover.rs::popover`: the base widget lays out and draws normally,
  and when a popup is present iced renders it through an `overlay::Element`
  anchored to the base's bounds — centred vertically on the anchor, flush to
  one side (leftward for outgoing messages) and clamped inside the viewport,
  so it covers the button the pointer was on. `Msg::React` sets the row's id
  as the cursor temporarily so `optimistic_react` (which works on the cursor)
  applies to the right message, then restores the cursor and closes the strip.
- **Delete** is deliberately two-step on both frontends: the first Ctrl-D (or
  "delete") arms it (`App::del_arm`, target forced to an *outgoing* message in
  the TUI; any explicit id in the GUI), and a second Enter/confirm actually
  sends `Request::Del`. Any unrelated action disarms it
  (`App::disarm_delete`). The Telegram backend revokes via
  `delete_messages`; the WhatsApp backend likewise.
- **Edit** reuses the send channel: `SendKind::EditText { id, text }` is
  answered with `SendDone::Edit`, and `App::replace_row` swaps the row in
  place keeping its date, reply and forwarding context (the local replacement
  row carries `date == 0` precisely so `push_each` can preserve it).

## Telegram links (`links.rs`)

`parse_link` recognises Telegram URLs and returns `None` for everything else
(which goes to the browser via `open_external`: `xdg-open`, `open` on macOS,
`rundll32 url.dll,FileProtocolHandler` on Windows to avoid `cmd` splitting URLs
on `&`; the process is spawned and never waited on):

| Input | `TgLink` |
| --- | --- |
| `t.me/<name>[/<post>]`, `t.me/s/<name>`, `tg://resolve?domain=…&post=…` | `Public { name, post }` |
| `t.me/+<hash>`, `t.me/joinchat/<hash>`, `tg://join?invite=…` | `Invite(hash)` |
| `t.me/c/<id>/<post>`, `tg://privatepost?channel=…&post=…` | `Private { channel, post }` |
| service paths (`addstickers`, `share`, `proxy`, `login`, …) | `None` |

`channel_chat(id)` converts a private-link channel id into the Bot-API
`ChatId` (`-(10^12 + id)`) used by the Telegram backend, so a private link to a
chat the user already has can open it locally. It returns `None` for ids
outside Telegram's channel and supergroup ranges.

```mermaid
flowchart TD
    U["URL (click, argv, hand-off)"] --> P{"links::parse_link"}
    P -->|None| B["open_external browser"]
    P -->|"Private channel"| C{"channel_chat id in contacts"}
    C -->|yes| L["link_open then open chat with post"]
    C -->|no| E["status error not among your chats"]
    P -->|"Public or Invite"| R["Request::Link to backend"]
    R --> V{"resolve_link result"}
    V -->|"LinkHit Chat"| D["insert dialog after pinned block, link_open"]
    V -->|"LinkHit Already"| A["Request::Dialogs if unknown, link_open"]
    V -->|"LinkHit Invite"| I["store app invite title and members"]
    I -->|"Join confirm"| J["Request::Join"]
    J --> K{"join_invite result"}
    K -->|"LinkHit Joined"| F["Request::Dialogs and open chat"]
```

Resolution is Telegram-only (`Request::Link`/`Join`). `resolve_link`
(`src/backend/tg/mod.rs`) handles the three cases:

- **Username** → `resolve_username`; a nonexistent or unreachable name is an
  error ("non esiste" / "non è raggiungibile"), success returns a ready
  `LinkHit::Chat` with a full `DialogInfo` (flags, photo id, name).
- **Invite hash** → `messages.checkChatInvite`. `Already` (you are a member)
  and `Peek` (public preview) both become `LinkHit::Already(chat id)`;
  `Invite` becomes `LinkHit::Invite { hash, title, members }`, which the UI
  stores for a confirmation dialog (title + participant count) before
  `Request::Join`.
- **Private link** → always fails with "chat privata: non è fra le tue";
  private links are only handled client-side via `channel_chat` when the chat
  is already in the contact list.

`join_invite` imports the invite with `messages.ImportChatInvite`; a result
that is not `ChatInviteJoinResult::Ok` is rejected ("si apre solo nell'app
ufficiale"), and the returned chat id (if the update names one) becomes
`LinkHit::Joined`. The shared handler in `src/sync.rs` turns `LinkHit::Chat`
into a new dialog inserted right after the pinned block (groups are marked as
guests) and defers the actual chat opening to the next update via
`app.link_open`, so the dialog list is consistent before navigation.

The WhatsApp backend answers `Request::Link`/`Join` with an "unsupported"
error.

In the GUI, links arriving as a command-line argument or handed off from
another instance over a Unix socket (`src/gui/net.rs`: each non-empty line is
a `NetEvent::Link`, always tagged with the Telegram environment) go through
`external_link`; unrecognized URLs are reported, not opened. *Settings →
Links* controls whether `t.me`/`tg://` links are handled in-app at all
(`links_in_app`, default on) and can register `rondine-gui.desktop` as the
`tg://` handler via `xdg-mime` (`settings::set_tg_handler`). See
[Desktop GUI](../frontends/gui.md).

## Starred messages (`starred.rs`)

Telegram has no message stars, so starring is local: `App::toggle_star` keeps a
`Vec<Star>` (chat id, chat name, message id, date, author, a **copy of the
text** or the row summary) and saves it to `<data>/rondine/starred.json` on
every change (inside a 0700 data dir), so the list is readable offline; a
corrupt or missing file simply loads as empty. On WhatsApp the GUI
additionally syncs the star with the phone (`Request::Star`); the Telegram
dispatcher ignores that request. Because the store is global and local, the
GUI's starred view can also open a starred message that belongs to the *other*
environment by switching to it first.

## Tests

- `links.rs`: `parse_link` formats and `channel_chat` Bot-API mapping.
- `clipboard.rs`: `uri_list_paths` / percent decoding.
- `tg/mod.rs`: `chat_id_andata_e_ritorno` checks that channel ids match
  `links::channel_chat`.
- `gui/popover.rs`: `place` keeps the popup inside the viewport while still
  covering the anchor button, for both leftward/rightward placement and at
  both viewport edges.
