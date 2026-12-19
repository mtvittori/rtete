---
type: feature-reference
title: Voice and video calls
description: Rondine's 1:1 calling system — WhatsApp VoIP through whatsapp-rust (MLOW PCM plus Opus-in-MLOW decoding, H.264 video via ffmpeg), Telegram calls with MTProto signaling in the backend and the separate LGPL rondine-tgcall engine side-car, the shared CallAudio/CallEvent plumbing, the GUI call banner, and the calls.log diagnostic register.
tags: [calls, voip, whatsapp, telegram, audio, video, subprocess-isolation]
verified:
  - by: openwiki/0.7.2
    at: 2026-12-19T13:49:24.509Z
sources:
  - id: openwiki-source-651d1fb6c9e49916a916ab51
    resource: repo://Cargo.toml
  - id: openwiki-source-a0fd0d32b0edacde0abe4c70
    resource: repo://CHIAMATE.md
  - id: openwiki-source-497a94ba1603b43ed5429046
    resource: repo://src/backend/tg/call.rs
  - id: openwiki-source-911ac49ed677c25780a954d6
    resource: repo://src/backend/tg/live.rs
  - id: openwiki-source-52b2e9fac92c4d8e41db7b04
    resource: repo://src/backend/tg/worker.rs
  - id: openwiki-source-a9945ce5fb83420d7891467c
    resource: repo://src/backend/wa/call.rs
  - id: openwiki-source-5282e29a55d4c3315601bfa7
    resource: repo://src/backend/wa/live.rs
  - id: openwiki-source-ad99572f7cef762aa709bf14
    resource: repo://src/call_audio.rs
  - id: openwiki-source-fe93d2e8d591018f89504bae
    resource: repo://src/call_video.rs
  - id: openwiki-source-f985e52353b94464277d2b2d
    resource: repo://src/gui/main.rs
  - id: openwiki-source-f57a68e955fb9bbaf4aac2fd
    resource: repo://src/gui/net.rs
  - id: openwiki-source-f49ad8bfdc46902545ddf2aa
    resource: repo://src/gui/ui.rs
  - id: openwiki-source-cc76cc07825d7eb399a2b402
    resource: repo://src/model.rs
  - id: openwiki-source-8b9177c16218108d4b93861c
    resource: repo://src/send.rs
  - id: openwiki-source-5b1fad98f7b3082039d72750
    resource: repo://src/sync.rs
  - id: openwiki-source-c2dacd6fc53516f2d6455aff
    resource: repo://tgcall/Cargo.toml
  - id: openwiki-source-991c8e973c8423110bc43e88
    resource: repo://tgcall/install.sh
  - id: openwiki-source-18bde6b8011c589445fce9b2
    resource: repo://tgcall/src/io.rs
  - id: openwiki-source-1ba7a6ecbdeef95aa73975e1
    resource: repo://tgcall/src/main.rs
generated: { by: "openwiki/0.7.2", at: "2026-12-19T13:49:24.509Z" }
---

# Voice and video calls

Rondine can place and receive 1:1 voice calls — and, on both services, video
calls — from inside the desktop app. The implementation was delivered by
`CHIAMATE.md`, which also records the operational rules around it (no group
calls without a live test partner, WhatsApp is an unofficial client whose
account may be suspended, no echo cancellation so headphones are advised).
Two very different back-ends sit behind one neutral model:

- **WhatsApp** uses `whatsapp-rust` 0.7 compiled with the `voip-mlow` and
  `voip-libopus` features ([Cargo.toml](../../Cargo.toml)); media runs as PCM
  16 kHz mono over channels, and remote video arrives as H.264 access units.
- **Telegram** does its own MTProto signaling in
  `src/backend/tg/call.rs` while all audio, DH crypto
  and WebRTC happen inside a *separate program*, `rondine-tgcall`, built from
  the `tgcall/` crate against NTgCalls.

Related: [Architecture overview](../architecture/overview.md),
[Request/response protocol](../architecture/request-response-protocol.md),
[GUI](../frontends/gui.md),
[Voice recording and local transcription](speech-recording-and-transcription.md)
(the microphone-sharing constraint below).

## Request/response flow

The GUI never touches a call manager directly. Like every other action it
sends a `Request` variant to the active environment's worker and consumes
`Response` values applied to the shared `App`:

- `Request::CallStart { peer_ref, peer, peer_name, video }`, `CallAccept { id }`,
  `CallReject { id }`, `CallHangup`, `CallMute(bool)`, `CallVideo(bool)`
  (`src/send.rs`). `video: true` only records intent: the webcam turns on once
  the call reaches `CallPhase::Active` (the GUI stores `want_video` and fires
  `Msg::CallVideo` itself).
