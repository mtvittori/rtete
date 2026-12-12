---
type: frontend
title: Desktop GUI (iced)
description: Architecture of the rondine-gui binary — the dedicated tokio runtime bridging backends to iced, the Telegram/WhatsApp environments with parked state, unified feed and solo instances, single-instance hand-off, in-window login and pairing, voice recording, settings, themes (including Omarchy), fonts/icons and desktop notifications.
tags: [gui, iced, tokio, environments, single-instance, voice-notes, notifications, themes, hyprland]
sources:
  - id: openwiki-source-9fec9d1af408501c9c455161
    resource: repo://src/app.rs
  - id: openwiki-source-f985e52353b94464277d2b2d
    resource: repo://src/gui/main.rs
  - id: openwiki-source-f57a68e955fb9bbaf4aac2fd
    resource: repo://src/gui/net.rs
  - id: openwiki-source-7a5825e480d75567b02eb04e
    resource: repo://src/gui/notify.rs
  - id: openwiki-source-1625d90af853e67e97811584
    resource: repo://src/gui/rec.rs
  - id: openwiki-source-73d3b88eef9cdf3ebbf1dd27
    resource: repo://src/gui/settings.rs
  - id: openwiki-source-b240b1b3f293de51103377cb
    resource: repo://src/gui/style.rs
  - id: openwiki-source-f49ad8bfdc46902545ddf2aa
    resource: repo://src/gui/ui.rs
generated: { by: "openwiki/0.7.2", at: "2026-12-12T01:08:11.487Z" }
verified:
  - by: openwiki/0.7.2
    at: 2026-12-12T01:08:11.487Z
---

# Desktop GUI (iced)

