---
type: feature
title: Voice recording and local transcription
description: How Rondine records voice messages with ffmpeg/PipeWire into temp Ogg/Opus files and transcribes incoming voice notes entirely on-device through the separate GPL rondine-asr binary (tinyasr), with no network round-trip.
tags: [voice-messages, recording, transcription, asr, tinyasr, ffmpeg, gui, subprocess]
sources:
  - id: openwiki-source-77655b7d96e344f0b3bb218a
    resource: repo://asr/Cargo.toml
  - id: openwiki-source-5ddd9c8540d60eb647ee85c9
    resource: repo://asr/install.sh
  - id: openwiki-source-5adc13c43759da233a1a50f1
    resource: repo://asr/src/main.rs
  - id: openwiki-source-a0fd0d32b0edacde0abe4c70
    resource: repo://CHIAMATE.md
  - id: openwiki-source-9fec9d1af408501c9c455161
    resource: repo://src/app.rs
  - id: openwiki-source-f92cc81c6861b9d1940a67cc
    resource: repo://src/asr.rs
  - id: openwiki-source-1317db6898e1cf0daa186e3d
    resource: repo://src/backend/tg/mod.rs
  - id: openwiki-source-52b2e9fac92c4d8e41db7b04
    resource: repo://src/backend/tg/worker.rs
  - id: openwiki-source-f985e52353b94464277d2b2d
    resource: repo://src/gui/main.rs
  - id: openwiki-source-1625d90af853e67e97811584
    resource: repo://src/gui/rec.rs
  - id: openwiki-source-f49ad8bfdc46902545ddf2aa
    resource: repo://src/gui/ui.rs
  - id: openwiki-source-cc76cc07825d7eb399a2b402
    resource: repo://src/model.rs
  - id: openwiki-source-5b1fad98f7b3082039d72750
    resource: repo://src/sync.rs
  - id: openwiki-source-89402e3f86a3a076c01e7039
    resource: repo://src/worker.rs
generated: { by: "openwiki/0.7.2", at: "2027-01-01T16:20:42.512Z" }
verified:
  - by: openwiki/0.7.2
    at: 2027-01-01T16:20:42.512Z
---

The speech subsystem has two independent halves that share one external
toolchain (`ffmpeg`) but never share code:

- **Recording** (`src/gui/rec.rs`): turns the default microphone into a
  temporary Ogg/Opus voice message that the normal send pipeline uploads.
- **Transcription** (`src/asr.rs` + `src/worker.rs` + the separate `asr/`
  crate): turns a received voice note back into text locally, using the same
  tinyasr engine Telegram itself uses — on the user's PC, without network or
  Premium.

Both deliberately shell out to `ffmpeg` instead of linking an audio library,
and both are fail-soft: a missing or crashing helper process produces a
status-bar error, never a broken Rondine.

## Recording a voice message

### Process and PipeWire-pipe safety

`rec::Recording::start(env, chat)` (`src/gui/rec.rs`) spawns a single ffmpeg
process that captures the default PulseAudio/PipeWire source
(`-f pulse -i default`) and encodes it to mono 48 kHz Opus at 32 kbps in
VOIP mode, capped at `MAX_SECS = 3600` seconds, writing Ogg to **stdout**.
Two worker threads then run beside it:

- a *copy* thread streams stdout into `<tmp>/voice-<millis-stamp>.ogg`;
- a *meter* thread reads a second raw PCM output (8 kHz s16le on **stderr**)
  in 0.1-second blocks and pushes each block's peak sample into a shared
  `Arc<Mutex<Vec<u16>>>` levels buffer.

The mic is fed through a pipe, so the safety property is structural: if
Rondine dies — even badly — the pipe breaks and ffmpeg stops capturing on
its own. Reinforced in code, `Drop for Recording` kills and waits the child,
joins both threads, and deletes the temp file unless `keep` was set (i.e.
unless the recording was successfully finished). In the updated GUI, at most
one recording exists at a time in `Gui.rec: Option<rec::Recording>`
(`src/gui/main.rs`); every cancel path simply sets that field to `None`,
which drops the `Recording` and lets `Drop` do the cleanup. Besides
`Msg::RecCancel` and Esc (the `cancel()` chain takes `self.rec`), an
in-progress recording is also dropped when a call starts or is accepted
(the microphone is exclusive) and in `leave_chat()`, so a half-recorded
voice message can never land in a different chat.

### Live level meter

While recording, the composer bar is replaced by a recorder strip
(`recorder` in `src/gui/ui.rs`) showing elapsed time, a red dot, and a live
waveform built from `Recording::live_wave(40)`: the last 40 peaks mapped onto
a 0–31 fixed scale (`WAVE_MAX`) so the volume is visible even at low levels.
On finish, the final `Voice.wave` rescales peaks against the recording's own
maximum, floor-limited (`top.max(200)`) so background noise maps to zero.

