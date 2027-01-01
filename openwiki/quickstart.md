---
type: quickstart
title: Quickstart
description: Entry point to the Rondine wiki — what the project is, how to build and run the TUI and GUI with Telegram and WhatsApp, first-run login, installing the optional rondine-tgcall call helper and the asr transcription helper, and a task-routing map to every other page.
tags: [quickstart, overview, build, run, navigation, calls, tgcall]
sources:
  - id: openwiki-source-77655b7d96e344f0b3bb218a
    resource: repo://asr/Cargo.toml
  - id: openwiki-source-5ddd9c8540d60eb647ee85c9
    resource: repo://asr/install.sh
  - id: openwiki-source-651d1fb6c9e49916a916ab51
    resource: repo://Cargo.toml
  - id: openwiki-source-574ba5de141fa72e75e3e68d
    resource: repo://misc/librerie.py
  - id: openwiki-source-23775c3de52f3ab95a13cb8b
    resource: repo://README.md
  - id: openwiki-source-f92cc81c6861b9d1940a67cc
    resource: repo://src/asr.rs
  - id: openwiki-source-497a94ba1603b43ed5429046
    resource: repo://src/backend/tg/call.rs
  - id: openwiki-source-f8b6ed185c6e26f9b0242389
    resource: repo://src/backend/wa/mod.rs
  - id: openwiki-source-f985e52353b94464277d2b2d
    resource: repo://src/gui/main.rs
  - id: openwiki-source-1625d90af853e67e97811584
    resource: repo://src/gui/rec.rs
  - id: openwiki-source-f49ad8bfdc46902545ddf2aa
    resource: repo://src/gui/ui.rs
  - id: openwiki-source-ed8bf05e307c6278442542c2
    resource: repo://src/lib.rs
  - id: openwiki-source-b9e8f1a85370799355eaada6
    resource: repo://src/updates.rs
  - id: openwiki-source-89402e3f86a3a076c01e7039
    resource: repo://src/worker.rs
  - id: openwiki-source-c2dacd6fc53516f2d6455aff
    resource: repo://tgcall/Cargo.toml
  - id: openwiki-source-991c8e973c8423110bc43e88
    resource: repo://tgcall/install.sh
generated: { by: "openwiki/0.7.2", at: "2027-01-01T16:20:42.512Z" }
verified:
  - by: openwiki/0.7.2
    at: 2027-01-01T16:20:42.512Z
---

# Quickstart

**Rondine** (formerly *RTete*; the repository folder keeps the old name) is a
low-RAM messaging client in Rust for Linux, with best-effort support for
macOS and Windows:

- **Telegram** through pure-Rust MTProto (`grammers`), no TDLib;
- **WhatsApp** (optional, unofficial) through `whatsapp-rust`'s multi-device
  protocol;
- two frontends over one shared core: a **ratatui TUI** (`rondine`) with real
  images via the kitty graphics protocol or sixel, and an **iced GUI**
  (`rondine-gui`) with voice-message recording and fully local speech
  transcription (via the separate GPL `asr/` side-car program);
- **1:1 voice and video calls** on both services: WhatsApp VoIP inside
  `whatsapp-rust` (built with its `voip` feature), and Telegram MTProto
  signaling delegated to the optional separate `rondine-tgcall` engine
  (`tgcall/`), see [Voice and video calls](features/voice-and-video-calls.md).

The UI is in Italian and English; source code comments and the README are in
Italian.

## Build and run

```sh
cargo build --release                                   # TUI, Telegram
target/release/rondine

cargo build --profile fast                              # faster dev build (thin LTO)
target/fast/rondine

cargo build --release --features whatsapp               # TUI + WhatsApp
target/release/rondine --whatsapp

cargo build --release --features gui --bin rondine-gui  # GUI, Telegram
cargo build --release --features gui,whatsapp --bin rondine-gui
target/release/rondine-gui                # both services in one window
target/release/rondine-gui --telegram     # or -t: Telegram-only instance
target/release/rondine-gui --whatsapp     # or -w: WhatsApp-only instance
```

The `rondine` TUI binary builds with no feature flags; the `rondine-gui`
binary is gated behind `--features gui`, and WhatsApp support behind
`--features whatsapp`. `misc/build.sh` wraps the `fast` profile with
cleanup/install options (`--clean`, `--install`, `--release`, `--tui`);
details: [Build, features and platforms](operations/build-and-platforms.md).

Only a stable Rust toolchain is required. Optional runtime tools: `mpv` or
`ffplay` (playback), `ffmpeg` (voice recording, call video, ASR audio decode),
`wl-clipboard` (Linux clipboard), `notify-send` (GUI notifications), a
kitty-protocol or sixel terminal for TUI images, and PipeWire (call echo
cancellation).

## Helper programs (optional)

