---
type: architecture
title: Architecture overview
description: Crate layout of Rondine (formerly RTete) — a shared library, a ratatui TUI binary and an optional iced GUI binary — and how frontends, state, workers, the Telegram/WhatsApp backends and the call subsystem (call_audio, call_video, per-backend call modules, the external tgcall helper) talk through one request channel and one response channel.
tags: [architecture, crate-layout, features, backends, channels, calls]
verified:
  - by: openwiki/0.7.2
    at: 2027-01-01T16:20:42.512Z
sources:
  - id: openwiki-source-77655b7d96e344f0b3bb218a
    resource: repo://asr/Cargo.toml
  - id: openwiki-source-36f054f1f38f2197a6af5bca
    resource: repo://build.rs
  - id: openwiki-source-651d1fb6c9e49916a916ab51
    resource: repo://Cargo.toml
  - id: openwiki-source-a0fd0d32b0edacde0abe4c70
    resource: repo://CHIAMATE.md
  - id: openwiki-source-9fec9d1af408501c9c455161
    resource: repo://src/app.rs
  - id: openwiki-source-f92cc81c6861b9d1940a67cc
    resource: repo://src/asr.rs
  - id: openwiki-source-dd9c1a772eaadcb86ee59311
    resource: repo://src/backend/mod.rs
  - id: openwiki-source-497a94ba1603b43ed5429046
    resource: repo://src/backend/tg/call.rs
  - id: openwiki-source-52b2e9fac92c4d8e41db7b04
    resource: repo://src/backend/tg/worker.rs
  - id: openwiki-source-a9945ce5fb83420d7891467c
    resource: repo://src/backend/wa/call.rs
  - id: openwiki-source-0a069b3906143584680c8e59
    resource: repo://src/backend/wa/worker.rs
  - id: openwiki-source-ad99572f7cef762aa709bf14
    resource: repo://src/call_audio.rs
  - id: openwiki-source-fe93d2e8d591018f89504bae
    resource: repo://src/call_video.rs
  - id: openwiki-source-f985e52353b94464277d2b2d
    resource: repo://src/gui/main.rs
  - id: openwiki-source-f57a68e955fb9bbaf4aac2fd
    resource: repo://src/gui/net.rs
  - id: openwiki-source-f49ad8bfdc46902545ddf2aa
    resource: repo://src/gui/ui.rs
  - id: openwiki-source-ed8bf05e307c6278442542c2
    resource: repo://src/lib.rs
  - id: openwiki-source-b55a21a31ede1b56cd31a6a6
    resource: repo://src/main.rs
  - id: openwiki-source-cc76cc07825d7eb399a2b402
    resource: repo://src/model.rs
  - id: openwiki-source-8b9177c16218108d4b93861c
    resource: repo://src/send.rs
  - id: openwiki-source-5b1fad98f7b3082039d72750
    resource: repo://src/sync.rs
  - id: openwiki-source-b9e8f1a85370799355eaada6
    resource: repo://src/updates.rs
  - id: openwiki-source-89402e3f86a3a076c01e7039
    resource: repo://src/worker.rs
  - id: openwiki-source-c2dacd6fc53516f2d6455aff
    resource: repo://tgcall/Cargo.toml
  - id: openwiki-source-991c8e973c8423110bc43e88
    resource: repo://tgcall/install.sh
  - id: openwiki-source-1ba7a6ecbdeef95aa73975e1
    resource: repo://tgcall/src/main.rs
generated: { by: "openwiki/0.7.2", at: "2027-01-01T16:20:42.512Z" }
---

# Architecture overview

Rondine is a low-RAM messaging client written in Rust. It started as a
Telegram-only terminal client called *RTete* (the repository directory still
carries that name) and grew a desktop GUI, an unofficial WhatsApp backend and
one-to-one voice/video calls. The guiding constraints, visible throughout the
code, are: pure-Rust protocol stacks (no TDLib, no browser), flat RAM (bounded
histories, media converted to disk immediately, call media handled in separate
processes) and a UI layer that knows nothing about the messaging service.

## Crate layout

One Cargo package (`rondine`) produces a library and two binaries:

