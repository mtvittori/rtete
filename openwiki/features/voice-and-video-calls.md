---
type: feature
title: Voice and Video Calls
description: How Rondine makes 1:1 calls on WhatsApp (whatsapp-rust 0.9 VoIP MLOW) and Telegram (MTProto signaling plus the separate rondine-tgcall NTgCalls engine), covering the 16 kHz PCM audio pipeline with PipeWire echo cancellation, H.264 video over ffmpeg subprocesses, the call state machine, calls.log diagnostics and known limits.
tags: [calls, voip, whatsapp, telegram, mtproto, mlow, ntgcalls, pipewire, echo-cancel, ffmpeg, h264, video]
verified:
  - by: openwiki/0.7.2
    at: 2027-01-01T16:20:42.512Z
sources:
  - id: openwiki-source-651d1fb6c9e49916a916ab51
    resource: repo://Cargo.toml
  - id: openwiki-source-a0fd0d32b0edacde0abe4c70
    resource: repo://CHIAMATE.md
  - id: openwiki-source-497a94ba1603b43ed5429046
    resource: repo://src/backend/tg/call.rs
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
  - id: openwiki-source-a95980b7b00ec1cc6b92e799
    resource: repo://tgcall/prova_locale.py
  - id: openwiki-source-18bde6b8011c589445fce9b2
    resource: repo://tgcall/src/io.rs
  - id: openwiki-source-1ba7a6ecbdeef95aa73975e1
    resource: repo://tgcall/src/main.rs
  - id: openwiki-source-48687865d2b2f75166f12010
    resource: repo://tgcall/src/video.rs
generated: { by: "openwiki/0.7.2", at: "2027-01-01T16:20:42.512Z" }
---

# Voice and Video Calls

Rondine can place and receive 1:1 voice calls — and, depending on the backend,
video calls — on both WhatsApp and Telegram. The subsystem is deliberately
split: each backend owns its own signaling, and both translate everything into
a single shared `model::CallEvent` stream that the app state, the call banner
and the ringtone layer consume. Media never travels through the event channel:
audio lives in `src/call_audio.rs` (PCM via `pw-cat`/`parecord` subprocesses)
and video in `src/call_video.rs` (H.264 via ffmpeg subprocesses into two fixed
frame slots the GUI polls).

> **Status caveat** (from [`CHIAMATE.md`](../../CHIAMATE.md)): the call stack
> compiles, passes its unit tests and has had local loopback trials
> (two local engines calling each other, real webcam), but **no real live call
> has been made yet with these versions** — live testing was postponed by the
> user. Treat everything below as "built, locally exercised, not yet proven on
> a live network call".

## Layering overview

| Layer | Files | Role |
| --- | --- | --- |
| Shared model | [`src/model.rs`](../../src/model.rs) | `CallEvent`, `CallPhase`, `CallInfo` |
| App state | [`src/sync.rs`](../../src/sync.rs) | `handle_call` folds events into `App.call` |
| WhatsApp backend | [`src/backend/wa/call.rs`](../../src/backend/wa/call.rs) | VoIP MLOW via `whatsapp-rust` 0.9 |
| Telegram backend | [`src/backend/tg/call.rs`](../../src/backend/tg/call.rs) | MTProto `phone.*` signaling |
| Telegram engine | [`tgcall/`](../../tgcall/) | `rondine-tgcall` process (NTgCalls/WebRTC) |
| Audio pipeline | [`src/call_audio.rs`](../../src/call_audio.rs) | PCM I/O, echo cancel, ringtone |
| Video pipeline | [`src/call_video.rs`](../../src/call_video.rs) | H.264 encode/decode, frame slots |
| GUI | [`src/gui/ui.rs`](../../src/gui/ui.rs), [`src/gui/main.rs`](../../src/gui/main.rs) | call banner, video panel, ringtone sync |

The UI sends `Request::CallStart`/`CallAccept`/`CallReject`/`CallHangup`/
`CallMute`/`CallVideo` (`src/send.rs`) to the backend worker; backends answer
only through `Response::Call(model::CallEvent)`. `sync::handle_call` then folds
each event into the single `App.call: Option<CallInfo>` with phases
`Incoming → Outgoing → Ringing → Active → Ended(reason)`. An incoming call
never overwrites a live one — it only sets a status line — and a missed call
must never ring (if the call already ended, the miss is a status message only).

