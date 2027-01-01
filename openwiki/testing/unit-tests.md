---
type: testing
title: Unit Tests
description: Where Rondine's tests live, what each inline test module covers, how the tgcall/prova_locale.py harness and the real-archive migration test work, how to run everything per feature combination, and which areas have no automated tests.
tags: [testing, cargo-test, unit-tests, features, coverage, tgcall]
verified:
  - by: openwiki/0.7.2
    at: 2027-01-01T16:20:42.512Z
sources:
  - id: openwiki-source-9fec9d1af408501c9c455161
    resource: repo://src/app.rs
  - id: openwiki-source-497a94ba1603b43ed5429046
    resource: repo://src/backend/tg/call.rs
  - id: openwiki-source-1317db6898e1cf0daa186e3d
    resource: repo://src/backend/tg/mod.rs
  - id: openwiki-source-25d2ea0da75fe281c2b01572
    resource: repo://src/backend/tg/settings.rs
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
  - id: openwiki-source-06a022ed9cbdaa6253701d5b
    resource: repo://src/gui/anim.rs
  - id: openwiki-source-6b228622f1f9b7bfe3586413
    resource: repo://src/gui/imgcache.rs
  - id: openwiki-source-1e36210a5b2a6b320c184aec
    resource: repo://src/gui/popover.rs
  - id: openwiki-source-73d3b88eef9cdf3ebbf1dd27
    resource: repo://src/gui/settings.rs
  - id: openwiki-source-2fffef48866c038e8594cf6c
    resource: repo://src/gui/shortcode.rs
  - id: openwiki-source-f49ad8bfdc46902545ddf2aa
    resource: repo://src/gui/ui.rs
  - id: openwiki-source-63bd149059b1e9f63769905a
    resource: repo://src/i18n.rs
  - id: openwiki-source-b9e8f1a85370799355eaada6
    resource: repo://src/updates.rs
  - id: openwiki-source-571998b1877b0f8daf274c97
    resource: repo://src/view.rs
  - id: openwiki-source-a95980b7b00ec1cc6b92e799
    resource: repo://tgcall/prova_locale.py
  - id: openwiki-source-18bde6b8011c589445fce9b2
    resource: repo://tgcall/src/io.rs
generated: { by: "openwiki/0.7.2", at: "2027-01-01T16:20:42.512Z" }
---

# Unit Tests

All tests are inline `#[cfg(test)]` modules next to the code they test; there
is no `tests/`, `benches/` or `examples/` directory and no CI job that runs
them (the only workflow regenerates this wiki, see
[Build, features and platforms](../operations/build-and-platforms.md)). Test
names and messages are mostly in Italian, matching the code. On top of the
inline modules there are two out-of-band checks: the local call harness
`tgcall/prova_locale.py` and the ignored real-archive migration test
`archivio_vero_si_aggiorna`.

## Running

```
cargo test                               # library + TUI modules
cargo test --features whatsapp           # + backend::wa (mod, store)
cargo test --features gui --bin rondine-gui   # + gui modules
cargo test --features gui,whatsapp       # everything
```

Feature-gated modules are compiled — and therefore tested — only with their
feature. The GUI tests (`gui::anim`, `gui::fonts`, `gui::icons`,
`gui::imgcache`, `gui::popover`, `gui::rec`, `gui::settings`,
`gui::shortcode`, `gui::style`, `gui::ui::media_tests`) belong to the
`rondine-gui` binary target.

Some tests are opt-in with `#[ignore]` because they need a resource the test
machine may not have:

```
cargo test --features whatsapp -- --ignored archivio_vero   # real WhatsApp archive copy (RONDINE_PROVA_DB)
cargo test -- --ignored filtro_vero_si_accende_e_si_spegne  # PipeWire echo-cancel filter
cargo test -- --ignored indice_vero                          # live crates.io index check
```

Tests that shell out to `ffmpeg` (call loopback, H.264 round trip, sticker
decoding, voice recording) return early when ffmpeg is absent instead of
failing.

## What is covered

