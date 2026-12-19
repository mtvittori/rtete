---
type: frontend
title: Desktop GUI (iced)
description: Architecture of the rondine-gui binary — the dedicated tokio runtime bridging backends to iced, the Telegram/WhatsApp environments with parked state, unified feed and solo instances, single-instance hand-off, in-window login and pairing, voice notes, calls (banner, mute/video controls, video frames), settings, themes (including Omarchy), fonts/icons and desktop notifications.
tags: [gui, iced, tokio, environments, single-instance, voice-notes, calls, notifications, themes, hyprland]
sources:
  - id: openwiki-source-9fec9d1af408501c9c455161
    resource: repo://src/app.rs
  - id: openwiki-source-0a069b3906143584680c8e59
    resource: repo://src/backend/wa/worker.rs
  - id: openwiki-source-fe93d2e8d591018f89504bae
    resource: repo://src/call_video.rs
  - id: openwiki-source-ed47fb2a36da5acfe9fa6fef
    resource: repo://src/gui/icons.rs
  - id: openwiki-source-a6479d667265868a98338b21
    resource: repo://src/gui/icons/LEGGIMI
  - id: openwiki-source-6b228622f1f9b7bfe3586413
    resource: repo://src/gui/imgcache.rs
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
  - id: openwiki-source-cc76cc07825d7eb399a2b402
    resource: repo://src/model.rs
generated: { by: "openwiki/0.7.2", at: "2026-12-19T13:49:24.509Z" }
verified:
  - by: openwiki/0.7.2
    at: 2026-12-19T13:49:24.509Z
---

# Desktop GUI (iced)

`rondine-gui` (`--features gui`, entry `src/gui/main.rs`) reuses the whole
shared library — backends, workers, media cache, `App` and `sync` — and
replaces the TUI with an [iced](https://iced.rs) interface: chat list on the
left, bubble history, real images for stickers and photos, a chat info panel,
Telegram-like settings pages, microphone recording of voice notes, and 1:1
voice calls (with video on WhatsApp) through a call banner and video frames.

## Module map

| File | Role |
| --- | --- |
| `gui/main.rs` | `Gui` state, `Msg` enum, `update`/`handle`, environment switching, call message handlers, startup, single instance |
| `gui/net.rs` | bridge between tokio backends and iced: runtime, event channel, login and pairing flows, `shutdown_calls` on exit |
| `gui/ui.rs` | all views (sidebar, chat, bubbles, composer/recorder, call banner and video frames, stickers, settings, info panel, dialogs) |
| `gui/settings.rs` | `Settings` persisted in `gui.conf`; solo mode; `tg://` handler via `xdg-mime` |
| `gui/style.rs` | global hot-swappable palette (Rondine, Telegram light, Unigram, WhatsApp, live Omarchy), text scale, widget styles |
| `gui/notify.rs` | desktop notifications through `notify-send`, including the critical incoming-call notification |
| `gui/rec.rs` | voice-note recording through `ffmpeg` (Ogg/Opus + live waveform) |
| `gui/imgcache.rs` | in-memory cache of decoded images (RGBA) so scrolling never decodes on the UI thread; budget follows low-power mode |
| `gui/anim.rs` | GIF animation decoding with `ffmpeg`/`ffprobe`, only for visible animations |
| `gui/fonts.rs` | lists installed font families and applies one as iced's global sans-serif via a virtual family ("Rondine UI") |
| `gui/font_view.rs`, `gui/marks.rs` | the font picker view; the vectorial read-receipt ticks (one or two strokes) |
| `gui/icons.rs` | the SVG icon set (57 icons incl. `Phone`/`PhoneOff`/`MicOff`) built once in a `OnceLock` and tinted with the active theme colours |
| `gui/icons/*.svg` | brand logos only (Telegram, WhatsApp colour logos + monochrome `.path` variants, Rondine mark); every UI glyph is inline SVG in `icons.rs` |

## Startup

`main()`:

1. `paths::migrate_old_dirs()`; set the UI language from settings.
2. Renderer: unless `ICED_BACKEND` is already set, when the effective GPU
   setting is off (`gpu = false`, or low-power mode on — `use_gpu()` is
   `gpu && !low_power`) the process pins `ICED_BACKEND=tiny-skia` (software
   drawing). The appearance page quotes ~115 MB with wgpu against ~80 with
   tiny-skia; the sidebar shows a "poche risorse · tiny-skia" marker while the
   software backend is active.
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
   (`rondine-gui`, `rondine-telegram` or `rondine-whatsapp`), 1100×760; after
   `run()` returns, `net::shutdown_calls()` gives the backend a moment (≤600 ms)
   to hang up any active call so the microphone switches off.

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
  also discards an in-progress voice recording via `leave_chat`), saves the
  style, applies that environment's theme and resets the Omarchy stamp, and
  resets the panels that belonged to the other one. The chat that comes back
  into view, if it has unread messages, gets a `mark_read` and its unread count
  is zeroed. It also keeps a `prev_chat` back-pointer (possibly to the other
  environment) for the Alt+← header button.
