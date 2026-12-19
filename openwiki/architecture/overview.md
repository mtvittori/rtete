---
type: architecture
title: Architecture overview
description: Crate layout of Rondine (formerly RTete) — a shared library, a ratatui TUI binary and an optional iced GUI binary, plus two deliberately unlinked side-car packages (asr/, tgcall/) — and how frontends, state, workers, the call subsystem and the Telegram/WhatsApp backends talk through one request channel and one response channel.
tags: [architecture, crate-layout, features, backends, channels, calls]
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
  - id: openwiki-source-911ac49ed677c25780a954d6
    resource: repo://src/backend/tg/live.rs
  - id: openwiki-source-25d2ea0da75fe281c2b01572
    resource: repo://src/backend/tg/settings.rs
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
  - id: openwiki-source-5b1fad98f7b3082039d72750
    resource: repo://src/sync.rs
  - id: openwiki-source-89402e3f86a3a076c01e7039
    resource: repo://src/worker.rs
  - id: openwiki-source-c2dacd6fc53516f2d6455aff
    resource: repo://tgcall/Cargo.toml
  - id: openwiki-source-1ba7a6ecbdeef95aa73975e1
    resource: repo://tgcall/src/main.rs
generated: { by: "openwiki/0.7.2", at: "2026-12-19T13:49:24.509Z" }
verified:
  - by: openwiki/0.7.2
    at: 2026-12-19T13:49:24.509Z
---

# Architecture overview

Rondine is a low-RAM messaging client written in Rust. It started as a
Telegram-only terminal client called *RTete* (the repository directory still
carries that name) and grew a desktop GUI, an unofficial WhatsApp backend and
1:1 voice/video calling. The guiding constraints, visible throughout the code,
are: pure-Rust protocol stacks (no TDLib, no browser), flat RAM (bounded
histories, media converted to disk immediately, CPU-heavy engines run as
separate processes) and a UI layer that knows nothing about the messaging
service.

## Crate layout

One Cargo package (`rondine`) produces a library and two binaries; two more
packages live beside it as **separate Cargo workspaces**, deliberately never
linked into Rondine (see below):

| Target | Path | Built when | Role |
| --- | --- | --- | --- |
| library `rondine` | `src/lib.rs` | always | state, protocol, workers, media cache, call audio/video, backends |
| binary `rondine` | `src/main.rs` | always | ratatui/crossterm TUI |
| binary `rondine-gui` | `src/gui/main.rs` | `--features gui` | iced desktop GUI |
| binary `rondine-asr` | `asr/` | own build (`asr/install.sh`) | speech-to-text side-car, spoken to over stdio |
| binary `rondine-tgcall` | `tgcall/` | own build (`tgcall/install.sh`) | Telegram call media engine (NTgCalls), spoken to over JSON lines |

Both side-car packages stay outside the Rondine binaries for license and crash
isolation: `asr/` embeds GPL-3.0 `tinyasr`, and `tgcall/` embeds the LGPL-3.0
`ntgcalls` crate, which drags in C++ WebRTC static libraries (~32 MB
downloaded at build time) that could collide with Rondine's own static
symbols; in both cases a crash in the engine must not take Rondine down
(`tgcall/Cargo.toml` header comment, CHIAMATE.md "Regole").

Cargo features:

- `gui` — enables `iced` and `rfd` (file picker) and the `rondine-gui` binary.
- `whatsapp` — enables `whatsapp-rust` with the SQLite storage binding,
  `serde` and `qrcode`; the `whatsapp-rust` dependency is compiled with the
  VoIP features `voip-mlow` and `voip-libopus`, which are what make the
  WhatsApp call engine available (MLOW PCM path plus decoding of Opus
  payloads that official apps hide inside MLOW). Without the feature the TUI
  rejects `--whatsapp` with an error and the GUI has no WhatsApp environment.

See [Build, features and platforms](../operations/build-and-platforms.md) for
the release profile and the Windows link workaround.

## Module map

