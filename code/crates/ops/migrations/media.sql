-- Tables of the media module: text read from media by OCR or speech-to-text.
CREATE TABLE IF NOT EXISTS ops.media_text (
    media_path TEXT NOT NULL,
    sha256 TEXT NOT NULL,
    t_ms BIGINT NOT NULL,
    source TEXT NOT NULL CHECK (source IN ('ocr', 'asr')),
    text TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (media_path, sha256, t_ms, source)
);
