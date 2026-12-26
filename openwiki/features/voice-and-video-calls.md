---
type: feature
title: Voice and video calls
description: How Rondine places and receives 1:1 voice and video calls — WhatsApp calls in-process via whatsapp-rust VoIP, Telegram calls through the separate LGPL rondine-tgcall side-car driven by MTProto signaling, with shared ffmpeg/pw-cat audio and video engines and a GUI call banner.
tags: [calls, voip, whatsapp, telegram, audio, video, ffmpeg, pipewire, ntgcalls]
verified:
  - by: openwiki/0.7.2
    at: 2026-12-26T14:39:32.325Z
sources:
  - id: openwiki-source-651d1fb6c9e49916a916ab51
    resource: repo://Cargo.toml
  - id: openwiki-source-a0fd0d32b0edacde0abe4c70
    resource: repo://CHIAMATE.md
  - id: openwiki-source-9fec9d1af408501c9c455161
    resource: repo://src/app.rs
  - id: openwiki-source-497a94ba1603b43ed5429046
    resource: repo://src/backend/tg/call.rs
  - id: openwiki-source-911ac49ed677c25780a954d6
    resource: repo://src/backend/tg/live.rs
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
  - id: openwiki-source-48687865d2b2f75166f12010
    resource: repo://tgcall/src/video.rs
generated: { by: "openwiki/0.7.2", at: "2026-12-26T14:39:32.325Z" }
---

# Voice and video calls

Rondine supports 1:1 voice calls on both WhatsApp and Telegram, plus video on
both (per `CHIAMATE.md`, the design log; Telegram video is implemented and
locally tested but not yet exercised on real accounts). The two services take
fundamentally different routes:

- **WhatsApp** calls run **in-process** through the VoIP features of the
  already-linked `whatsapp-rust` 0.7 crate (`src/backend/wa/call.rs`).
