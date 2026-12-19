---
type: testing
title: Testing
description: Where Rondine's tests live, what each inline test module covers, how to run them for each feature combination, and which areas have no automated tests.
tags: [testing, cargo-test, unit-tests, features, coverage]
sources:
  - id: openwiki-source-651d1fb6c9e49916a916ab51
    resource: repo://Cargo.toml
  - id: openwiki-source-a0fd0d32b0edacde0abe4c70
    resource: repo://CHIAMATE.md
  - id: openwiki-source-dd9c1a772eaadcb86ee59311
    resource: repo://src/backend/mod.rs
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
  - id: openwiki-source-6b228622f1f9b7bfe3586413
    resource: repo://src/gui/imgcache.rs
  - id: openwiki-source-73d3b88eef9cdf3ebbf1dd27
    resource: repo://src/gui/settings.rs
  - id: openwiki-source-63bd149059b1e9f63769905a
    resource: repo://src/i18n.rs
  - id: openwiki-source-ed8bf05e307c6278442542c2
    resource: repo://src/lib.rs
  - id: openwiki-source-4466ece223872f4ff62d48b9
    resource: repo://src/loader.rs
  - id: openwiki-source-5b1fad98f7b3082039d72750
    resource: repo://src/sync.rs
  - id: openwiki-source-571998b1877b0f8daf274c97
    resource: repo://src/view.rs
  - id: openwiki-source-c2dacd6fc53516f2d6455aff
    resource: repo://tgcall/Cargo.toml
  - id: openwiki-source-18bde6b8011c589445fce9b2
    resource: repo://tgcall/src/io.rs
generated: { by: "openwiki/0.7.2", at: "2026-12-19T13:49:24.509Z" }
verified:
  - by: openwiki/0.7.2
    at: 2026-12-19T13:49:24.509Z
---

# Testing

All tests are inline `#[cfg(test)]` modules next to the code they test; there
is no `tests/`, `benches/` or `examples/` directory and no CI job that runs
them (the only workflow regenerates this wiki, see
[Build, features and platforms](../operations/build-and-platforms.md)).
There are 80 tests across 25 files of the `rondine` crate, plus one in the
separate `tgcall/` workspace. Test names and messages are mostly in
Italian, matching the code.

## Running

```
cargo test                               # library + TUI modules
cargo test --features whatsapp           # + backend::wa (mod, store, call) + call_audio
cargo test --features gui --bin rondine-gui   # + gui modules
cargo test --features gui,whatsapp       # everything
cargo test --features gui,whatsapp --no-fail-fast   # CHIAMATE.md's full-suite run
```

Feature-gated modules are compiled — and therefore tested — only with their
feature: `backend::wa` (including its `call.rs` test module), `call_audio` and
`call_video` are only reachable with `--features whatsapp`. The GUI tests
(`gui::fonts`, `gui::icons`, `gui::imgcache`, `gui::rec`, `gui::settings`,
`gui::style`) belong to the `rondine-gui` binary target.

The Telegram call engine `rondine-tgcall` is its own workspace
(`tgcall/`, separate Cargo.lock, see [Calls](../features/calls.md)); run its
one test with `cargo test` from inside `tgcall/` — it needs NTgCalls'
prebuilt static libraries, downloaded by the crate's build script.

## What is covered

