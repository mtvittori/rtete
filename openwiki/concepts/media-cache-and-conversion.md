---
type: concept
title: Media cache and conversion
description: Rondine's low-RAM media pipeline — how stickers, photos, GIFs and video thumbnails are downloaded once into an on-disk asset cache, converted to PNG/APNG or served as small JPEG originals, tracked in App state, and pruned by value under a byte cap.
tags: [media, cache, png, apng, gif, conversion, low-ram, avatars]
sources:
  - id: openwiki-source-9fec9d1af408501c9c455161
    resource: repo://src/app.rs
  - id: openwiki-source-1317db6898e1cf0daa186e3d
    resource: repo://src/backend/tg/mod.rs
  - id: openwiki-source-52b2e9fac92c4d8e41db7b04
    resource: repo://src/backend/tg/worker.rs
  - id: openwiki-source-f8b6ed185c6e26f9b0242389
    resource: repo://src/backend/wa/mod.rs
  - id: openwiki-source-0a069b3906143584680c8e59
    resource: repo://src/backend/wa/worker.rs
  - id: openwiki-source-6b228622f1f9b7bfe3586413
    resource: repo://src/gui/imgcache.rs
  - id: openwiki-source-f985e52353b94464277d2b2d
    resource: repo://src/gui/main.rs
  - id: openwiki-source-f57a68e955fb9bbaf4aac2fd
    resource: repo://src/gui/net.rs
  - id: openwiki-source-73d3b88eef9cdf3ebbf1dd27
    resource: repo://src/gui/settings.rs
  - id: openwiki-source-4466ece223872f4ff62d48b9
    resource: repo://src/loader.rs
  - id: openwiki-source-b55a21a31ede1b56cd31a6a6
    resource: repo://src/main.rs
  - id: openwiki-source-514af1f9d4353b80cbbf634c
    resource: repo://src/paths.rs
generated: { by: "openwiki/0.7.2", at: "2027-01-01T16:20:42.512Z" }
verified:
  - by: openwiki/0.7.2
    at: 2027-01-01T16:20:42.512Z
---

# Media cache and conversion

The project's RAM goal shapes the media pipeline: decoded frames are never held
in the heap longer than one conversion, and every visible asset ends up either
as a PNG/APNG file on disk that the renderer reads by path or — for the GUI —
as a small original JPEG shown as-is. The kitty terminal protocol needs the
converted file; sixel and the iced GUI load it when needed (see
[Terminal graphics](../frontends/terminal-graphics.md) and
[Desktop GUI](../frontends/gui.md)).

## Flow

```mermaid
flowchart TD
    APP["App::refresh_preview_queue / ensure_previews"] -->|"Request::Conv(MediaRef)"| DISP["backend dispatcher · Semaphore(2)"]
    DISP --> JOB["worker conv_job: key + backend fetch_raw"]
    JOB --> CTP["loader::convert_to_png(key, fetch)"]
    CTP -->|"cached_preview hit"| READY["return cached path"]
    CTP --> FETCH["fetch to assets/key.ext — the original, downloaded once"]
    FETCH --> AGAIN{"cached_preview hit after download?"}
    AGAIN -->|"yes"| READY
    AGAIN -->|"no"| BLK["spawn_blocking convert_sync into key.tmp.png"]
    BLK -->|"ok"| REN["rename tmp.png to key.png"]
    BLK -->|"error or panic"| DEL["delete partial tmp.png, report error"]
    READY --> RESP["Response::Converted (key, Result path)"]
    REN --> RESP
    DEL --> RESP
    RESP --> SYNC["sync: previews[key] = path, else conversion_failed(key)"]
```

*Conversion request lifecycle: the dispatcher gates two concurrent jobs, each
of which converts exactly once through `loader::convert_to_png`.*

## Cache layout

All files live in `paths::media_dir()` = `<data>/rondine/assets/`:

| File | Producer |
| --- | --- |
| `<key>.<ext>` | `loader::cache_raw` — the original as downloaded (`jpg`, `png`, `webp`, `gif`, `mp4`, `bin`) |
| `<key>.png` | `loader::cache_png` — the converted, renderable image (written via a `.tmp.png` rename) |
| `<key>.mp4` | Telegram GIF (animated mp4 ≤ 8 MiB) fetched whole into the cache; its preview is a static ffmpeg poster, animation renders from the mp4 |
| `<key>-t.jpg` | WhatsApp inline preview thumbnail from the message payload |
| `avatars/<photo_id>.jpg` | `paths::avatar_path` — small profile pictures |