`CallInfo` also carries `emojis` (Telegram key-verification emoji),
`video_on`/`video_asked`, and `uses_mic()`, which returns true for every
non-`Ended` phase because a live call holds the single microphone — mutually
exclusive with voice-note recording.

## End-to-end call sequence

```mermaid
sequenceDiagram
    autonumber
    participant A as Rondine caller
    participant B as Rondine callee
    A->>A: EchoCancel and CallAudio start
    A->>B: Telegram phone.requestCall with g_a_hash
    B->>B: phone.receivedCall, phase Incoming and ringtone
    B->>A: phone.acceptCall with g_b
    A->>B: phone.confirmCall with g_a
    B->>B: phoneCall arrives, exchange_keys
    A->>A: phoneCall arrives, connect engine
    B->>B: connect engine
    A-->>B: audio and H.264 video via Telegram servers
    B-->>A: audio and H.264 video via Telegram servers
    A->>B: phone.discardCall on hangup
```

One outbound Telegram call: MTProto signaling and DH exchange between the two
Rondine instances, then media over the call's WebRTC connections (the engine
side is not drawn).

```mermaid
sequenceDiagram
    participant UI as Call banner GUI
    participant WA as WaCalls manager
    participant LIB as whatsapp-rust VoIP
    UI->>WA: Request CallStart with video
    WA->>WA: EchoCancel and CallAudio start
    WA->>LIB: voip.call.peer.audio.mic.spk.start
    LIB-->>WA: CallHandle and event stream
    WA->>UI: CallEvent Outgoing
    WA->>WA: spawn_watcher loops until wait_ended
    WA-->>LIB: media_stats every 5 s go to calls.log
```

Outbound WhatsApp call: the manager starts local audio, hands its channels to
the library, and a watcher task owns the handle until the call ends.

## WhatsApp backend (`whatsapp-rust` 0.9)

`Cargo.toml` enables `whatsapp-rust` 0.9.0 with the `voip` feature (which pulls
in `voip-mlow` and `voip-libopus`). `WaCalls` (`src/backend/wa/call.rs`) keeps
two maps: `ringing` (pending `IncomingCall` offers) and `active` (one
`ActiveCall` with the `CallHandle`, the `CallAudio` guard, video parts, a
stored `VideoUpgradeToken` and a known `end_reason`).

**Call vs video call.** Since 0.9, outgoing calls can start as a true video
call: `start_call(video: true)` opens the webcam first and passes
`call.video(src, sink)` to the library, so the phone rings as a video call. If
the webcam or decoder fails to start, the call still proceeds as a plain voice
call (`try_video` emits an `Error` and returns `None`). Incoming offers carry
`is_video` in `CallAction::Offer`; accepting with `video` requires the offer to
actually be a video call (`offered`). Group calls and the status JID are
rejected up front ("le chiamate di gruppo non sono ancora supportate"), and
`starting` is an atomic flag with a `StartingGuard` that makes double-start
races harmless.

**Answer options.** An incoming video call offers «Rispondi» (with webcam) or
«Solo voce» — the `video` flag on `accept_call` decides; on a voice offer the
video parts are never opened regardless.

**Turning the webcam off doesn't kill the peer's video.** `set_video(false)`
takes the local `Camera` out of `VideoParts` and calls `handle.stop_video()`;
the `Decoder` stays. Turning it back on reuses a stored peer request via
`handle.accept_video(token, …)`, resumes with `handle.resume_video` when the
peer already has video enabled, and otherwise `start_video`. Peer-side state
arrives as `PeerVideoStateChanged`: `UpgradeRequest` stores the
`VideoUpgradeToken` and emits `CallEvent::VideoRequest` (the GUI shows an
«Accetta video» prompt), cancels clear the token, and `Stopped`/`Disabled`
clear the remote frame slot.

**Opus-in-MLOW fix.** Official WhatsApp apps often send the peer's audio as
standard Opus (or Opus wrapped in an MLOW "escape"), which the library's PCM
MLOW path delivers as `WaCallEvent::ForeignAudio`. The watcher decodes it with
`voip-libopus` via `decode_foreign` — first `decode_mlow_escape`, then plain
`decode` — and pushes PCM to the speaker channel. This fixed the
"audio arrives but silence" failure from the first live trial; the unit test
`opus_dentro_mlow_diventa_audio` proves an Opus packet survives the round trip
(`CHIAMATE.md`, 13/12 evening entry).

