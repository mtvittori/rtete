---
type: frontend
title: Terminal UI (ratatui)
description: How the rondine TUI binary starts, runs its single select loop over terminal events and backend responses, renders with ratatui plus image placements, handles keyboard, mouse and paste input, and always restores the terminal on exit or panic.
tags: [tui, ratatui, crossterm, input, event-loop, terminal]
sources:
  - id: openwiki-source-651d1fb6c9e49916a916ab51
    resource: repo://Cargo.toml
  - id: openwiki-source-9fec9d1af408501c9c455161
    resource: repo://src/app.rs
  - id: openwiki-source-5cbf00031a9c6425a5db3350
    resource: repo://src/events.rs
  - id: openwiki-source-6aa7b8ef076b4ef4f9683a99
    resource: repo://src/gfx.rs
  - id: openwiki-source-f985e52353b94464277d2b2d
    resource: repo://src/gui/main.rs
  - id: openwiki-source-f49ad8bfdc46902545ddf2aa
    resource: repo://src/gui/ui.rs
  - id: openwiki-source-4466ece223872f4ff62d48b9
    resource: repo://src/loader.rs
  - id: openwiki-source-b55a21a31ede1b56cd31a6a6
    resource: repo://src/main.rs
  - id: openwiki-source-8b9177c16218108d4b93861c
    resource: repo://src/send.rs
  - id: openwiki-source-21d982b4ac6f23138bba84b3
    resource: repo://src/styles.rs
  - id: openwiki-source-5b1fad98f7b3082039d72750
    resource: repo://src/sync.rs
  - id: openwiki-source-2ec5229a97d7e4100c05d317
    resource: repo://src/term.rs
  - id: openwiki-source-571998b1877b0f8daf274c97
    resource: repo://src/view.rs
generated: { by: "openwiki/0.7.2", at: "2026-12-19T13:49:24.509Z" }
verified:
  - by: openwiki/0.7.2
    at: 2026-12-19T13:49:24.509Z
---

# Terminal UI (ratatui)

The `rondine` binary (`src/main.rs`) is the original frontend: a ratatui +
crossterm client styled after *jellyfin-tui*. Its modules are private to the
binary:

| Module | Role |
| --- | --- |
| `main.rs` | startup, channels, terminal setup, main loop |
| `events.rs` | keyboard, mouse and bracketed-paste handling |
| `view.rs` | layout and drawing; projects image positions into `Cmd::Place` |
| `term.rs` | terminal restore, `TermGuard`, panic hook |
| `styles.rs` | ANSI palette that follows the terminal theme |
| `gfx.rs`, `kitty.rs`, `sixel.rs` | images, see [Terminal graphics](terminal-graphics.md) |

State and backend responses use the shared library
([App state and sync](../architecture/app-state-and-sync.md)).

## Startup

1. `paths::migrate_old_dirs()`; `i18n::set(i18n::detect())`.
2. `gfx::startup_detect()` — graphics protocol and cell size, **before** the
   TUI owns stdin.
3. `loader::prune_cache()` — cache caps 512 MiB / at least 200 files (the
   file cap grows with the byte cap, ~64 kB per file); evicts
   regenerable PNGs first, originals last. The GUI instead calls
   `prune_cache_to` with the size from its settings.
4. One `Request` and one `Response` unbounded channel.
5. Backend, still in normal terminal mode so prompts can use stdin:
   - default Telegram: load or prompt credentials, `connect_and_sign`
     (phone/code/2FA on stdin, retries on network wobble), `load_dialogs`,
     `own_name`, `tg::worker::start` ([Telegram backend](../backends/telegram.md));
   - `--whatsapp`/`-w`: `backend::wa::start` (QR in the terminal or pair code
     via `RONDINE_WA_PHONE`), or an error if built without the feature
     ([WhatsApp backend](../backends/whatsapp.md)).
6. `App { contacts (pinned first), me, translate: Config::load(), .. }`.
7. Terminal setup: panic hook, raw mode, `TermGuard`, alternate screen, hidden
   cursor, `refresh_cells` again, mouse capture, bracketed paste, and the kitty
   keyboard protocol flag `DISAMBIGUATE_ESCAPE_CODES` (so Cmd/Super+letter
   arrives cleanly).

## Main loop

```
while !app.quit {
    gfx::sync_begin()             sixel: DECSET 2026, synchronized update
    render: terminal.draw(view::draw) → Vec<Cmd::Place>
    gfx::observe_frame(buffer)    sixel: note which cells ratatui rewrote
    if placements changed since last frame → app.refresh_preview_queue
    app.request_older / request_quoted / flush_translations / flush_read_mark
    images: gfx frame_begin → draw_png per Cmd → frame_end → frame_flush
    select! {
        crossterm EventStream  → events::handle_event
        response channel       → sync::handle_response
        sleep 500 ms           (only while a read mark is pending)
    }
}
```