- The workers dispatch straight into the per-service call managers:
  `src/backend/wa/worker.rs` → `WaCalls`, `src/backend/tg/worker.rs` →
  `TgCalls`, each spawned on the runtime.
- Inbound events travel the other way as `Response::Call(CallEvent)`, applied
  to `App.call: Option<CallInfo>` by `handle_call` in `src/sync.rs`.

`Msg::Call*` handling in `src/gui/main.rs` adds the UI-side invariants: starting
a call aborts any voice message being recorded (there is only one microphone),
group/broadcast/status chats are rejected locally with
«le chiamate di gruppo non sono ancora supportate», and accept/reject/hangup/quit
clear the ringing sound and the desktop call notification.

## Neutral model types (`src/model.rs`)

One state machine serves both services:

- `CallPhase`: `Incoming` (banner with Rispondi/Rifiuta) → `Outgoing` →
  `Ringing` (peer device ringing) → `Active` (audio flowing) →
  `Ended(String reason)` shown briefly.
- `CallInfo` holds the backend call id, peer identity, `video` flag, phase,
  `connected_at`/`ended_at` timestamps, `muted`, verification `emojis`
  (Telegram fingerprint check), and the `video_on` / `video_asked` flags. Its
  helpers encode the important invariants: `is_live()` for «not ended» and
  `uses_mic()` (Outgoing/Ringing/Active) so the chat panel knows a call owns the
  microphone.
- `CallEvent` is the backend→app vocabulary: `Incoming`, `Outgoing`, `Ringing`,
  `Active`, `Muted`, `Emojis`, `Video`, `VideoRequest`, `Ended`, `Missed`,
  `EndedElsewhere`, `Error`.

`handle_call` in `src/sync.rs` keeps `App.call` consistent: an incoming offer
never replaces a live call (it degrades to a status line), `Missed` on an
already-closed call must not open the banner («una chiamata persa offline non
deve aprire il banner»), and `Ended`/`EndedElsewhere`/`Error` stamp
`ended_at` so the banner fades after a few seconds. Unit tests cover the full
outgoing cycle and the missed/answered-elsewhere edge cases.

## WhatsApp voice and video (`src/backend/wa/call.rs`)

`WaCalls` keeps at most one `active` call plus a map of `ringing` offers, gated
by a `starting` atomic so two simultaneous starts cannot double-open devices.
Outgoing calls refuse `@g.us` groups and the status JID up front; accepting or
rejecting an incoming offer drives `client.voip().accept(...)` /
`reject(...)`, and hangup sends `<terminate>` before dropping the local media.
Inbound signals land in `on_incoming_event`/`on_missed`/`on_ended_elsewhere`,
called from the event bus match in `src/backend/wa/live.rs`; a WebSocket drop
drains all pending offers as `Connessione interrotta`.

Audio wiring comes from `src/call_audio.rs::CallAudio::start()`: it spawns
`pw-cat` (PipeWire) or falls back to `parecord`/`pacat` (PulseAudio) and hands
the engine `mic_rx`/`spk_tx` channels of 960-sample (60 ms) `Vec<i16>` frames.
Official WhatsApp apps often send plain Opus even inside MLOW; the watcher task
decodes those `WaCallEvent::ForeignAudio` packets itself with a
`WaOpusDecoder` — first trying the MLOW-escape wrapper, then raw Opus
(`decode_foreign`, tested by `opus_dentro_mlow_diventa_audio`) — because
without this the mic-to-speaker path went silent in real testing. A dedicated
watcher task guarantees that whichever end closes first, `CallAudio` is dropped
exactly once and exactly one `Ended` event is emitted; network failures
(relay allocate timeouts, format mismatch) surface as readable reasons.

Video rides the same handle: `set_video(true)` starts a local `Camera`
(webcam) plus a `Decoder` for the peer stream, wired by a small bridge task
that drops old frames rather than accumulating latency (`try_send`); turning
video on when the peer asked counts as accepting, which is why a
`VideoUpgradeToken` is stored on the request. Peer upgrade requests arrive as
`VideoState::UpgradeRequest` and become `CallEvent::VideoRequest` («Accetta
video» button); the peer switching off clears the remote slot.

On shutdown, `net::shutdown_calls()` (`src/gui/net.rs`) blocks up to 600 ms on
`wa::call::hangup_active()` so the final `<terminate>` still leaves and the
microphone dies with the process.

### End-to-end WhatsApp flow