**Orientation and keyframes.** Phone frames carry a rotation count;
`upright(orientation)` converts WhatsApp's clockwise quarter-turns into the
turn the decoder applies (`telefono_girato_si_raddrizza`). Outgoing frames are
`TimedVideoFrame`s stamped with a 90 kHz RTP clock derived from the capture
instant. On the receive side, the decoder must start from a keyframe; while it
waits (or if the input channel is full), the bridge asks the peer for an
immediate keyframe with `request_peer_keyframe(KeyframeUrgency::Immediate)`
rather than accumulating latency — one lost frame triggers an instant
re-keyframe request (`CHIAMATE.md` 0.9 note).

**Lifecycle and teardown.** A `spawn_watcher` task per call selects on
`handle.wait_ended()`, samples `handle.media_stats()` every 5 s, and processes
the handle's event stream: relay failures/timeouts and `AudioFormatMismatch`
become a human-readable `diag_reason`; every non-audio event name is written to
`calls.log` (audio data never is). On exit the watcher drops the `CallAudio`
guard and video parts, then emits one `Ended` with the best known reason
(local `end_reason`, then diagnostic, then generic). Signaling comes through
`src/backend/wa/live.rs`, which routes `Event::IncomingCall`,
`Event::MissedCall` and `Event::CallEndedElsewhere` to `WaCalls`; a dropped
WebSocket drains all ringing offers as `Ended("Connessione interrotta")`. On
application exit, `gui/net.rs::shutdown_calls` gives `hangup_active()` at most
600 ms to send `<terminate>` and kill the microphone cleanly.

**calls.log counters.** As `CHIAMATE.md` requires, every WhatsApp call is
closed in the log with a final line pair: the decoded-Opus/errored counters
and the last `media_stats()` dump.

## Telegram backend and the `rondine-tgcall` engine

