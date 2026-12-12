---
type: feature
title: Message translation
description: How Rondine translates chat messages with DeepL or an OpenAI-compatible service (Groq, OpenRouter, Ollama) — configuration file, test sentence, manual toggle versus per-chat automatic translation, worker dispatch and rate limiting.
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
  - id: openwiki-source-5b1fad98f7b3082039d72750
    resource: repo://src/sync.rs
  - id: openwiki-source-88bf525ee1897df0d3f5c2db
    resource: repo://src/translate.rs
  - id: openwiki-source-89402e3f86a3a076c01e7039
    resource: repo://src/worker.rs
generated: { by: "openwiki/0.7.2", at: "2026-12-12T01:08:11.487Z" }
verified:
  - by: openwiki/0.7.2
    at: 2026-12-12T01:08:11.487Z
---

# Message translation

Rondine can translate incoming message text with an external network service.
This is independent from the UI's own languages (see
[Interface languages](i18n.md)): a French interface does not imply French
translations, it only supplies the default target language when none is chosen.
Message text leaves the machine only when a translation is actually requested
(README "Traduzione dei messaggi").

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

The file is `<config>/rondine/translate.conf`, saved with `private_file`
(0600) inside a 0700 directory because it contains API keys (see
[On-disk storage and paths](../concepts/storage-and-paths.md)). Both the TUI
and GUI read it with `Config::load()` at startup; only the GUI edits it
(*Settings → Translation*: provider, keys, presets, target language, "Test"),
calling `save_translate()` after every change. TUI users edit the file by hand.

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

<!-- openwiki: mermaid parse failed and this diagram was converted to a text fence so it does not break rendering. Fix the diagram source and restore the mermaid fence. Parser error: Parse error on line 20: ...e, status error;<br/>if auto -> set_auto Expecting 'NEWLINE', ',', '()', 'SOLID_OPEN_ARROW', 'DOTTED_OPEN_ARROW', 'SOLID_ARROW', 'SOLID_ARROW_TOP', 'SOLID_ARROW_BOTTOM', 'STICK_ARROW_TOP', 'STICK_ARROW_BOTTOM', 'SOLID_ARROW_TOP_DOTTED', 'SOLID_ARROW_BOTTOM_DOTTED', 'STICK_ARROW_TOP_DOTTED', 'STICK_ARROW_BOTTOM_DOTTED', 'SOLID_ARROW_TOP_REVERSE', 'SOLID_ARROW_BOTTOM_REVER -->
```text
sequenceDiagram
    participant U as UI (TUI Ctrl-G / GUI 🌐)
    participant A as App state
    participant W as backend worker
    participant S as sync handle_response

    U->>A: toggle_translation(peer, id)
    Note over A: GUI auto toggle -> set_auto +<br/>auto_translate(peer, 20)
    Note over A: history load / live NewMessage<br/>queue (peer, id, auto=true)
    A->>A: flush_translations drains tr_queue
    Note over A: not ready -> clear queue,<br/>status "configure translation"
    A->>W: Request::Translate for each queued text row
    W->>W: Semaphore(3) permit, spawn_blocking translate
    W-->>S: Response::Translated { peer, id, auto, target, res }
    alt already in target language
        S->>A: TrState::Same (status note only if manual)
    else ok
        S->>A: TrState::Shown
    else error
        S->>A: remove state, status error;<br/>if auto -> set_auto(peer, false)
    end
```

*Caption: from user gesture to displayed translation — queueing in `App`,
dispatch through `worker::translate_job`, and result handling in
`sync::handle_response`.*

- Only non-empty text rows are translated (`App::row_text`). In the TUI,
  `Ctrl-G` picks the cursor-selected text message or the last received one;
  pressing again hides the translation (`Shown` ↔ `Hidden` without a new
  request), while `Busy` presses are ignored.
- Opening an auto chat or turning auto on queues the last
  `AUTO_TRANSLATE_LAST = 20` incoming, non-empty text messages that have no
  translation state yet (`App::auto_translate`); afterwards, new incoming
  messages in auto chats with a loaded history are pushed straight into
  `tr_queue` by `sync::handle_live`.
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