- `in_env(env, f)` applies a network event to the hidden environment by
  swapping it in temporarily with `background = true` (scroll/focus tasks are
  discarded). This is how a finished voice note from the *other* environment
  still sends correctly, and how every call control reaches its environment.
- **Unified feed** (`Settings::mixed()`: `unified` on, not solo, whatsapp
  feature): both chat lists appear in one list ordered by date with a service
  badge; actions on the other environment's chats are wrapped as
  `Msg::InEnv(env, msg)` — opening a chat or deleting it from the list first
  switches into that environment and then applies the message, all other
  messages run behind the scenes via `in_env`. The feed has its own style and
  theme (`theme_mix`).
- **Solo instances** keep their own window, socket and theme; `Settings::save`
  in a solo instance preserves the other instance's style/theme on disk.
- If WhatsApp is unlinked from the devices page (`Response::SessionEnded`
  while WhatsApp is visible), its `App` is reset, the link dropped, settings
  closed and the phase returns to `Linking`.

## Update loop

`update` wraps `handle(msg)` and starts animations (sticker panel, message
action bar) from state changes; it also watches `want_video` and fires
`Msg::CallVideo(env, true)` the moment a video call reaches `Active`. After
message handling, `after_change` runs the same state-driven requests the TUI
loop runs: `request_older`, `request_quoted`, `request_avatars`,
`refresh_preview_queue`, `flush_translations` (see [App state and sync](../architecture/app-state-and-sync.md)).
Responses are applied with the shared `handle_live` / `handle_response`; the
history snaps to the bottom on the first page or when already at the bottom.

Subscriptions: the network stream, keyboard, window focus/unfocus, file drop,
Cmd/Ctrl+V outside text inputs, Cmd/Ctrl+K/F/N shortcuts, Alt+← (back to the
previous chat); frames only while an animation runs; a 50 ms `AnimTick` while
any visible GIF plays; a frame signal whenever `imgcache` finishes decoding an
image (so freshly decoded thumbnails appear without other events); and one
periodic `Tick` whose interval is chosen in priority order — 80 ms while
connecting (spinner), 400 ms while anyone is typing or a deferred read mark is
pending, 100 ms while recording (400 ms in low-power), **66 ms while a live
call is showing video** (15 fps frames), **500 ms while a call is live without
video** (the banner clock and the fade-out of the ended banner), 2 s with the
Omarchy theme active outside low-power, none otherwise. An idle window does no
periodic work. Every `Tick` cancels a "typing" left for 5 s without keys,
prunes the ended-call banner after 4 s in *both* environments, syncs the
ringtone with the call phase, calls `App::flush_read_mark` to send a deferred
read mark, and rechecks whether Omarchy's `colors.toml` changed on disk.

Presence and typing: `Request::Presence(focused && show_online)` is sent to
both environments on focus changes and after `Ready`; typing is sent at most
every 4 s while composing (gated by the show-typing setting, suppressed while
editing a message; Telegram expires it after ~6 s) and cancelled after 5 s
without keys, on blur, on send or when the compose box empties.

## Voice recording and transcripts

