---
type: concept
title: Media cache and conversion
description: Rondine's low-RAM media pipeline — how stickers, photos, GIFs and video thumbnails are downloaded once into an on-disk asset cache, converted to PNG/APNG off the async runtime, tracked in App state, and pruned to a size cap.
tags: [media, cache, png, apng, gif, conversion, low-ram, avatars]
sources:
  - id: openwiki-source-9fec9d1af408501c9c455161
    resource: repo://src/app.rs
  - id: openwiki-source-1317db6898e1cf0daa186e3d
    resource: repo://src/backend/tg/mod.rs
  - id: openwiki-source-52b2e9fac92c4d8e41db7b04
    resource: repo://src/backend/tg/worker.rs
  - id: openwiki-source-6b228622f1f9b7bfe3586413
    resource: repo://src/gui/imgcache.rs
  - id: openwiki-source-f985e52353b94464277d2b2d
    resource: repo://src/gui/main.rs
  - id: openwiki-source-f57a68e955fb9bbaf4aac2fd
    resource: repo://src/gui/net.rs
  - id: openwiki-source-73d3b88eef9cdf3ebbf1dd27
    resource: repo://src/gui/settings.rs
  - id: openwiki-source-f49ad8bfdc46902545ddf2aa
    resource: repo://src/gui/ui.rs
  - id: openwiki-source-4466ece223872f4ff62d48b9
    resource: repo://src/loader.rs
  - id: openwiki-source-b55a21a31ede1b56cd31a6a6
    resource: repo://src/main.rs
  - id: openwiki-source-514af1f9d4353b80cbbf634c
    resource: repo://src/paths.rs
generated: { by: "openwiki/0.7.2", at: "2026-12-19T13:49:24.509Z" }
verified:
  - by: openwiki/0.7.2
    at: 2026-12-19T13:49:24.509Z
---

# Media cache and conversion

The project's RAM goal shapes the media pipeline: no decoded image lives in the
heap longer than one conversion, and every visible asset ends up as a PNG (or
APNG) file on disk that the renderer reads by path. The kitty terminal protocol
reads the file itself; sixel and iced load it when needed (see
[Terminal graphics](../frontends/terminal-graphics.md) and
[Desktop GUI](../frontends/gui.md)).

## Flow

```
App::refresh_preview_queue / ensure_previews     (state decides what is visible)
        │ Request::Conv(MediaRef)      ── skipped if in previews, pending, or backing off
        ▼
backend dispatcher  ── Semaphore(2) ──▶ worker::conv_job(key, backend::fetch_raw)
        │                                   │
        │                     loader::convert_to_png(key, fetch)
        │                       ├─ assets/<key>.png exists? → done
        │                       ├─ fetch → assets/<key>.<ext>  (raw original, downloaded once)
        │                       └─ spawn_blocking(convert_sync) → assets/<key>.png
        ▼
Response::Converted((key, Result<PathBuf>)) ──▶ sync: previews[key] = path | conversion_failed(key)
```

## Cache layout

All files live in `paths::media_dir()` = `<data>/rondine/assets/`:

| File | Producer |
| --- | --- |
| `<key>.<ext>` | `loader::cache_raw` — the original as downloaded (`jpg`, `png`, `webp`, `gif`, `bin`) |
| `<key>.png` | `loader::cache_png` — the converted, renderable image |
| `<key>.mp4` | Telegram GIF (animated mp4 ≤ 8 MiB) fetched whole into the cache; its preview is a static ffmpeg poster, animation renders from the mp4 |
| `avatars/<photo_id>.jpg` | `paths::avatar_path` — small profile pictures |

`key` comes from the backend's `MediaRef`: Telegram uses the hex MD5 of the
server media id; WhatsApp builds its own stable key. The cache is shared across
media types and across backends.

## Fetching originals

Each backend provides `fetch_raw(client, media) -> PathBuf`, which downloads
the original into `cache_raw` only if absent:

- **Telegram**: an animated document (a "GIF", mp4 ≤ 8 MiB) is downloaded as a
  full `<key>.mp4`; ordinary videos only fetch the largest thumbnail (as `jpg`),
  never the video file. When a Telegram GIF arrives at the worker already in
  cache as a static thumbnail, `wants_gif_file` detects the missing `.mp4` and
  downloads it before converting, so the row can upgrade to a live animation.
- **WhatsApp**: for videos the JPEG thumbnail embedded in the message is
  written directly; other media are downloaded and decrypted from the CDN.

## Conversion rules (`loader::convert_sync`)

If the cached file has an `.mp4` extension (a Telegram GIF), no decoding happens
in Rust at all: `ffmpeg` writes a single-frame poster (`-frames:v 1`) scaled to
at most 640 px wide as `<key>.png`; a failing or missing `ffmpeg` surfaces as a
conversion error.

For everything else the input format is sniffed from magic bytes, not trusted
from the extension:

| Input | Output |
| --- | --- |
| APNG (PNG with an `acTL` chunk in the first 1 KiB) | bytes copied unchanged — kitty animates it |
| static PNG ≤ 1000 px on the long side (read from IHDR, no decode) | bytes copied |
| static PNG larger, JPEG, WebP, other | decoded with the long side capped at 1000 px (`decode_cap`), re-encoded as RGBA PNG |
| GIF ≤ 700 px (logical size read from the GIF header) | re-encoded as APNG (max 80 frames) by `gif_to_apng` |
| GIF larger | first frame, capped and encoded as PNG |