- **Local transcription**: `asr/install.sh` builds the separate `asr/` crate
  into `rondine-asr` in `~/.local/bin` and downloads the tinyasr language
  model and VAD model into `~/.local/share/rondine/asr`:

  ```sh
  asr/install.sh
  ```

- **Telegram calls**: `tgcall/install.sh` builds `rondine-tgcall` (the
  NTgCalls/WebRTC call engine, a separate LGPL-3.0 program) into
  `~/.local/bin`; its first build downloads the precompiled NTgCalls
  libraries. Rondine does MTProto call signaling and speaks JSON lines to
  this helper over stdin/stdout; without it, Telegram calls report an error
  pointing at `tgcall/install.sh`:

  ```sh
  tgcall/install.sh
  ```

  Details: [Telegram call helper (rondine-tgcall)](integrations/telegram-call-helper.md).

## First run

- **Telegram**: API ID and API hash from my.telegram.org (saved once in
  `~/.config/rondine/credentials`), then phone number, login code and optional
  2FA password — in the terminal for the TUI, inside the window for the GUI.
  The session is kept in `~/.local/share/rondine/rondine.db`.
- **WhatsApp**: scan the QR from *WhatsApp → Linked devices* on the phone, or
  pair with an 8-character code (`RONDINE_WA_PHONE=…` in the TUI, phone field in
  the GUI). Use a secondary number: it is not an official client.

## Keeping dependencies fresh

The Telegram, WhatsApp and calls libraries change often. Rondine checks once
a day whether newer versions exist and warns in the GUI (Impostazioni →
Librerie); updates themselves are applied from the repository with
`misc/librerie.py`:

```sh
misc/librerie.py                 # versions in use vs. latest releases
misc/librerie.py --pull tg       # update (tg, wa, chiamate, tutte) and try a compile
```

## Where to go

| I want to… | Read |
| --- | --- |
| understand the overall structure and crates | [Architecture overview](architecture/overview.md) |
| add or change a backend operation | [Request/Response protocol and neutral model](architecture/request-response-protocol.md) |
| understand chat state, unread counts, paging, retries | [App state and sync](architecture/app-state-and-sync.md) |
| work on Telegram login, session or API calls | [Telegram backend](backends/telegram.md) |
| work on WhatsApp pairing, local archive or events | [WhatsApp backend](backends/whatsapp.md) |
| change TUI keys, layout or the event loop | [Terminal UI](frontends/tui.md) |
| fix image rendering in the terminal | [Terminal graphics (kitty and sixel)](frontends/terminal-graphics.md) |
| change the desktop app, environments, settings, themes, notifications | [Desktop GUI](frontends/gui.md) |
| make, answer or debug voice/video calls | [Voice and video calls](features/voice-and-video-calls.md) |
| install or fix the Telegram call engine (`tgcall/`, NTgCalls) | [Telegram call helper (rondine-tgcall)](integrations/telegram-call-helper.md) |
| change how media is downloaded, converted or cached | [Media cache and conversion](concepts/media-cache-and-conversion.md) |
| find a file on disk, calls.log or change permissions/migration | [On-disk storage and paths](concepts/storage-and-paths.md) |
| record a voice message or fix the microphone/recording flow | [Voice recording and local transcription](features/speech-recording-and-transcription.md) |
| set up or debug local transcription (`asr/`, `rondine-asr`, models) | [Voice recording and local transcription](features/speech-recording-and-transcription.md) |
| work on message translation (DeepL / OpenAI-compatible) | [Message translation](features/translation.md) |
| add or fix UI strings or a new UI language | [Interface languages (i18n)](features/i18n.md) |
| work on saving, playback, clipboard, Telegram links, stars | [Downloads, playback, clipboard and links](features/media-actions-and-clipboard.md) |
| build, release or update the dependency libraries | [Build and platforms](operations/build-and-platforms.md) |
| run or add tests | [Testing](testing/unit-tests.md) |

## Key invariants to keep in mind

- UI and state never import backend types: everything crosses one `Request`
  channel and one `Response` channel using `src/model.rs` types.
- RAM stays flat: at most 500 history rows per chat, media converted to disk,
  two conversions at a time.
- Every new `tr("…")` string needs an entry in `locales/en.txt`, or
  `cargo test` fails.
- Secrets (credentials, sessions, translation keys) live in 0700 directories
  and 0600 files.
- Speech stays local and separate: recording pipes microphone audio through
  ffmpeg (a broken pipe silences the mic if Rondine dies), and transcription
  runs the GPL `rondine-asr` program as a subprocess, one transcription at a
  time — so its memory is freed and a crash cannot take Rondine down.
- The Telegram call engine is out-of-process on purpose: `rondine-tgcall`
  (LGPL-3.0, NTgCalls with C++ WebRTC) is spawned per call, its stderr lands in
  `calls.log`, and a crash of it cannot take Rondine down.
