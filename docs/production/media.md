# Media at upload time

## Problem it solves

The plan reads stored media descriptions. A new media file needs a vision call before a plan can use it. A full rebuild of the index pays for every file again.

## What it does

The watcher hashes each media file and compares the hash with `code/media_index/media_index.sqlite`. It queues one `index_media` job for each new or changed file. An unchanged file gets no job. The job key is `<path>:<sha256>`, so the queue keeps one open job for the same content.

Two optional commands read text from media with local tools. They save the text in `ops.media_text` when `DATABASE_URL` is set.

## Commands

```sh
campaign-ops media scan --media-dir dataset/media --index code/media_index/media_index.sqlite
campaign-ops media scan --media-dir dataset/media --index code/media_index/media_index.sqlite --enqueue
campaign-ops media ocr <image or frame>        # needs tesseract
campaign-ops media transcribe <video>          # needs whisper, or whisper-cli, ffmpeg and WHISPER_MODEL
```

`--enqueue` needs `DATABASE_URL`.

## Numbers

We ran this command three times on the current data, with a release build, from the repository root:

```sh
campaign-ops media scan --media-dir dataset/media --index code/media_index/media_index.sqlite
```

Output of the first run:

```text
scanned 88 files, 23412768 bytes, in 68 ms
new 0, changed 0, unchanged 88
vision cost avoided: $0.0630 (88 skipped x $0.000716 per asset)
```

The second and third runs took 21 ms.

| Measure | Value |
|---|---|
| Assets scanned | 88 (60 images, 28 videos) |
| Bytes scanned | 23,412,768 |
| Scan time | 68 ms first run, 21 ms after |
| Changes found | 0 |
| Jobs a rebuild of everything needs | 88 assets, 373 vision calls |
| Jobs the watcher needs | 0 |
| Vision cost avoided | $0.0630 |

The cost per asset is the index build cost divided by the assets: $0.0630 / 88 = $0.000716. The build cost comes from `code/evaluation/usage_report.md` (373 calls). It is an average. A video costs more than an image.

Tools on the measurement machine: `ffmpeg` is installed. `tesseract`, `whisper` and `whisper-cli` are not installed. Therefore we did not run OCR or speech-to-text on real media. Without its tool, each command stops with a message:

```text
Error: tesseract is not on PATH; install it to use this command
Error: whisper or whisper-cli is not on PATH; install it to use this command
```

## Limits

- The watcher compares file content only. A new vision model or prompt version does not queue a job.
- The watcher does not report a file that someone deleted.
- The watcher reads each file into memory to hash it.
- The command runs once. A scheduler must call it after each upload.
- The command only queues jobs. It does not call a vision model.
- The plan does not read `ops.media_text`.
