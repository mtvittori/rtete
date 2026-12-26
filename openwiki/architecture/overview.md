---
type: architecture
title: Architecture overview
description: System-level map of Rondine (formerly RTete) — a shared core library (state, workers, cache, backends) reused by the ratatui TUI and the iced GUI, the neutral model + Request/Response boundary, and the out-of-process media engines (rondine-tgcall for Telegram calls, rondine-asr for transcription, ffmpeg/pw-cat for audio/video).
tags: [architecture, crate-layout, features, backends, channels, side-cars]
sources:
  - id: openwiki-source-77655b7d96e344f0b3bb218a
    resource: repo://asr/Cargo.toml
  - id: openwiki-source-651d1fb6c9e49916a916ab51
    resource: repo://Cargo.toml
  - id: openwiki-source-a0fd0d32b0edacde0abe4c70
    resource: repo://CHIAMATE.md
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
  - id: openwiki-source-ed8bf05e307c6278442542c2
    resource: repo://src/lib.rs
  - id: openwiki-source-b55a21a31ede1b56cd31a6a6
    resource: repo://src/main.rs
  - id: openwiki-source-cc76cc07825d7eb399a2b402
    resource: repo://src/model.rs
  - id: openwiki-source-8b9177c16218108d4b93861c
    resource: repo://src/send.rs
  - id: openwiki-source-89402e3f86a3a076c01e7039
    resource: repo://src/worker.rs
  - id: openwiki-source-c2dacd6fc53516f2d6455aff
    resource: repo://tgcall/Cargo.toml
  - id: openwiki-source-18bde6b8011c589445fce9b2
    resource: repo://tgcall/src/io.rs
  - id: openwiki-source-1ba7a6ecbdeef95aa73975e1
    resource: repo://tgcall/src/main.rs
  - id: openwiki-source-48687865d2b2f75166f12010
    resource: repo://tgcall/src/video.rs
generated: { by: "openwiki/0.7.2", at: "2026-12-26T14:39:32.325Z" }
verified:
  - by: openwiki/0.7.2
    at: 2026-12-26T14:39:32.325Z
---

# Architecture overview

Rondine is a low-RAM messaging client written in Rust. It started as a
Telegram-only terminal client called *RTete* (the repository directory still
carries that name) and grew a desktop GUI, an unofficial WhatsApp backend and
voice/video calls. The guiding constraints, visible throughout the code, are:
pure-Rust protocol stacks inside the main binary (no TDLib, no browser), flat
RAM (bounded histories, media converted to disk immediately), a UI layer that
knows nothing about the messaging service, and heavy or awkwardly-licensed
media engines kept out of the main process as separate programs.

## Crate layout

One Cargo package (`rondine`) produces a library and two binaries, plus two
separate single-binary crates under `tgcall/` and `asr/`:

| Target | Path | Built when | Role |
| --- | --- | --- | --- |
| library `rondine` | `src/lib.rs` | always | state, protocol, workers, media cache, call support, backends |
| binary `rondine` | `src/main.rs` | always | ratatui/crossterm TUI |
| binary `rondine-gui` | `src/gui/main.rs` | `required-features = ["gui"]` | iced desktop GUI |
| binary `rondine-tgcall` | `tgcall/` | own workspace | Telegram call engine (NTgCalls/WebRTC) |
| binary `rondine-asr` | `asr/` | own workspace | local speech-to-text (tinyasr) |

Cargo features:

- `gui` — enables `dep:iced` and `dep:rfd` (file picker); the `rondine-gui`
  binary declares `required-features = ["gui"]`.
- `whatsapp` — enables `whatsapp-rust`, its SQLite storage, `serde` and
  `qrcode`, and compiles `backend::wa`. Without it the TUI rejects
  `--whatsapp` with an error and the GUI has no WhatsApp environment.

The optional `whatsapp-rust` dependency turns on the VoIP feature flags
(`voip-mlow`, `voip-libopus`) used by the WhatsApp call implementation; a
comment beside the dependency records why `whatsapp-rust-sqlite-storage` is
used instead of its bundled SQLite: grammers (libsql) already ships one, and
two static copies would not link. See
[Build, features and platforms](../operations/build-and-platforms.md) for
the release profile and the Windows link workaround (`build.rs` uses `cc`).

## Module map