| File | Tests cover |
| --- | --- |
| `src/i18n.rs` | every `tr(`/`trf!(` literal in `src/` has an English translation with the same number of `{}`, and `locales/en.txt` has no unused entries; `fill` ordering — see [Interface languages](../features/i18n.md) |
| `src/paths.rs` | `sanitize_file_name` (separators, `..`, empty/dot names); `unique_save_path` collisions |
| `src/model.rs` | `fmt_size`, `fmt_secs`, `caption` truncation, `ChatId::own_msg_ids` ranges, `MediaRef` downcasting |
| `src/app.rs` | `pinned_first`; `bump_chat` keeps pinned chats in place |
| `src/links.rs` | `parse_link` formats (t.me, tg://, invites, private posts, service paths); `channel_chat` |
| `src/clipboard.rs` | `uri_list_paths` and percent-decoding |
| `src/loader.rs` | asset pruning: over a size cap, regenerable previews (a `.png` whose original still exists) are dropped before old originals and orphan previews |
| `src/translate.rs` | LLM JSON parsing (`parse_llm`), DeepL target codes |
| `src/sync.rs` | `handle_call` drives `App.call` through the phases: outgoing → ringing → active (with `connected_at`) → muted → ended; a missed-offline call never opens the banner; ended-elsewhere ends with «Risposta su un altro dispositivo» |
| `src/call_audio.rs` | s16le byte ⇄ sample round trip; the synthesized ringtone cycles start audible and end in silence (both `RingKind`s); a local, network-free loopback: ffmpeg generates a 440 Hz sine as a fake microphone, `CallAudio::from_commands` feeds 960-sample frames through the channels into a file sink (`suoneria_ha_tono_e_silenzio`, `loopback_locale_frame_da_960_campioni`; skipped when ffmpeg is absent) |
| `src/call_video.rs` | `i420_to_rgba` (white and pure red, rejects odd sizes); `AuSplitter` cuts Annex-B access units at the type-9 delimiter even across pipe-sized chunks; a local encode/decode round trip: ffmpeg encodes a `testsrc` clip as H.264 baseline with `aud=1`, the splitter's access units go into a real `Decoder` and a 64×64 RGBA frame comes out, cleared on drop (skipped without ffmpeg or libx264) |
| `src/backend/tg/mod.rs` | `ChatId` ↔ `PeerId` round trip (incl. self user and channels matching `links::channel_chat`), `ChatRef` carries the access hash, `normalize_phone` cases, `call_label`/`clock` strings for outgoing/incoming/missed/busy/failed calls |
| `src/backend/tg/call.rs` | the JSON relay toward `rondine-tgcall`: `server()` maps WebRTC and reflector `PhoneConnection` values (base64 `peer_tag`, `turn` flag only for WebRTC), `proto()` builds `PhoneCallProtocol` from JSON |
| `src/backend/tg/settings.rs` | privacy `classify` (base + exceptions), `rebuild` keeps exceptions when the base changes, folder `contains` (groups/muted/manual exclusion), per-dialog-type notification defaults |
| `src/backend/wa/mod.rs` | protobuf → `StoredMsg` for text, replies and photos (media survives round trip); reactions/protocol messages are not rows; whatsapp-rust SQLite storage opens and reopens next to libsql (`#[tokio::test]`) |
| `src/backend/wa/store.rs` | stable chat ids above Telegram ranges, `WA_STATUS` matches `chat_id_of(STATUS_JID)`, 24 h status pruning, contacts merged across `@lid`/phone JIDs, a @lid↔phone link merges dialogs, messages and unread counts and survives reopening, new people get a chat id without dirtying the dialog list, `with_mentions` (mentions written as contact names; unknown numbers, short numbers and e-mail addresses left alone), insert id assignment/dedup/reload from disk in date order, update of message and preview (deleted messages), dialog ordering and names, a pin set on a @lid JID survives linking and save/reload |
| `src/backend/wa/call.rs` | `opus_dentro_mlow_diventa_audio` (in `mod opus_tests`): `decode_foreign` turns Opus packets — first as an MLOW «escape», then plain Opus — from a `WaOpusEncoder::new_mlow_escape` stream back into audible 960-sample PCM frames, the same path the call watcher uses for `WaCallEvent::ForeignAudio` from official apps |
| `src/sixel.rs` | PNG → sixel encoding, missing file, rewritten-cell detection, wide characters, last-row rule, LRU eviction — see [Terminal graphics](../frontends/terminal-graphics.md) |
| `src/view.rs` | compose growth, labels, URL detection and wrapping, long-word wrapping, timezone formatting, message meta lines, reply quotes with cache/deleted fallbacks |
| `src/gui/settings.rs` | each style keeps its own theme; save/load round trip (style, themes, favorites, font, weight, text scale) incl. legacy `tema = rtete` values and non-numeric fallbacks; low-power mode overrides media prefs without touching user settings; theme code round trips (`telegram_chiaro`, `unigram`) |
| `src/gui/fonts.rs` | normal/bold weight pick the closest available system weight, nothing when none exist |
| `src/gui/icons.rs` | every built-in icon produces valid SVG and its enum index matches its position in `Icon::ALL` |
| `src/gui/imgcache.rs` | `decode` downscales oversized images to `MAX_SIDE` with the aspect kept, `handle` serves the first read from disk (a `Path` handle) and later reads from the in-memory RGBA cache |
| `src/gui/rec.rs` | voice-note recording end to end via ffmpeg (silently skipped when ffmpeg is absent): Opus output with wave data resample/pack/unpack like Telegram does it; cancelled or failed recordings leave no file |
| `src/gui/style.rs` | `fs()` applies the global text scale |
| `tgcall/src/io.rs` | `shrink_i420` halves a 640×480 I420 frame to 320×240 keeping Y/U/V planes (separate workspace, own `cargo test`) |

## Test environment notes

- Filesystem tests write under `std::env::temp_dir()` with the process id in
  the directory name and clean up afterwards (paths, WhatsApp store and
  storage, image cache, settings, recording, loopback file).
- The local-media tests (`loopback_locale_frame_da_960_campioni`,
  `codifica_e_decodifica_in_locale`, `registra_ferma_e_lascia_un_opus`) shell
  out to `ffmpeg` and quietly pass when it is not installed; the loopback test
  also needs nothing else — no PipeWire, no real microphone, no network —
  because it drives `CallAudio::from_commands` with synthetic commands
  (ffmpeg sine generator → `cat` into a temp file).
- `salva_e_rilegge_stile_temi_e_preferite` sets `XDG_CONFIG_HOME` for the whole
  test process to redirect `gui.conf` to a temp directory; because that
  variable is process-wide, the test takes a mutex so tests that change it do
  not run in parallel.
- The i18n test reads source files from `CARGO_MANIFEST_DIR/src` at test time,
  so it must run from a checkout that includes the sources. It scans every
  `.rs` file except `i18n.rs` itself, so call strings passed to `tr(`/`trf!(`
  anywhere in the code — including `backend/wa/call.rs` — must already have
  their `locales/en.txt` entry.

## Not covered

No automated tests exercise network behaviour (grammers or whatsapp-rust
against real servers), the dispatcher loops, `sync::handle_response` /
`handle_live` (only `handle_call` is tested), `loader.rs` asset conversion,
the TUI event loop and input handling in `events.rs`, kitty output, most iced
views and animation/marks/net helpers, notifications or external tools (mpv/
ffplay, wl-clipboard, xdg-open, hyprctl), or real PipeWire/PulseAudio and
`rondine-tgcall` subprocess interaction. Changes there need manual
verification by running the binaries (see [Quickstart](../quickstart.md)).
