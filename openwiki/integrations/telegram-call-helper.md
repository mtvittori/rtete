---
type: integration
title: Telegram Call Helper (rondine-tgcall)
description: The separate rondine-tgcall helper program that runs NTgCalls (LGPL-3.0, C++ WebRTC) out of process for Telegram 1:1 calls, its JSON-lines stdin/stdout protocol, External audio/video devices via pw-cat and ffmpeg, and how src/backend/tg/call.rs drives it from MTProto signaling to connect.
tags: [telegram, calls, ntgcalls, webrtc, subprocess, pipewire, pw-cat, ffmpeg, opus, h264, json-protocol, video]
verified:
  - by: openwiki/0.7.2
    at: 2027-01-01T16:20:42.512Z
sources:
  - id: openwiki-source-497a94ba1603b43ed5429046
    resource: repo://src/backend/tg/call.rs
  - id: openwiki-source-c2dacd6fc53516f2d6455aff
    resource: repo://tgcall/Cargo.toml
  - id: openwiki-source-991c8e973c8423110bc43e88
    resource: repo://tgcall/install.sh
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

# Telegram Call Helper (rondine-tgcall)

Telegram voice and video calls need two very different pieces: MTProto
signaling (which belongs to the Telegram backend) and the actual media engine,
NTgCalls with its bundled C++ WebRTC. Rondine keeps them apart: the backend in
<!-- openwiki: broken internal link [../src/backend/tg/call.rs] file "../src/backend/tg/call.rs" does not exist. Fix the href or restore the target, then delete this comment. -->
[`src/backend/tg/call.rs`](../src/backend/tg/call.rs) does the signaling and
spawns a separate program, `rondine-tgcall` (source in `tgcall/`), which talks
to it over JSON lines on stdin/stdout. The user-facing behavior is described in
[Voice and Video Calls](../features/voice-and-video-calls.md); this page covers
the helper program itself.

## Why out-of-process

<!-- openwiki: broken internal link [../tgcall/Cargo.toml] file "../tgcall/Cargo.toml" does not exist. Fix the href or restore the target, then delete this comment. -->
The header of [`tgcall/Cargo.toml`](../tgcall/Cargo.toml) states the design
reasons explicitly:

- **Licensing and symbol isolation.** NTgCalls is LGPL-3.0 and drags in C++
  WebRTC with static symbols that could collide with Rondine's own symbols if
  linked into the main binary. A separate program keeps both sides free.
- **Crash isolation.** If NTgCalls/WebRTC crashes, only the helper dies;
  Rondine stays up.
- **A hard kill switch.** The helper treats its stdin as a liveness signal:
  when stdin closes it stops every call, flushes the last stdout lines (a
  300 ms grace window for its writer task), and exits. If Rondine dies or
  closes the pipe, the microphone turns off — the helper never keeps capturing
  audio on its own.

The helper is its own Cargo workspace, pinned to `ntgcalls = "=4.0.0-rc04"`;
the build downloads the library's ~32 MB of prebuilt static libs from GitHub
on first compile. Its own license is `LGPL-3.0-only`, matching NTgCalls.

## Installation and discovery

<!-- openwiki: broken internal link [../tgcall/install.sh] file "../tgcall/install.sh" does not exist. Fix the href or restore the target, then delete this comment. -->
[`tgcall/install.sh`](../tgcall/install.sh) runs `cargo build --release` in
`tgcall/` and installs the binary to `~/.local/bin/rondine-tgcall`, writing to
a `.new` temp name and `mv`-ing over the target so a running call never sees a
half-written binary.

On the Rondine side, `helper_path()` looks for `rondine-tgcall` (with the
platform `EXE_SUFFIX`) beside the Rondine executable first, then falls back to
`PATH` lookup via `crate::worker::which`. If neither exists, spawning a call
fails with a localized message telling the user to run `tgcall/install.sh`.

## The JSON-lines protocol

One JSON object per line, in each direction:

- **Commands** (Rondine → helper): `{"id":N,"op":"…","user":…,…}`. Every
  reply carries the same `id` plus either `"ok":true` and result fields, or
  `"err":"…"`. Malformed command lines are skipped silently.
- **Events** (helper → Rondine), no `id`:
  - `{"ev":"signaling","user":…,"data":<base64>}` — WebRTC signaling bytes to
    relay to the peer via `sendSignalingData`;
  - `{"ev":"state","user":…,"state":"connecting|connected|failed|timeout|closed|unknown"}`
    — NTgCalls connection state;
  - `{"ev":"video","user":…,"slot":"remote"|"local","w":…,"h":…,"turn":…,"i420":<base64>}`
    — decoded I420 frames (see below).

All binary payloads (DH parameters, key exchanges, signaling data, video)
travel base64-encoded. Rondine's `Helper::call()` assigns incrementing `id`s,
matches replies by `id`, and applies a **20-second timeout** per command; a
helper crash surfaces as `{"ev":"exit"}` and pending waiters are failed.