The composer's round button becomes a microphone whenever the compose box is
empty and nothing is pending/editing/uploading; starting a recording is
refused while a call is using the microphone (`CallInfo::uses_mic`).
`Msg::RecStart` spawns `rec::Recording::start`, which captures the default
PulseAudio/PipeWire input with `ffmpeg` into a temporary `voice-<stamp>.ogg`
(mono Opus 32 kbps, capped at one hour): stdout is copied to the file by one
thread while stderr carries raw PCM whose peaks feed a live level meter shown
as a scrolling waveform. Dropping the `Recording` kills ffmpeg and deletes the
file, so cancelling (trash button or Esc) leaves nothing behind — even if
Rondine itself crashes, the broken pipe stops the microphone. `finish` refuses
files under 400 bytes ("nothing recorded"), then hands a
`Voice { path, seconds, wave, env, chat, reply_to }` back as `Msg::Recorded`,
which sends it as `SendKind::Voice` through the right environment's request
channel. The recorder widget replaces the composer while recording and shows
elapsed time and live levels; incoming voice bubbles draw their packed
waveform resampled to 40 bars and offer a Trascrivi button — `Msg::Transcribe`
delegates to the shared `App::toggle_transcript`, sending `Request::Transcribe`
once and then only toggling show/hide of the cached result.
See [Speech recording and transcription](../features/speech-recording-and-transcription.md).

## Calls

1:1 voice calls — with video support wired on WhatsApp — live entirely in the shared `App`
state: each environment holds `app.call: Option<model::CallInfo>` with the
phase (`Incoming`, `Outgoing`, `Ringing`, `Active`, `Ended(reason)`), mute
flag, encryption emojis and video flags; `sync::handle_call` updates it from
the backend's `CallEvent`s. `Gui::active_call()` finds the call in *either*
environment, so the banner shows even while you are looking at the other
service. See [Calls](../features/calls.md).

```mermaid
stateDiagram-v2
    [*] --> Incoming: backend CallEvent Incoming
    [*] --> Outgoing: CallStart sends Request
    Outgoing --> Ringing: other device ringing
    Incoming --> Active: CallAccept
    Outgoing --> Active: connected
    Ringing --> Active: connected
    Active --> Ended: hangup, ended elsewhere, error
    Incoming --> Ended: CallReject or missed
    Ended --> [*]: banner pruned after 4 s of Tick
```

The banner's state machine as the GUI sees it (`CallPhase` in `model.rs`).

**Starting a call.** The chat header gains `Icon::Video` and `Icon::Phone`
buttons (`Msg::CallStart(true/false)`) whenever the chat is not a group,
broadcast or WhatsApp status, and on Telegram only for real people.
`Msg::CallStart` refuses while a call is already live, drops any in-progress
voice recording (one microphone), sends `Request::CallStart { peer_ref, peer,
peer_name, video }` to the visible environment, and remembers the environment
in `want_video` when video was requested — `update` then turns the webcam on
(`Msg::CallVideo(env, true)`) only once the call reaches `Active`, or gives up
if the call ended or never connected.

**The banner.** `call_banner` in `ui.rs` sits at the top of the right pane
(above chat, info or settings) whenever a call exists: peer name with an env
pill in the unified feed, a phase subtitle (incoming offer, "Squilla…", a mono
elapsed clock with mute and verification emojis once `Active`, or the end
reason), and controls per phase — **Rispondi/Rifiuta**
(`Msg::CallAccept`/`CallReject`) while incoming, **Muto/Riattiva**
(`Msg::CallMute`), the **Chiudi** hangup (`Msg::CallHangup`) and, only while
`Active`, a video toggle (`Msg::CallVideo(env, !video_on)`) that also serves
as "Accetta video" when the other side asked (`video_asked`). Accept/reject/
hangup/mute/video are routed through `in_env`, so they work no matter which
environment is visible.

**Video frames.** The backend publishes decoded frames into two fixed slots of
`rondine::call_video` (`Slot::Remote`/`Slot::Local`, H.264 → RGBA through
ffmpeg processes). On each redraw `call_banner` reads `call_video::latest` for
both slots and, while the call is live with video on, draws the remote frame
large (420 px) with the local webcam preview as a 120 px thumbnail in the
corner — no images travel in the event channel. The subscription raises the
Tick to 66 ms exactly to keep those frames moving.