```
src/lib.rs ── shared core (pub mods)
 ├─ model.rs      neutral types: ChatId, ChatRef, MediaRef, DialogInfo, HistoryRow,
 │                Live, CallEvent/CallPhase …   (send.rs defines Request/Response)
 ├─ app.rs        App state + update helpers
 ├─ sync.rs       apply Live events and Responses to App
 ├─ worker.rs     backend-neutral jobs: save, player, translate, convert, transcribe
 ├─ loader.rs     asset cache + PNG/APNG conversion
 ├─ paths.rs      config/data/cache/download directories, migration, permissions
 ├─ translate.rs  DeepL / OpenAI-compatible translation
 ├─ i18n.rs       tr()/trf! with locales/<lang>.txt
 ├─ asr.rs        driver for the external rondine-asr program
 ├─ call_audio.rs low-latency call PCM (pw-cat / parecord+pacat), ring tones, calls.log
 ├─ call_video.rs webcam → H.264 encode and remote decode via ffmpeg, frame slots
 ├─ clipboard.rs, links.rs, starred.rs
 └─ backend/
     ├─ tg/       Telegram via grammers (mod, worker, live, call, settings…)
     └─ wa/       WhatsApp via whatsapp-rust (mod, store, worker, live, call)  [feature]

src/main.rs ── TUI only: events.rs, view.rs, term.rs, styles.rs, gfx.rs, kitty.rs, sixel.rs
src/gui/   ── GUI only: main.rs, net.rs, ui.rs, settings.rs, style.rs, notify.rs,
             anim.rs, font_view.rs, fonts.rs, icons.rs, marks.rs, rec.rs
tgcall/    ── separate Cargo workspace: rondine-tgcall (NTgCalls engine)
asr/       ── separate Cargo workspace: rondine-asr (tinyasr transcription)
```

The TUI-specific modules are declared with `mod` inside `src/main.rs`, not in
the library, so the GUI never links them. `lib.rs` re-exports
`backend::tg` as `rondine::tg` and provides `env_var`, which reads
`RONDINE_<KEY>` and falls back to the legacy `RTETE_<KEY>`.

### Side-car processes and why they stay outside the main binary

Everything media-heavy that cannot or must not be linked into Rondine runs as
a separate executable, spoken to over stdin/stdout pipes:

- **`rondine-tgcall`** (`tgcall/`, installed by `tgcall/install.sh`) drives
  NTgCalls 4.0.0-beta07 for Telegram private calls: DH key exchange inputs,
  WebRTC and Opus encoding. Its Cargo header states the licensing and safety
  reasons explicitly: NTgCalls is LGPL-3.0 and carries C++ WebRTC static
  symbols that could collide with Rondine's, and a crash in the engine must
  not close Rondine. CHIAMATE.md adds the standing rule: *no GPL inside the
  Rondine binary without discussion*. If Rondine dies the closed stdin ends
  the call and releases the microphone automatically.
- **`rondine-asr`** (`asr/`, installed by `asr/install.sh`) is the voice
  transcription engine (tinyasr, the same revision used by Telegram Android
  13.4.4). Its Cargo header gives the same three reasons: tinyasr is GPL-3.0,
  its memory frees when the job ends, and its crash cannot take down Rondine.
- **`ffmpeg`, `pw-cat` / `parecord`+`pacat`**: even inside the main binary's
  logic, capture, playback and codec work are delegated to system processes
  (see `call_audio.rs`, `call_video.rs` and `tgcall/src/io.rs`), so a hard
  Rondine exit breaks the pipes and the hardware stops by itself.

Both engine helpers follow the same discovery pattern: look for the executable
beside the running binary, then fall back to the PATH
(`src/asr.rs::find`, `src/backend/tg/call.rs::helper_path`), and fail with a
clear message pointing at the install script.

#### Voice transcription (asr.rs)

`src/asr.rs` is a shared library module, usable by both frontends: it drives
the local speech-to-text engine through the external `rondine-asr` program,
with no network and no Telegram Premium.
`asr::find()` requires the `model.tzf` and `vad.onnx` files under
`paths::data_dir()/asr`; `Asr::run()` pipes `ffmpeg`-decoded 16 kHz mono f32
PCM into the program's stdin and forces the recognition language to the
interface language (it/en). The backend workers handle `Request::Transcribe`
through the shared `worker::transcribe_job`: before downloading anything it
checks `asr::find()`, then the job serializes transcription behind a static
one-slot semaphore, runs the blocking subprocess on `spawn_blocking`, deletes
the temp file and reports back as `Response::Transcribed`.

## The backend boundary

The central design rule (stated in `lib.rs`, `backend/mod.rs` and
`model.rs`, and in the README "Architettura"): the UI and `App` talk to a
backend **only** through the neutral types of `model.rs` and the
`Request`/`Response` enums of `send.rs`. Each backend:

1. translates its native objects (grammers messages, WhatsApp protobufs) into
   `DialogInfo`, `HistoryRow`, `MediaRef`…;
2. runs a dispatcher that receives `Request`s on the unbounded request channel
   and spawns one task per job;
3. sends every result — and every live server event as `Response::Live` — on
   the single response channel.

Backend-only requests degrade gracefully rather than failing silently: e.g.
the Telegram dispatcher answers `Request::Privacy`/`SetPrivacy` with
"WhatsApp only" errors and vice versa. Adding a service means adding a folder
under `src/backend/` that executes the same requests (README "Architettura").
The details of the contract are in
[Request/Response protocol](request-response-protocol.md).