| File | Tests cover |
| --- | --- |
| `src/i18n.rs` | every `tr(`/`trf!(` literal in `src/` has an English translation with the same number of `{}`, and `locales/en.txt` has no unused entries; `fill` ordering — see [Interface languages](../features/i18n.md) |
| `src/paths.rs` | `sanitize_file_name` (separators, `..`, empty/dot names); `unique_save_path` collisions |
| `src/model.rs` | `fmt_size`, `fmt_secs`, `caption` truncation, `ChatId::own_msg_ids` ranges, `MediaRef` downcasting |
| `src/app.rs` | sender avatars requested once per `photo_id`; optimistic reactions restored when the server rejects; per-chat drafts stashed/restored (a half-sent edit never becomes a draft); `merge_page` re-stitches history when rows are missing or arrive live; `pinned_first`; `bump_chat` keeps pinned chats in place |
| `src/links.rs` | `parse_link` formats (t.me, tg://, invites, private posts, service paths); `channel_chat` |
| `src/clipboard.rs` | `uri_list_paths` and percent-decoding |
| `src/translate.rs` | LLM JSON parsing (`parse_llm`), DeepL target codes |
| `src/updates.rs` | semver comparison (`newer`, incl. prerelease ordering), index parsing that skips yanked/HTML rows, update news announced once and surviving restart; ignored `indice_vero` hits the real index |
| `src/call_audio.rs` | PipeWire echo-cancel filter lifecycle (ignored, needs PipeWire); only Rondine's own stale filter modules are removed; i16/bytes PCM round trip; ringtone PCM has tone then silence; local ffmpeg loopback through `CallAudio::from_commands` with 960-sample frames (skipped without ffmpeg) |
| `src/call_video.rs` | I420 → RGBA conversion (white, red, odd-size rejection); quarter-turn rotation; H.264 access-unit splitting at the delimiter; local ffmpeg encode → decode into a `Decoder` slot (skipped without ffmpeg) |
| `src/backend/tg/mod.rs` | home DCS key not re-derived (`dcs_to_renew`); `ChatId` ↔ `PeerId` round trip (incl. self user and channels matching `links::channel_chat`); `ChatRef` carries the access hash; `normalize_phone` cases; call label/duration strings (`call_label_tests`) |
| `src/backend/tg/settings.rs` | privacy base + exceptions classification (`classify`), rebuilding rule order for all/contacts/none, chat-folder membership (muted/hand-excluded/1:1), per-type notification defaults |
| `src/backend/tg/call.rs` | WebRTC/reflector server JSON shape (`server`), `PhoneCallProtocol` built from the helper's protocol reply |
| `src/backend/wa/mod.rs` | protobuf → `StoredMsg` for text, replies and photos (media survives round trip); reactions/protocol messages are not rows; whatsapp-rust SQLite storage opens and reopens next to libsql (`#[tokio::test]`); `keep_old_db` backup copy taken once; ignored `archivio_vero_si_aggiorna` — see below |
| `src/backend/wa/store.rs` | avatar files known after restart without creating chats (`foto_di_chi_scrive_nei_gruppi`), stable chat ids above Telegram ranges, `WA_STATUS` matches `chat_id_of(STATUS_JID)`, 24 h status pruning, contacts merged across `@lid`/phone JIDs, new people get a chat id without dirtying the dialog list, `with_mentions` (mentions written as contact names; unknown numbers, short numbers and e-mail addresses left alone), insert id assignment/dedup/reload from disk, update of message and preview, dialog ordering and names, pin made on a `@lid` JID surviving the link, save and reload |
| `src/backend/wa/call.rs` | Opus inside MLOW escape decoding back to audible PCM (`opus_dentro_mlow_diventa_audio`); phone-rotated video correction (`telefono_girato_si_raddrizza`) |
| `src/sixel.rs` | PNG → sixel encoding, missing file, rewritten-cell detection, wide characters, last-row rule, LRU eviction — see [Terminal graphics](../frontends/terminal-graphics.md) |
| `src/view.rs` | compose growth, labels, URL detection and wrapping, long-word wrapping, timezone formatting, message meta lines, reply quotes with cache/deleted fallbacks |
| `src/gui/settings.rs` | mutually exclusive env marks (`alone_ed_etichetta_si_escludono`); each style keeps its own theme; save/load round trip (style, themes, favorites, font, weight, text scale) incl. legacy `tema = rtete` values and non-numeric fallbacks; low-power mode overrides media prefs without touching user settings; theme code round trips (`telegram_chiaro`, `unigram`) |
| `src/gui/fonts.rs` | normal/bold weight pick the closest available system weight, nothing when none exist |
| `src/gui/icons.rs` | every built-in icon produces valid SVG and its enum index matches its position in `Icon::ALL` |
| `src/gui/imgcache.rs` | avatar preload makes the first `thumb()` hit memory; `decode` downscales and the cache promotes `Handle::Path` to RGBA |
| `src/gui/popover.rs` | the popup covers its anchor button and stays inside the viewport in all four edge cases |
| `src/gui/rec.rs` | voice-note recording end to end via ffmpeg (silently skipped when ffmpeg is absent): Opus output with live wave data plus wave resample/pack/unpack like Telegram does it; cancelled or failed recordings leave no file |
| `src/gui/shortcode.rs` | `:name:` emoji suggestions in English and Italian, no interference with normal text, `:heart:` conversion on the closing colon, suggestion accept/step navigation, Italian table entries exist in the `emojis` crate |
| `src/gui/style.rs` | `fs()` applies the global text scale |
| `src/gui/ui.rs` | `media_box` sizing keeps aspect ratio with min/max clamps |

## External harness: tgcall/prova_locale.py

<!-- openwiki: broken internal link [../tgcall/prova_locale.py] file "../tgcall/prova_locale.py" does not exist. Fix the href or restore the target, then delete this comment. -->
[`tgcall/prova_locale.py`](../tgcall/prova_locale.py) is a Python script that
starts two local `rondine-tgcall` helpers (the out-of-process media engine
described in [Telegram Call Helper](../integrations/telegram-call-helper.md))
and makes them call each other on the same machine — Telegram is not involved
and nobody is actually called. It exploits the helper's test hooks: the
`RONDINE_TGCALL_MIC`, `RONDINE_TGCALL_SPK` and `RONDINE_TGCALL_CAM`
environment variables replace the real microphone, speaker and webcam with
`sh -c` commands (`tgcall/src/io.rs`), here ffmpeg sine tones and a `testsrc`
video.

The script drives the JSON-lines protocol directly: it relays `signaling`
events between the two sides, runs the Diffie-Hellman key exchange
(`create`, `init_exchange`, `exchange_keys`), connects P2P, turns video on,
and after a set number of seconds checks each side: audio must arrive (measured
from the bytes `cat` wrote to a `.raw` file) and video frames must arrive in
both directions (`remote` slot counts). It exits 0 only when both sides saw
sound and video the whole way; recordings and logs stay in a temp directory
for diagnosis. Usage: `prova_locale.py [binary] [seconds]`.

## Not covered

No automated tests exercise network behaviour (grammers or whatsapp-rust
against real servers), the dispatcher loops, `sync::handle_response` /
`handle_live`, `loader.rs` asset conversion, the TUI event loop and input
handling in `events.rs`, kitty output, most iced views and animation internals,
notifications or external tools (mpv/ffplay, wl-clipboard, xdg-open,
hyprctl). Changes there need manual verification by running the binaries (see
[Quickstart](../quickstart.md)) or, for the Telegram call engine,
`tgcall/prova_locale.py`.

The one bridge into the real world is `archivio_vero_si_aggiorna` in
`src/backend/wa/mod.rs`: after a `whatsapp-rust` version bump it verifies a
copy of a real paired archive still opens and keeps its device
(`RONDINE_PROVA_DB=/percorso/copia.db cargo test --features whatsapp -- --ignored
archivio_vero`). It is `#[ignore]`d by default because it wants a copy of a
genuine archive, never a production one.
