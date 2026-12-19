---
type: operations
title: Build, features and platforms
description: How to build Rondine's binaries and feature combinations, what the release and fast profiles imply, the Windows SQLite link workaround, platform differences between Linux, macOS and Windows, runtime environment variables, external tools (mpv/ffplay, ffmpeg, wl-clipboard, notify-send), the misc/build.sh helper script, and the two separately installed side-car programs (GPL rondine-asr for transcription and LGPL rondine-tgcall for Telegram calls).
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
  - id: openwiki-source-16e6e7418602542c69565bde
    resource: repo://Cargo.lock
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
  - id: openwiki-source-a9945ce5fb83420d7891467c
    resource: repo://src/backend/wa/call.rs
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
generated: { by: "openwiki/0.7.2", at: "2026-12-19T13:49:24.509Z" }
verified:
  - by: openwiki/0.7.2
    at: 2026-12-19T13:49:24.509Z
---

# Build, features and platforms

Rondine is a single Cargo package (`rondine`, edition 2021). The README states
that only a stable Rust toolchain is needed — no system libraries (SQLite is
bundled through grammers' libsql, TLS through rustls in `ureq`). External tools
matter only at *runtime*: nothing needs a C library or an audio SDK to compile
(see [External runtime tools](#external-runtime-tools) below). The main
package is joined by two optional side-car crates — `asr/` (transcription) and
`tgcall/` (Telegram calls) — each deliberately outside the main workspace and
installed by its own script (below).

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
- `whatsapp` → `whatsapp-rust` 0.7 (signal, tokio transport, ureq client, plus
  the VoIP features described below), `whatsapp-rust-sqlite-storage` with
  default features off, `serde`, `qrcode`.
- Always on: `grammers-client`/`grammers-session` 0.11 (sqlite storage),
  `ratatui` 0.29, `crossterm` 0.28, `tokio`, `image` (webp/png/jpeg/gif only),
  `png`, `icy_sixel`, `ureq` 3 (rustls, json), `jiff`, `rpassword`, `md5`.
- `arboard` is added only for `cfg(not(target_os = "linux"))`.

Architecture background: [Architecture overview](../architecture/overview.md).

### WhatsApp call features (voip-mlow, voip-libopus)

The `whatsapp-rust` dependency is compiled with the optional `voip-mlow` and
`voip-libopus` features so that Rondine's WhatsApp calls work: `voip-mlow`
enables the MLOW PCM path that official clients use by default, while
`voip-libopus` pulls in the `opus` crate (via `audiopus_sys`, which builds
libopus through cmake/pkg-config) so that audio which the other side sends as
Opus — including Opus "escaped" inside MLOW, which official apps send often —
can be decoded instead of dropped as silence. Both features are handled in
`src/backend/wa/call.rs`: `decode_foreign` first tries `decode_mlow_escape`
then plain Opus, and the unit test `opus_dentro_mlow_diventa_audio` guards the
round trip. See [Voice and video calls](../features/calls.md).

Build caveat from CHIAMATE.md: these features drag in `webrtc-dtls`,
`webrtc-sctp` and `webrtc-data`, which are not in the cargo cache, so the
**first** build must run without `--offline`; afterwards `--offline` is fine.

## Release profile

```
opt-level = 2, lto = true, codegen-units = 1, strip = true, panic = "abort"
```

`panic = "abort"` means destructors do not run on panic. The TUI therefore
restores the terminal from a panic hook as well as from its `TermGuard`
(see [Terminal UI](../frontends/tui.md#terminal-lifecycle-termrs)).

## Fast development profile

`[profile.fast]` inherits `release` but switches to `lto = false`,
`codegen-units = 256`, incremental compilation and keeps symbols
(`strip = false`); for dependencies it lowers `codegen-units` to 16 and turns
incremental off, so the crates stay optimized. It is for iterating:
`cargo build --profile fast` writes `target/fast/rondine` (or
`target/fast/rondine-gui` with the `gui` feature). `cargo check` is faster
still when only compilation needs confirming. Release artifacts should always
come from the `release` profile (README "Build veloce").

## misc/build.sh

`misc/build.sh` wraps the `fast` profile and adds cleanup and installation.
By default it builds `rondine-gui` with `--features gui,whatsapp`; `--tui`
builds the `rondine` TUI binary with `--features whatsapp` instead. Options
combine freely:

| Flag | Effect |
| --- | --- |
| `--release` / `--fast` | switch profile (`fast` is the default) |
| `--check` | `cargo check` only, no binary |
| `--tui` | build the TUI instead of the GUI |
| `--install` | copy the binary into `~/.local/bin` |
| `--clean` | before building, remove the other profiles' `target/<p>` dirs and stale incremental/test files older than 2 days |
| `--clean-only` | clean and stop |
| `--purge` | `cargo clean`: delete all of `target/` and stop |
| `-h` / `--help` | print the usage header |

Details worth knowing: if `mold` is on `PATH` the script exports
`RUSTFLAGS=-C link-arg=-fuse-ld=mold` so linking is near-instant;
`--install` keeps the version being replaced as `.bak` (plus a per-day
`.bak-AAAAMMDD` on the first replacement of the day) and installs by copying
to `*.new` and renaming, so a running binary is never overwritten in place.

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
- For **Telegram calls** only: `pw-cat` (PipeWire, shipped with `pipewire`)
  and ffmpeg, used by `rondine-tgcall` for microphone/speaker and webcam (below).

## Side-car programs: `asr/` and `tgcall/`

Rondine keeps GPL- or LGPL-licensed media engines **outside** the main
workspace, installed as separate programs into `~/.local/bin` and talked to as
child processes. Both are required only for their feature (transcription,
Telegram calls); the main binary builds and runs without them.

### Speech transcription: the separate `asr/` crate

`asr/` holds `rondine-asr`, a standalone program that transcribes voice notes
on-device ("the same engine as Telegram, without network or Premium"). It is
deliberately **not** part of the main workspace: `tinyasr` is GPL-3.0, so
linking it into the Rondine binary would put GPL code inside Rondine — CHIAMATE.md
states the rule plainly ("no GPL inside the Rondine binary without discussing
it; `asr/` is a separate program also for this reason"). A separate process
also frees the model's memory at end of job and keeps a crash from closing
Rondine.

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

### Telegram calls: the separate `tgcall/` crate

`tgcall/` holds `rondine-tgcall`, the audio/video engine for 1:1 Telegram
calls, built against NTgCalls. Its `Cargo.toml` comment states the design
reasons: NTgCalls is LGPL-3.0 and drags in C++ WebRTC (static symbols that
could clash with Rondine's own C libraries), and a separate process means its
crash does not close Rondine. Rondine itself does the MTProto signaling
(`src/backend/tg/call.rs`) and the two processes exchange JSON lines over
stdin/stdout.

- `tgcall/Cargo.toml` declares its own `[workspace]` and
  `license = "LGPL-3.0-only"`; it depends on `ntgcalls = "=4.0.0-beta07"`,
  whose build script downloads ~32 MB of precompiled static libraries from
  GitHub — so the first build needs network access.
- The protocol: one JSON object per line per command (`{"id":N,"op":"…"}`) on
  stdin, answered with the same `id` and `"ok":true` or `"err"`; spontaneous
  engine events (`{"ev":"signaling",…}`, `{"ev":"state",…}`) arrive without an
  id; bytes travel base64-encoded. When stdin closes, calls end and the
  program exits — if Rondine dies, the microphone switches off.
- `--devices` lists the microphones and speakers NTgCalls sees and shows the
  currently selected ones (PipeWire defaults via `pactl`).
- Audio and video use *External* sources: microphone and speaker are piped
  through `pw-cat` (48 kHz mono s16le, 10 ms chunks, PipeWire Communication
  role) and the webcam through ffmpeg (I420 640×480@15), because NTgCalls'
  internal WebRTC audio module could not open the system devices. See
  [Voice and video calls](../features/calls.md).
- `tgcall/install.sh` runs `cargo build --release` in `tgcall/` and installs
  `target/release/rondine-tgcall` into `~/.local/bin` via copy-to-`.new`-then-
  rename, so a running call is never interrupted. The first build downloads
  the NTgCalls static libraries from GitHub.
- `src/backend/tg/call.rs::helper_path()` locates the program beside Rondine's
  own binary or on `PATH`; when it is missing, starting a Telegram call fails
  with "motore delle chiamate Telegram non installato (tgcall/install.sh)".
  The engine's stderr is appended to `calls.log` in the data directory.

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

`cargo test` runs the inline unit tests; add `--features whatsapp` (and `gui`)
to include the tests of those modules. CHIAMATE.md reports the full call
feature set passing 62 of 63 tests, the one failure
(`ogni_testo_ha_la_traduzione_inglese`, five unused emoji-group titles in
`locales/en.txt`) being pre-existing. See [Testing](../testing/unit-tests.md).
