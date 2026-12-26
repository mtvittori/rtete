---
type: concept
title: On-disk storage and paths
description: Where Rondine keeps credentials, sessions, caches, settings, call logs and saved files on Linux, macOS and Windows; the RTete-to-Rondine directory migration; private file permissions; the GUI data-and-storage page (cache usage, clearing, cache cap); and safe naming of downloads.
tags: [paths, storage, xdg, permissions, migration, config, security, cache]
sources:
  - id: openwiki-source-5ddd9c8540d60eb647ee85c9
    resource: repo://asr/install.sh
  - id: openwiki-source-f92cc81c6861b9d1940a67cc
    resource: repo://src/asr.rs
  - id: openwiki-source-497a94ba1603b43ed5429046
    resource: repo://src/backend/tg/call.rs
  - id: openwiki-source-ad99572f7cef762aa709bf14
    resource: repo://src/call_audio.rs
  - id: openwiki-source-f985e52353b94464277d2b2d
    resource: repo://src/gui/main.rs
  - id: openwiki-source-f57a68e955fb9bbaf4aac2fd
    resource: repo://src/gui/net.rs
  - id: openwiki-source-73d3b88eef9cdf3ebbf1dd27
    resource: repo://src/gui/settings.rs
  - id: openwiki-source-f49ad8bfdc46902545ddf2aa
    resource: repo://src/gui/ui.rs
  - id: openwiki-source-4466ece223872f4ff62d48b9
    resource: repo://src/loader.rs
  - id: openwiki-source-b55a21a31ede1b56cd31a6a6
    resource: repo://src/main.rs
  - id: openwiki-source-514af1f9d4353b80cbbf634c
    resource: repo://src/paths.rs
  - id: openwiki-source-38251fdb0c9989d14c9dda87
    resource: repo://src/starred.rs
  - id: openwiki-source-88bf525ee1897df0d3f5c2db
    resource: repo://src/translate.rs
  - id: openwiki-source-89402e3f86a3a076c01e7039
    resource: repo://src/worker.rs
  - id: openwiki-source-991c8e973c8423110bc43e88
    resource: repo://tgcall/install.sh
generated: { by: "openwiki/0.7.2", at: "2026-12-26T14:39:32.325Z" }
verified:
  - by: openwiki/0.7.2
    at: 2026-12-26T14:39:32.325Z
---

# On-disk storage and paths

`src/paths.rs` is the single source of directory locations, shared by every
backend and frontend. Rondine keeps no message history of its own for
Telegram (the server has it); what it stores is credentials, sessions, caches,
small settings files and — for WhatsApp only — a local message archive.

## Directory roots

| Root | Resolution order | Typical Linux value |
| --- | --- | --- |
| config base | `$XDG_CONFIG_HOME` (only if absolute) → `%APPDATA%` (Windows only) → `$HOME/.config` → `.` | `~/.config` |
| data base | `$XDG_DATA_HOME` (only if absolute) → `%LOCALAPPDATA%` (Windows only) → `$HOME/.local/share` → `.` | `~/.local/share` |
| home | `$HOME`, else `%USERPROFILE%` | |
| downloads | `$XDG_DOWNLOAD_DIR` (quotes stripped, `$HOME` expanded, must be absolute) → `<home>/Downloads` | `~/Downloads` |

`config_dir()` and `data_dir()` append the app directory `rondine`.

## What lives where