```mermaid
flowchart LR
    subgraph FE["Frontends"]
        TUI["rondine TUI<br/>(ratatui)"]
        GUI["rondine-gui<br/>(iced, own tokio runtime in net.rs)"]
    end
    subgraph CORE["Shared library rondine (src/lib.rs)"]
        MODEL["model + send<br/>neutral types, Request / Response"]
        STATE["app + sync<br/>App state"]
        WORKER["worker<br/>save, player, translate, transcribe"]
        BE["backend::tg / backend::wa<br/>dispatchers + live streams"]
    end
    subgraph CAR["Out-of-process engines"]
        TGCALL["rondine-tgcall<br/>(NTgCalls, JSON lines on stdio)"]
        ASRX["rondine-asr<br/>(tinyasr, PCM on stdin)"]
        SYS["ffmpeg / pw-cat / parecord<br/>codecs and mic/speaker"]
    end
    TG["Telegram servers"]
    WA["WhatsApp web"]
    TUI -->|"Request"| MODEL
    GUI -->|"Request"| MODEL
    MODEL --> BE
    BE -->|"Response incl. Live"| STATE
    STATE --> TUI
    STATE --> GUI
    BE --> TG
    BE --> WA
    WORKER --> ASRX
    WORKER --> SYS
    BE --> TGCALL
    TGCALL --> SYS
    TGCALL --> TG
```

*Core ↔ frontends ↔ backends ↔ side-cars: one request channel in, one response
channel out; the call/transcription engines live outside the binary.*

## Calls

Calls cross the same boundary as everything else: the frontends send
`Request::CallStart/Accept/Reject/Hangup/Mute/Video`, backends answer with
`Response::Call(model::CallEvent)`, and `sync.rs` applies those events to the
`CallInfo` in `App` (`CallPhase`: Incoming, Outgoing, Ringing, Active, Ended).

- **Telegram** (`src/backend/tg/call.rs`): Rondine keeps MTProto signaling
  (getDhConfig → requestCall/acceptCall/confirmCall, DH exchange and the
  verification fingerprints) and delegates audio, encryption transport and
  WebRTC to `rondine-tgcall`, speaking to it with numbered JSON commands and
  spontaneous events on stdout, bytes base64-encoded. The helper takes mic and
  speaker from `pw-cat` at 48 kHz mono ("External" sources in
  `tgcall/src/io.rs`, because NTgCalls' internal WebRTC audio module cannot
  open devices on this system) and codecs video with ffmpeg. Its stderr goes
  into `calls.log` in the data folder, the same log the main binary writes via
  `call_audio::call_log`.
- **WhatsApp** (`src/backend/wa/call.rs`): the whole engine is
  `whatsapp-rust`'s VoIP inside the binary (VoIP MLOW PCM); `WaCalls` wires
  the local 16 kHz PCM channels from `call_audio::CallAudio` to the library's
  `Receiver`/`Sender` and translates `IncomingCall`, `MissedCall` and media
  events into `CallEvent`. Opus payloads arriving wrapped inside MLOW are
  decoded in-process (`decode_foreign`), fixed after first real-world testing
  produced silence (CHIAMATE.md). A weak global reference hangs up any open
  call cleanly when Rondine terminates.
- **Local audio/video plumbing** is shared: `call_audio.rs` captures and plays
  16 kHz mono s16le PCM through `pw-cat` (falling back to PulseAudio
  `parecord`/`pacat`), exposing short bounded `async_channel` queues — stale
  frames are dropped, never queued. `call_video.rs` encodes the webcam to
  H.264 Annex-B and decodes the remote stream with separate ffmpeg processes,
  publishing the last frame in fixed `REMOTE`/`LOCAL` slots the GUI polls when
  redrawing, so images never travel on the event channel.

Details and known limits: [Voice and video calls](../features/voice-and-video-calls.md).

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

`App` (in `app.rs`) holds one account's chats, bounded histories and pending
work; `sync.rs` mutates it from responses. Both frontends share this code. See
[App state and sync](app-state-and-sync.md).

## Backends

- [Telegram backend](../backends/telegram.md): grammers 0.11, sqlite session
  `rondine.db`, API ID/hash from `credentials`.
- [WhatsApp backend](../backends/whatsapp.md): whatsapp-rust 0.7 multi-device,
  `whatsapp/whatsapp.db` plus a local JSON/JSONL message archive because the
  server keeps no history.

## Cross-cutting concerns

- [Media cache and conversion](../concepts/media-cache-and-conversion.md)
- [On-disk storage and paths](../concepts/storage-and-paths.md)
- [Message translation](../features/translation.md)
- [Interface languages](../features/i18n.md)
- [Downloads, playback, clipboard and links](../features/media-actions-and-clipboard.md)