Telegram has no ready-made call stack in grammers, so signaling is implemented
directly in `src/backend/tg/call.rs` against the MTProto `phone.*` methods,
while audio encryption, WebRTC transport and media are done by
[NTgCalls](https://github.com/pytgcalls/ntgcalls) inside the separate,
LGPL-licensed `rondine-tgcall` binary (`tgcall/`), kept out of the Rondine
binary. The two talk JSON lines over stdin/stdout: commands carry an `id` and
get `{"ok":true,…}` or `{"err":"…"}` replies (20 s timeout); engine events
arrive without an id as `{"ev":"signaling"|"state"|"video"|"exit"}`. Binary
payloads are base64. If Rondine dies, the pipes break, the engine exits and
the microphone turns off by itself; the helper child is also `kill_on_drop`
and `Helper::drop` kills it.

**Signaling state machine** (`Stage`): `Ringing` (incoming, ringing locally),
`Requested` (outgoing, invite sent), `Exchanging` (keys exchanged, waiting for
`phoneCall`), `Connected`. The DH flow per Telegram's video-call protocol:
the caller does `getDhConfig` → engine `create` + `init_exchange` (returns
`g_a_hash`) → `phone.requestCall` (with the `video` flag) → on
`phoneCallAccepted` the engine's `exchange_keys` computes `g_a` →
`phone.confirmCall` → `phoneCall` → engine `connect` with the connection
servers. The callee mirrors it: `phoneCallRequested` → `phone.receivedCall` →
`init_exchange` (returns `g_b`) → `phone.acceptCall` → `exchange_keys` with
`key_fingerprint` → `connect`. `updatePhoneCallSignalingData` is relayed
straight to the engine as `op: signaling`; engine-originated signaling goes
back out via `phone.sendSignalingData` — this is the WebRTC ICE/DTLS exchange
riding on MTProto.

**Busy and discard semantics.** An incoming `phoneCallRequested` while another
call is live is auto-discarded with reason `Busy`. Local hangup picks the
discard reason by stage: `Missed` for an unanswered outgoing call, `Busy`
while ringing incoming, `Hangup` otherwise. A remote `phoneCallDiscarded`
maps to localized reasons (busy, missed-while-ringing becomes
`CallEvent::Missed`, disconnect, "handled elsewhere"). The engine's
connection states `failed`/`timeout` discard with `Disconnect`.

**Verification emoji.** On first `state: connected`, the caller-side manager
emits `CallEvent::Active`, then asks the engine for `op: emojis` and emits
`CallEvent::Emojis` — the key-verification emoji string shown in the banner
(`src/model.rs` documents them as equal on both phones).

**Video on Telegram** is supported (unlike the older notes in `CHIAMATE.md`
that predate the fix): the camera button in the banner sends `op: video` to
the engine; incoming frames are decoded inside `rondine-tgcall` by ffmpeg
(`video::RemoteDec`, H.264/H265 Annex-B or VP8/VP9/AV1 in IVF) to y4m, shrunk
to at most 640 px (`io::REMOTE_MAX_W`), rotated per `VideoRotation`, and sent
back as base64 `video` events (local preview slots capped at 320 px). On the
Rondine side, `put_i420` converts to RGBA into the `Remote`/`Local` slots on a
blocking task so frame conversion never blocks the event reader. Outgoing
frames go through `video::H264Enc` (libx264 ultrafast/zerolatency, AUD
delimiters, SPS/PPS on every keyframe) as `Codec::H264`; `tgcall/prova_locale.py`
makes two local engines call each other with fake mic and webcam.

**External I/O.** `tgcall/src/io.rs` configures NTgCalls with
`MediaSource::External`: microphone and speaker run through `pw-cat` at 48 kHz
mono s16le (WebRTC-shaped 10 ms chunks) and the webcam through ffmpeg at
640x480@15, because NTgCalls' internal WebRTC audio module fails to open the
system devices ("Unable to set playout device", seen in the first live trial).
When Rondine's `EchoCancel` filter is active, `tg/call.rs` exports
`RONDINE_TGCALL_MIC_TARGET=rondine_mic` / `RONDINE_TGCALL_SPK_TARGET=rondine_spk`
so the helper captures from the cleaned devices. Test-only environment overrides
`RONDINE_TGCALL_MIC`/`_SPK` replace the whole pw-cat command, and
`rondine-tgcall --devices` lists microphones/speakers. Engine stderr goes
directly into `calls.log` (the helper's `Stdio` for stderr), which is how the
"Unable to set playout device" root cause was found.

## PCM audio pipeline (`src/call_audio.rs`)

`CallAudio` is the call's microphone + speaker pair, in **16 kHz mono s16le
with 960-sample (60 ms) frames** — WhatsApp MLOW's required format. It spawns
two child processes: `pw-cat` on PipeWire (with `--media-role Communication`,
20 ms latency, named nodes `rondine-call-mic`/`rondine-call-spk`), falling
back to `parecord`/`pacat` on PulseAudio, and errors if neither exists. The
endpoints exposed to the VoIP engine are an `async_channel` of `Vec<i16>` in
each direction, capped at 6 frames: when the microphone channel is full, the
**oldest frame is dropped** so latency never grows (`try_send` → drain →
retry) — a deliberate VoIP trade-off.

Lifetime is guard-based: the returned `CallAudioEndpoints.guard` is held alive
by `ActiveCall._audio`, so dropping the call — by hangup, by the watcher at
`wait_ended`, or by Rondine crashing — kills both children and joins the
threads. The pipes are self-terminating: even a hard crash breaks the pipes and
the capture processes exit on their own. `CallAudio::from_commands` accepts
arbitrary mic/speaker commands, which is what the network-free loopback test
uses (ffmpeg sine source → channel → `cat > file`, asserting exact 960-sample
frames).

The same module synthesizes **ringtones** in PCM: `Ringtone::start(RingKind::Incoming)`
plays a 2.7 s double-chime (C5+E5 bursts), `Outgoing` the European 425 Hz
ringback for 4 s; the GUI's `sync_ringtone` starts/stops it exactly from the
`CallPhase` (Incoming rings, Outgoing/Ringing rings, otherwise silence).

## Echo cancellation (`EchoCancel`)

During a call, `EchoCancel::start` loads PipeWire's `module-echo-cancel` with
the WebRTC AEC (`aec_method=webrtc`), creating the virtual devices
`rondine_mic` and `rondine_spk` above the system defaults, at 48 kHz mono,
with noise suppression and high-pass on but **automatic gain control off**
(AGC would raise hiss during pauses). Both `pw-cat` endpoints retarget to the
virtual devices, and the `rondine-tgcall` helper does the same via its
`RONDINE_TGCALL_*_TARGET` variables. The module is shared: one instance is
ref-counted with a `Weak` across concurrent calls, stale modules left by a
crashed Rondine are unloaded on next start (only ones matching
`source_name=rondine_mic`), and `Drop` unloads it. If the system has no such
module, the call proceeds unfiltered.

Measured results from `CHIAMATE.md` (27/12 update): background hiss −15 dB,
simulated echo gone, voice −1 dB. **Known limit:** it cannot remove echo that
arrives from *another* device's speaker in the same room — headphones remain
the reliable answer there.

## Video pipeline (`src/call_video.rs`)

Video uses ffmpeg subprocesses on both ends of every hop, for the same
crash-safety reason as audio: if Rondine dies, the webcam light goes off.

**Encode (`Camera`).** The first capturable `/dev/videoN` (v4l2, main index)
is fed to ffmpeg as MJPEG 640x480 and encoded with libx264 baseline 3.1,
`ultrafast`/`zerolatency`, ~700 kb/s, 15 fps (`FPS`), no B-frames, one
keyframe per second, and `aud=1:repeat-headers=1`. An `AuSplitter` cuts the
Annex-B stream at the AUD NAL delimiters into whole access units (delimiters
stripped), each stamped with the capture instant (`Shot { data, at }`); the
short output channel (cap 4) drops the oldest AU when the network is behind.
WhatsApp receives these as `TimedVideoFrame`s; the Telegram helper feeds them
to NTgCalls as `Codec::H264`.

**Decode (`Decoder`).** A per-direction ffmpeg process reads H.264 from stdin
(`nobuffer`, low-delay probing) and emits RGBA scaled into a square of
`side`: 640 px for `Slot::Remote` (`REMOTE_SIDE`), 200 px for `Slot::Local`
(the webcam preview). A `turn` atomic carries the current rotation, applied by
`rotate` before storage.

**Frame hand-off.** Decoded frames land in two fixed global slots,
`REMOTE`/`LOCAL`, as `Frame { width, height, rgba, seq }` with a monotonically
increasing `seq`. **No image ever travels in the event channel** — the GUI's
call banner polls `latest(Slot::Remote)` and `latest(Slot::Local)` on each
redraw (remote at 420 px, local preview cornered at 120 px) and only rebuilds
the iced image when `seq` changed. `clear` empties a slot (peer stopped video,
local webcam off, discard). Unit tests cover I420→RGBA color math, rotation
round-trips, AUD splitting of a pipe-delivered stream, and a full local
encode→decode round trip when ffmpeg is present.

## Diagnostics: `calls.log`

`call_log` appends timestamped lines to `calls.log` in the data directory and
recycles the file once it passes 1 MB. It records only events, states,
counters and errors — never keys, signaling payloads or audio: engine commands
(`tg comando: …`), engine events (`tg evento: …` — except the dozens-per-second
`video` events —, `wa: …` with event names truncated to 160 chars), the Opus
decode counters (periodically and at call end), echo-filter start/failure,
plus NTgCalls' own stderr forwarded by the helper. It exists precisely to
diagnose calls that misbehave; after the first live-trial silence issues, the
instruction is to read it after the next trial.

## Known limits

From `CHIAMATE.md` (27/12 update) plus the code:

- **Nothing verified on a real live call yet** with the current versions;
  local loopback and unit tests only.
- 1:1 only: groups are explicitly refused on WhatsApp (`@g.us` and the status
  JID); Telegram signaling accepts only a user peer.
- Echo cancellation cannot fight another device's speaker in the same room;
  headphones are the workaround.
- The microphone is a single shared resource: a live call blocks voice-note
  recording (`CallInfo::uses_mic`).
- WhatsApp is an unofficial client (suspension risk noted in `CHIAMATE.md`);
  the historical 0.7-era bug [#1917](https://github.com/oxidezap/whatsapp-rust/issues/1917)
  is resolved in the 0.9 in use.
- External runtime requirements: PipeWire (`pw-cat`) or PulseAudio
  (`parecord`/`pacat`) for audio, `ffmpeg` for video, and the separately
  installed `rondine-tgcall` binary (`tgcall/install.sh`) for Telegram calls.

## Related pages

- [Architecture overview](../architecture/overview.md)
- [Telegram backend](../backends/telegram.md) and [WhatsApp backend](../backends/whatsapp.md)
- [Desktop GUI](../frontends/gui.md) (call banner and video panel)
- [Voice recording and transcription](speech-recording-and-transcription.md) (shared microphone)