```
<config>/rondine/
 ├─ credentials        Telegram API ID + hash                 (tg/mod.rs, 0600)
 ├─ translate.conf     translation provider, keys, auto chats (translate.rs, 0600)
 └─ gui.conf           GUI settings, "key = value" lines      (gui/settings.rs)

<data>/rondine/
 ├─ rondine.db (+ -wal/-shm/-journal)  Telegram sqlite session (0600)
 ├─ starred.json        locally starred messages (with text copy)
 ├─ calls.log           voice/video call event log (append-only, deleted past 1 MB)
 ├─ assets/             media cache: <key>.<ext>, <key>.png
 │   └─ avatars/<photo_id>.jpg
 ├─ tmp/                clipboard photos, playback temp files (play-<gen>-<name>)
 ├─ asr/                [voice transcription]
 │   ├─ model.tzf       ASR model (downloaded by asr/install.sh)
 │   └─ vad.onnx        voice-activity model (downloaded by asr/install.sh)
 └─ whatsapp/           [feature whatsapp]
     ├─ whatsapp.db
     ├─ chats.json
     └─ msgs/<chat_id>.jsonl

<downloads>/            saved documents (Ctrl-O / GUI "save")
~/.local/bin/           rondine-asr, rondine-tgcall helpers installed by tgcall/install.sh
```

Owners: [Telegram backend](../backends/telegram.md) (credentials, session),
[WhatsApp backend](../backends/whatsapp.md) (whatsapp/),
[Media cache](media-cache-and-conversion.md) (assets/),
[Message translation](../features/translation.md) (translate.conf),
[Desktop GUI](../frontends/gui.md) (gui.conf),
[Voice and video calls](../features/voice-and-video-calls.md) (calls.log),
[Downloads, playback, clipboard and links](../features/media-actions-and-clipboard.md)
(tmp/, starred.json, downloads).

The `asr/` directory belongs to on-device voice transcription (`src/asr.rs`):
`asr::find()` only succeeds when the `rondine-asr` executable (next to the
Rondine binary or on `PATH`) and both files
`<data>/rondine/asr/model.tzf` and `vad.onnx` exist; otherwise voice
transcription reports it as not installed and points to `asr/install.sh`.
That script downloads the multilingual model and Silero VAD from the
tinyasr repository (verifying their SHA-256 sums) into
`${XDG_DATA_HOME:-$HOME/.local/share}/rondine/asr`, builds `rondine-asr` and
installs it to `~/.local/bin`. At runtime `Asr::run` pipes 16 kHz mono PCM
from `ffmpeg` into the engine with the UI language as the transcription
language.

A solo GUI instance (`--telegram` or `--whatsapp`) rewrites `gui.conf` but keeps
the values that belong to the other environment as read from disk: its `save()`
re-reads the on-disk file and copies over the stored `stile` (last used
environment) and the *other* environment's theme, so two instances open side by
side do not overwrite each other's choices. `load()` parses `key = value` lines
against `Settings::default()` and keeps the default for missing keys, legacy
codes (`rtete` for the Rondine theme) and invalid or out-of-range values (a
`NaN` text scale is discarded because `clamp` cannot fix it).

## The call log (calls.log)

Calls are diagnosed through `<data>/rondine/calls.log`, an append-only event
file written by `call_audio::call_log()`: one line per event — `"timestamp
message"` with millisecond precision — containing states, counters and errors
but deliberately **no keys and no audio**. Before appending, the function
checks the size and deletes the whole file once it exceeds 1 MB, so the log
restarts rather than rolling into rotated files. The same path is used as the
stderr sink of the external Telegram calling engine: `rondine-tgcall`'s stderr
is piped straight into `calls.log` (via `OpenOptions` create+append; if that
fails, the child gets `/dev/null`), so engine output ends up in the same log.
`rondine-tgcall` itself is built and installed to `~/.local/bin` by
`tgcall/install.sh`.

## GUI data-and-storage settings

The GUI's "Dati e archiviazione" settings page (`CacheKind` in
`src/gui/main.rs`, panel rendered in `src/gui/ui.rs`) treats three parts of the
disk cache as clearable units:

| Cache kind | Directory measured and cleared |
| --- | --- |
| Media (photos, stickers, thumbnails) | `<data>/rondine/assets` |
| Avatars | `<data>/rondine/assets/avatars` |
| Temp (audio, video, clipboard files) | `<data>/rondine/tmp` |

