---
type: feature
title: Downloads, playback, clipboard and links
description: How Rondine saves messages and media to Downloads, plays audio/video through an external player, copies and pastes text, images and files from the clipboard, turns Telegram URLs into in-app link resolution, and keeps starred messages locally.
tags: [downloads, player, mpv, clipboard, wl-clipboard, arboard, links, starred, transcription]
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
  - id: openwiki-source-f8b6ed185c6e26f9b0242389
    resource: repo://src/backend/wa/mod.rs
  - id: openwiki-source-0a069b3906143584680c8e59
    resource: repo://src/backend/wa/worker.rs
  - id: openwiki-source-0cf72d8af742ec949f01473b
    resource: repo://src/clipboard.rs
  - id: openwiki-source-5cbf00031a9c6425a5db3350
    resource: repo://src/events.rs
  - id: openwiki-source-f985e52353b94464277d2b2d
    resource: repo://src/gui/main.rs
  - id: openwiki-source-2d54f64140ade8c180921259
    resource: repo://src/links.rs
  - id: openwiki-source-514af1f9d4353b80cbbf634c
    resource: repo://src/paths.rs
  - id: openwiki-source-38251fdb0c9989d14c9dda87
    resource: repo://src/starred.rs
  - id: openwiki-source-5b1fad98f7b3082039d72750
    resource: repo://src/sync.rs
  - id: openwiki-source-89402e3f86a3a076c01e7039
    resource: repo://src/worker.rs
generated: { by: "openwiki/0.7.2", at: "2026-12-19T13:49:24.509Z" }
verified:
  - by: openwiki/0.7.2
    at: 2026-12-19T13:49:24.509Z
---

# Downloads, playback, clipboard and links

Saving, playback and transcription are written once in `src/worker.rs` and shared by both
backends; the clipboard, link recognition and local starring live in `src/clipboard.rs`,
`src/links.rs` and `src/starred.rs`. Both dispatchers (`src/backend/tg/worker.rs`,
`src/backend/wa/worker.rs`) run one task per network job on a single unbounded `Request`
channel and contribute only a "download this media to this path" closure.

```mermaid
sequenceDiagram
    participant UI as TUI or GUI loop
    participant RP as Request channel
    participant WK as Backend dispatcher
    participant BE as Backend download closure
    participant FS as Local filesystem
    UI->>RP: Request::Save or Request::Play
    RP->>WK: recv one request
    WK->>WK: spawn worker::save_job or Player::play
    WK->>BE: closure with target path
    BE->>FS: write temp file (.part or play-gen-name)
    WK->>FS: rename into Downloads or delete after playback
    WK-->>UI: Response::Saved or Response::Played
```

Both request flows go through the same shape: the dispatcher spawns a job that calls a
shared function in `src/worker.rs` with the backend's download closure, and the result comes
back as one `Response` variant ([Request/response protocol](../architecture/request-response-protocol.md)).

## Saving media (`worker::save_job`)

Triggered by `Request::Save { media, name }` (TUI `Ctrl-O`, GUI save action):