`key` comes from the backend's `MediaRef`: Telegram uses the hex MD5 of the
server media id; WhatsApp builds its own stable key. The cache is shared across
media types and across backends.

## Fetching originals

Both backends provide `fetch_raw(client, media) -> PathBuf`, which downloads
the original into `cache_raw` only if absent. Both write through a temporary
`.part` file that is renamed into place only after the full bytes are written,
so a truncated download (or an app quit mid-download) never looks cached;
Telegram additionally rejects empty results outright because an empty file
would stay in the cache looking valid forever.

- **Telegram**: a document carrying the `Animated` attribute (a "GIF", mp4
  ≤ 8 MiB, `GIF_MAX_BYTES`) is downloaded as a full `<key>.mp4`; ordinary
  videos only fetch the largest thumbnail (saved as `jpg`), never the video
  file. A failing sticker download is retried once through `sticker_from_set`,
  which re-fetches a fresh reference for the same sticker from its set — the
  reference carried by the message may no longer be valid. When a Telegram GIF
  arrives already cached as a static thumbnail, `wants_gif_file` detects the
  missing `.mp4` and the worker dispatches `fetch_raw` again before converting,
  so the row can upgrade to a live animation.
- **WhatsApp**: for videos above `POSTER_MAX_BYTES` (10 MiB) the JPEG
  thumbnail embedded in the message is used; smaller videos are downloaded as
  full `.mp4` just to extract a sharp poster frame. Other media are downloaded
  and decrypted from the CDN. Photos and videos also carry a blurred inline
  JPEG preview (`inline_preview`, keyed `<key>-t.jpg`) usable immediately while
  the real download proceeds.

## Conversion rules (`loader::convert_sync`)

If the cached file has an `.mp4` extension (a Telegram GIF), no decoding
happens in Rust at all: `ffmpeg` writes a single-frame poster (`-frames:v 1`)
scaled to at most 640 px wide as `<key>.png`; a failing or missing `ffmpeg`
surfaces as a conversion error.

Otherwise the input format is sniffed from magic bytes (`loader::sniff`), not
trusted from the extension:

| Input | Output |
| --- | --- |
| webm (video sticker) | ffmpeg first frame; `-c:v libvpx-vp9` is passed for webm so the internal VP9 decoder does not drop transparency |
| tgs (Lottie sticker) | rendered locally: `tgs_poster` produces a 512 px PNG of the first frame, or of the middle if the first is nearly empty (stickers often animate in); the gzipped JSON is capped at 8 MiB |
| APNG (PNG with an `acTL` chunk in the first 1 KiB) | bytes copied unchanged — kitty animates it |
| static PNG ≤ 1000 px on the long side (read from IHDR, no decode) | bytes copied |
| larger static PNG, JPEG, WebP, other | decoded with the long side capped at 1000 px (`decode_cap`), re-encoded as RGBA PNG |
| GIF ≤ 700 px (logical size read from the GIF header) | re-encoded as APNG (max 80 frames) by `gif_to_apng` |
| larger GIF | first frame, capped and encoded as PNG |

`gif_to_apng` keeps RAM flat with two passes: the first counts frames (the
APNG header needs the exact count), the second decodes and writes one frame at
a time, rejecting frames whose size differs from the first. A source comment
notes that accumulating frames previously cost up to ~150 MB (80 RGBA frames
at 700×700). Frame delays are clamped to 20–600 ms and also applied to the
first frame.

Animated stickers are still converted when requested — TGS with tlottie and
WebM via ffmpeg — but they are never *auto*-downloaded: moving stickers are
detected by sniffing the file content (`moving_sticker` caches per-key verdicts
because Telegram does not say so in attributes), and only the TUI animates
them frame by frame with its own `Tgs` renderer.

### JPEG preview mode (GUI)

The GUI calls `loader::show_jpeg()` once at startup, which flips a process-wide
flag: photo previews then come straight from the original cached JPEG, because
the PNG copy weighs about three times as much and was filling the cache. A
cached `<key>.jpg` is accepted directly only when it really is a JPEG (magic
bytes `FF D8 FF`) and at most 3 MiB (`JPEG_MAX_BYTES`); bigger or non-JPEG
files still go through conversion. This affects both lookup paths:
`cached_preview` returns the JPEG early, and `convert_to_png` re-checks it
after fetching, so a freshly downloaded small photo needs no conversion pass
at all. `loader::original` exposes such cached jpg/png originals for the full-size viewer.