```
src/lib.rs ── shared core (pub mods)
 ├─ model.rs      neutral types: ChatId, ChatRef, MediaRef, DialogInfo, HistoryRow, Live, CallEvent …
 ├─ send.rs       Request / Response / SendJob protocol
 ├─ app.rs        App state + update helpers
 ├─ sync.rs       apply Live events, Responses and CallEvents to App
 ├─ worker.rs     backend-neutral jobs: save, player, translate, convert
 ├─ loader.rs     asset cache + PNG/APNG conversion
 ├─ paths.rs      config/data/cache/download directories, migration, permissions
 ├─ translate.rs  DeepL / OpenAI-compatible translation
 ├─ i18n.rs       tr()/trf! with locales/<lang>.txt
 ├─ asr.rs        voice-transcription driver for the external rondine-asr program
 ├─ call_audio.rs call PCM (mic + speaker as child processes), ringtone, calls.log
 ├─ call_video.rs call video: webcam → H.264 encode and remote H.264 → RGBA decode (ffmpeg)
 ├─ clipboard.rs, links.rs, starred.rs
 └─ backend/
     ├─ tg/       Telegram via grammers (mod, worker, live, call, settings)
     └─ wa/       WhatsApp via whatsapp-rust (mod, store, worker, live, call)  [feature]

src/main.rs ── TUI only: events.rs, view.rs, term.rs, styles.rs, gfx.rs, kitty.rs, sixel.rs
src/gui/   ── GUI only: main.rs, net.rs, ui.rs, settings.rs, style.rs, notify.rs,
             anim.rs, font_view.rs, fonts.rs, icons.rs, marks.rs, rec.rs
asr/       ── separate Cargo package (rondine-asr), deliberately outside the Rondine binaries
tgcall/    ── separate Cargo package (rondine-tgcall), Telegram call media engine, same rule
```

The TUI-specific modules are declared with `mod` inside `src/main.rs`, not in
the library, so the GUI never links them. `lib.rs` re-exports
`backend::tg` as `rondine::tg` and provides `env_var`, which reads
`RONDINE_<KEY>` and falls back to the legacy `RTETE_<KEY>`.

### Voice transcription (asr.rs)

`src/asr.rs` is a shared library module, usable by both frontends: it drives
the local speech-to-text engine through the external `rondine-asr` program
(the top-level `asr/` folder), with no network and no Telegram Premium.
`asr::find()` looks for the executable beside the running binary or on the
PATH and requires the `model.tzf` and `vad.onnx` files under
`paths::data_dir()/asr` (installed by `asr/install.sh`); `Asr::run()` pipes
`ffmpeg`-decoded 16 kHz mono f32 PCM into the program's stdin and forces the
recognition language to the interface language (it/ en). The backend workers
handle `Request::Transcribe` through the shared
`worker::transcribe_job`: download first checks `asr::find()`, then the job
serializes transcription behind a static one-slot semaphore, runs the
blocking subprocess on `spawn_blocking`, deletes the temp file and reports
back as `Response::Transcribed`.

## Calls

1:1 voice and (WhatsApp) video calling is a first-class part of both
backends; the user-facing behaviour, testing status and known limitations are
documented in [Calls](../features/calls.md). Architecturally it reuses the
same boundary rules — frontends send `Request`s, everything comes back as
`Response`s — with three additions:

- **Neutral call protocol.** `send.rs` carries `Request::CallStart`,
  `CallAccept`, `CallReject`, `CallHangup`, `CallMute` and `CallVideo`, and a
  single asynchronous variant `Response::Call(model::CallEvent)`. The
  `CallEvent` enum in `model.rs` (Incoming, Outgoing, Ringing, Active, Muted,
  Emojis for Telegram key verification, Video, VideoRequest, Ended, Missed,
  Error…) is service-neutral: both backends emit the same variants, and
  `sync::handle_response` folds them into `App` exactly like other responses.
- **Shared media plumbing in the library.** `src/call_audio.rs` starts the
  microphone and speaker as separate OS processes (`pw-cat` on PipeWire, with
  `parecord`/`pacat` fallback) carrying 16 kHz mono s16le PCM in 960-sample
  (60 ms) frames over short bounded channels; dropping the returned
  `CallAudio` guard kills both children, so a Rondine crash mutes the mic by
  itself. It also owns `call_log()`, the rotating `calls.log` in the data
  directory used by both backends. `src/call_video.rs` encodes webcam frames
  to H.264 (Annex-B) and decodes the remote stream to RGBA, both through
  ffmpeg child processes; the newest frames sit in fixed static slots
  (`REMOTE`/`LOCAL`) that the GUI pulls when repainting — pixel data never
  travels the response channel.
