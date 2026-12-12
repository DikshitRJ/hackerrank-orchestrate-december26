-- Run records, the model response cache and evaluator verdicts.
-- The owner role runs this. code/docker/postgres/initdb grants the agent and evaluator roles.
CREATE SCHEMA IF NOT EXISTS run;
CREATE SCHEMA IF NOT EXISTS cache;
CREATE SCHEMA IF NOT EXISTS eval;

CREATE TABLE run.runs (
    run_id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    started_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    mode TEXT NOT NULL CHECK (mode IN ('live', 'replay')),
    model_config JSONB NOT NULL,
    git_commit TEXT NOT NULL
);

CREATE TABLE run.cases (
    run_id BIGINT NOT NULL REFERENCES run.runs ON DELETE CASCADE,
    case_id TEXT NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('running', 'done', 'failed')),
    started_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    finished_at TIMESTAMPTZ,
    error TEXT,
    PRIMARY KEY (run_id, case_id)
);

CREATE TABLE run.decisions (
    run_id BIGINT NOT NULL,
    case_id TEXT NOT NULL,
    seq INTEGER NOT NULL,
    kind TEXT NOT NULL,
    payload JSONB NOT NULL,
    PRIMARY KEY (run_id, case_id, seq),
    FOREIGN KEY (run_id, case_id) REFERENCES run.cases ON DELETE CASCADE
);

CREATE TABLE run.tool_calls (
    run_id BIGINT NOT NULL,
    case_id TEXT NOT NULL,
    seq INTEGER NOT NULL,
    tool TEXT NOT NULL,
    input JSONB NOT NULL,
    output JSONB NOT NULL,
    ms BIGINT NOT NULL,
    PRIMARY KEY (run_id, case_id, seq),
    FOREIGN KEY (run_id, case_id) REFERENCES run.cases ON DELETE CASCADE
);

CREATE TABLE run.model_calls (
    run_id BIGINT NOT NULL,
    case_id TEXT NOT NULL,
    seq INTEGER NOT NULL,
    provider TEXT NOT NULL,
    model TEXT NOT NULL,
    purpose TEXT NOT NULL,
    request_hash TEXT NOT NULL,
    input_tokens BIGINT NOT NULL,
    output_tokens BIGINT NOT NULL,
    ms BIGINT NOT NULL,
    cached BOOLEAN NOT NULL,
    PRIMARY KEY (run_id, case_id, seq),
    FOREIGN KEY (run_id, case_id) REFERENCES run.cases ON DELETE CASCADE
);

CREATE TABLE cache.model_responses (
    request_hash TEXT PRIMARY KEY,
    provider TEXT NOT NULL,
    model TEXT NOT NULL,
    request JSONB NOT NULL,
    response_bytes BYTEA NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE eval.verdicts (
    run_id BIGINT NOT NULL REFERENCES run.runs ON DELETE CASCADE,
    case_id TEXT NOT NULL,
    verdict TEXT NOT NULL CHECK (verdict IN ('PASS', 'WARN', 'FAIL')),
    reason TEXT NOT NULL,
    checks JSONB NOT NULL,
    PRIMARY KEY (run_id, case_id)
);