`gif_to_apng` keeps RAM flat with two passes: the first counts frames (the APNG
header needs the exact count), the second decodes and writes one frame at a
time, rejecting frames whose size differs from the first. A source comment
notes that accumulating frames previously cost up to ~150 MB (80 RGBA frames at
700×700). Frame delays are clamped to 20–600 ms and also applied to the first
frame.

`convert_to_png` runs the synchronous conversion in `spawn_blocking`. If the
conversion fails or the blocking task panics, the partial `<key>.png` is
removed — otherwise `exists()` would return a broken file forever.

Animated Telegram stickers (TGS/Lottie) and video stickers (WebM) are not
converted: `MediaPrefs::auto` excludes animated stickers, and the README
explains that rendering them would need heavy C libraries (rlottie/libvpx).

## State tracking and retries

In `App` (see [App state and sync](../architecture/app-state-and-sync.md)):

- `previews: HashMap<key, PathBuf>` — converted files ready to draw;
- `pending: HashSet<key>` — conversions in flight (never requested twice);
- `failed: HashMap<key, (Instant, u32)>` — exponential backoff 1 s → 60 s, so a
  broken asset is not re-downloaded on every layout change.

`MediaPrefs` (chosen by the GUI in *Settings*; the TUI keeps the default of all
on, and the GUI forces everything off in low-power mode) decides which rows
auto-convert via `MediaPrefs::auto`: animated sticker rows never, static sticker
rows always, photo rows and GIF videos (`Video { gif: true }`) follow `photos`,
regular video thumbnails follow `video_thumbs`, and every other row type is
skipped. Opened sticker sets are auto-converted too (first 24 docs), bypassing
the prefs filter. The GUI's "load preview" action requests a single preview
when auto-download is off.

## Concurrency

Both dispatchers limit conversions to two at a time with a `Semaphore(2)`. On
Telegram the avatar downloads share that semaphore because the whole chat list
requests avatars at startup; WhatsApp uses a separate `Semaphore(4)` for
avatar lookups.

## Avatars

`App::request_avatars` sends one `Request::Avatar` per `photo_id` not yet
known, first checking whether `avatars/<photo_id>.jpg` already exists. Telegram
downloads the small (non-"big") peer photo into a `.part` file and renames it,
so a half-written file never looks cached. Failed ids stay in `avatar_asked`
and are not retried during the session.

## Pruning (on-disk assets)

`loader::prune_cache_to(max_bytes)` caps the regular files directly inside
`assets/` (not subdirectories, so `avatars/` is not pruned here) by a byte cap
and a file cap of `max(200, max_bytes / 64 KiB)`. Deletion is not pure
LRU-by-age: files are ranked first by regenerability, then by age.
PNG previews whose original (`<key>.<ext>`) is still in the cache rank first
because they can be rebuilt from disk without the network; PNGs without an
original come next; the raw originals are deleted last, because on WhatsApp a
file link expires and a deleted original can never be re-downloaded. Within
each group the oldest files (by mtime) go first.

- TUI: `prune_cache()` at startup with the built-in default of **512 MiB**
  (`CACHE_MAX_BYTES`), before any image reaches the terminal.
- GUI: `net::start` prunes to `settings.cache_bytes()` (choices 32, 128, 512,
  2048 MB in *Settings → Data and storage*; low-power mode caps it at 32 MB);
  "prune now" applies the configured value immediately. The same page shows
  usage per area (`dir_usage`) and can clear the media cache, avatars or the
  temp directory (`clear_dir`).

See [On-disk storage and paths](storage-and-paths.md) for the directory roots.

## In-memory decoded image cache (`src/gui/imgcache.rs`)

The on-disk cache answers "what can be drawn"; the GUI additionally caches
*decoded* images so iced does not re-read and re-decode the same file on every
scroll or chat switch — iced's `Handle::from_path` re-decodes during painting,
which is exactly what the low-RAM design avoids. `imgcache.rs` is a process-
wide cache of decoded RGBA buffers:

- Entries are keyed by `(path, mtime, length, side)`, so a replaced thumbnail
  is a different key and the old one is evicted naturally.
- Decoding happens once on a dedicated `imgcache` worker thread fed by a
  queue; the result (downscaled to at most 1024 px, or to the requested `side`)
  is kept as an RGBA `Handle` until the RAM budget forces eviction.
- Budget: 128 MiB normally, 32 MiB in low-power mode (`set_low`); when over
  the cap the least-recently-used entries are evicted down to ¾ of it. Failed
  decodes are recorded and not retried.
- Before an entry is decoded, `handle`/`thumb` fall back to
  `Handle::from_path` (no holes), and the queue guarantees the cached copy
  takes over on the next view. For grids, `ready` returns a cached handle only
  (never queues the original onto the UI thread) and the caller shows a
  placeholder instead.
- Each finished decode fires a `done()` signal subscribed by the GUI so
  waiting thumbnails appear and the window redraws without other events.
- `clear()` empties the cache, e.g. after the on-disk cache was cleared.

This layer sits entirely on top of the disk cache: it caches whatever files
`loader` produces, and does not change the fetch/convert contract.
