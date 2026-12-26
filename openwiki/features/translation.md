---
type: feature
title: Message translation
description: How Rondine translates chat messages with DeepL or an OpenAI-compatible service (Groq, OpenRouter, Ollama) — configuration file translate.conf (0600), manual translation (GUI 🌐 / TUI Ctrl-G), per-chat auto-translate of incoming messages queued in App.tr_queue, and the Test button.
tags: [translation, deepl, openai, groq, ollama, ureq, auto-translate]
sources:
  - id: openwiki-source-9fec9d1af408501c9c455161
    resource: repo://src/app.rs
  - id: openwiki-source-52b2e9fac92c4d8e41db7b04
    resource: repo://src/backend/tg/worker.rs
  - id: openwiki-source-0a069b3906143584680c8e59
    resource: repo://src/backend/wa/worker.rs
  - id: openwiki-source-5cbf00031a9c6425a5db3350
    resource: repo://src/events.rs
  - id: openwiki-source-f985e52353b94464277d2b2d
    resource: repo://src/gui/main.rs
  - id: openwiki-source-514af1f9d4353b80cbbf634c
    resource: repo://src/paths.rs
  - id: openwiki-source-5b1fad98f7b3082039d72750
    resource: repo://src/sync.rs
  - id: openwiki-source-88bf525ee1897df0d3f5c2db
    resource: repo://src/translate.rs
  - id: openwiki-source-89402e3f86a3a076c01e7039
    resource: repo://src/worker.rs
generated: { by: "openwiki/0.7.2", at: "2026-12-26T14:39:32.325Z" }
verified:
  - by: openwiki/0.7.2
    at: 2026-12-26T14:39:32.325Z
---

# Message translation

Rondine can translate message text with an external network service.
This is independent from the UI's own languages (see
[Interface languages](i18n.md)): a French interface does not imply French
translations, it only supplies the default target language when none is chosen.
Message texts are only sent to the configured service when a translation is
actually requested.

Translation should not be confused with **voice transcription**: ASR speech-to-text
also appears next to message actions, but it runs entirely on-device through the
separate `rondine-asr` subprocess with no network round-trip (see
[Voice recording and local transcription](speech-recording-and-transcription.md)).
Both toggles live in `App` (`translations` vs `transcripts`) and share the same
`Busy → Shown/Hidden` UX pattern, but only translation talks to the network.

## Configuration (`translate::Config`)

| Field | `translate.conf` key | Default |
| --- | --- | --- |
| `provider` (`DeepL` / `OpenAi`) | `servizio = deepl\|openai` | DeepL |
| `deepl_key` | `deepl_chiave` | empty |
| `oa_url` | `openai_url` | `https://api.groq.com/openai/v1` |
| `oa_key` | `openai_chiave` | empty |
| `oa_model` | `openai_modello` | `llama-3.3-70b-versatile` |
| `target` (ISO code, `None` = UI language) | `lingua = auto\|<code>` | auto |
| `auto` (chat ids translated automatically) | `auto = id,id,…` | empty |

The file is `<config>/rondine/translate.conf`, written through `private_file`
(0600 on Unix) inside a directory forced to 0700 by `ensure_private_dir`,
because it contains API keys (see [On-disk storage and paths](../concepts/storage-and-paths.md)).
Both the TUI and GUI read it with `Config::load()` at startup; only the GUI edits
it (*Settings → Translation*: provider, keys, presets, target language, "Test"),
calling `save_translate()` after every change. `save_translate()` also clears
any stale `tr_test` result before saving, and writes the whole file through
`Config::save()`. TUI users edit the file by hand.

`PRESETS` offers three OpenAI-compatible endpoints: Groq, OpenRouter and a local
Ollama (`http://localhost:11434/v1`). `TARGETS` lists twelve target languages.
`target_lang()` falls back to the interface language code (`i18n::lang()`) when
`target` is `None`.

`Config::ready()` is true when DeepL has a key, or the OpenAI provider has a
key or an URL containing `localhost` (Ollama needs no key). If it is false, the
flush loop clears the pending queue and shows a "configure translation" status
instead of failing requests one by one.

## Providers (`translate::translate`)

All HTTP calls are synchronous `ureq` requests with a 25 s global timeout and
HTTP status codes read manually (`http_status_as_error(false)`), so error
bodies become readable messages. They block, which is why the worker always
runs them inside `spawn_blocking`.