| Target | Path | Built when | Role |
| --- | --- | --- | --- |
| library `rondine` | `src/lib.rs` | always | state, protocol, workers, media cache, backends, call media |
| binary `rondine` | `src/main.rs` | always | ratatui/crossterm TUI |
| binary `rondine-gui` | `src/gui/main.rs` | `--features gui` | iced desktop GUI |

Cargo features:

- `gui` — pulls in optional dependencies `iced`, `rfd` (file picker),
  `emojis` and `unicode-segmentation`; the `rondine-gui` binary declares
  `required-features = ["gui"]`.
- `whatsapp` — enables `whatsapp-rust` 0.9 (with its `voip` feature),
  `whatsapp-rust-sqlite-storage`, `serde` and `qrcode`, and compiles
  `backend::wa`. Without it the TUI rejects `--whatsapp` with an error and the
  GUI has no WhatsApp environment.

A build script (`build.rs`) runs only on Windows with the `whatsapp` feature:
it compiles an empty `sqlite3_stub.c` into a `sqlite3.lib`, because
`whatsapp-rust-sqlite-storage` (libsqlite3-sys without its own SQLite) asks
the linker for that library while grammers' libsql already provides the
sqlite3 symbols.

Two other Cargo packages sit outside the Rondine binaries:

- `asr/` (`rondine-asr`) — local speech-to-text, deliberately a separate
  process (see below).
- `tgcall/` (`rondine-tgcall`, LGPL-3.0-only) — the Telegram call engine
  built on NTgCalls; installed into `~/.local/bin` by `tgcall/install.sh`,
  which downloads ~32 MB of prebuilt NTgCalls static libraries on first build.

See [Build, features and platforms](../operations/build-and-platforms.md) for
the release profile and the Windows link workaround.

## Module map

```
src/lib.rs ── shared core (pub mods)
 ├─ model.rs      neutral types: ChatId, ChatRef, MediaRef, DialogInfo, HistoryRow, Live,
 │                CallPhase/CallInfo/CallEvent …
 ├─ send.rs       Request / Response / SendJob protocol (incl. CallStart … CallVideo)
 ├─ app.rs        App state + update helpers (App::call: Option<CallInfo>)
 ├─ sync.rs       apply Live events and Responses to App (handle_call)
 ├─ worker.rs     backend-neutral jobs: save, player, translate, convert, transcribe
 ├─ loader.rs     asset cache + PNG/APNG conversion
 ├─ paths.rs      config/data/cache/download directories, migration, permissions
 ├─ translate.rs  DeepL / OpenAI-compatible translation
 ├─ i18n.rs       tr()/trf! with locales/<lang>.txt
 ├─ asr.rs        voice-transcription driver for the external rondine-asr program
 ├─ call_audio.rs call PCM: mic/speaker subprocesses, echo cancel, ringtone
 ├─ call_video.rs webcam capture (ffmpeg→H.264) + H.264→RGBA decode into fixed slots
 ├─ clipboard.rs, links.rs, starred.rs, updates.rs
 └─ backend/
     ├─ tg/       Telegram via grammers (mod, call, live, settings, worker)
     └─ wa/       WhatsApp via whatsapp-rust (mod, call, live, store, worker)  [feature]

src/main.rs ── TUI only: events.rs, view.rs, term.rs, styles.rs, gfx.rs, kitty.rs, sixel.rs
src/gui/   ── GUI only: main.rs, net.rs, ui.rs, settings.rs, style.rs, notify.rs,
             anim.rs, font_view.rs, fonts.rs, icons.rs, marks.rs, rec.rs
asr/       ── separate Cargo package (rondine-asr), deliberately outside the Rondine binaries
tgcall/    ── separate Cargo package (rondine-tgcall), the Telegram call engine (NTgCalls)
```

`lib.rs` re-exports `backend::tg` as `rondine::tg` and provides `env_var`,
which reads `RONDINE_<KEY>` and falls back to the legacy `RTETE_<KEY>` (used,
for instance, by `backend/tg/call.rs` to pass the cleaned audio device names
to the `rondine-tgcall` helper).

## The backend boundary

The central design rule (stated in `lib.rs`, `backend/mod.rs` and
`model.rs`): the UI and `App` talk to a backend **only** through the neutral
types of `model.rs` and the `Request`/`Response` enums of `send.rs`. Each
backend:

1. translates its native objects (grammers messages, WhatsApp protobufs) into
   `DialogInfo`, `HistoryRow`, `MediaRef`…;
2. runs a dispatcher that receives `Request`s on an unbounded mpsc channel and
   spawns one task per job;
3. sends every result — and every live server event as `Response::Live` — on a
   single unbounded response channel.

```mermaid
flowchart TD
    FE["Frontend (TUI or GUI)"] -->|"Request on one unbounded mpsc channel"| DISP
    subgraph BE["backend::tg or backend::wa dispatcher"]
        DISP["worker dispatcher, one spawned task per Request"]
        LIVE["live update stream from the service"]
    end
    DISP -->|"Response results"| SYNC
    LIVE -->|"Response::Live"| SYNC
    DISP -->|"Response::Call of model::CallEvent"| SYNC
    SYNC["sync::handle_response in App"] --> FE
```

Requests travel one way and responses the other on exactly two unbounded mpsc
channels; call events ride the same response channel as `Response::Call`.

Adding a service means adding a folder under `src/backend/` that executes the
same requests (README "Architettura"). The details of the contract are in
[Request/Response protocol](request-response-protocol.md).

## Calls

Voice and video calls follow the same boundary: the UI sends the call
`Request`s (`CallStart`, `CallAccept`, `CallReject`, `CallHangup`, `CallMute`,
`CallVideo`), backends emit `Response::Call(model::CallEvent)` on the shared
response channel, `sync::handle_call` folds them into `App::call` (a
`model::CallInfo` with phases `Incoming → Outgoing/Ringing → Active →
Ended`), and all local media is handled in **separate processes** so a Rondine
crash — even with `panic = "abort"` — cannot leave a microphone or webcam
running. User-facing behavior is documented in
[Voice and video calls](../features/voice-and-video-calls.md).

- `call_audio.rs` (shared): starts the microphone and speaker as `pw-cat`
  (PipeWire) or `parecord`/`pacat` (PulseAudio) child processes streaming raw
  16 kHz mono s16le PCM, in 60 ms / 960-sample frames across short
  `async_channel`s (capacity 6, stale frames dropped rather than queued). Its
  `EchoCancel` loads a shared PipeWire `module-echo-cancel` (WebRTC AEC, noise
  suppression on, gain control off) exposing virtual devices `rondine_mic` /
  `rondine_spk`; dropping the guard kills the children and unloads the module.
  It also synthesizes the incoming ringtone and the outgoing ringback tone,
  and appends the events-only `calls.log` to the data directory (rotated past
  1 MB) — no keys, no audio.
- `call_video.rs` (shared): captures the webcam via an `ffmpeg` subprocess
  (`v4l2` MJPEG → x264, 640x480, 15 fps, Annex-B with access-unit
  delimiters, one keyframe per second) into a short channel that drops the
  oldest shot when the network falls behind; decodes incoming H.264 via
  another `ffmpeg` into fixed static slots `REMOTE` (640 px) and `LOCAL`
  (200 px) as RGBA frames with a sequence number, applying the phone-reported
  rotation. Frames never travel on the event channel — the GUI polls the
  latest frame when it redraws.
- `backend/tg/call.rs`: keeps MTProto signaling (`requestCall`, `acceptCall`,
  `confirmCall`, `sendSignalingData`, `discardCall`, the `updatePhoneCall*`
  updates) in `TgCalls`, one call at a time, users only. Media, DH encryption
  and WebRTC are delegated to the external `rondine-tgcall` engine (folder
  `tgcall/`), spoken to as base64-encoded JSON lines over stdin/stdout; the
  helper is located beside the Rondine binary or on the PATH, and a missing
  helper produces a clear error pointing at `tgcall/install.sh`. The helper is
  intentionally a separate program because NTgCalls is LGPL-3.0 with C++
  WebRTC statics, and a crash there must not take down Rondine.
