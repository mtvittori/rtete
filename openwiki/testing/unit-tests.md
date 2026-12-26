---
type: testing
title: Testing
description: Where Rondine's tests live, what each inline test module covers (i18n completeness, WhatsApp store lid/dedup/pruning, call audio and Opus), how to run them for each feature combination, and which areas have no automated tests.
tags: [testing, cargo-test, unit-tests, features, coverage]
sources:
  - id: openwiki-source-a0fd0d32b0edacde0abe4c70
    resource: repo://CHIAMATE.md
  - id: openwiki-source-80c2bd1e37cad8be7873853b
    resource: repo://locales/en.txt
  - id: openwiki-source-497a94ba1603b43ed5429046
    resource: repo://src/backend/tg/call.rs
  - id: openwiki-source-1317db6898e1cf0daa186e3d
    resource: repo://src/backend/tg/mod.rs
  - id: openwiki-source-a9945ce5fb83420d7891467c
    resource: repo://src/backend/wa/call.rs
  - id: openwiki-source-f8b6ed185c6e26f9b0242389
    resource: repo://src/backend/wa/mod.rs
  - id: openwiki-source-bc27099a99ce839206d235cb
    resource: repo://src/backend/wa/store.rs
  - id: openwiki-source-ad99572f7cef762aa709bf14
    resource: repo://src/call_audio.rs
  - id: openwiki-source-fe93d2e8d591018f89504bae
    resource: repo://src/call_video.rs
  - id: openwiki-source-1625d90af853e67e97811584
    resource: repo://src/gui/rec.rs
  - id: openwiki-source-73d3b88eef9cdf3ebbf1dd27
    resource: repo://src/gui/settings.rs
  - id: openwiki-source-f49ad8bfdc46902545ddf2aa
    resource: repo://src/gui/ui.rs
  - id: openwiki-source-63bd149059b1e9f63769905a
    resource: repo://src/i18n.rs
  - id: openwiki-source-5b1fad98f7b3082039d72750
    resource: repo://src/sync.rs
  - id: openwiki-source-571998b1877b0f8daf274c97
    resource: repo://src/view.rs
  - id: openwiki-source-c2dacd6fc53516f2d6455aff
    resource: repo://tgcall/Cargo.toml
  - id: openwiki-source-18bde6b8011c589445fce9b2
    resource: repo://tgcall/src/io.rs
  - id: openwiki-source-48687865d2b2f75166f12010
    resource: repo://tgcall/src/video.rs
generated: { by: "openwiki/0.7.2", at: "2026-12-26T14:39:32.325Z" }
verified:
  - by: openwiki/0.7.2
    at: 2026-12-26T14:39:32.325Z
---

# Testing

All tests are inline `#[cfg(test)] mod tests` blocks next to the code they
test; there is no `tests/`, `benches/` or `examples/` directory and no CI job
that runs them (the only workflow regenerates this wiki, see
[Build, features and platforms](../operations/build-and-platforms.md)). Tests
live in the shared library, in the two frontends, and in the separate
`tgcall/` side-car crate; test names and messages are mostly in Italian,
matching the code.

## Running

```
cargo test                               # library + TUI modules
cargo test --features whatsapp           # + backend::wa (mod, store)
cargo test --features gui --bin rondine-gui   # + gui modules
cargo test --features gui,whatsapp       # everything in the main package
```

Feature-gated modules are compiled — and therefore tested — only with their
feature. The GUI tests (`gui::fonts`, `gui::icons`, `gui::imgcache`,
`gui::popover`, `gui::rec`, `gui::settings`, `gui::style`) belong to the
`rondine-gui` binary target. The call-engine side-car `rondine-tgcall` is a
separate crate outside the workspace, so its tests run from `tgcall/`:

```
cd tgcall && cargo test
```