- **Usage measurement**: opening the page calls `measure_cache()`, which runs
  `loader::dir_usage(dir)` per kind — a non-recursive count of regular files in
  the directory returning `(files, bytes)` — and stores the results in
  `Gui::cache_usage`; the panel shows each row plus a total.
- **Clearing**: each row's "Svuota" button asks for confirmation, then
  `clear_cache(kind)` empties the directory with `loader::clear_dir()` (which
  removes only files, keeping subdirectories such as `avatars/`). Clearing
  media also drops in-memory preview state (`previews`, `failed`), clearing
  avatars drops `avatars`/`avatar_asked`, and clearing `tmp/` is refused while
  an upload or a pending attachment photo is in flight. Afterwards the in-memory
  image cache (`imgcache::clear()`) is wiped too, since everything needed is
  simply re-downloaded later.
- **Cache cap**: `Settings::cache_mb` (default 512, parsed and clamped to
  16–8192 MB from `gui.conf`) is picked from `CACHE_LIMITS` `[32, 128, 512,
  2048]` and persisted by `save()`. `cache_bytes()` converts it to bytes and,
  in low-power mode, additionally caps it at the smallest limit (32 MB). The
  cap is applied at startup — `net::start()` passes `cache_bytes()` into
  `loader::prune_cache_to()`, which prunes `assets/` oldest-first (regenerable
  PNG previews first, original raw files last, since WhatsApp file links
  expire) down to `max(cache_mb-based file allowance, 200)` files — and the
  TUI applies the fixed default via `prune_cache()`. "Sfoltisci ora"
  (`Msg::PruneNow`) runs the prune immediately, retains only still-existing
  previews in memory, and re-measures usage.

## Private permissions

Files that contain secrets are protected on Unix:

- `ensure_private_dir(path)` creates the directory and **always** chmods it to
  0700, also repairing directories that older installs created with the
  default umask (755).
- `private_file()` returns `OpenOptions` with mode 0600 on Unix, so files are
  born private instead of being written with the umask and chmod-ed later.
  On Windows it falls back to the permissions inherited from the user profile.

Used by `credentials`, `translate.conf`, the Telegram session (pre-created
0600 and repaired on open) and WhatsApp message files. Sqlite side files rely
on the 0700 directory. `starred.json` is written with a plain `fs::write`
inside the 0700 data directory (its writer first calls
`ensure_private_dir(data_dir())`), `calls.log` likewise uses plain
create+append inside that directory (it never holds secrets by design), and
`gui.conf` with plain `fs::write` in the config directory (it holds no secrets;
the GUI creates the config directory itself with `create_dir_all` before
writing).

## RTete → Rondine migration

The app used to be called RTete and stored data under `rtete/`.
`paths::migrate_old_dirs()` runs first in both binaries (`src/main.rs` for the
TUI, `src/gui/main.rs` for the GUI):

1. for both the config and data base, rename `rtete/` to `rondine/` if the old
   one exists and the new one does not;
2. in the data directory, rename `rtete.db` (and `-wal`, `-shm`, `-journal`) to
   `rondine.db…` if the new names are absent.

So an existing login keeps working. Environment variables follow the same rule:
`rondine::env_var("X")` reads `RONDINE_X`, falling back to `RTETE_X`.

## Saving files safely

- `sanitize_file_name` strips control characters, replaces `/`, `\` and `..`
  with `_`, trims trailing dots and whitespace, and returns `None` for names
  that become empty or `.`.
- `unique_save_path` never overwrites: it tries `name`, then `name (1).ext` …
  `name (999).ext`, then falls back to a millisecond timestamp suffix.
- `worker::save_job` downloads to a hidden `.rondine-<ts>.part` in the
  downloads directory and renames to the unique name only after a complete
  download; the `.part` is always removed afterwards.

## Tests

`src/paths.rs` tests `sanitize_file_name` (path separators, `..`, empty/dot
names) and `unique_save_path` collision handling; `src/gui/settings.rs` tests
that the low-power mode caps `cache_bytes()` at 32 MB while normal mode uses
the full chosen limit.
