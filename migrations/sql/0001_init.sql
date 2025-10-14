-- 0001_init.sql
-- Creates core tables for guarded CLI runs

CREATE EXTENSION IF NOT EXISTS "uuid-ossp";

CREATE TABLE IF NOT EXISTS runs (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    status TEXT NOT NULL CHECK (status IN ('pending', 'running', 'succeeded', 'failed', 'aborted')),
    target_cli_cmdline TEXT NOT NULL,
    agent_mode TEXT NOT NULL CHECK (agent_mode IN ('off', 'assist', 'auto')),
    plan_hash TEXT,
    metadata JSONB DEFAULT '{}'::JSONB
);

CREATE TABLE IF NOT EXISTS steps (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    run_id UUID NOT NULL REFERENCES runs(id) ON DELETE CASCADE,
    idx INTEGER NOT NULL,
    name TEXT NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('pending', 'running', 'succeeded', 'failed', 'skipped', 'paused')),
    started_at TIMESTAMPTZ,
    finished_at TIMESTAMPTZ,
    stdout_ref TEXT,
    stderr_ref TEXT,
    artifacts_ref TEXT,
    parent_step_id UUID REFERENCES steps(id) ON DELETE SET NULL,
    metadata JSONB DEFAULT '{}'::JSONB,
    UNIQUE (run_id, idx)
);

CREATE TABLE IF NOT EXISTS artifacts (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    run_id UUID NOT NULL REFERENCES runs(id) ON DELETE CASCADE,
    step_id UUID REFERENCES steps(id) ON DELETE CASCADE,
    kind TEXT NOT NULL,
    path_or_blob TEXT NOT NULL,
    meta_json JSONB DEFAULT '{}'::JSONB,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS policies (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4 (),
    name TEXT NOT NULL,
    version TEXT NOT NULL,
    rules_json JSONB NOT NULL,
    enabled BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (name, version)
);

CREATE TABLE IF NOT EXISTS approvals (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    run_id UUID NOT NULL REFERENCES runs(id) ON DELETE CASCADE,
    step_id UUID REFERENCES steps(id) ON DELETE CASCADE,
    gate TEXT NOT NULL,
    decision TEXT NOT NULL CHECK (decision IN ('pending', 'approved', 'rejected')),
    decided_by TEXT,
    decided_at TIMESTAMPTZ,
    reason TEXT,
    metadata JSONB DEFAULT '{}'::JSONB
);

CREATE TABLE IF NOT EXISTS events (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4 (),
    run_id UUID NOT NULL REFERENCES runs (id) ON DELETE CASCADE,
    step_id UUID REFERENCES steps (id) ON DELETE CASCADE,
    ts TIMESTAMPTZ NOT NULL DEFAULT now(),
    level TEXT NOT NULL CHECK (
        level IN (
            'trace',
            'debug',
            'info',
            'warn',
            'error'
        )
    ),
    message_json JSONB NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_steps_run_id_idx ON steps (run_id, idx);

CREATE INDEX IF NOT EXISTS idx_events_run_id_ts ON events (run_id, ts DESC);

CREATE INDEX IF NOT EXISTS idx_events_message_json ON events USING GIN (message_json);

CREATE INDEX IF NOT EXISTS idx_artifacts_run_step ON artifacts (run_id, step_id);