```mermaid
sequenceDiagram
    participant UI as GUI Msg CallStart
    participant W as wa worker
    participant C as WaCalls
    participant L as whatsapp-rust voip
    participant A as CallAudio pw-cat

    UI->>W: Request CallStart peer video
    W->>C: start_call(jid)
    C->>A: spawn mic and speaker processes
    C->>L: client.voip().call(peer).audio(mic_rx spk_tx).start()
    L-->>C: CallHandle
    C->>UI: Response Call Outgoing
    alt inbound Offer action
        L-->>C: Event IncomingCall
        C->>UI: Response Call Incoming (banner squilla)
        UI->>C: accept_call(id) via CallAccept
        C->>A: spawn mic and speaker processes
        C->>L: voip().accept(incoming).audio().start()
    end
    loop until ended
        L-->>C: CallEvent ForeignAudio Opus
        C->>A: decode to PCM, try_send spk_tx
    end
    C->>UI: Response Call Active or Ended
    Note over C,A: watcher drop releases CallAudio, mic dies with Rondine
```

Caption: WhatsApp call lifecycle from button press through `wa/call.rs` to the
PCM audio processes, including Opus-in-MLOW decoding of foreign audio.

## Telegram calls (`src/backend/tg/call.rs` + `tgcall/`)

grammers has no call support, so Rondine implements the MTProto half itself,
following <https://core.telegram.org/api/end-to-end/video-calls>:
`getDhConfig` → engine `init_exchange` (produces `g_a_hash` when calling, `g_b`
when accepting) → `requestCall` / `acceptCall` → on `updatePhoneCallAccepted`
finish the exchange and `confirmCall` → on the final `phoneCall` connect the
engine to the returned RTC servers. Relayed payloads go through
`sendSignalingData` / `updatePhoneCallSignalingData`, both directions
transparently. `src/backend/tg/live.rs` routes only
`Update::PhoneCall` and `Update::PhoneCallSignalingData` (via
`TgCalls::is_call_update`) to this manager instead of the generic `Live` event
stream. As on WhatsApp there is one call at a time; an offer during a live call
is answered with `DiscardCall(Busy)`.

The heavy lifting is delegated to a subprocess. `Helper` (`src/backend/tg/call.rs`)
spawns `rondine-tgcall` — looked up next to the Rondine executable or in `PATH`
— with piped stdin/stdout and stderr appended to `calls.log`. Commands are JSON
lines `{"id":N,"op":"…",…}`; replies carry the same `id` with `"ok"` plus data
or `"err"`, correlated through a `oneshot` map with a 20-second timeout; engine
events (no `id`) include `signaling`, `state`, `video`, and a synthetic `exit`.
All binary material (DH parameters, keys, signaling bytes, I420 pixels) travels
base64-encoded. `TgCalls` maps engine events back to protocol actions: engine
`signaling` → `SendSignalingData`, `state connected` →
`CallEvent::Active` plus the encryption-emoji fingerprint check, `failed`/
`timeout`/`closed` → discard with a localized reason, subprocess exit mid-call
→ `Ended("motore delle chiamate chiuso")`. Hangup picks the correct server-side
discard reason (`Missed` for an unacknowledged outgoing invite, `Busy` for a
ringing inbound, `Hangup` otherwise).

Inside `tgcall/`, `main.rs` runs NTgCalls on a single-thread LocalSet (its
futures hold `&self`) and answers commands `ping`, `protocol`, `create`,
`video`, `init_exchange`, `exchange_keys`, `connect`, `signaling`, `mute`,
`emojis`, `stop`. Closing stdin makes it stop every call and exit — so a
crashed Rondine kills the microphone automatically. Because WebRTC's internal
audio module failed to open devices on this system, `tgcall/src/io.rs` feeds
NTgCalls with `MediaSource::External`: mic and speaker are again `pw-cat`
processes (48 kHz mono, 10 ms chunks pushed via `send_external_frame`) and the
webcam is an ffmpeg capture in I420 640x480@15; remote camera frames come back
through `on_frames`, shrunk to 320 px and forwarded to Rondine as base64 `video`
events (any third frame doubles as the local preview). `rondine-tgcall
--devices` lists the PipeWire devices it saw and the chosen defaults (via
`pactl`).

### End-to-end Telegram flow

```mermaid
sequenceDiagram
    participant U as GUI
    participant T as tg worker TgCalls
    participant S as Telegram server MTProto
    participant E as rondine-tgcall NTgCalls

    U->>T: Request CallStart user video
    T->>E: spawn helper, op getDhConfig inputs, op create, op init_exchange
    E-->>T: g_a_hash base64
    T->>S: phone.requestCall(g_a_hash)
    S-->>T: PhoneCall waiting or requested
    T->>U: Response Call Outgoing
    Note over T,S: phoneCallAccepted carries g_b from the peer
    T->>E: op exchange_keys(g_b)
    E-->>T: g_a and key_fingerprint
    T->>S: phone.confirmCall(g_a)
    S-->>T: PhoneCall call with servers
    T->>E: op connect(servers versions p2p)
    E-->>T: ev state connected
    T->>E: op emojis
    T->>U: Response Call Active plus Emojis
    loop call duration
        E-->>T: ev signaling base64
        T->>S: phone.sendSignalingData
        S-->>T: updatePhoneCallSignalingData
        T->>E: op signaling
    end
    T->>S: phone.discardCall(reason)
    T->>E: op stop, stdin closes on exit
```