**DeepL** — `POST /v2/translate` with `DeepL-Auth-Key`. Keys ending in `:fx`
(free plan) use `api-free.deepl.com`, others `api.deepl.com`. Some targets need
variants (`en`→`EN-US`, `pt`→`PT-BR`, `zh`→`ZH-HANS`). 403, 456 (quota) and 429
map to specific localized messages. The detected source language is returned.

**OpenAI-compatible** — `POST {oa_url}/chat/completions` with an optional
Bearer key, `temperature: 0`, `response_format: json_object`, and a system
prompt asking for `{"source": "<ISO 639-1>", "text": "<translation>"}` while
keeping tone, emojis, links and formatting. Error bodies are parsed for
`error.message`; 401/403 map to "invalid API key" and 429 to retry-later.
`parse_llm` extracts the first `{…}` block (so fenced JSON works) and falls back
to the raw content with an unknown source if the model ignores the format; a
detected `source` is only kept when it is exactly two letters long.

`Translated::same_as(target)` compares the detected source with the requested
target case-insensitively, letting the caller detect "already your language".

## Request flow

```mermaid
sequenceDiagram
    participant U as UI (TUI Ctrl-G or GUI globe button)
    participant A as App state
    participant W as backend worker
    participant S as sync handle_response

    U->>A: toggle_translation(peer, id)
    Note over A: GUI auto toggle sets auto then calls auto_translate for last 20
    Note over A: history load and live NewMessage queue entries with auto true
    A->>A: flush_translations drains tr_queue
    Note over A: not ready means clear queue and status configure translation
    A->>W: Request Translate for each queued text row
    W->>W: Semaphore of 3 permits then spawn_blocking translate
    W-->>S: Response Translated with peer, id, auto, target, res
    alt already in target language
        S->>A: TrState Same, status note only if manual
    else ok
        S->>A: TrState Shown
    else error
        S->>A: remove state and status error, auto off on failure
    end
```

*Caption: from user gesture to displayed translation — queueing in `App`,
dispatch through `worker::translate_job`, and result handling in
`sync::handle_response`.*

- Only non-empty text rows are translated (`App::row_text`). In the TUI,
  `Ctrl-G` picks the cursor-selected text message or the last received one;
  pressing again hides the translation (`Shown` ↔ `Hidden` without a new
  request), while `Busy` presses are ignored. The TUI also warns up front that
  translation must be configured when `Config::ready()` is false. In the GUI,
  the 🌐/"Traduci"/"Originale" action on a message row sends `Msg::Translate`,
  which calls the same `App::toggle_translation`.
- Opening an auto chat queues the last
  `AUTO_TRANSLATE_LAST = 20` incoming, non-empty text messages that have no
  translation state yet: `sync::handle_response` calls `App::auto_translate`
  whenever a `Response::Hist` arrives, and the GUI's *Auto-translate* toggle
  calls it immediately after switching a chat on. Afterwards, live delivery
  keeps feeding the queue: in `sync::handle_live`, each incoming (non-outgoing)
  `Live::NewMessage` for a chat whose auto flag is set **and** whose history is
  already loaded (`app.histories.contains_key(&peer_id)`) is pushed directly
  onto `App.tr_queue` as `(peer_id, row.id, true)` — no matter whether its
  chat window is open, so background chats accumulate translations too.
- The queue is dispatched from both front ends by draining `tr_queue`: the GUI
  calls `App::flush_translations` in `after_change`, the TUI once per frame.
  Each entry becomes `Request::Translate { peer, id, text, cfg, auto }` with
  the message marked `TrState::Busy` first; entries already `Busy` or without
  translatable text are skipped.
- Each backend keeps its own `Semaphore(3)` (`tr_permits`, created in both
  `backend/tg/worker.rs` and `backend/wa/worker.rs`): at most three translations
  run concurrently, so bursts of auto-queued messages stay inside service rate
  limits.
- A failed *automatic* translation disables auto mode for that chat until the
  user turns it back on, so a broken key cannot produce repeated error
  barrages; manual failures just show the status-bar error.
- `Request::TranslateTest` translates the fixed phrase
  `"Hello! This is a test message from Rondine 🙂"` via `worker::translate_test_job`;
  the GUI stores the result in `App.tr_test` and renders it as
  `"<text> (SRC → TGT)"` when the source language was detected.

Per-message states live in `TrState` (`Busy` / `Shown` / `Hidden` / `Same`) and
are detailed in [App state and sync](../architecture/app-state-and-sync.md).

## Tests

`translate.rs` tests `parse_llm` (fenced JSON extraction, plain-text fallback
with `source = None`, case-insensitive `same_as`) and the DeepL target-code
mapping (`codici_deepl`).