Tests that shell out to external tools silently pass when the tool is
missing (`ffmpeg` in `gui::rec`, `call_audio`, `call_video`; libopus is
pulled in through whatsapp-rust's `voip-libopus` feature). CHIAMATE.md runs
the whole suite with `cargo test --features gui,whatsapp --no-fail-fast`.

## What is covered

| File | Tests cover |
| --- | --- |
| `src/i18n.rs` | every `tr(`/`trf!(` literal in `src/` has an English translation with the same number of `{}`, and `locales/en.txt` has no unused entries; `fill` ordering — see [Interface languages](../features/i18n.md) |
| `src/paths.rs` | `sanitize_file_name` (separators, `..`, empty/dot names); `unique_save_path` collisions |
| `src/model.rs` | `fmt_size`, `fmt_secs`, `caption` truncation, `ChatId::own_msg_ids` ranges, `MediaRef` downcasting |
| `src/app.rs` | `pinned_first`; `bump_chat` keeps pinned chats in place |
| `src/links.rs` | `parse_link` formats (t.me, tg://, invites, private posts, service paths); `channel_chat` |
| `src/clipboard.rs` | `uri_list_paths` and percent-decoding |
| `src/translate.rs` | LLM JSON parsing (`parse_llm`), DeepL target codes |
| `src/loader.rs` | cache pruning removes regenerable previews before originals |
| `src/sync.rs` | a channel's comment group never becomes a chat (dialog list reread once); the full call lifecycle in `App`: outgoing → ringing → active → mute → ended, missed-while-offline does not open a banner, answer-on-another-device ends the call — see [Voice and video calls](../features/voice-and-video-calls.md) |
| `src/backend/tg/mod.rs` | `ChatId` ↔ `PeerId` round trip (incl. self user and channels matching `links::channel_chat`), `ChatRef` carries the access hash, `normalize_phone` cases, call label strings (`etichette_delle_chiamate`) |
| `src/backend/tg/call.rs` | the `tgcall/` JSON protocol: WebRTC/reflector server objects and `PhoneCallProtocol` from the engine's JSON |
| `src/backend/tg/settings.rs` | privacy rules: base + exceptions classification, rebuilding a new base while keeping exceptions, folder filters, per-type notification defaults |
| `src/backend/wa/mod.rs` | protobuf → `StoredMsg` for text, replies and photos (media survives round trip); reactions/protocol messages are not rows; whatsapp-rust SQLite storage opens and reopens next to libsql (`#[tokio::test]`) |
| `src/backend/wa/store.rs` | stable chat ids above Telegram ranges, `WA_STATUS` matches `chat_id_of(STATUS_JID)`, 24 h status pruning, contacts merged across `@lid`/phone JIDs, new people get a chat id without dirtying the dialog list, `with_mentions` (mentions written as contact names; unknown numbers, short numbers and e-mail addresses left alone), insert id assignment/dedup/reload from disk, update of message and preview, dialog ordering and names, a pin set on a `@lid` chat surviving `link` and save/reload — see [WhatsApp backend](../backends/whatsapp.md) |
| `src/backend/wa/call.rs` | `opus_dentro_mlow_diventa_audio`: Opus encoded MLOW-escape (what the official apps send) decodes back to audible 960-sample PCM through `decode_foreign` |
| `src/call_audio.rs` | PCM byte conversion round trip, ringtone has tone then silence, and a network-free loopback: ffmpeg tone → mic channel → speaker `cat` writing a temp file, frames exactly 960 samples |
| `src/call_video.rs` | I420 → RGBA conversion, access-unit splitting on AUD delimiters, and a local encode/decode round trip through ffmpeg (skipped without libx264) |
| `src/sixel.rs` | PNG → sixel encoding, missing file, rewritten-cell detection, wide characters, last-row rule, LRU eviction — see [Terminal graphics](../frontends/terminal-graphics.md) |
| `src/view.rs` | compose growth, labels, URL detection and wrapping, long-word wrapping, timezone formatting, message meta lines, reply quotes with cache/deleted fallbacks |
| `src/gui/settings.rs` | each style keeps its own theme; save/load round trip (style, themes, favorites, font, weight, text scale) incl. legacy `tema = rtete` values and non-numeric fallbacks; low-power mode overrides media prefs without touching user settings; theme code round trips (`telegram_chiaro`, `unigram`) |
| `src/gui/fonts.rs` | normal/bold weight pick the closest available system weight, nothing when none exist |
| `src/gui/icons.rs` | every built-in icon produces valid SVG and its enum index matches its position in `Icon::ALL` |
| `src/gui/imgcache.rs` | decode downscales to `MAX_SIDE`; the first handle is a path, later ones hit the in-memory RGBA cache |
| `src/gui/popover.rs` | the popup covers its button and stays within the view, including against both edges |
| `src/gui/rec.rs` | voice-note recording end to end via ffmpeg (silently skipped when ffmpeg is absent): Opus output with wave data, resample/pack/unpack like Telegram does it; cancelled or failed recordings leave no file |
| `src/gui/style.rs` | `fs()` applies the global text scale |
| `tgcall/src/io.rs` | Opus mic round trip (50 × 10 ms chunks decode to exactly 0.5 s) and I420 downscale |
| `tgcall/src/video.rs` | H.264 splitting on AUD, y4m header parsing, 32-byte IVF header |

## Test environment notes

- Filesystem tests write under `std::env::temp_dir()` with the process id in
  the directory name and clean up afterwards (paths, WhatsApp store, storage,
  image cache, loader cache, settings, recording, call loopback). The store
  tests share a `tmp_store(tag)` helper that creates a fresh temp directory
  and `Store` per test.
- `salva_e_rilegge_stile_temi_e_preferite` sets `XDG_CONFIG_HOME` for the whole
  test process to redirect `gui.conf` to a temp directory; because that
  variable is process-wide, the test takes a mutex so tests that change it do
  not run in parallel.
- The i18n test reads source files from `CARGO_MANIFEST_DIR/src` at test time,
  so it must run from a checkout that includes the sources. It has a known
  pre-existing failure recorded in CHIAMATE.md: unused emoji group titles
  (`Faccine`, `Gesti`, `Cuori`, `Natura e cibo`, `Oggetti e simboli`) in
  `locales/en.txt` trip the "no unused translation" assertion. CHIAMATE.md
  still reports 62 of 63 passing with that one failure.
- Call and video tests need no network: audio is looped back through ffmpeg
  pipes (`call_audio.rs::from_commands` takes arbitrary mic/speaker commands
  precisely so tests can substitute a sine generator), and Opus is exercised
  locally in-process (`opus_dentro_mlow_diventa_audio`, `tgcall::io`).

## Not covered

No automated tests exercise network behaviour (grammers or whatsapp-rust
against real servers), the dispatcher loops, `sync::handle_response`
(the call and comment-group paths in `sync` are covered), the actual WhatsApp
or Telegram call flows end to end (`CHIAMATE.md` notes no real call has been
tested yet), the TUI event loop and input handling in `events.rs`, kitty
output, most iced views and animation/marks/net helpers, notifications or
external tools (mpv/ffplay, wl-clipboard, xdg-open, hyprctl). Changes there
need manual verification by running the binaries (see
[Quickstart](../quickstart.md)).
