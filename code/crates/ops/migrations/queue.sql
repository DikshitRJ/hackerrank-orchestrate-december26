CREATE TABLE IF NOT EXISTS ops.jobs (
    id BIGSERIAL PRIMARY KEY,
    kind TEXT NOT NULL,
    idem_key TEXT NOT NULL,
    payload JSONB NOT NULL DEFAULT '{}'::jsonb,
    status TEXT NOT NULL DEFAULT 'queued' CHECK (status IN ('queued', 'running', 'done', 'failed')),
    attempts INTEGER NOT NULL DEFAULT 0,
    max_attempts INTEGER NOT NULL DEFAULT 5,
    run_after TIMESTAMPTZ NOT NULL DEFAULT now(),
    last_error TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX IF NOT EXISTS jobs_open_key ON ops.jobs (kind, idem_key) WHERE status IN ('queued', 'running');
CREATE INDEX IF NOT EXISTS jobs_ready ON ops.jobs (run_after) WHERE status = 'queued';