Caption: the caller's path through MTProto signaling in `tg/call.rs` and the
JSON-line command/event protocol toward the `rondine-tgcall` subprocess.

## Shared audio and video plumbing

`src/call_audio.rs` is WhatsApp-side media infrastructure reused conceptually
by both flows: low-latency PCM pipes with bounded channels that prefer dropping
old frames over building delay, `Drop`-based teardown of the spawned audio
processes, and the synthesized ringtone/ringback (`RingKind::Incoming` double
chime, `RingKind::Outgoing` 425 Hz tone) played through yet another short-lived
audio process. The GUI's `sync_ringtone` simply reconciles the desired ringtone
with the current `CallPhase`.

`src/call_video.rs` provides everything visual without putting pixels on any
event channel: two fixed slots (`Remote`, `Local`) of latest `Frame`s guarded by
mutexes, which `call_banner` reads while repainting (the GUI ticks at ~15 fps —
66 ms — whenever a call video is live). `Camera.start` encodes the webcam with
ffmpeg (v4l2 MJPEG in → libx264 baseline 15 fps, `aud=1`) and an `AuSplitter`
cuts the Annex-B stream into one access unit per NAL type-9 delimiter — the
unit whatsapp-rust expects. `Decoder.start` runs ffmpeg the other way (H.264 in,
scaled RGBA square out). Telegram video bypasses these codecs entirely: the
subprocess delivers ready-made downscaled I420 frames via `put_i420`. Tests
cover AU splitting across pipe chunks, a local encode/decode round-trip, and
the I420→RGBA conversion.

## GUI surface (`src/gui/ui.rs`, `src/gui/main.rs`)

Phone and video buttons sit in the chat header next to search and info
(`Msg::CallStart(false)` / `Msg::CallStart(true)`). The `call_banner` pinned
above the right pane renders per phase: Accept/Decline buttons for `Incoming`;
duration clock, mute state and Telegram verification emojis for `Active`; Muto
and Chiudi controls always; a Video button that becomes «Accetta video» when
`video_asked` is set. When video is on, the banner stacks the peer frame large
(420 px) with the local webcam preview small in the corner, reading directly
from the `call_video` slots. Because `Gui::active_call` also looks at the parked
environment, a call stays visible (and the ringtone keeps playing) while the
user browses the other service's chat list.

## Diagnostics: `calls.log`

`call_log()` (`src/call_audio.rs`) appends timestamped lines to
`calls.log` in the data directory (`crate::paths::data_dir()`), restarting the
file once it exceeds 1 MB. It records events, states and counters only — never
keys or audio: WhatsApp call-engine events (truncated to 160 chars), Opus
decode success/error tallies, Telegram command names and engine events, and the
stderr of `rondine-tgcall` (which is piped straight into the same file). It is
the primary debugging register for calls that connect but stay silent or drop,
as documented in `CHIAMATE.md`.

## License and deployment constraints

- NTgCalls is **LGPL-3.0** and bundles C++ WebRTC; CHIAMATE.md forbids linking
  it (or GPL code such as tinyasr used by `asr/`) into the Rondine binary. That
  is why the Telegram engine lives in the standalone `tgcall/` workspace
  (own Cargo.lock, `license = "LGPL-3.0-only"`), installed separately by
  `tgcall/install.sh` into `~/.local/bin/rondine-tgcall`; a missing helper is
  reported as «motore delle chiamate Telegram non installato». A side benefit:
  an NTgCalls crash cannot take Rondine down.
- The ntgcalls build script downloads ~32 MB of prebuilt static libraries from
  GitHub on first compile; warn the user beforehand.
- Calls need `ffmpeg` (WhatsApp video), PipeWire or PulseAudio binaries
  (`pw-cat`, or `parecord`/`pacat`), and a webcam at `/dev/videoN` for video.

## Known limits

From `CHIAMATE.md` and the code:

- No group calls on either service; the GUI and `WaCalls` refuse them.
- No video on Telegram beyond the experimental external-camera frames; an
  incoming WhatsApp *video* offer can only be answered with voice («Videochiamata
  in arrivo (solo voce)»).
- whatsapp-rust 0.7 has issue
  [#1917](https://github.com/oxidezap/whatsapp-rust/issues/1917): outbound 1:1
  video may fail to decode on Android clients; fixed in 0.8, which is the next
  planned upgrade.
- There is no echo cancellation — use headphones.
- One microphone device: starting a call interrupts voice-message recording,
  and calls occupy it exclusively.