There is a single `tokio::select!` over the terminal event stream and the one
response channel; a closed channel or stream ends the loop. The 500 ms branch
exists so that a `MarkRead` deferred by the 2 s throttle is sent even when no
other event arrives (see [App state and sync](../architecture/app-state-and-sync.md)). Every iteration
redraws, so state changes from either side appear immediately. Each frame is
bracketed by `gfx::sync_begin()` before the draw and `gfx::observe_frame(done.buffer)`
right after it, so sixel can tell which cells ratatui rewrote (no-ops under the
kitty protocol) — details in [Terminal graphics](terminal-graphics.md). The
preview queue is refreshed only when the list of `Cmd::Place` placements
(rect + path) differs from the previous frame. Avatars are not
requested in the TUI loop (only the GUI calls `request_avatars`).

## Input (`events.rs`)

- **Modifiers**: Super (kitty keyboard protocol) or Alt-only (legacy terminals
  degrade Super to Alt) + `c`/`v` copy/paste; AltGr (Ctrl+Alt) is left for
  typing accented characters.
- **Ctrl combos** never change the compose text: `C` copies the selected
  message or quits when nothing is selected, `V` paste, `E` edit own text
  message, `D` arm deletion (Enter confirms), `O` save document, `P` play
  audio, `Y` copy, `R` reply, `T` quick reactions bar (←/→ or 1–8, Enter
  toggles), `G` translate, `F` server-side search in the chat. There is no
  key binding for local voice transcription (`Request::Transcribe` /
  `App::toggle_transcript`); that feature is [GUI-only](gui.md) — see
  [Voice recording and local
  transcription](../features/speech-recording-and-transcription.md).
- **Navigation**: ↑/↓ always; `j`/`k` only where nothing is being typed
  (sticker panel or chat list); `h`/`l` and ←/→ in the sticker grid; `q` quits
  only from the chat list with an empty compose. Moving ↑ past the oldest row
  sets `want_older`, which loads 60 more (up to 500 per chat).
- **Esc is layered**: close search → leave set / close sticker panel → close
  reactions → discard pending photo/file → cancel edit → cancel reply (text
  kept) → disarm deletion → clear selection → finally close the chat.
- **Tab** toggles the sticker panel (requests `Sets` the first time).
- **Enter** in the chat list opens a chat: sets `open`, sends `Request::Hist`
  and resets edit/reply/search state; in the compose box it sends text, a
  pending photo/file or confirms an edit/deletion.
- **Typing** is capped at 4096 characters (1024 as a caption).
- **Mouse**: wheel scrolls contacts when over the left column
  (`view::side_w`), otherwise moves the message selection; left click selects a
  message or opens a link (`links::open_external`, also for URLs wrapped over
  several lines). Shift+drag still lets kitty select text.
- **Bracketed paste** (`Event::Paste`): multi-line text stays one message in
  the compose box; in search, newlines become spaces.

Clipboard and link details: [Downloads, playback, clipboard and links](../features/media-actions-and-clipboard.md).

**Calls**: the TUI does not surface calls. Neither `src/events.rs` nor
`src/view.rs` references call types at all: there is no key binding that
sends `Request::CallStart`/`CallAccept`/…, and nothing draws `app.call`.
The shared core still delivers `Response::Call` into `App` (via
`sync::handle_call`), so `App::call` state is maintained in the TUI too,
but it is invisible: call control and the call UI are
[GUI-only](gui.md).

## View (`view.rs`)

Rounded panels with the title embedded in the top border, a count on the right
edge, an amber border on the focused pane, key hints in the bottom border, a
scroll rail with arrows, a breadcrumb row (`rondine › chat › sticker/ricerca`)
with the transient `app.status` notice right-aligned on it, and a multi-line
compose box (`draw_input_box`) whose title and border colour change with the
mode: amber for edit/reply/pending photo/file, warning red for armed deletion,
and the reaction bar replaces the text while the reactions bar is open.
`view::draw` fills `Vec<Cmd>`; each `Cmd::Place { rect, path }` is an image to
draw after the ratatui frame. Image band heights scale with `RONDINE_SCALE`
(0.5–4). `history_lines` projects rows into wrapped lines with clickable link
spans; `draw_history` then records `mouse_map` (screen row → message id, one
entry per row of a multi-row image band) and `link_map` (row, column span, URL)
in `App` so `events.rs` can resolve clicks.

`styles.rs` uses only `Color::Reset` and the 16 ANSI colours, so the TUI
follows the terminal theme (e.g. Omarchy's foot/kitty colours); the selection
bar is `REVERSED`.

## Terminal lifecycle (`term.rs`)

The release profile uses `panic = "abort"`, which skips `Drop`. So restore is
done twice-safely:

- `TermGuard`'s `Drop` covers normal returns and `?` errors;
- `panic_hook` covers panics;
- both consume the `TUI_UP` atomic flag, so restore runs exactly once.

`restore_terminal` clears images, shows the cursor, pops the keyboard flags,
disables mouse capture and bracketed paste, leaves raw mode and the alternate
screen — each step independent so one failure does not block the rest.

## Related

- [Desktop GUI](gui.md) — the iced frontend over the same core.