### Finish and send

`Recording::finish(reply_to)` writes `q` to ffmpeg's stdin (a graceful stop),
joins the copy thread, and rejects anything under 400 bytes ("headers only",
i.e. nothing came from the mic) with *non ho registrato niente: controlla il
microfono*. On success it flips `keep` to true and returns a `Voice` carrying
the temp path, duration (≥ 1 s), wave, environment, chat, and optional
reply target.

Before recording can even start, `Msg::RecStart` (`src/gui/main.rs`) refuses
if a call that `uses_mic()` is active ("microfono in uso nella chiamata") or
if a recording is already in flight; otherwise it calls
`rec::Recording::start(env, chat)` with the current chat and any start error
goes to the status bar. `Msg::RecSend` takes the `Recording` out of
`Gui.rec`, detaches the pending reply target, runs `finish` on a plain thread
(ffmpeg needs a moment to close the file), and delivers the result back
through `Task::perform` as `Msg::Recorded`. On success it wraps the result as
`SendKind::Voice { path, seconds, wave }` inside a `SendJob` (peer, peer id,
and `reply_to`) sent as `Request::Send`, routed to the recording's own
environment via `in_env`; `Msg::Recorded(Err)` just shows the error in the
status bar. The
backend worker (`src/backend/tg/worker.rs`) uploads via `send_voice` as an
`audio/ogg` document with `voice: true`, a duration, and the wave packed
(`wave_pack(wave_resample(wave, 100))`) — the same Telegram voice-message
shape — then deletes the local temp file. So the recorder's output is an
ordinary outgoing attachment: no special transport.

```mermaid
sequenceDiagram
    participant C as Composer (Msg::RecStart)
    participant R as Recording (rec.rs)
    participant F as ffmpeg
    participant G as GUI update (Msg::RecSend)
    participant W as Backend worker
    participant T as Telegram

    C->>C: reject if a call uses_mic or rec already active
    C->>R: Recording::start(env, chat)
    R->>F: spawn, pulse default in, opus 32k on stdout pipe
    Note over R: copy thread writes voice-millis.ogg, meter thread fills levels
    G->>R: take rec, finish(reply_to) on a plain thread
    R->>F: write q to stdin, join copy thread
    alt under 400 bytes
        R-->>G: Err (non ho registrato niente) to status bar
    else ok
        R-->>G: Voice (path, seconds, wave, env, chat, reply_to)
        G->>W: Request::Send with SendKind::Voice
        W->>T: send_voice as audio/ogg document, voice true
        W->>W: delete the temp file
    end
```

Caption: the voice-recording lifecycle — start gate, ffmpeg pipe, the
graceful `finish`, and the hand-off to the normal send pipeline.

## Transcribing a voice message on-device

### The licensing/dependency boundary

`asr/` is a **separate Cargo crate** (own `[workspace]`, declared in
`asr/Cargo.toml` as `GPL-3.0-or-later`) producing the `rondine-asr` binary;
its dependency is `tinyasr`, pinned to the revision used by Telegram Android
13.4.4. `CHIAMATE.md` states the rule explicitly: no GPL inside the Rondine
binary, which is one reason `asr/` is a program rather than a library. The
boundary pays three dividends: Rondine links none of the GPL code, the model's
memory is freed when the helper exits, and a tinyasr crash cannot take Rondine
down with it.

### Setup: `asr/install.sh`

`install.sh` (run from the `asr/` folder) does everything in one shot:

1. Downloads `en-es-it-pt.tzf.gz` (the multilingual tinyasr model) and
   `silero_vad.onnx.gz` (Silero VAD) from the pinned tinyasr revision and
   verifies both with `sha256sum -c`.
2. Builds `rondine-asr` with `cargo build --release --locked`.
3. Installs the binary to `~/.local/bin/rondine-asr` and the model files
   (`model.tzf`, `vad.onnx`) into the XDG data directory
   `${XDG_DATA_HOME:-~/.local/share}/rondine/asr` — which is where
   `paths::data_dir()` looks for them at runtime.

### Discovery and the not-installed error

`asr::find()` (`src/asr.rs`) resolves everything before any download happens:
it looks for `rondine-asr` (with `EXE_SUFFIX`) next to the Rondine executable
first, then anywhere on `PATH` (via `worker::which`), and requires both
`<data>/asr/model.tzf` and `<data>/asr/vad.onnx` to exist. If any piece is
missing it returns the error string *"non installata (asr/install.sh)"*,
pointing the user at the setup script.

### The driver: `Asr::run`

`Asr::run(audio)` decodes with a first `ffmpeg` child (`-nostdin`, capped at
one hour, `-vn -ac 1 -ar 16000 -f f32le pipe:1`) and pipes that raw 16 kHz
mono f32-LE stream into `rondine-asr <lang> <model> <vad>` on stdin. The
language is forced from the interface locale (`i18n::lang()` → `it` or `en`)
on purpose: with a single language the engine guesses less and errs less than
with auto-detect. The helper (`asr/src/main.rs`) loads the tinyasr models,
checks the language is supported, sets 4 threads, and streams words back to
stdout joined by spaces. Failure semantics are explicit in `run`:

- ffmpeg spawn failure → `ffmpeg: <err>`;
- helper exit failure → its stderr text becomes the error;
- ffmpeg decode failure → the translated "audio illeggibile" error;
- success → trimmed transcript on stdout (possibly empty: the UI shows
  "Nessuna parola riconosciuta" for an empty result).

If the helper errors, ffmpeg is killed so the pipe can't dangle.

### One-at-a-time gate and temp-file lifecycle

`worker::transcribe_job` (`src/worker.rs`) serializes all transcriptions
through a `const Semaphore(1)`: the tinyasr worker already uses several
cores, so parallel transcriptions are pointless contention. The spawned task:

1. calls `asr::find()` **before** downloading (no point fetching audio with no
   engine installed);
2. downloads the voice note into `<tmp>/asr-<peer>-<id>.ogg` via the backend's
   `download_media_to` closure (the dispatcher in `src/backend/tg/worker.rs`
   or `src/backend/wa/worker.rs` supplies the service-specific download);
3. runs `asr.run` in `spawn_blocking` (it's synchronous subprocess work);
4. deletes the temp file unconditionally, then sends
   `Response::Transcribed { peer, id, res }` on the response channel.

### From response to UI state

The GUI's `Msg::Transcribe(id)` (fired by the "Trascrivi" button under a voice
bubble) calls `app.toggle_transcript`, which manages per-message state in
`app.transcripts: HashMap<(ChatId, i32), AsrState>` where `AsrState` is
`Busy | Shown(String) | Hidden(String)`. First press sends `Request::Transcribe`
and stores `Busy`; `sync.rs` applies `Response::Transcribed` by inserting
`Shown(text)` (or removing the entry and showing a status-bar error on
failure). `Hidden` exists so hiding the text is free — the transcript is never
re-requested just to re-show it — and the button is disabled while `Busy`.

```mermaid
sequenceDiagram
    participant UI as GUI (Msg::Transcribe)
    participant App as App state
    participant W as Backend worker
    participant J as transcribe_job
    participant F as ffmpeg
    participant R as rondine-asr
    participant S as sync.rs

    UI->>App: toggle_transcript(peer, id)
    Note over App: no state yet, so store Busy
    App->>W: Request::Transcribe { peer, id, media }
    W->>J: transcribe_job + download_media_to closure
    Note over J: acquire GATE semaphore (1 at a time)
    J->>J: asr::find() first, error if not installed
    J->>W: download voice note to tmp asr-peer-id.ogg
    J->>F: spawn, stdin is the audio file
    F-->>R: stdout of f32le 16 kHz mono PCM via pipe
    R-->>J: transcript text on stdout
    J->>J: delete the temp file
    J->>S: Response::Transcribed { peer, id, res }
    S->>App: transcripts insert Shown(t) or remove + status error
    App-->>UI: bubble shows text or the Trascrivi button again
```

The transcribe request/response flow: the GUI toggles per-message state, the
backend worker downloads the voice note, and a gate-serialized job pipes
ffmpeg-decoded PCM into `rondine-asr` before the result lands back in `App`.

## Tests and boundaries worth knowing

`src/gui/rec.rs` ships two ffmpeg-backed unit tests (they skip when ffmpeg is
absent) that substitute a synthetic sine source (`lavfi sine=frequency=440`)
for the microphone: one asserts a real recording produces a valid Ogg/Opus
file, a live non-flat wave, correct seconds, and a wave that survives the
pack/resample/unpack round-trip Telegram performs; the other asserts a
cancelled or silent-input recording leaves no temp file behind.

Key invariants to preserve when changing this subsystem:

- Never link tinyasr (or any GPL code) into the Rondine binary — the helper
  process boundary is a licensing and crash-isolation requirement
  (`CHIAMATE.md`, `asr/Cargo.toml`).
- Recording cleanup is owned by `Drop`: any new early-exit path must not set
  `keep`, or temp Ogg files leak into `<tmp>`.
- `transcribe_job` checks `asr::find()` before downloading and always deletes
  its temp file — keep both when editing.
- The transcript language follows the UI locale, not audio detection; a new
  locale without a corresponding tinyasr language must be mapped before it can
  be passed through.

Related: the request/response envelope used here lives in
[Request/Response Protocol](../architecture/request-response-protocol.md),
temp/data paths in [Storage and Paths](../concepts/storage-and-paths.md), the
voice wave encoding in [Media Actions and Clipboard](../features/media-actions-and-clipboard.md),
the message loop in the [GUI](../frontends/gui.md), and build/install details
in [Build and Platforms](../operations/build-and-platforms.md).