1. `paths::sanitize_file_name(name)` strips control characters, maps `/` and `\` to `_`,
   replaces `..` and trailing dots, and returns an error if nothing usable remains.
2. The backend closure downloads into `<downloads>/.rondine-<ms>.part`:
   `tg::download_media_to` creates the parent directory and streams with
   `client.download_media`; `wa::download_to` buffers bytes then writes them.
   `paths::downloads_dir()` honours `XDG_DOWNLOAD_DIR` (with `$HOME` expansion), else
   `~/Downloads`.
3. On success, `std::fs::rename` moves the complete file onto
   `paths::unique_save_path(dir, sane_name)`, which never overwrites: it tries
   `name (1).ext`, `(2)`, … and falls back to a timestamp suffix past 999 collisions.
4. Whatever the outcome, the `.part` is removed afterwards so no partial file lingers under
   its temporary name.

The result is `Response::Saved(Ok(path))`, rendered as "salvato in …". See
[On-disk storage and paths](../concepts/storage-and-paths.md).

## Playback (`worker::Player`, `play_job`)

There is no audio library in the binary: playback spawns an external player in its own process.

- The player is `RONDINE_PLAYER` (or the legacy `RTETE_PLAYER`, see `lib::env_var`) if set,
  otherwise the first of `mpv`, `ffplay` found on `PATH` via `worker::which`, which joins each
  `PATH` entry with the correct executable suffix for the OS.
- Arguments depend on the detected player (`file_stem() == "mpv"`): mpv gets
  `--no-video --no-terminal --really-quiet` for audio and `--no-terminal --really-quiet
  --title=Rondine` for video; anything else is treated as ffplay with `-nodisp -autoexit
  -loglevel quiet` for audio and `-autoexit -loglevel quiet` for video.
- The file is first downloaded to `<data>/rondine/tmp/play-<gen>-<name>`; stdout/stderr are
  null and `kill_on_drop(true)` means dropping the child closes the player too.
- **One track at a time**: each `Player::play` takes the previous `watch::Sender`, replaces it
  with a fresh channel carrying a new generation from the global `NEXT_PLAY` counter, and the
  old job reacts in three ways — before downloading, between download and spawn, and on
  natural exit it re-reads the watch value; when superseded it kills its child, deletes its
  temp file and does *not* send the late "finished" status that would overwrite the newer
  player's state. A code comment records that this replaced killing by PID, which could hit an
  unrelated reused PID.
- The TUI sends `video: false` always (`events::ctrl_play` picks the last `RowKind::Audio`);
  the GUI also offers video rows with `video: true`.

## Voice transcription (`worker::transcribe_job`)

Voice messages take the same backend-closure shape: `Request::Transcribe` dispatches to
`worker::transcribe_job`, whose spawned task first acquires a **one-permit
`tokio::sync::Semaphore`** ("una alla volta" — transcription already uses several cores, so jobs
queue instead of fighting for them), then checks that the `rondine-asr` program and its models
exist (`asr::find`, before any network work), downloads the voice to
`<data>/rondine/tmp/asr-<chat>-<id>.ogg`, runs the engine off the async runtime with
`tokio::task::spawn_blocking(move || asr.run(&audio))`, deletes the temp file and reports the
result as `Response::Transcribed { peer, id, res }`. Engine internals, recording and
per-message state live on the dedicated page:
[Speech recording and transcription](speech-recording-and-transcription.md).

## Clipboard (`clipboard.rs`)

| Platform | Copy | Paste probe |
| --- | --- | --- |
| Linux | `wl-copy` with text on **stdin** (an argument starting with `-` would be parsed as an option); stdin is closed so wl-copy keeps serving pastes until replaced | `wl-paste --list-types`; then `text/uri-list` (files), then `image/png`/`image/jpeg`, then plain text |
| other OS | `arboard` | image (RGBA converted to PNG), then text; files copied in a file manager are not readable |

`arboard` is a dependency only for `cfg(not(target_os = "linux"))` (see
[Build, features and platforms](../operations/build-and-platforms.md)).

Paste never blocks the UI loop: `ctrl_paste` bails out unless the search panel is open or a chat
is open while not editing, then runs `probe_clipboard` on a plain `std::thread` and delivers the
result as `Response::Clipboard(ClipboardHit)`. `handle_clipboard` re-reads UI state at delivery
time rather than using the state captured at key press:

- **Image** → `clipboard_png_file` writes it inside the 0700 tmp dir as `appunti-<ms>.{png,jpg}`
  opened through `paths::private_file()` (0600 from creation, never created under umask and
  fixed later); the app disarms any armed deletion and stores it as `pending_photo`. Enter then
  sends it as `SendKind::Photo` with the compose text as caption, and the successful upload in
  the backend removes the temp file. Any other paste or attach replaces the pending photo and
  deletes its file (`App::discard_pending_photo`).
- **Files** (uri-list: comments skipped, only local `file://` URIs, host part skipped, `%XX`
  decoded by `percent_decode`) → `attach_file` rejects non-files, drops a pending photo, and
  sets `pending_file` (kept on disk after sending); only the first of several copied files is
  used, and the status says so.
- **Text** → into the search box (newlines become spaces, capped at 200 chars) or the compose
  box (newlines kept, tabs and CR dropped, control characters stripped, capped to
  `compose_cap()` minus what is already typed: 4096 for text, 1024 when a photo or file is
  pending). With no chat open the paste is reported as an error instead.

`ctrl_copy` copies the selected message's copyable text — body text, caption (preferring the
caption over the attachment name for docs and audio), sticker emoji or service note — or, with
no cursor, the last row of the loaded history that has text. It refuses while a search or
sticker panel is open, and runs `copy_to_clipboard` on its own thread.

