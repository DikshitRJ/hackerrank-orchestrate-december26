-- Approvals of the guard module. One row per decision about one case's plan.
CREATE TABLE IF NOT EXISTS ops.approvals (
    id BIGSERIAL PRIMARY KEY,
    case_id TEXT NOT NULL,
    plan JSONB NOT NULL,
    total_usd DOUBLE PRECISION NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('pending', 'approved', 'rejected', 'blocked', 'bookable')),
    reason TEXT,
    decided_by TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    decided_at TIMESTAMPTZ
);
-- A case has at most one open row. A person's decision closes the row.
CREATE UNIQUE INDEX IF NOT EXISTS approvals_open_case ON ops.approvals (case_id)
    WHERE status IN ('pending', 'bookable', 'blocked');