<!-- openwiki: broken internal link [../tgcall/src/main.rs] file "../tgcall/src/main.rs" does not exist. Fix the href or restore the target, then delete this comment. -->
Supported `op`s (`run()` in [`tgcall/src/main.rs`](../tgcall/src/main.rs)):
`ping` (returns the NTgCalls version), `protocol` (min/max layer, `udp_p2p`,
`udp_reflector`, library versions — fed straight into `PhoneCallProtocol`),
`create`, `init_exchange`, `exchange_keys`, `connect`, `signaling`, `mute`,
`emojis` (encryption fingerprint emoji text), `video` (camera on/off), and
`stop`. Unknown commands return an error.

Concurrency: NTgCalls is not `Sync` and its futures borrow `&self`, so the
whole engine runs inside a `tokio::task::LocalSet` on a single thread; real
work happens in the library's `spawn_blocking`. Each command line is handled
in its own spawned local task, so a slow command (notably `connect`) does not
block reading the next one. A single writer task owns stdout so lines never
interleave.

## How the backend drives it

`TgCalls` in `src/backend/tg/call.rs` owns the MTProto half:
`getDhConfig`, `requestCall`, `acceptCall`, `confirmCall`, `sendSignalingData`,
`discardCall`, and the `updatePhoneCall*` updates. `prepare()` runs
`protocol` → `create` → `init_exchange` on the helper (with `g_a_hash` when
answering, since the ringing side already has it), and the resulting `g_a`/
`g_b` values go into `requestCall`/`acceptCall`. When the server finally emits
`phoneCall` (with final keys and connections), `on_active()` sends
`exchange_keys` (for the callee) and then `connect` with the RTC servers,
library versions, `p2p_allowed` and optional custom parameters; each
`PhoneConnection` is mapped to the helper's server JSON shape (TURN/STUN/TCP
flags, base64 `peer_tag`). Engine `signaling` events are relayed back out via
`sendSignalingData`; `state` events drive `CallEvent::Active` / `Ended`,
including discarding the call on `failed`/`timeout`. Hangup paths send `stop`
to the helper before/alongside `discardCall`.

```mermaid
sequenceDiagram
    participant R as Rondine call.rs
    participant H as rondine-tgcall
    participant N as NTgCalls engine
    participant M as pw-cat mic
    participant S as pw-cat speaker

    R->>H: spawn process via helper_path
    R->>R: getDhConfig over MTProto
    R->>H: op protocol, create, init_exchange
    H->>N: create_p2p_call and set External sources
    H->>M: start pw-cat record
    R->>R: requestCall or AcceptCall
    R->>H: op exchange_keys
    R->>H: op connect with servers, versions, p2p
    H->>N: connect_p2p
    M-->>H: PCM 10 ms chunks
    H->>N: send_external_frame Opus packets
    N-->>H: on_frames with remote Opus audio
    H->>S: decoded PCM to playback
    N-->>H: on_signaling_data
    H-->>R: event signaling
    R->>R: sendSignalingData over MTProto
    R->>H: close stdin
    H->>N: stop calls
    H-->>R: process exits, mic off
```

*Process launch, key exchange, media flow, and the stdin-close teardown between Rondine and the helper.*

## External audio and video devices

NTgCalls' internal WebRTC audio module cannot open devices on the target
<!-- openwiki: broken internal link [../tgcall/src/io.rs] file "../tgcall/src/io.rs" does not exist. Fix the href or restore the target, then delete this comment. -->
systems ("Unable to set playout device"), so [`tgcall/src/io.rs`](../tgcall/src/io.rs)
configures every stream as `MediaSource::External` and shuttles samples through
subprocesses:

**Audio — pw-cat (48 kHz mono).** `pw_cat()` spawns `pw-cat --record` /
`--playback --raw --format s16 --rate 48000 --channels 1 --latency 20ms
--media-role Communication` with named PipeWire nodes (`rondine-tg-mic`,
`rondine-tg-spk`). Capture runs on a reader thread emitting fixed 10 ms chunks
(`CHUNK` = 960 samples). `pump_mic()` feeds those through `OpusMic` (Opus
encoder, VoIP application, 32 kbps, in-band FEC, 20 ms packets — NTgCalls 4.0
rejects raw PCM and produces noise with it) and pushes packets with
`send_external_frame(StreamDevice::Microphone)`. The other side's audio
arrives via `on_frames` as Opus packets (routed to the playback "microphone"
slot in private calls), and `start_speaker()` decodes them back to s16le PCM
into the playback pw-cat's stdin through a short bounded queue (30 chunks) that
prefers dropping packets over accumulating latency.

**Video — ffmpeg (I420 640x480 @ 15 fps).** `start_camera()` picks the first
`/dev/videoN` whose v4l2 index is 0 and runs `ffmpeg -f v4l2 -input_format
mjpeg … -vf scale=640:480,fps=15 -f rawvideo -pix_fmt yuv420p -`. Because the
engine wants pre-encoded frames:

<!-- openwiki: broken internal link [../tgcall/src/video.rs] file "../tgcall/src/video.rs" does not exist. Fix the href or restore the target, then delete this comment. -->
- **Outbound**: [`tgcall/src/video.rs`](../tgcall/src/video.rs) `H264Enc` pipes
  the I420 frames into a second ffmpeg running libx264 (`ultrafast`,
  `zerolatency`, baseline, 700k/900k bitrate, `aud=1:repeat-headers=1`) and
  splits the Annex-B output on AUD (NAL type 9) start codes, marking frames
  containing an IDR slice as keyframes. A depth-2 queue drops frames when
  ffmpeg falls behind.
- **Inbound**: the peer's frames arrive still encoded (H264, H265, VP8, VP9,
  AV1). `RemoteDec` spawns a per-codec ffmpeg decoder (H264/H265 as raw
  streams; VP8/VP9/AV1 wrapped in a synthesized 32-byte IVF header), which
  letterboxes into a 480x480 box and emits yuv4mpegpipe. Frames are throttled to
  at most one every 60 ms, shrunk to at most 640 px wide, and emitted as
  base64 `{"ev":"video","slot":"remote"}` events with a `turn` field (quarter
  turns from the frame rotation) so Rondine can straighten phone-camera video.

Rondine's local preview follows the same path at every third webcam frame,
downscaled to at most 320 px wide (`slot: "local"`), with only the newest
frame kept in the queue. On the Rondine side, `on_engine` decodes the base64
I420 and hands it to `crate::call_video::put_i420` on a blocking task per slot.

## Device selection and `--devices`

`rondine-tgcall --devices` prints the microphones and speakers NTgCalls sees
plus which one is selected. The `device()` helper resolves the system default
by running `pactl get-default-source` / `get-default-sink` (PipeWire/PulseAudio)
and matching the returned name inside each device's metadata; if that fails it
falls back to the first device that isn't a speaker `.monitor`. This default
metadata is what `RONDINE_TGCALL_SPK_SRC=device` uses for testing.

## Test hooks and local verification

Several environment variables reroute the media sources without touching
Telegram or hardware:

| Variable | Effect |
| --- | --- |
| `RONDINE_TGCALL_MIC` / `RONDINE_TGCALL_SPK` | Replace the pw-cat command with an arbitrary `sh -c` command (s16le 48 kHz mono on stdout / from stdin). |
| `RONDINE_TGCALL_CAM` | Replace ffmpeg webcam capture with a command emitting I420 640x480 on stdout. |
| `RONDINE_TGCALL_MIC_SRC` / `RONDINE_TGCALL_SPK_SRC` | `file:/path` or `shell:cmd` switch NTgCalls itself to `MediaSource::File`/`Shell`; `device` picks the pactl default. |
| `RONDINE_TGCALL_MIC_TARGET` / `RONDINE_TGCALL_SPK_TARGET` | Passed to pw-cat as `--target`; Rondine sets these to its echo-cancelled clean devices (`call_audio::CLEAN_MIC`/`CLEAN_SPK`) when they exist. |

<!-- openwiki: broken internal link [../tgcall/prova_locale.py] file "../tgcall/prova_locale.py" does not exist. Fix the href or restore the target, then delete this comment. -->
[`tgcall/prova_locale.py`](../tgcall/prova_locale.py) is an end-to-end local
test: it spawns **two** helper processes that call each other on the same
machine, with a synthesized sine tone as mic, `cat > file` as speaker capture,
and ffmpeg `testsrc` as the webcam. It performs the full handshake
(`protocol` → `create` → `init_exchange` with `g_a_hash` → `exchange_keys` →
`connect`, relaying signaling between the two helpers), enables video, and
exits 0 only if audio arrives in both directions (> half the run seconds) and
remote video frames flow at more than 4 per second — no Telegram, no real
calls involved. Logs land in a temp directory named in the failure message.

## Failure semantics and logging

The helper's stderr is Rondine's call log: `Helper::spawn` appends it to
`<data dir>/calls.log`. The helper's `StderrLog` forwards all warnings/errors
plus NTgCalls info-level messages, and the code also prints lifecycle markers
("microfono partito", "primo audio ricevuto", frame counts on stop). On the
Rondine side, event lines are logged except `video` frames (tens per second)
and signaling payloads; commands are logged except `signaling`.

Failure paths: a crashed helper makes pending commands fail and emits
`{"ev":"exit"}`, which Rondine turns into a discarded call with an
"engine closed" message; `failed`/`timeout` connection states discard the
Telegram call too. Within the helper, encoder/decoder subprocess failures are
logged once (or every 500th error) and degrade rather than kill the call — a
dead remote-video decoder respawns on the next frame of the same codec, and
bad Opus packets are skipped.

## Focused tests

Unit tests in `tgcall/src/` cover the self-contained pieces: OpusMic
encode→decode round-trip (50 × 10 ms chunks → exactly 24 000 samples),
`shrink_i420` downscale to 320x240 with plane sizes, AUD-based H264 frame
splitting (and IDR detection), yuv4mpegpipe header parsing, and the IVF header layout. On the Rondine side, `src/backend/tg/call.rs` tests the
`PhoneConnection` → helper JSON server mapping and `PhoneCallProtocol`
construction from the helper's `protocol` reply. See
[Unit Tests](../testing/unit-tests.md) for how these run in CI-style builds.