**Ringtone and notifications.** `sync_ringtone` starts or stops one
`call_audio::Ringtone` (incoming vs outgoing) matching the visible call phase,
and is called from the Tick and every call event. An incoming call when the
window is unfocused or updated in the background raises `notify::show_call`:
an urgent `notify-send` (critical urgency, `-u critical`) with an "Apri"
action that opens the chat and focuses the window; it is dismissed as soon as
the call is answered, rejected, hung up or the app quits
(`notify::dismiss_call`, `gdbus CloseNotification`). `Msg::Quit` and the end
of `run()` both call `net::shutdown_calls()`, which hangs up an active
WhatsApp call on the runtime with a 600 ms timeout.

The microphone is shared with voice notes: `Msg::RecStart` is refused while
any live call is in a phase that uses the mic, and `Msg::CallStart`/
`CallAccept` discard an in-progress recording instead.

## Settings (`settings.rs`)

`Settings` is stored in `<config>/rondine/gui.conf` as Italian `key = value`
lines (`tema`, `tema_whatsapp`, `stile`, `preferite`, `scala`, `font`,
`peso_font`, `scala_testo`, `gpu`, `poche_risorse`, `notifiche`,
`notifiche_testo`, `foto_auto`, `miniature_video`, `foto_profilo`,
`misura_foto`, `cache_mb`, `lingua`, `barra_ambienti`, `feed_unico`,
`segno_feed`, `tema_feed`, `mostra_online`, `mostra_scrivo`, `foto_mia`,
`notifiche_telegram`). Notable fields: per-style theme (`theme`, `theme_wa`,
defaults Omarchy / WhatsApp), favourites (Bot-API ids for the "Favorites"
filter), UI scale (clamped 0.7–1.6), font and weight (100–900) plus a
text-only scale (0.70–1.60), links-in-app, media auto-download preferences
(mapped to `App::media_prefs`), photo size (220/320/440), cache cap
(default 512 MB; offered 32/128/512/2048, clamped 16–8192 on load), env rail,
unified feed with service marks (chip/bar/bubbles/theme), show online, show
typing, and a low-power mode that forces software rendering, static GIFs, no
automatic downloads and the smallest cache — without touching the underlying
preferences. The settings pages include a **Translation** page (DeepL or an
OpenAI-compatible endpoint — Groq/OpenRouter/Ollama presets, keys and model,
target language, test button; config saved to `~/.config/rondine/translate.conf`)
alongside account, appearance, notifications, media, storage, devices,
privacy, Telegram-only security and links. A "prune now" action trims the
asset cache to the chosen cap immediately, and cache parts (media, avatars,
temp) can be cleared individually. Media and cache behaviour is described in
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
tick-mark receipt glyphs live in `marks.rs`. Every UI glyph is an SVG built by
`icons.rs`: 57 inline `Icon` variants (including `Phone`, `PhoneOff` and
`MicOff` for calls) compiled once into `svg::Handle`s and tinted per draw with
the active theme colour; the `icons/` directory holds only the brand logos.

## Image memory cache (`imgcache.rs`)

`image::Handle::from_path` makes iced reread and redecode a file on the render
thread every time an image becomes visible again. `imgcache` decodes each
image once on a dedicated background thread into RGBA (capped at 1024 px per
side, keyed by path + mtime + size + side), keeps it in a bounded map
(128 MB normally, 32 MB in low-power via `set_low`, trimmed by least-recent
use down to ¾ of the budget), and hands out an `Rgba` handle; until the decode
finishes the widget falls back to `from_path`, and `imgcache::done` signals a
redraw so queued thumbnails pop in. Clearing the on-disk cache clears this one
too.

## Notifications (`notify.rs`)

New incoming messages trigger `notify-send` unless notifications are off, the
chat is muted (per chat or via the Telegram per-type defaults), it is the
WhatsApp status chat, or it is the open chat of a focused window; group bodies
are prefixed with the sender. One notification per chat is kept (`-r <id>`
replaces it), the contact avatar is the icon, the app name tells the
environment, and the body is the message text or "nuovo messaggio" if text
previews are disabled. A thread per notification waits for the "Apri" action
and then opens that chat (switching environment if needed) and focuses the
window. Opening the chat, reading it elsewhere or re-focusing with it open
closes the notification through `gdbus` `CloseNotification`. Incoming calls
use the same machinery with critical urgency and their own single slot
(see Calls above).

## Related

- [Terminal UI](tui.md) — the other frontend over the same core.
- [Speech recording and transcription](../features/speech-recording-and-transcription.md).
- [Architecture overview](../architecture/overview.md).
