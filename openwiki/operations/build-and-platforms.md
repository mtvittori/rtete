---
type: operations
title: Build and platforms
description: How to build Rondine's binaries and feature combinations, what the release/fast profiles imply, misc/build.sh, dependency updates via misc/librerie.py, tgcall/install.sh, the Windows SQLite link workaround, platform differences between Linux, macOS and Windows, runtime environment variables, and the external tools needed at runtime (ffmpeg, mpv/ffplay, PipeWire/pw-cat, wl-clipboard, notify-send).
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
  - id: openwiki-source-574ba5de141fa72e75e3e68d
    resource: repo://misc/librerie.py
  - id: openwiki-source-f92cc81c6861b9d1940a67cc
    resource: repo://src/asr.rs
  - id: openwiki-source-f8b6ed185c6e26f9b0242389
    resource: repo://src/backend/wa/mod.rs
  - id: openwiki-source-ad99572f7cef762aa709bf14
    resource: repo://src/call_audio.rs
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
  - id: openwiki-source-f49ad8bfdc46902545ddf2aa
    resource: repo://src/gui/ui.rs
  - id: openwiki-source-891fdbcad23ece13326c0724
    resource: repo://src/kitty.rs
  - id: openwiki-source-ed8bf05e307c6278442542c2
    resource: repo://src/lib.rs
  - id: openwiki-source-4466ece223872f4ff62d48b9
    resource: repo://src/loader.rs
  - id: openwiki-source-b9e8f1a85370799355eaada6
    resource: repo://src/updates.rs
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
generated: { by: "openwiki/0.7.2", at: "2027-01-01T16:20:42.512Z" }
verified:
  - by: openwiki/0.7.2
    at: 2027-01-01T16:20:42.512Z
---

# Build and platforms

