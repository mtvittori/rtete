---
type: testing
title: Testing
description: Where Rondine's tests live, what each inline test module covers, how to run them for each feature combination, and which areas have no automated tests.
tags: [testing, cargo-test, unit-tests, features, coverage]
sources:
  - id: openwiki-source-1317db6898e1cf0daa186e3d
    resource: repo://src/backend/tg/mod.rs
  - id: openwiki-source-f8b6ed185c6e26f9b0242389
    resource: repo://src/backend/wa/mod.rs
  - id: openwiki-source-bc27099a99ce839206d235cb
    resource: repo://src/backend/wa/store.rs
  - id: openwiki-source-73d3b88eef9cdf3ebbf1dd27
    resource: repo://src/gui/settings.rs
  - id: openwiki-source-63bd149059b1e9f63769905a
    resource: repo://src/i18n.rs
  - id: openwiki-source-571998b1877b0f8daf274c97
    resource: repo://src/view.rs
generated: { by: "openwiki/0.7.2", at: "2026-12-12T01:08:11.487Z" }
verified:
  - by: openwiki/0.7.2
    at: 2026-12-12T01:08:11.487Z
---

# Testing

All tests are inline `#[cfg(test)] mod tests` blocks next to the code they
test; there is no `tests/`, `benches/` or `examples/` directory and no CI job
that runs them (the only workflow regenerates this wiki, see
[Build, features and platforms](../operations/build-and-platforms.md)).
There are 67 tests across 17 files. Test names and messages are mostly in
Italian, matching the code.

## Running

```
cargo test                               # library + TUI modules
cargo test --features whatsapp           # + backend::wa (mod, store)
cargo test --features gui --bin rondine-gui   # + gui modules
cargo test --features gui,whatsapp       # everything
```

Feature-gated modules are compiled — and therefore tested — only with their
feature. The GUI tests (`gui::fonts`, `gui::icons`, `gui::rec`,
`gui::settings`, `gui::style`) belong to the `rondine-gui` binary target.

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
| `src/backend/tg/mod.rs` | `ChatId` ↔ `PeerId` round trip (incl. self user and channels matching `links::channel_chat`), `ChatRef` carries the access hash, `normalize_phone` cases |
| `src/backend/wa/mod.rs` | protobuf → `StoredMsg` for text, replies and photos (media survives round trip); reactions/protocol messages are not rows; whatsapp-rust SQLite storage opens and reopens next to libsql (`#[tokio::test]`) |
| `src/backend/wa/store.rs` | stable chat ids above Telegram ranges, `WA_STATUS` matches `chat_id_of(STATUS_JID)`, 24 h status pruning, contacts merged across `@lid`/phone JIDs, new people get a chat id without dirtying the dialog list, `with_mentions` (mentions written as contact names; unknown numbers, short numbers and e-mail addresses left alone), insert id assignment/dedup/reload from disk, update of message and preview, dialog ordering and names |
| `src/sixel.rs` | PNG → sixel encoding, missing file, rewritten-cell detection, wide characters, last-row rule, LRU eviction — see [Terminal graphics](../frontends/terminal-graphics.md) |
| `src/view.rs` | compose growth, labels, URL detection and wrapping, long-word wrapping, timezone formatting, message meta lines, reply quotes with cache/deleted fallbacks |
| `src/gui/settings.rs` | each style keeps its own theme; save/load round trip (style, themes, favorites, font, weight, text scale) incl. legacy `tema = rtete` values and non-numeric fallbacks; low-power mode overrides media prefs without touching user settings; theme code round trips (`telegram_chiaro`, `unigram`) |
| `src/gui/fonts.rs` | normal/bold weight pick the closest available system weight, nothing when none exist |
| `src/gui/icons.rs` | every built-in icon produces valid SVG and its enum index matches its position in `Icon::ALL` |
| `src/gui/rec.rs` | voice-note recording end to end via ffmpeg (silently skipped when ffmpeg is absent): Opus output with wave data resample/pack/unpack like Telegram does it; cancelled or failed recordings leave no file |
| `src/gui/style.rs` | `fs()` applies the global text scale |

## Test environment notes

- Filesystem tests write under `std::env::temp_dir()` with the process id in
  the directory name and clean up afterwards (paths, WhatsApp store and
  storage, settings, recording).
- `salva_e_rilegge_stile_temi_e_preferite` sets `XDG_CONFIG_HOME` for the whole
  test process to redirect `gui.conf` to a temp directory; because that
  variable is process-wide, the test takes a mutex so tests that change it do
  not run in parallel.
- The i18n test reads source files from `CARGO_MANIFEST_DIR/src` at test time,
  so it must run from a checkout that includes the sources.

## Not covered

No automated tests exercise network behaviour (grammers or whatsapp-rust
against real servers), the dispatcher loops, `sync::handle_response` /
`handle_live`, `loader.rs` asset conversion, the TUI event loop and input
handling in `events.rs`, kitty output, most iced views and animation/marks/
net helpers, notifications or external tools (mpv/ffplay, wl-clipboard,
xdg-open, hyprctl). Changes there need manual verification by running the
binaries (see [Quickstart](../quickstart.md)).
