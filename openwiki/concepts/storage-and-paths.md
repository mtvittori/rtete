---
type: concept
title: On-disk storage and paths
description: Where Rondine keeps credentials, sessions, caches, settings and saved files on Linux, macOS and Windows; the RTete-to-Rondine directory migration; the self-rotating calls.log; the prima-0.9 WhatsApp database backup; private file permissions; and safe naming of downloads.
tags: [paths, storage, xdg, permissions, migration, config, security]
sources:
  - id: openwiki-source-5ddd9c8540d60eb647ee85c9
    resource: repo://asr/install.sh
  - id: openwiki-source-f92cc81c6861b9d1940a67cc
    resource: repo://src/asr.rs
  - id: openwiki-source-497a94ba1603b43ed5429046
    resource: repo://src/backend/tg/call.rs
  - id: openwiki-source-f8b6ed185c6e26f9b0242389
    resource: repo://src/backend/wa/mod.rs
  - id: openwiki-source-ad99572f7cef762aa709bf14
    resource: repo://src/call_audio.rs
  - id: openwiki-source-f985e52353b94464277d2b2d
    resource: repo://src/gui/main.rs
  - id: openwiki-source-73d3b88eef9cdf3ebbf1dd27
    resource: repo://src/gui/settings.rs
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
generated: { by: "openwiki/0.7.2", at: "2027-01-01T16:20:42.512Z" }
verified:
  - by: openwiki/0.7.2
    at: 2027-01-01T16:20:42.512Z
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
 ├─ calls.log           call events, restarts over 1 MB
 ├─ assets/             media cache: <key>.<ext>, <key>.png
 │   └─ avatars/<photo_id>.jpg
 ├─ tmp/                clipboard photos, playback temp files (play-<gen>-<name>)
 ├─ asr/                [voice transcription]
 │   ├─ model.tzf       ASR model (downloaded by asr/install.sh)
 │   └─ vad.onnx        voice-activity model (downloaded by asr/install.sh)
 └─ whatsapp/           [feature whatsapp]
     ├─ whatsapp.db (+ -wal/-shm)
     ├─ prima-0.9/      one-time backup of the pre-0.9 whatsapp.db
     ├─ chats.json
     └─ msgs/<chat_id>.jsonl

<downloads>/            saved documents (Ctrl-O / GUI "save")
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

## calls.log

`<data>/rondine/calls.log` is a plain append-only text log of call events for
the [voice and video calls](../features/voice-and-video-calls.md) feature, in
both environments: `call_audio::call_log()` appends
`"<timestamp> <message>"` lines (events, states, counters and errors — never
keys or audio) from the WhatsApp call path, and the Telegram backend spawns
`rondine-tgcall` with its stderr attached to the same file, so the helper
engine's output lands there too. The log is unconditionally self-rotating:
before every append, `call_log()` deletes the file once it exceeds 1 MB, so a
long-running installation never grows it without bound — at the cost of losing
the earlier lines, which is acceptable because the log only helps debug a call
that went wrong.

## prima-0.9: the WhatsApp database backup

The `whatsapp-rust` 0.9 library upgrades the on-disk format of its archive,
and a pre-0.9 build can no longer read it — downgrading would force a new
pairing. So before opening `whatsapp.db`, `start_with()` calls
`keep_old_db(<data>/rondine/whatsapp)`, which makes exactly one backup copy of
the archive as it was *before* 0.9 rewrote it:

- it runs only if `prima-0.9/` does not already exist and `whatsapp.db` is
  there, so at most one backup is ever kept (later launches skip it);
- it copies `whatsapp.db` (plus `-wal`/`-shm` if present) into a temporary
  `prima-0.9.part` directory created with `ensure_private_dir` (0700 on Unix)
  and renames it to `prima-0.9` only after all copies succeed — a half-finished
  copy never looks like a valid backup;
- a copy failure aborts startup with an explicit error rather than silently
  losing the rollback path.

The test `la_copia_dell_archivio_si_fa_una_volta_sola` (in
`src/backend/wa/mod.rs`) verifies all of this: no copy without an archive, the
old content preserved when `whatsapp.db` is later rewritten, and no second copy.

A solo GUI instance (`--telegram` or `--whatsapp`) rewrites `gui.conf` but keeps
the values that belong to the other environment as read from disk: its `save()`
re-reads the on-disk file and copies over the stored `stile` (last used
environment) and the *other* environment's theme, so two instances open side by
side do not overwrite each other's choices. `load()` parses `key = value` lines
against `Settings::default()` and keeps the default for missing keys, legacy
codes (`rtete` for the Rondine theme) and invalid or out-of-range values (a
`NaN` text scale is discarded because `clamp` cannot fix it).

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
`ensure_private_dir(data_dir())`), and `gui.conf` with plain `fs::write` in the
config directory (it holds no secrets; the GUI creates the config directory
itself with `create_dir_all` before writing).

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
names) and `unique_save_path` collision handling.
