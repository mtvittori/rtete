---
type: operations
title: Build, features and platforms
description: How to build Rondine's binaries and feature combinations (gui, whatsapp, voip), the release and fast profiles, misc/build.sh options and install, the Windows SQLite link workaround, platform differences between Linux, macOS and Windows, runtime environment variables, external tools (mpv/ffplay, ffmpeg, wl-clipboard, notify-send), the separate side-car crates asr/ (GPL tinyasr) and tgcall/ (LGPL NTgCalls) with their install scripts, testing, and the scheduled OpenWiki workflow.
tags: [build, cargo, features, windows, linux, environment-variables, ci, licensing]
sources:
  - id: openwiki-source-6d4b4e707b8d60b6ccfa3425
    resource: repo://.github/workflows/openwiki-update.yml
  - id: openwiki-source-77655b7d96e344f0b3bb218a
    resource: repo://asr/Cargo.toml
  - id: openwiki-source-5ddd9c8540d60eb647ee85c9
    resource: repo://asr/install.sh
  - id: openwiki-source-36f054f1f38f2197a6af5bca
    resource: repo://build.rs
  - id: openwiki-source-651d1fb6c9e49916a916ab51
    resource: repo://Cargo.toml
  - id: openwiki-source-a0fd0d32b0edacde0abe4c70
    resource: repo://CHIAMATE.md
  - id: openwiki-source-0325071cc4b6a62a1e0ac196
    resource: repo://misc/build.sh
  - id: openwiki-source-f92cc81c6861b9d1940a67cc
    resource: repo://src/asr.rs
  - id: openwiki-source-497a94ba1603b43ed5429046
    resource: repo://src/backend/tg/call.rs
  - id: openwiki-source-f8b6ed185c6e26f9b0242389
    resource: repo://src/backend/wa/mod.rs
  - id: openwiki-source-0cf72d8af742ec949f01473b
    resource: repo://src/clipboard.rs
  - id: openwiki-source-6aa7b8ef076b4ef4f9683a99
    resource: repo://src/gfx.rs
  - id: openwiki-source-06a022ed9cbdaa6253701d5b
    resource: repo://src/gui/anim.rs
  - id: openwiki-source-f57a68e955fb9bbaf4aac2fd
    resource: repo://src/gui/net.rs
  - id: openwiki-source-1625d90af853e67e97811584
    resource: repo://src/gui/rec.rs
  - id: openwiki-source-891fdbcad23ece13326c0724
    resource: repo://src/kitty.rs
  - id: openwiki-source-ed8bf05e307c6278442542c2
    resource: repo://src/lib.rs
  - id: openwiki-source-4466ece223872f4ff62d48b9
    resource: repo://src/loader.rs
  - id: openwiki-source-571998b1877b0f8daf274c97
    resource: repo://src/view.rs
  - id: openwiki-source-89402e3f86a3a076c01e7039
    resource: repo://src/worker.rs
  - id: openwiki-source-c2dacd6fc53516f2d6455aff
    resource: repo://tgcall/Cargo.toml
  - id: openwiki-source-991c8e973c8423110bc43e88
    resource: repo://tgcall/install.sh
  - id: openwiki-source-18bde6b8011c589445fce9b2
    resource: repo://tgcall/src/io.rs
  - id: openwiki-source-1ba7a6ecbdeef95aa73975e1
    resource: repo://tgcall/src/main.rs
generated: { by: "openwiki/0.7.2", at: "2026-12-26T14:39:32.325Z" }
verified:
  - by: openwiki/0.7.2
    at: 2026-12-26T14:39:32.325Z
---

# Build, features and platforms