`rondine-gui` (`--features gui`, entry `src/gui/main.rs`) reuses the whole
shared library — backends, workers, media cache, `App` and `sync` — and
replaces the TUI with an [iced](https://iced.rs) interface: chat list on the
left, bubble history, real images for stickers and photos, a chat info panel,
Telegram-like settings pages, and microphone recording of voice notes.

## Module map

| File | Role |
| --- | --- |
| `gui/main.rs` | `Gui` state, `Msg` enum, `update`/`handle`, environment switching, startup, single instance |
| `gui/net.rs` | bridge between tokio backends and iced: runtime, event channel, login and pairing flows |
| `gui/ui.rs` | all views (sidebar, chat, bubbles, composer/recorder, stickers, settings, info panel, dialogs) |
| `gui/settings.rs` | `Settings` persisted in `gui.conf`; solo mode; `tg://` handler via `xdg-mime` |
| `gui/style.rs` | global hot-swappable palette (Rondine, Telegram light, Unigram, WhatsApp, live Omarchy), text scale, widget styles |
| `gui/notify.rs` | desktop notifications through `notify-send` |
| `gui/rec.rs` | voice-note recording through `ffmpeg` (Ogg/Opus + live waveform) |
| `gui/anim.rs` | GIF animation decoding with `ffmpeg`/`ffprobe`, only for visible animations |
| `gui/fonts.rs` | lists installed font families and applies one as iced's global sans-serif via a virtual family ("Rondine UI") |
| `gui/font_view.rs`, `gui/marks.rs` | the font picker view; the vectorial read-receipt ticks (one or two strokes) |
| `gui/icons.rs` | the SVG icon set built once in a `OnceLock` and tinted with the active theme colours |

## Startup

`main()`:

1. `paths::migrate_old_dirs()`; set the UI language from settings.
2. Renderer: unless `ICED_BACKEND` is already set, when the effective GPU
   setting is off (`gpu = false`, or low-power mode on) the process pins
   `ICED_BACKEND=tiny-skia` (software drawing). The appearance page quotes
   ~115 MB with wgpu against ~80 with tiny-skia; the sidebar shows a "poche
   risorse · tiny-skia" marker while the software backend is active.
3. `--telegram`/`-t` or `--whatsapp`/`-w` (whatsapp builds only) select a
   **solo** environment; the first non-flag argument is a link (ignored in a
   WhatsApp-only instance).
4. **Single instance**: try `net::hand_off` to the sockets of instances that
   would share the same sessions (`rondine-gui`, `rondine-telegram`,
   `rondine-whatsapp`; a solo instance also hands off to `rondine-gui`); if
   one answers, pass it the link, focus it and exit.
5. `net::start(app_id, telegram, link, cache_bytes)` (which also prunes the
   asset cache to the configured cap) and, if a WhatsApp session exists,
   `net::start_whatsapp(None)`.
6. Run the iced application with window class / Wayland app id `app_id()`
   (`rondine-gui`, `rondine-telegram` or `rondine-whatsapp`), 1100×760.

### Single instance (Unix only)

`net::listen` binds `$XDG_RUNTIME_DIR/<app_id>.sock` (fallback temp dir),
removing a stale socket first; each line received is a link forwarded as
`NetEvent::Link`. `focus_existing` asks Hyprland (`hyprctl dispatch …`) to focus
the window class. On Windows `hand_off` always returns false: every launch
opens its own window.

## Network bridge (`net.rs`)

iced runs its own executor, so the network lives on a separate multi-threaded
tokio runtime with 2 worker threads stored in the `RT` `OnceLock`. All backend
output for both environments flows into one
`mpsc::UnboundedSender<(Env, NetEvent)>`:

```
Telegram run() ─┐                              ┌─ NetEvent::Status / Login / Ready / Failed
WhatsApp run_wa()┼─▶ (Env, NetEvent) channel ──▶ Subscription::run(net::events) ─▶ Msg::Net(Carrier)
socket listener ─┤                              └─ NetEvent::Response(Response) per backend
notify click ───┘  (net::open_peer)
```

`Carrier` wraps the event in `Arc<Mutex<Option<…>>>` because iced messages must
be `Clone` while `NetEvent` is not; the receiver `take()`s it once.

`NetEvent` variants: `Status(step, text)` (startup steps 0–2), `Ready { link,
contacts, me }` (with the per-backend `Request` sender), `Failed`,
`Response`, `Link`, `OpenPeer`, `Pair(Pairing)`, `Login(Login)`.

**Telegram in the window** (`run`): ask for API ID + hash if no credentials
file exists (validated: numeric id, hash ≥ 16 chars), connect with doubling
retry up to 16 s, and if not authorised drive `tg::sign_in_steps` — questions
are sent as `NetEvent::Login(Phone | Code | Password)` and answers return
through `net::answer`. Then load dialogs, start the Telegram worker, emit
`Ready`, and forward every `Response`. See [Telegram backend](../backends/telegram.md).

**WhatsApp** (`run_wa`): call `wa::start_with` with a `PairSink` that maps QR /
code / paired / status into `NetEvent::Pair`; optional phone number for code
pairing. See [WhatsApp backend](../backends/whatsapp.md).

## Environments: active and parked

A `Gui` shows one environment (`env: Env`, which is `UiStyle::Telegram` or
`UiStyle::WhatsApp`) and keeps the other as `parked: Option<Parked>` — its own
`App`, `Link` and `Phase`. `Phase` is `Connecting(step, text)`, `Failed`,
`Ready`, `Linking` (WhatsApp not linked yet), `Login(..)` or
`Pairing { qr, code }`.

- `switch_env` (env rail, Ctrl+1/Ctrl+2, notification click) swaps `app`,
  `link` and `phase` with the parked slot, moves the shared starred list
  across, stops a pending "typing" on the old service, leaves the chat (which
  also discards an in-progress voice recording), saves the style, applies that
  environment's theme and resets the Omarchy stamp, and closes panels that
  belonged to the other one. A recording that comes back into view, if it has
  unread messages, gets a `mark_read` and its unread count is zeroed.
- `in_env(env, f)` applies a network event to the hidden environment by
  swapping it in temporarily with `background = true` (scroll/focus tasks are
  discarded). This is how a finished voice note from the *other* environment
  still sends correctly.
- **Unified feed** (`Settings::mixed()`: `unified` on, not solo, whatsapp
  feature): both chat lists appear in one list ordered by date with a service
  badge; actions on the other environment's chats are wrapped as
  `Msg::InEnv(env, msg)` — opening a chat (or deleting it) switches into that
  environment first, the rest run behind the scenes. The feed has its own
  style and theme (`theme_mix`).
- **Solo instances** keep their own window, socket and theme; `Settings::save`
  in a solo instance preserves the other instance's style/theme on disk.
- If WhatsApp is unlinked from the devices page, its `App` is reset and the
  phase returns to `Linking`.

## Update loop

`update` wraps `handle(msg)` and starts animations (sticker panel, message
action bar) from state changes. After message handling, `after_change` runs the
same state-driven requests the TUI loop runs: `request_older`,
`request_quoted`, `request_avatars`, `refresh_preview_queue`,
`flush_translations` (see [App state and sync](../architecture/app-state-and-sync.md)).
Responses are applied with the shared `handle_live` / `handle_response`; the
history snaps to the bottom on the first page or when already at the bottom.

Subscriptions: the network stream, keyboard, window focus/unfocus, file drop,
Cmd/Ctrl+V outside text inputs, Cmd/Ctrl+K/F/N shortcuts; per-frame ticks only
while an animation runs; a 50 ms `AnimTick` while any visible GIF plays; and
one periodic `Tick` whose interval is chosen in priority order — 80 ms while
connecting (spinner), 400 ms while anyone is typing (either side) or a
deferred read mark is pending, 100 ms while recording (400 ms in low-power),
2 s with the Omarchy theme active (also skipped in low-power), none otherwise.
An idle window does no periodic work. Every `Tick` cancels a "typing" left for
5 s without keys, expires stale typing markers, calls `App::flush_read_mark`
to send a deferred read mark, and rechecks whether Omarchy's `colors.toml`
changed on disk.

Presence and typing: `Request::Presence(focused && show_online)` is sent to
both environments on focus changes and after `Ready`; typing is sent at most
every 4 s while composing (Telegram expires it after ~6 s) and cancelled after
5 s without keys, on blur, on send or when the compose box empties.

## Voice recording and transcripts

The composer's round button becomes a microphone whenever the compose box is
empty and nothing is pending. `Msg::RecStart` spawns `rec::Recording::start`,
which captures the default PulseAudio/PipeWire input with `ffmpeg` into a
temporary `voice-<stamp>.ogg` (mono Opus 32 kbps, capped at one hour): stdout
is copied to the file by one thread while stderr carries raw PCM whose peaks
feed a live level meter shown as a scrolling waveform. Dropping the `Recording`
kills ffmpeg and deletes the file, so cancelling (trash button or Esc) leaves
nothing behind — even if Rondine itself crashes, the broken pipe stops the
microphone. `finish` refuses files under 400 bytes ("nothing recorded"), then
hands a `Voice { path, seconds, wave, env, chat, reply_to }` back as
`Msg::Recorded`, which sends it as `SendKind::Voice` through the right
environment's request channel. The recorder widget replaces the composer while
recording and shows elapsed time and live levels; incoming voice bubbles draw
their packed waveform and offer a Trascrivi button — `Msg::Transcribe` delegates
to the shared `App::toggle_transcript`, sending `Request::Transcribe` once and
then only toggling show/hide of the cached result.
See [Speech recording and transcription](../features/speech-recording-and-transcription.md).

## Settings (`settings.rs`)

`Settings` is stored in `<config>/rondine/gui.conf` as Italian `key = value`
lines (`tema`, `tema_whatsapp`, `stile`, `preferite`, `scala`, `font`,
`peso_font`, `scala_testo`, `gpu`, `poche_risorse`, `notifiche`,
`notifiche_testo`, `foto_auto`, `miniature_video`, `foto_profilo`,
`misura_foto`, `cache_mb`, `lingua`, `barra_ambienti`, `feed_unico`,
`segno_feed`, `tema_feed`, `mostra_online`, `mostra_scrivo`). Notable fields:
per-style theme (`theme`, `theme_wa`, defaults Omarchy / WhatsApp), favourites
(Bot-API ids for the "Favorites" filter), UI scale (clamped 0.7–1.6), font and
weight (100–900) plus a text-only scale (0.70–1.60), links-in-app, media
auto-download preferences (mapped to `App::media_prefs`), photo size
(220/320/440), cache cap (32/128/512/2048 MB), env rail, unified feed with
service marks (chip/bar/bubbles/theme), show online, show typing and a
low-power mode that forces software rendering, static GIFs, no automatic
downloads and the smallest cache — without touching the underlying
preferences. Media and cache behaviour is described in
[Media cache and conversion](../concepts/media-cache-and-conversion.md).

## Themes, fonts and icons (`style.rs`, `fonts.rs`, `icons.rs`)

The palette is a global `RwLock<Pal>` swapped at runtime through
`apply_theme(settings.active_theme())`. `ThemeChoice` offers five themes:
`Rondine` (dark, modelled on Telegram Desktop, the default for the Telegram
style), `TelegramLight` ("Day"), `Unigram`, `WhatsApp` (green, the default for
the WhatsApp style) and **Omarchy**, a live theme read from
`$XDG_STATE_HOME/omarchy/current/theme/colors.toml` (falling back to
`~/.local/state/omarchy/current`); missing keys such as `selection` are mixed
from what the file provides, and the readable theme name comes from
`theme.name`. `style::omarchy_stamp()` records the file's mtime; every
`Tick`, window regain-focus and environment switch compares it and reapplies
the palette when it changed, so `omarchy theme set` applies live. With the unified feed the whole
feed normally wears its own `theme_mix` theme; turning on the "tema" service
mark makes each service fall back to its own stored theme again. A second global (an `AtomicU32` of `f32` bits) scales every
font size through `style::fs`. Font choice loads the installed-family list in
the background and registers the pick as a virtual cosmic-text family; the
tick-mark receipt glyphs live in `marks.rs` and every UI glyph is an SVG from
`icons.rs`.

## Notifications (`notify.rs`)

New incoming messages trigger `notify-send` unless notifications are off, the
chat is muted, it is the WhatsApp status chat, or it is the open chat in the
focused window. One notification per chat is kept (`-r <id>` replaces it), the
contact avatar is the icon, the app name tells the environment, and the body is
the message text or "nuovo messaggio" if text previews are disabled. A thread
per notification waits for the "Apri" action and then opens that chat
(switching environment if needed) and focuses the window. Opening the chat or
reading it elsewhere closes the notification through `gdbus`
`CloseNotification`.

## Related

- [Terminal UI](tui.md) — the other frontend over the same core.
- [Speech recording and transcription](../features/speech-recording-and-transcription.md).
- [Architecture overview](../architecture/overview.md).