## Telegram links (`links.rs`)

`parse_link` recognises Telegram URLs and returns `None` for everything else, which goes to the
browser via `open_external` (`xdg-open`, `open` on macOS, `rundll32 url.dll,FileProtocolHandler`
on Windows, deliberately not `cmd /c start` because the shell splits URLs on `&`):

| Input | `TgLink` |
| --- | --- |
| `t.me/<name>[/<post>]`, `t.me/s/<name>`, `telegram.me/…`, `tg://resolve?domain=…&post=…` | `Public { name, post }` |
| `t.me/+<hash>`, `t.me/joinchat/<hash>`, `tg://join?invite=…` | `Invite(hash)` |
| `t.me/c/<id>/<post>`, `tg://privatepost?channel=…&post=…` | `Private { channel, post }` |
| service paths (`addstickers`, `share`, `proxy`, `socks`, `login`, …) | `None` |

`channel_chat(id)` converts a private-link channel id into the Bot-API `ChatId`
(`-(10^12 + id)`) used everywhere in the backend, accepting only Telegram's channel/supergroup
and mono-forum ranges; ids outside them yield `None`. That lets a private link to a chat the user
already has open locally without touching the server — the GUI resolves `TgLink::Private` against
its own contact list and only reports "link a una chat privata che non è fra le tue" otherwise.

Resolution itself is Telegram-only (`Request::Link` / `Request::Join`), both dispatched as tasks
that answer with `Response::Link`:

- `resolve_link` for `Public` resolves the username, fails with "@name non esiste" or "@name non è
  raggiungibile" when there is no peer or no reachable reference, and otherwise builds a ready
  `DialogInfo` (flags, name, `peer_id`, `peer_ref`, optional photo) plus the post →
  `LinkHit::Chat`.
- For `Invite` it invokes `messages.checkChatInvite`: `Already`/`Peek` map to `LinkHit::Already`
  (error "chat dell'invito non valida" if the chat cannot be mapped to an id), while a real
  preview gives `LinkHit::Invite { hash, title, members }` so the UI can ask for confirmation.
- `join_invite` invokes `messages.ImportChatInvite`; a non-`Ok` join result is rejected with
  "questo invito si apre solo nell'app ufficiale", and the returned updates supply the chat id
  for `LinkHit::Joined` (`Option`, since the update may not name it).
- Any `Private` link reaching the backend errors with "chat privata: non è fra le tue".

The WhatsApp backend answers both requests with an unsupported error. In the TUI, link hits are
applied in `sync.rs` (inserting an unknown dialog after the pinned block, storing
`app.link_open` and asking for `Request::Dialogs` after joining); the GUI defers opening the chat
until the peer appears in the contact list. Links arriving as a command-line argument or from
another instance travel the single-instance socket as `NetEvent::Link` (see
[Desktop GUI](../frontends/gui.md)), and *Settings → Links* reads the current `tg://` handler and
can register `rondine-gui.desktop` through `xdg-mime query/default x-scheme-handler/tg`.

## Starred messages (`starred.rs`)

Telegram has no message stars, so starring is local. `App::toggle_star` keeps a `Vec<Star>` —
Bot-API chat id, chat name resolved from contacts, message id, Unix date, author (own handle for
outgoing messages) and either the message text or its row summary — and persists the whole list
to `<data>/rondine/starred.json` on every change through `paths::ensure_private_dir`, so the list
is readable offline and malformed JSON simply yields an empty list. After toggling locally, the
GUI additionally sends `Request::Star { peer_ref, id, on }`: the WhatsApp backend mirrors it to
the phone (errors surfacing as `Response::LiveErr`), while the Telegram dispatcher ignores the
request entirely.

## Tests

- `links.rs`: `parse_link` formats (public/invite/private, service paths rejected, foreign hosts
  ignored) and `channel_chat` Bot-API mapping including the out-of-range case.
- `clipboard.rs`: `uri_list_paths` percent decoding, host skipping and non-file URIs filtered out.
- `paths.rs`: `sanitize_file_name` bins paths, dots and empty names.
- `tg/mod.rs`: `chat_id_andata_e_ritorno` asserts channel ids round-trip and match
  `links::channel_chat`, tying the two representations together.