The main Rondine package is a single Cargo package (`rondine`, edition 2021).
The README states that only a stable Rust toolchain is needed — no system
libraries (SQLite is bundled through grammers' libsql, TLS through rustls in
`ureq`). External tools matter only at *runtime*: nothing needs a C library or
an audio SDK to compile the main binary (see
[External runtime tools](#external-runtime-tools) below). Two exceptions are
the side-car programs built separately — `tgcall/` downloads NTgCalls'
prebuilt C libraries at build time (see
[Telegram calls: the separate `tgcall/` crate](#telegram-calls-the-separate-tgcall-crate)),
and on Windows a `cc`-compiled SQLite stub is built (see
[SQLite](#sqlite-one-copy-and-the-windows-stub)).

## Binaries and features

| Command | Produces |
| --- | --- |
| `cargo build --release` | `target/release/rondine` (TUI, Telegram) |
| `cargo build --release --features whatsapp` | TUI with `--whatsapp` / `-w` |
| `cargo build --release --features gui --bin rondine-gui` | GUI, Telegram only |
| `cargo build --release --features gui,whatsapp` | GUI with both environments |

- `gui` → `iced` 0.14 (wgpu + tiny-skia renderers, Wayland and X11, `qr_code`,
  `image`, `tokio`) and `rfd` (XDG portal file picker). `rondine-gui` has
  `required-features = ["gui"]`.
- `whatsapp` → `whatsapp-rust` 0.7 (signal, tokio transport, ureq client, and
  the call codecs `voip-mlow` + `voip-libopus`),
  `whatsapp-rust-sqlite-storage` with default features off, `serde`, `qrcode`.
  The voip features are what make WhatsApp voice/video calls work
  (see [Voice and video calls](../features/voice-and-video-calls.md)).
- **First build with `whatsapp` needs network access.** The voip features pull
  `webrtc-dtls`, `webrtc-sctp` and friends, which are *not* in the cargo cache:
  CHIAMATE.md warns "il primo build va fatto senza `--offline`". Once
  everything has been fetched once, `cargo build --offline` works until a
  dependency is added.
- Always on: `grammers-client`/`grammers-session` 0.11 (sqlite storage),
  `ratatui` 0.29, `crossterm` 0.28, `tokio`, `image` (webp/png/jpeg/gif only),
  `png`, `icy_sixel`, `ureq` 3 (rustls, json), `jiff`, `rpassword`, `md5`.
- `arboard` is added only for `cfg(not(target_os = "linux"))`.

Builds are slow enough to plan around: the full GUI build
(`cargo build --release --features gui,whatsapp --bin rondine-gui`) takes
roughly 4–7 minutes. CHIAMATE.md's advice: "I build sono lunghi: lanciarli in
background."

Architecture background: [Architecture overview](../architecture/overview.md).

## `misc/build.sh`: build, clean, install

`misc/build.sh` is the everyday build entrypoint. By default it builds the GUI
(`rondine-gui`, features `gui,whatsapp`) with the `fast` profile; `--tui`
builds the `rondine` TUI instead (with `--features whatsapp`). Flags combine
(`misc/build.sh --clean --install`):

| Flag | Effect |
| --- | --- |
| `--release` | use the `release` profile (full LTO; slow, for releases) |
| `--fast` | the default `fast` profile |
| `--check` | `cargo check` only, no binary produced |
| `--tui` | build `rondine` (TUI) instead of `rondine-gui` |
| `--install` | copy the binary to `~/.local/bin` (see below) |
| `--clean` | remove `target/<other profiles>` and stale incremental/deps older than 2 days, then build |
| `--clean-only` | clean and exit without building |
| `--purge` | `cargo clean` (removes all of `target/`) and exit |

Two behaviors worth knowing:

- **mold detection**: if `mold` is on `PATH`, the script exports
  `RUSTFLAGS="-C link-arg=-fuse-ld=mold"` (appended to any existing RUSTFLAGS),
  making the link step nearly instant.
- **Atomic install**: `--install` never overwrites the binary in place — it
  copies the new binary to `~/.local/bin/<bin>.new` and renames it into place,
  so a running instance is not disturbed. The replaced version is kept as
  `.bak` (always the immediately previous one) plus a per-day `.bak-AAAAMMGG`
  that is never overwritten within the day.

Output paths are `target/<profile>/rondine` or `target/<profile>/rondine-gui`
(`fast` → `target/fast/…`, `release` → `target/release/…`).

## Release profile

```
opt-level = 2, lto = true, codegen-units = 1, strip = true, panic = "abort"
```

`panic = "abort"` means destructors do not run on panic. The TUI therefore
restores the terminal from a panic hook as well as from its `TermGuard`
(see [Terminal UI](../frontends/tui.md#terminal-lifecycle-termrs)).

## Fast development profile

`[profile.fast]` inherits `release` but disables LTO (`lto = false`), raises
`codegen-units = 256` and turns on incremental compilation, keeping symbols
(`strip = false`). Dependencies are built with `codegen-units = 16` and
without incremental builds (`[profile.fast.package."*"]`), so they stay close
to release quality while Rondine's own crate compiles fast. It is the
iteration profile used by `misc/build.sh`: `cargo build --profile fast` writes
`target/fast/rondine-gui`. `cargo check` (or `misc/build.sh --check`) is
faster still when only compilation needs confirming. Release artifacts should
always come from the `release` profile (README "Build veloce").

## SQLite: one copy, and the Windows stub

grammers' sqlite session uses libsql, which statically links SQLite. The
WhatsApp storage crate is used **without** its own SQLite copy, because two
static copies in one binary would not link (comment in `Cargo.toml`). On
Windows with `--features whatsapp`, `libsqlite3-sys` still asks the linker for
`sqlite3.lib`, which does not exist there. `build.rs` handles exactly this
case: when `CARGO_CFG_TARGET_OS == "windows"` and `CARGO_FEATURE_WHATSAPP` is
set, it writes an empty `sqlite3_stub.c` to `OUT_DIR`, compiles it with `cc`
into `sqlite3.lib`, and adds `OUT_DIR` to the native link search path. In every
other configuration `build.rs` does nothing.

## Platform differences

| Concern | Linux | macOS | Windows |
| --- | --- | --- | --- |
| Config / data dirs | XDG or `~/.config`, `~/.local/share` | same rules (`$HOME`) | `%APPDATA%`, `%LOCALAPPDATA%` |
| File permissions | 0700 dirs, 0600 secret files | same (Unix) | inherited profile ACLs |
| Clipboard | `wl-copy` / `wl-paste` (Wayland; files via `text/uri-list`) | `arboard` | `arboard` |
| Open URL | `xdg-open` | `open` | `rundll32 url.dll,FileProtocolHandler` |
| GUI single instance | Unix socket in `$XDG_RUNTIME_DIR` | Unix socket | disabled (each launch opens a window) |
| GUI window class | `application_id` set (Hyprland rules) | — | — |
| foot detection via `/proc` | yes | no | no |

Desktop integrations in the GUI shell out to Linux tools: `notify-send` and
`gdbus` (notifications), `hyprctl` (focus an existing window), `xdg-mime`
(register the `tg://` handler). Details in [Storage and paths](../concepts/storage-and-paths.md),
[Desktop GUI](../frontends/gui.md).

## External runtime tools

No external tool is needed to build; several are needed at runtime:

- **mpv or ffplay** for audio playback (`Ctrl-P`): the worker uses the
  `RONDINE_PLAYER` override or the first of `mpv`/`ffplay` found on `PATH`,
  failing with "no player: install mpv or ffplay" otherwise. See
  [Downloads, playback, clipboard and links](../features/media-actions-and-clipboard.md).
- **ffmpeg**, required for recording voice messages and for media conversion:
  the GUI recorder spawns `ffmpeg` to capture the microphone into Ogg/Opus and
  reports a dedicated "for voice messages you need ffmpeg" error when it is
  missing; animated GIF frame extraction (GUI) and mp4 poster frames also shell
  out to `ffmpeg`. Voice-message transcription pipes `ffmpeg` output into
  `rondine-asr` (below). See
  [Speech recording and transcription](../features/speech-recording-and-transcription.md).
- **wl-clipboard** (`wl-copy`/`wl-paste`) on Linux; `arboard` elsewhere.
- **notify-send** (plus `gdbus`) for desktop notifications in the GUI.

## Speech transcription: the separate `asr/` crate

`asr/` holds `rondine-asr`, a standalone program that transcribes voice notes
on-device ("the same engine as Telegram, without network or Premium"). It is
deliberately **not** part of the main workspace: `tinyasr` is GPL-3.0, so
linking it into the Rondine binary would put GPL code inside Rondine — CHIAMATE.md
states the rule plainly ("no GPL inside the Rondine binary without discussing
it; `asr/` is a separate program also for this reason"), and names NTgCalls
(LGPL-3.0) as the calls crate whose license must be assessed if calls are ever
added. A separate process also frees the model's memory at end of job and keeps
a crash from closing Rondine.

- `asr/Cargo.toml` declares its own `[workspace]`; it depends on `tinyasr`
  pinned to git rev `5144cc9…` (the revision used by Telegram Android 13.4.4)
  and ships `license = "GPL-3.0-or-later"`.
- The program takes `LINGUA MODELLO VAD` arguments, reads mono 16 kHz f32le PCM
  from stdin and prints text — everything local.
- `asr/install.sh` builds it with `cargo build --release --locked`, downloads
  the `en-es-it-pt` model and Silero VAD weights from the tinyasr repository,
  verifies their SHA-256 checksums, and installs the binary into
  `~/.local/bin` with the models into `${XDG_DATA_HOME:-~/.local/share}/rondine/asr`.
- `src/asr.rs::find()` locates the executable beside Rondine's own binary or on
  `PATH`, and requires both model files under `paths::data_dir()/asr`; until
  installed, transcription offers the hint "non installata (asr/install.sh)".
  Its `run()` converts audio with `ffmpeg` (-ac 1 -ar 16000 -f f32le pipe:1)
  and feeds it to `rondine-asr`, choosing the interface language (Italian or
  English) so the engine never guesses it.

## Telegram calls: the separate `tgcall/` crate

`tgcall/` holds `rondine-tgcall`, the media engine for Telegram voice/video
calls. It is a standalone program for the same reasons `asr/` is: NTgCalls is
LGPL-3.0 and drags in C++ WebRTC with static symbols that could clash with
Rondine's, and a crash of the engine must not close Rondine. Inside Rondine
only MTProto call signalling is implemented (`src/backend/tg/call.rs`); the
engine is spawned as a child process and they talk JSON lines over
stdin/stdout. Like `asr/`, `tgcall/Cargo.toml` declares its own `[workspace]`
and ships `license = "LGPL-3.0-only"`.

- **Warning before the first build:** the `ntgcalls` 4.0.0-beta07 build script
  downloads **~32 MB of prebuilt static libraries from GitHub** (comment in
  `tgcall/Cargo.toml`, also flagged in CHIAMATE.md: "dirlo all'utente prima di
  compilarlo"). The first build therefore needs network access and a large
  download; tell the user before running it.
- `tgcall/install.sh` builds with `cargo build --release`, then installs
  atomically: it writes `~/.local/bin/rondine-tgcall.new` and renames it over
  `~/.local/bin/rondine-tgcall`, so a running call engine is not
  overwritten in place.
- `src/backend/tg/call.rs::helper_path()` finds the executable beside Rondine's
  own binary or on `PATH`; until installed, calls report "motore delle chiamate
  Telegram non installato (tgcall/install.sh)".
- Test-only environment overrides inside `tgcall`: `RONDINE_TGCALL_MIC`/
  `RONDINE_TGCALL_SPK` replace the `pw-cat` device commands,
  `RONDINE_TGCALL_MIC_SRC`/`_SPK_SRC` feed the engine from fixed
  `file:`/`shell:` sources instead of live devices (used for local
  two-process audio tests, see [Voice and video calls](../features/voice-and-video-calls.md)).

## Runtime environment variables

All `RONDINE_*` variables also accept the legacy `RTETE_*` prefix
(`rondine::env_var`).

| Variable | Effect |
| --- | --- |
| `RONDINE_PLAYER` | player binary instead of mpv/ffplay |
| `RONDINE_SCALE` | TUI image size multiplier (0.5–4) |
| `RONDINE_CELL_W`, `RONDINE_CELL_H` | override terminal cell size in pixels |
| `RONDINE_FORCE_KITTY`, `RONDINE_FORCE_SIXEL` | force a graphics protocol |
| `RONDINE_B64` | kitty: send base64 image data instead of file paths |
| `RONDINE_WA_PHONE` | TUI WhatsApp: pair with an 8-char code instead of QR |
| `RONDINE_TGCALL_MIC`, `RONDINE_TGCALL_SPK` | `rondine-tgcall` test overrides for the device commands |
| `RONDINE_TGCALL_MIC_SRC`, `RONDINE_TGCALL_SPK_SRC` | `rondine-tgcall` test sources (`file:`/`shell:`) instead of live devices |
| `ICED_BACKEND` | GUI renderer (`tiny-skia` / `wgpu`); overrides the GPU setting |
| `LC_ALL`, `LC_MESSAGES`, `LANG` | UI language detection |
| `XDG_CONFIG_HOME`, `XDG_DATA_HOME`, `XDG_DOWNLOAD_DIR`, `XDG_RUNTIME_DIR`, `XDG_STATE_HOME` | directories (state: Omarchy theme) |

## Memory expectations

From the README: TUI RSS is typically tens of MB; the GUI uses about 75 MB with
software rendering (tiny-skia) and about 105 MB with the GPU (wgpu). The code
keeps RAM flat with bounded histories, disk-backed media and at most two
concurrent conversions (see [Media cache and conversion](../concepts/media-cache-and-conversion.md)).

## OpenWiki workflow

The only GitHub workflow, `.github/workflows/openwiki-update.yml`, runs daily at
08:00 UTC and on manual dispatch: full-history checkout (`fetch-depth: 0`, so
the incremental diff can find its baseline commit), Node 22,
`npm install -g openwiki@0.7.2 mermaid jsdom`, then `openwiki code --update --print`
with provider OpenRouter (model `qwen/qwen4-35b-a3b`) using `OPENROUTER_API_KEY`
and optional LangSmith tracing from repository secrets. Afterwards it removes
`openwiki/.run.json` and opens (or updates) a pull request on branch
`openwiki/update` covering the `openwiki/` directory, `AGENTS.md`, the workflow
file and `CLAUDE.md` if present. The OpenWiki step is `continue-on-error`: a
failed run still leaves a PR containing only the pages completed before the
failure — the body tells the maintainer to merge it so that progress becomes
the baseline — and only afterwards does a final step propagate the failure by
exiting 1. No workflow builds or tests the Rust code.

## Tests

The recommended invocation is:

```sh
cargo test --features gui,whatsapp --no-fail-fast
```

`--features gui,whatsapp` includes the tests of the feature-gated modules
(GUI and WhatsApp backend, including the call-codec tests such as
`opus_dentro_mlow_diventa_audio`); `--no-fail-fast` lets every test run even
if one fails. CHIAMATE.md records the suite at 62/63 passing, the one failure
(`ogni_testo_ha_la_traduzione_inglese`) being pre-existing: unused emoji group
titles in `locales/en.txt` without English entries. Tests are ordinary unit
tests over the same build — nothing needs a live Telegram or WhatsApp session.
See [Testing](../testing/unit-tests.md).