- **Per-backend call managers.** The WhatsApp worker delegates to
  `backend::wa::call::WaCalls`, which wires the local PCM channels straight
  into the `whatsapp-rust` VoIP engine (and refuses group and status chats);
  the Telegram worker delegates to `backend::tg::call::TgCalls`, which speaks
  MTProto call signaling and Diffie-Hellman itself over grammers while
  NTgCalls does audio, encryption and WebRTC inside the `rondine-tgcall`
  side-car. Telegram phone-call updates are intercepted by the live-update
  stream before they become `Live` events and routed to `TgCalls`, so the app
  only ever sees `Response::Call`.

```mermaid
sequenceDiagram
    participant FE as Frontend TUI or GUI
    participant WK as Backend worker
    participant CM as Call manager, tg call.rs or wa call.rs
    participant ME as Media engine, side-car or library
    participant IO as call_audio and call_video
    FE->>WK: Request::CallStart and friends
    WK->>CM: start, accept, hangup, mute, video
    CM->>IO: start mic and speaker child processes
    CM->>ME: signaling and keys
    ME-->>CM: engine events and connection state
    CM-->>FE: Response::Call with CallEvent
    Note over FE: sync applies the CallEvent to App
```

The flow of one outgoing call: frontend → worker → per-backend call manager →
media engine, with every outcome surfacing as `Response::Call`.

Failure handling follows the process-isolation rule: `TgCalls`' `Helper`
kills the `rondine-tgcall` child on drop and its stderr feeds `calls.log`;
when the engine is missing, starting a call fails with a localized message
pointing at `tgcall/install.sh`. Both backends allow at most one active
call and reject a second attempt with `CallEvent::Error`.

### Telegram account settings (backend/tg/settings.rs)

`backend/tg/settings.rs` centralizes the Telegram-only account surface: the
eleven privacy keys (`PRIVACY_KEYS`), blocked users, unknown-chats filtering,
security items (two-step verification, linked websites, self-destruct timer,
session expiry), default timer, sensitive content and chat folders used as
list filters. `Request::TgSettings` loads it into
`Response::TgSettings(Result<TgSettings, _>)`; the WhatsApp worker answers
the same requests with an explicit "Telegram only" error rather than silently
dropping them.

## The backend boundary

The central design rule (stated in `lib.rs`, `backend/mod.rs` and
`model.rs`): the UI and `App` talk to a backend **only** through the neutral
types of `model.rs` and the `Request`/`Response` enums of `send.rs`. Each
backend:

1. translates its native objects (grammers messages, WhatsApp protobufs) into
   `DialogInfo`, `HistoryRow`, `MediaRef`…;
2. runs a dispatcher that receives `Request`s on an unbounded mpsc channel and
   spawns one task per job;
3. sends every result — and every live server event as `Response::Live`, and
   every call-state change as `Response::Call` — on a single unbounded
   response channel.

```
            ┌──────────── Request (mpsc, unbounded) ─────────────┐
 Frontend ──┤                                                    ▼
 (TUI/GUI)  │                                         backend dispatcher
   ▲        │                              (tg::worker / wa::worker + tg::call / wa::call)
   │        └──── App helpers (previews, older, quoted, translations)
   │                                                        │  │
   └── sync::handle_response ◀── Response (mpsc, incl. Call) ┘  │
                                   ▲                           │
                                   └── Response::Live ◀── live update stream
```

Adding a service means adding a folder under `src/backend/` that executes the
same requests (README "Architettura"). The details of the contract are in
[Request/Response protocol](request-response-protocol.md).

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
work — including the current call state; `sync.rs` mutates it from responses
and call events. Both frontends share this code. See
[App state and sync](app-state-and-sync.md).

## Backends

- [Telegram backend](../backends/telegram.md): grammers 0.11, sqlite session
  `rondine.db`, API ID/hash from `credentials`; calls via `tg/call.rs` and
  the `rondine-tgcall` side-car, account settings via `tg/settings.rs`.
- [WhatsApp backend](../backends/whatsapp.md): whatsapp-rust 0.7 multi-device,
  `whatsapp/whatsapp.db` plus a local JSON/JSONL message archive because the
  server keeps no history; calls via `wa/call.rs` against the library's
  VoIP features.

## Cross-cutting concerns

- [Media cache and conversion](../concepts/media-cache-and-conversion.md)
- [On-disk storage and paths](../concepts/storage-and-paths.md)
- [Message translation](../features/translation.md)
- [Interface languages](../features/i18n.md)
- [Downloads, playback, clipboard and links](../features/media-actions-and-clipboard.md)
- [Calls](../features/calls.md)