- `backend/wa/call.rs`: `WaCalls` runs whatsapp-rust's VoIP (MLOW PCM) in
  process for 1:1 calls only (groups and the status JID are rejected). It
  connects the local `CallAudio` PCM endpoints to `client.voip().call(jid)
  .audio(mic_rx, spk_tx)`, wires `Camera`/`Decoder` into the library's
  `VideoSource`/keyframe requests for video calls (requesting a peer keyframe
  whenever frames are lost), tracks ringing/active offers, and registers for
  clean shutdown at app exit.

```mermaid
sequenceDiagram
    participant UI as Frontend UI
    participant WK as Backend worker dispatcher
    participant CS as backend call module
    participant EX as External process
    participant SYS as System audio or video
    UI->>WK: Request::CallStart
    WK->>CS: start_call spawned as a task
    CS->>EX: spawn helper process with echo cancel
    EX->>SYS: pw-cat or parecord or pacat or ffmpeg child processes
    CS->>WK: Response::Call of CallEvent Outgoing or Incoming
    WK-->>UI: sync handle_call updates App call state
    EX-->>CS: engine events over JSON lines or VoIP events
    CS-->>WK: Response::Call CallEvent Active, Muted, Video, Ended
```

The Telegram call handshake, caller side: `getDhConfig` → engine
`init_exchange` (g_a_hash) → `requestCall` → on `phoneCallAccepted`
exchange_keys (g_b) → `confirmCall` → connect. Responder side mirrors it with
`acceptCall` (g_b) and the server's `phoneCall` carrying g_a and the key
fingerprint. Signaling data arriving as `updatePhoneCallSignalingData` is
forwarded verbatim to the engine. Inbound calls while another call is live are
rejected with `Busy`; `hangup` picks the discard reason from the current stage
(`Missed` / `Busy` / `Hangup`). All engine events and states land in
`calls.log` (except the per-frame `video` events).

The TUI does not drive calls; the GUI is the frontend with call UI (buttons,
call banner, ringtone, desktop notification, and a guard against recording a
voice message while a call uses the microphone — `CallInfo::uses_mic`).

## Startup paths

**TUI** (`src/main.rs`): migrate old RTete directories → set UI language →
detect terminal graphics → prune the asset cache → create the two channels →
start either Telegram (credentials and sign-in prompted on stdin, then
`tg::worker::start`) or, with `--whatsapp`/`-w`, `backend::wa::start` → build
`App` with the loaded dialogs → enter raw mode and run the
render/select loop. Details: [Terminal UI](../frontends/tui.md).

**GUI** (`src/gui/main.rs`): migrate directories → load settings → choose the
iced renderer → parse `--telegram`/`--whatsapp` solo modes → single-instance
hand-off → `net::start` builds a dedicated tokio runtime and, unless
`--whatsapp` is set, starts Telegram; WhatsApp also starts when
`backend::wa::has_session()` finds an existing `whatsapp/whatsapp.db` →
iced application. Login and
WhatsApp pairing happen inside the window (the module doc comment in
`src/gui/main.rs` still says login is TUI-only; `src/gui/net.rs` now
implements in-window sign-in). Details: [Desktop GUI](../frontends/gui.md).

## State

`App` (in `app.rs`) holds one account's chats, bounded histories, pending
work and the current `call: Option<CallInfo>`; `sync.rs` mutates it from
responses and call events. Both frontends share this code. See
[App state and sync](app-state-and-sync.md).

## Backends

- [Telegram backend](../backends/telegram.md): grammers 0.11, sqlite session
  `rondine.db`, API ID/hash from `credentials`.
- [WhatsApp backend](../backends/whatsapp.md): whatsapp-rust 0.9 multi-device,
  `whatsapp/whatsapp.db` plus a local JSON/JSONL message archive because the
  server keeps no history.

The library also watches for newer versions of grammers-client,
whatsapp-rust and ntgcalls (read from `Cargo.lock` and `tgcall/Cargo.lock`
against the crates.io index) because both services change rules without
warning (`src/updates.rs`).

## Cross-cutting concerns

- [Voice and video calls](../features/voice-and-video-calls.md)
- [Media cache and conversion](../concepts/media-cache-and-conversion.md)
- [On-disk storage and paths](../concepts/storage-and-paths.md)
- [Message translation](../features/translation.md)
- [Interface languages](../features/i18n.md)
- [Downloads, playback, clipboard and links](../features/media-actions-and-clipboard.md)