- **Telegram** calls keep only MTProto signaling in Rondine
  (`src/backend/tg/call.rs`); audio, Diffie-Hellman key exchange and WebRTC
  live inside a **separate process**, `rondine-tgcall` (folder `tgcall/`),
  built on the LGPL-3.0 [NTgCalls](https://github.com/pytgcalls/ntgcalls)
  engine, which Rondine talks to with JSON lines over stdin/stdout.

All of the plumbing is expressed in the shared request/response protocol
(see [Request/Response protocol](../architecture/request-response-protocol.md));
this page covers the call-specific parts.

## Model types and request/response plumbing

The call state machine lives in `src/model.rs`:

- `CallPhase` — `Incoming` (ringing locally), `Outgoing` (invitation sent),
  `Ringing` (the peer's device is ringing), `Active`, or `Ended(reason)`
  (shown briefly with a human-readable cause).
- `CallInfo` — one current call in `App` (`src/app.rs` field `call`): call id,
  peer, phase, `connected_at`/`ended_at` instants, `muted`, `emojis`
  (Telegram encryption-verification emoji), `video_on` and `video_asked`.
  `uses_mic()` reports whether the call holds the microphone (Outgoing,
  Ringing or Active).
- `CallEvent` — backend-to-app events: `Incoming`, `Outgoing`, `Ringing`,
  `Active`, `Muted`, `Emojis`, `Video { on }`, `VideoRequest`, `Ended`,
  `Missed`, `EndedElsewhere`, `Error`.

On the way in, the GUI sends `Request::CallStart { peer_ref, peer,
peer_name, video }`, `CallAccept { id }`, `CallReject { id }`, `CallHangup`,
`CallMute(bool)` and `CallVideo(bool)` (`src/send.rs`); each backend worker
dispatches them to its call manager. On the way back, both managers emit
`Response::Call(CallEvent)`, applied to `App` by `handle_call` in
`src/sync.rs`. `handle_call` guards the invariants: an incoming call never
overwrites a live one, `Missed`/`EndedElsewhere` never cause ringing (they end
the banner with a reason, or only set a status line if the call is gone), and
`Active` stamps `connected_at` for the duration clock.

## Shared engines: `call_audio.rs` and `call_video.rs`

### Audio (`src/call_audio.rs`)

`CallAudio::start()` spawns two child processes — `pw-cat` on PipeWire, falling
back to `parecord`/`pacat` on PulseAudio — capturing the microphone and
playing to the speaker as raw PCM, 16 kHz mono s16le in fixed 960-sample
(60 ms) frames. The mic thread pushes frames into a bounded channel (cap 6)
and **drops the oldest frame when full** so latency never grows; the speaker
thread writes frames to the child's stdin. Dropping the `CallAudio` guard
kills both processes, which is also the safety net if Rondine crashes: the
pipes break and the microphone turns off by itself.

The same module holds the ringtone: `Ringtone::start(RingKind)` plays a
synthesized PCM cycle (double soft chime for incoming, 425 Hz "line busy"
reception tone for outgoing) through another `pw-cat`/`pacat` playback child,
written in 40 ms slices so it stops almost immediately when dropped.

`call_log(msg)` appends timestamped diagnostics to `calls.log` in the data
directory — events, states, counters and errors only, never keys or audio —
and deletes the file when it grows past 1 MB.

### Video (`src/call_video.rs`)

The WhatsApp-side video engine encodes and decodes with ffmpeg children:

- `Camera::start(preview)` captures the first usable `/dev/videoN` as MJPEG
  640x480@15 fps and pipes it through libx264 (baseline, ultrafast/zerolatency,
  AUD access-unit delimiters, repeated SPS/PPS) to H.264 Annex-B; an
  `AuSplitter` slices the byte stream into whole access units, delivered one
  `Vec<u8>` at a time on a short channel that drops the oldest AU when the
  network lags. Dropping the `Camera` kills ffmpeg and clears the LOCAL slot.
- `Decoder::start(slot, side)` feeds H.264 access units to another ffmpeg
  process and reads back square RGBA frames, stored into one of two fixed
  slots, `REMOTE` (peer, 640 px) and `LOCAL` (own preview, 200 px). The GUI
  reads `latest(slot)` when it repaints — **no frames travel on the event
  channel**; `put_i420` (I420 → RGBA, BT.601) fills slots for the Telegram
  path, and `clear(slot)` blanks a slot when video stops.

Tests cover the color conversion, AUD splitting, a local encode/decode
round-trip (`codifica_e_decodifica_in_locale`), the Opus-over-MLOW decode
(`opus_dentro_mlow_diventa_audio`, in `src/backend/wa/call.rs`), the Opus mic
round-trip and I420 shrink in `tgcall/src/io.rs`, plus a no-network audio
loopback test (`loopback_locale_frame_da_960_campioni`).

## WhatsApp: in-process VoIP via whatsapp-rust

`Cargo.toml` enables `voip-mlow` and `voip-libopus` on `whatsapp-rust` 0.7.0.
`WaCalls` (`src/backend/wa/call.rs`) is the manager shared between the
WhatsApp event stream (`src/backend/wa/live.rs`) and the request worker
(`src/backend/wa/worker.rs`); it tracks ringing offers (`ringing` map), the
single `active` call, and a `starting` flag preventing concurrent starts.

- **Outgoing**: `start_call` starts `CallAudio`, then
  `client.voip().call(&jid).audio(mic_rx, spk_tx).start()` yields a
  `CallHandle`; a watcher task (`spawn_watcher`) follows the handle's events
  until `wait_ended()`, always releasing the audio guard and emitting exactly
  one `CallEvent::Ended` (with the recorded `end_reason` or a diagnostic like
  "audio connection refused/timed out").
- **Incoming**: `Event::IncomingCall` from the library's event bus is routed
  to `on_incoming_event`, which stores the `IncomingCall` in `ringing` and
  emits `CallEvent::Incoming`. `accept_call` re-attaches the PCM channels via
  `client.voip().accept(...)`; `reject_call` sends a reject; group offers and
  Status-JID targets are refused up front.
- **Foreign Opus audio**: official apps often send the peer's audio as Opus
  (sometimes "escaped" inside an MLOW frame). With plain MLOW PCM that audio
  arrives as `CallEvent::ForeignAudio` and would be silent; the watcher
  decodes it with `WaOpusDecoder` (`decode_foreign`: try `decode_mlow_escape`
  first, then plain `decode`) and forwards PCM to the speaker channel. The
  unit test `opus_dentro_mlow_diventa_audio` verifies a full Opus-in-MLOW
  round-trip.
- **Video**: turning video on while connected starts the shared `Camera` and
  `Decoder` and calls `handle.start_video(cam_rx, sink_tx)`; if the peer
  already requested video, `VideoState::UpgradeRequest` stores the
  `VideoUpgradeToken` and the GUI shows "Accept video", which turns into
  `handle.accept_video(token, ...)`. `VideoState::Stopped/Disabled` clears the
  REMOTE slot; rejects/timeouts emit errors. Known limitation: whatsapp-rust
  0.7 has bug
  [#1917](https://github.com/oxidezap/whatsapp-rust/issues/1917) — outgoing
  1:1 video may not decode on Android (fixed in 0.8); incoming video calls can
  only be answered with voice.
- **Edge cases**: `Event::MissedCall` emits `CallEvent::Missed` (never rings);
  `Event::CallEndedElsewhere` emits `EndedElsewhere` with the accepted flag
  (answered/rejected on another device); reject/terminate reasons map to
  localized "busy", "no answer", "rejected" strings; a dropped WebSocket
  (`Event::Disconnected`) drains all ringing offers with "connection lost".

```mermaid
sequenceDiagram
    participant UI as GUI (Msg::CallStart)
    participant W as WaCalls (wa/call.rs)
    participant A as CallAudio (pw-cat)
    participant V as whatsapp-rust VoIP
    participant P as Peer device

    UI->>W: Request::CallStart
    W->>A: CallAudio::start() (mic + speaker PCM)
    W->>V: voip().call(jid).audio(mic_rx, spk_tx).start()
    V->>P: call offer
    W-->>UI: Response::Call(Outgoing)
    P-->>V: accept
    V-->>W: CallHandle events (Active, then ForeignAudio)
    W-->>UI: CallEvent::Active, media flows
    Note over W,A: watcher decodes Opus-in-MLOW frames to PCM for the speaker
    UI->>W: Request::CallHangup
    W->>V: terminate + hangup
    W->>A: drop guard (processes killed)
    W-->>UI: CallEvent::Ended
```

*One outgoing WhatsApp call: manager, local PCM channels and the in-process VoIP engine.*

### Shutdown cleanup (`ACTIVE_MGR`)

`WaCalls::register_shutdown` stores weak references to the live manager and
client in the global `ACTIVE_MGR` slot. On exit, `net::shutdown_calls()` in
`src/gui/net.rs` runs for up to 600 ms and calls `hangup_active()`, so an open
WhatsApp call gets a `<terminate>` and the microphone goes off when Rondine
closes mid-call.

## Telegram: MTProto signaling plus the `rondine-tgcall` side-car

Telegram's MTProto call methods exist in `grammers-tl-types`, but there is no
ready call engine, and the reference engine (NTgCalls) is LGPL-3.0, beta, and
drags C++ WebRTC static libraries that could collide with symbols in the main
binary. Rondine therefore splits the work:

- **In Rondine** (`src/backend/tg/call.rs`, `TgCalls`): all MTProto
  signaling — `phone.requestCall` (with `video` flag), `receivedCall`,
  `acceptCall`, `confirmCall`, `sendSignalingData`, `discardCall`, and the
  `updatePhoneCall` / `updatePhoneCallSignalingData` updates intercepted in
  `src/backend/tg/live.rs` via `is_call_update` (call updates go to `TgCalls`,
  never to the normal `Live` event stream). Only one call at a time is
  tracked (`Stage`: Ringing, Requested, Exchanging, Connected); a call
  arriving while another is live is discarded with reason *Busy*.
- **Out of process** (`tgcall/`, binary `rondine-tgcall`): NTgCalls WebRTC,
  audio capture/playback via external `pw-cat` sources, and ffmpeg video
  encode/decode. Its build script downloads ~32 MB of prebuilt static
  libraries from GitHub on first build; `tgcall/install.sh` builds and
  installs it to `~/.local/bin`. `rondine-tgcall --devices` lists the
  microphones and speakers NTgCalls sees and marks the selected defaults
  (resolved from PipeWire via `pactl`).

The JSON-line protocol: Rondine writes `{"id":N,"op":"…",…}` commands; the
engine answers with the same `id` plus `"ok":true` and data, or `"err":"…"`
(20 s timeout per command). Spontaneous engine events arrive without an id:
`{"ev":"signaling","data":<base64>}` (relay via
`phone.sendSignalingData`) and `{"ev":"state","state":"connected|failed|timeout|closed"}`.
Video frames travel back as `{"ev":"video","slot":"local|remote","i420":<base64>}`.
The child is spawned with `kill_on_drop(true)`; when its stdout closes, waiting
commands fail and an `{"ev":"exit"}` event makes `TgCalls` discard the call.
The engine's stderr is appended straight into `calls.log` (`Helper::log_file`),
which is how WebRTC/NTgCalls diagnostics reach the log.

Outgoing key exchange and connection (also described at the top of the file):
`getDhConfig` → engine `create` + `init_exchange` (yields `g_a_hash`) →
`requestCall` → on `phoneCallAccepted` the engine `exchange_keys` produces
`g_a` and the fingerprint → `confirmCall` → on `phoneCall` the engine
`connect` is given the RTC server list, protocol versions and custom
parameters. Incoming calls mirror it: `phoneCallRequested` → `receivedCall` →
engine init with `g_a_hash` (yields `g_b`) → `acceptCall` → `exchange_keys`
from the `phoneCall` update → `connect`. On `state: connected` Rondine emits
`Active`, timestamps `connected_at`, and fetches the verification emoji
fingerprint from the engine (`CallEvent::Emojis`, shown in the banner).

### The side-car's media pipeline

`tgcall/src/io.rs` and `tgcall/src/video.rs` implement everything as external
sources, because NTgCalls 4.0.0-beta07 works in "passthrough": WebRTC's
internal audio module cannot open devices on this system ("Unable to set
playout device"), and the engine expects **pre-encoded packets**:

- Microphone: `pw-cat` captures 48 kHz mono s16le in 10 ms chunks; `OpusMic`
  compresses to 20 ms Opus packets (VoIP application, 32 kbit/s, inband FEC)
  fed to `send_external_frame` as `Codec::Opus`. Raw PCM would be misread as
  Opus and produce noise at the far end.
- Speaker: incoming playback frames (delivered on the "Microphone" playback
  track in private calls) arrive as Opus packets and are decoded with libopus
  before being written to a `pw-cat` playback child.
- Outgoing video: an ffmpeg child captures the webcam as I420 640x480@15;
  `H264Enc` re-encodes to H.264 (AUD-delimited frames, SPS/PPS repeated on
  keyframes) and the engine re-encodes into the call codec. One frame in
  three is shrunk to ≤320 px and sent back to Rondine as a `local` video
  event for the preview.
- Incoming video: `RemoteDec` decodes H264/H265 (Annex-B) or VP8/VP9/AV1
  (framed in IVF) with ffmpeg to y4m 320 px, throttled to ~15 frames/s, then
  shipped as base64 `video` events; `TgCalls` converts them with `put_i420`
  on a blocking task so event reading never stalls.

Testing-only environment variables (not needed in normal use):
`RONDINE_TGCALL_MIC`/`_SPK` replace the pw-cat command for mic/speaker, and
`RONDINE_TGCALL_MIC_SRC`/`_SPK_SRC` pick engine media sources
(`file:`/`shell:`/`device`) — used to run the local two-engine test bench.

```mermaid
sequenceDiagram
    participant UI as GUI (Msg::CallStart)
    participant T as TgCalls (tg/call.rs)
    participant S as Telegram servers (MTProto)
    participant H as rondine-tgcall (NTgCalls)
    participant P as Peer device

    UI->>T: Request::CallStart
    T->>H: spawn, op protocol + create + init_exchange
    H-->>T: g_a_hash
    T->>S: phone.requestCall (g_a_hash, protocol)
    T-->>UI: Response::Call(Outgoing)
    S-->>T: updatePhoneCall phoneCallAccepted (g_b)
    T->>H: op exchange_keys (g_b)
    H-->>T: g_a + fingerprint
    T->>S: phone.confirmCall (g_a, fingerprint)
    S-->>T: updatePhoneCall phoneCall (connections)
    T->>H: op connect (servers, versions, p2p)
    H->>P: WebRTC media via pw-cat and ffmpeg
    H-->>T: ev state connected
    T-->>UI: CallEvent::Active + CallEvent::Emojis
    Note over T,S: signaling data relays both ways via sendSignalingData and the engine
```

*One outgoing Telegram call: MTProto signaling in Rondine, media in the side-car.*

## GUI: banner, buttons, notifications and ringtone

- The chat header (`src/gui/ui.rs`) adds a phone button and a video button
  (`Msg::CallStart(false)` / `Msg::CallStart(true)`). Starting a call aborts
  any in-progress voice recording (`self.rec = None` — there is only one
  microphone); starting voice recording while a live call holds the mic
  (`CallInfo::uses_mic()`) is refused with a status message. A requested
  video call sets `want_video`, and the webcam turns on automatically once the
  phase reaches `Active`.
- `call_banner` renders the current call for either environment (`active_call`
  also finds a call in the parked environment when two-env mode is on):
  accept/reject for `Incoming`; mute, video ("Accept video" when
  `video_asked`, otherwise "Video"/"Spegni video") and hangup for
  Outgoing/Ringing/Active with a monospace duration clock and the Telegram
  emoji fingerprint; the end reason text for `Ended`. The banner auto-hides
  ~4 s after `ended_at` (`src/app.rs`).
- Incoming calls raise a desktop notification (`notify::show_call`, dismissed
  on answer/any later call event) and the GUI plays the appropriate
  `Ringtone` via `sync_ringtone`: incoming chime for `Incoming` phase,
  reception tone for `Ringing`, silence otherwise.
- While call video is live the GUI schedules repaints every ~66 ms (15 fps) to
  pull the latest REMOTE/LOCAL frames; otherwise a 500 ms tick drives the
  duration clock and banner dismissal.
- On quit, `net::shutdown_calls()` hangs up the WhatsApp call before the
  process exits; the Telegram side-car dies with its parent (or on stdin
  close), silencing its microphone.

## Known limits and operations notes

From `CHIAMATE.md` (the design log and current status source):

- **No echo cancellation**: without it the far end hears itself through the
  speaker — use headphones for tests and calls (PipeWire has an echo-cancel
  module if speakers are required).
- **whatsapp-rust 0.7 video bug #1917**: outgoing 1:1 video may fail to decode
  on Android receivers; fixed in 0.8, which is the planned upgrade. Incoming
  WhatsApp video offers can only be answered with voice.
- **Telegram video** is implemented end to end (code above) and tested only
  between two local engines; the log's earlier "no Telegram video" note refers
  to the pre-implementation status.
- WhatsApp is an unofficial client: the library warns the account may be
  suspended; the log says the call risk is unknown — say so before first use.
- Group and Status calls are unsupported (rejected with an error event).
- No real-account call had been verified as of the log's last update;
  `calls.log` in the data directory (events, states, counters, `rondine-tgcall`
  stderr) is the diagnostic entry point.

Build/test notes: the main binary builds with `cargo build --release
--features gui,whatsapp`; the WhatsApp VoIP feature pulls new transitive
dependencies, so the first build cannot use `--offline`. The side-car builds
separately with `tgcall/install.sh` (first build downloads ~32 MB of NTgCalls
prebuilt libraries).

Related: [WhatsApp backend](../backends/whatsapp.md),
[Telegram backend](../backends/telegram.md),
[GUI](../frontends/gui.md),
[Request/Response protocol](../architecture/request-response-protocol.md),
[App state and sync](../architecture/app-state-and-sync.md),
[Voice recording and transcription](./speech-recording-and-transcription.md),
[Build and platforms](../operations/build-and-platforms.md).