`convert_to_png` runs the synchronous conversion in `spawn_blocking`, writing
to `<key>.tmp.png` first: if the conversion fails or the blocking task panics,
the partial temp file is removed (otherwise `exists()` would return a broken
file forever); on success it is atomically renamed to `<key>.png`.

## State tracking and retries

In `App` (see [App state and sync](../architecture/app-state-and-sync.md)):

- `previews: HashMap<key, PathBuf>` — converted files ready to draw;
- `pending: HashSet<key>` — conversions in flight (never requested twice);
- `failed: HashMap<key, (Instant, u32)>` — exponential backoff 1 s → 60 s, so a
  broken asset is not re-downloaded on every layout change.

`ensure_previews` skips keys already in `previews`/`pending` or inside the
backoff window, and short-circuits entirely when `cached_preview` finds the
asset on disk — inserting the path into `previews` without touching the
network (for GIF-typed rows it still queues the conversion so the mp4 can be
fetched later). The GUI forces auto-download off in low-power mode.

`MediaPrefs` (chosen by the GUI in *Settings*; the TUI keeps the default of
all on) decides which chat rows auto-convert via `MediaPrefs::auto`: sticker
rows always (they weigh only tens of kB), photo rows and GIF videos
(`Video { gif: true }`) follow `photos`, ordinary video thumbnails follow
`video_thumbs`, and every other row type is skipped.
`App::refresh_preview_queue` adds the documents of an opened sticker panel at
the front of the queue regardless of `MediaPrefs` and with no truncation — an
earlier overall cap left long sets (or whole ones) without images — bypassing
the per-row preferences filter that applies to chat history. The GUI's
"load preview" action requests a single preview when auto-download is off.

## Concurrency

Both dispatchers limit conversions to two at a time with a `Semaphore(2)`
(flat RAM). On Telegram avatar downloads run under a *separate*
`Semaphore(2)` (`pic_permits`) so the hundreds of avatars requested at startup
never make photos of the open chat wait.

## Avatars

`App::request_avatars` sends one `Request::Avatar` per `photo_id` not yet known
— contact-list avatars, faces of the open chat's senders, and the first
`MEMBER_PHOTOS` (40) members of the member card — first checking whether
`avatars/<photo_id>.jpg` already exists. It is gated on `MediaPrefs::avatars`.
Telegram downloads the small (non-"big") peer photo through `fetch_to` (bytes
buffered fully, `.part` file, rename), so a half-written file never looks
cached. Asked ids stay in `avatar_asked` and are not retried during the session.

The GUI adds an in-memory decode cache (`src/gui/imgcache.rs`): iced
re-reads and re-decodes a `Handle::from_path` file on every redraw, so the
module decodes each image once on a background thread (EXIF orientation
applied, downscaled to at most 1024 px on the long side) and keeps the RGBA
result under a budget of 128 MiB (32 MiB in low-power mode), evicting least-
recently-used entries down to three quarters of the cap. Until an entry is
decoded, views fall back to `Handle::from_path`, and finished decodings trigger
a redraw through a `done()` stream. Avatar preloading (`preload`) warms recent
profile photos at up to a quarter of the budget on a dedicated thread.

## Pruning

`loader::prune_cache_to(max_bytes)` first drops zero-byte files older than 60
seconds (`drop_empty` — interrupted downloads used to linger and count as
already-downloaded assets, so the image never appeared again), then lists the regular files directly inside `assets/` (not
subdirectories, so `avatars/` is not pruned here) and deletes until it fits
under the byte cap and a file cap of `max(200, max_bytes / 64 KiB)`. Deletion
is *value-ordered*, not purely oldest-first: PNG previews whose original is
still on disk rank first (they can be rebuilt from disk without the network),
then standalone PNGs, and originals last — on WhatsApp the download link
expires, and a deleted original can never be re-fetched. Inside each group the
oldest files go first; the `sfoltisce_prima_le_anteprime_rifacibili` test pins
this order.

- TUI: `prune_cache()` at startup against a hard-coded 512 MiB cap
  (`CACHE_MAX_BYTES`).
- GUI: `net::start` prunes to the configured `cache_mb` (choices 32, 128, 512,
  2048 MB in *Settings → Data and storage*; low-power clamps it to 32 MB),
  before anything else starts. A "prune now" action re-applies it
  immediately. The same page shows usage per area (`dir_usage`) and can clear
  the media cache, avatars or the temp directory (`clear_dir`); clearing also
  wipes the in-memory decode cache (`imgcache::clear`).

See [On-disk storage and paths](storage-and-paths.md) for the directory roots.