Rondine is a single Cargo package (`rondine`, edition 2021). The README states
that only a stable Rust toolchain is needed — no system libraries (SQLite is
bundled through grammers' libsql, TLS through rustls in `ureq`). External tools
matter only at *runtime*: nothing needs a C library or an audio SDK to compile
(see [External runtime tools](#external-runtime-tools) below).

## Binaries and features

| Command | Produces |
| --- | --- |
| `cargo build --release` | `target/release/rondine` (TUI, Telegram) |
| `cargo build --release --features whatsapp` | TUI with `--whatsapp` / `-w` |
| `cargo build --release --features gui --bin rondine-gui` | GUI, Telegram only |
| `cargo build --release --features gui,whatsapp` | GUI with both environments |

- `gui` → `iced` 0.14 (wgpu + tiny-skia renderers, Wayland and X11, `qr_code`,
  `image`, `svg`, `tokio`, …) and `rfd` (XDG portal file picker), plus
  `emojis` and `unicode-segmentation` for written emoji names in the GUI
  (`:heart`). `rondine-gui` has `required-features = ["gui"]`.
- `whatsapp` → `whatsapp-rust` 0.9 (ring crypto, signal, tokio transport, ureq
  client, voip), `whatsapp-rust-sqlite-storage` 0.9 with default features off,
  `serde` and `qrcode`.
- Always on: `grammers-client`/`grammers-session` 0.11 (sqlite storage),
  `ratatui` 0.29, `crossterm` 0.28, `tokio`, `image` (webp/png/jpeg/gif only),
  `png`, `icy_sixel`, `ureq` 3 (rustls, json), `jiff`, `rpassword`, `md5`, and
  `tlottie` pinned to a git revision for animated Telegram stickers (`.tgs`
  Lottie files, not on crates.io).
- `arboard` is added only for `cfg(not(target_os = "linux"))`.

Architecture background: [Architecture overview](../architecture/overview.md).

## Release profile

```
opt-level = 2, lto = true, codegen-units = 1, strip = true, panic = "abort"
```

`panic = "abort"` means destructors do not run on panic. The TUI therefore
restores the terminal from a panic hook as well as from its `TermGuard`
(see [Terminal UI](../frontends/tui.md#terminal-lifecycle-termrs)).

## Fast development profile

`[profile.fast]` inherits `release` but sets `lto = false`,
`codegen-units = 256`, `incremental = true` and keeps symbols
(`strip = false`); a `[profile.fast.package."*"]` section keeps *dependencies*
at `codegen-units = 16` and non-incremental, so they stay as optimized as in
release while the crate itself compiles in seconds. Iterating:
`cargo build --profile fast` writes `target/fast/rondine` (or `rondine-gui`);
`cargo check` is faster still when only compilation needs confirming. Release
artifacts should always come from the `release` profile (README "Build
veloce").

## misc/build.sh — the build driver

`misc/build.sh` wraps the profiles with the flags the maintainer uses
(combinable, e.g. `--clean --install`):

- default: GUI (`--features gui,whatsapp`, binary `rondine-gui`) with the
  `fast` profile; `--tui` builds `rondine` instead (`--features whatsapp`);
  `--release` switches to the full-LTO profile for releases.
- `--check` runs `cargo check --profile …` and produces no binary.
- `--clean` removes `target/<other profiles>` entirely and, inside the kept
  profile, deletes incremental sessions and `rondine*` test binaries older
  than two days; `--clean-only` just cleans; `--purge` is `cargo clean`.
- `--install` copies the binary to `~/.local/bin` after saving the previous
  one as `.bak` and, once per day, as `.bak-AAAAMMGG`. The copy goes to a
  `.new` file that is then renamed, so a running binary is never touched in
  place.
- If `mold` is on `PATH` it is used as the linker
  (`-C link-arg=-fuse-ld=mold`).

## SQLite: one copy, and the Windows stub

grammers' sqlite session uses libsql, which statically links SQLite. The
WhatsApp storage crate is used **without** its own SQLite copy, because two
static copies in one binary would not link (comment in `Cargo.toml`). On
Windows with `--features whatsapp`, `libsqlite3-sys` still asks the linker for
`sqlite3.lib`, which does not exist there. `build.rs` handles exactly this
case: when `CARGO_CFG_TARGET_OS == "windows"` and `CARGO_FEATURE_WHATSAPP` is
set, it writes an empty `sqlite3_stub.c` to `OUT_DIR`, compiles it with `cc`
(into a library named `sqlite3`, without cc metadata) and adds `OUT_DIR` to
the native link search path — the sqlite3 symbols are already provided by
libsql, so an empty library with the right name is enough. In every other
configuration `build.rs` does nothing.

## Dependency updates: misc/librerie.py

`misc/librerie.py` tracks the three libraries that talk to the services —
`grammers-client`/`grammers-session` (Telegram), `whatsapp-rust`(+ sqlite
storage) and `ntgcalls` (in the separate `tgcall/` workspace) — against the
crates.io index. With no arguments it prints the version in use (read from the
`Cargo.lock` files) versus the latest non-yanked release.
`misc/librerie.py --pull tg|wa|chiamate|tutte` bumps the version strings in
`Cargo.toml` and then runs a check (`misc/build.sh --check` for the main
package, `cargo check --release` for `tgcall/`). Its contract: it only edits
`Cargo.toml` and `Cargo.lock`, makes no commits and installs nothing, and it
refuses to run if those files have uncommitted changes — so undoing an update
is always one `git checkout` away. On a successful check it prints the follow-up
(here: tests, `misc/build.sh --install` or `tgcall/install.sh`, and the exact
revert command); on failure it says the code must be adapted.

The app has the same mechanism built in: `src/updates.rs` re-reads the
crates.io index at most once a day (for the three followed libraries, using
the `Cargo.lock` versions compiled in via `include_str!`), and the GUI's
Settings → Librerie panel shows what is outdated and tells the user to run
`misc/librerie.py --pull tutte`.

## tgcall/install.sh — the Telegram call engine

Telegram calls run in `tgcall/`, a separate Cargo workspace producing
`rondine-tgcall` (license `LGPL-3.0-only`): NTgCalls is LGPL and drags in
WebRTC in C++ with static symbols that could collide with Rondine's, and a
separate process means its crash cannot close Rondine. Rondine does the
MTProto signalling and talks to the helper as JSON lines on
stdin/stdout. `tgcall/install.sh` is `cargo build --release` (the first build
downloads the ~32 MB prebuilt NTgCalls static libraries from GitHub) followed
by an atomic install of `rondine-tgcall` into `~/.local/bin` via a `.new`
temp file. It needs `pw-cat` (PipeWire) at runtime; see
[Voice and video calls](../features/voice-and-video-calls.md) and
[Telegram call helper](../integrations/telegram-call-helper.md).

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
(register the `tg://` handler). The launcher scripts in `misc/` are Linux-only
too: `misc/rondine` picks the best terminal for stickers (kitty → ghostty →
wezterm → system terminal, sixel inside foot), `misc/rondine-gui` refuses to
start while the TUI holds the same sqlite session. Details in
[Storage and paths](../concepts/storage-and-paths.md), [Desktop GUI](../frontends/gui.md).

## External runtime tools

No external tool is needed to build; several are needed at runtime:

- **mpv or ffplay** for audio playback (`Ctrl-P`): the worker uses the
  `RONDINE_PLAYER` override or the first of `mpv`/`ffplay` found on `PATH`,
  failing with "no player: install mpv or ffplay" otherwise. See
  [Downloads, playback, clipboard and links](../features/media-actions-and-clipboard.md).
- **ffmpeg**, required for recording voice messages and for media conversion:
  the GUI recorder spawns `ffmpeg` to capture the microphone into Ogg/Opus and
  reports a dedicated "for voice messages you need ffmpeg" error when it is
  missing; animated GIF/webm frame extraction (GUI) and mp4 poster frames in
  `src/loader.rs` also shell out to `ffmpeg`; call video encode/decode uses it
  as well; voice-message transcription pipes `ffmpeg` output into
  `rondine-asr` (below). See
  [Speech recording and transcription](../features/speech-recording-and-transcription.md).
- **wl-clipboard** (`wl-copy`/`wl-paste`) on Linux; `arboard` elsewhere.
- **notify-send** (plus `gdbus`) for desktop notifications in the GUI.
- **PipeWire or PulseAudio for calls**: the call audio I/O needs `pw-cat`
  (preferred, PipeWire) or `parecord`/`pacat` (PulseAudio) — otherwise calls
  fail with "calls need PipeWire (pw-cat) or PulseAudio (parecord/pacat)".
  CHIAMATE.md documents the echo-cancellation setup on top of PipeWire
  (below).

## Call audio and PipeWire prerequisites

CHIAMATE.md (the calls design log) records the runtime audio prerequisites
for calls, and `src/call_audio.rs` implements them:

- **Echo and noise cancellation** during a call: `EchoCancel::start()` loads
  PipeWire's WebRTC filter module (`pactl load-module module-echo-cancel
  aec_method=webrtc … rate=48000 channels=1`, with noise suppression and a
  high-pass filter on and automatic gain control *off* so pauses do not raise
  hiss). It creates virtual devices `rondine_mic`/`rondine_spk` above the
  system defaults, shares one module across concurrent calls (a `Weak` static),
  unloads stale modules left by a Rondine that died mid-call, and drops the
  module when the last call ends. If PipeWire lacks the module the call
  proceeds unfiltered. Measured per CHIAMATE.md: hiss −15 dB, simulated echo
  gone; it cannot remove echo from *another* device in the same room.
- **Microphone and speaker streams**: `system_audio_commands()` picks
  `pw-cat` when present, else `parecord`/`pacat`, both streaming raw s16le
  16 kHz mono with 20 ms latency and `--media-role Communication`, retargeted
  to the echo-cancelling devices when they are active. The separate
  `tgcall` engine likewise runs its mic/speaker through `pw-cat` 48 kHz mono
  (`tgcall/src/io.rs`), replaceable for experiments with
  `RONDINE_TGCALL_MIC`/`_SPK`.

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
| `RONDINE_TGCALL_MIC`, `RONDINE_TGCALL_SPK` | calls: replace the pw-cat mic/speaker command |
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
to include the tests of those modules. A few tests shell out to external tools
and skip when the tool is absent (e.g. the call-audio loopback test needs
`ffmpeg`). See [Testing](../testing/unit-tests.md).
