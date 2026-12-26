-- Migration 0001: initial P1 schema for AI Session Cleaner.
--
-- Design notes:
--  * PIDs are never used as permanent identity. Process instances get an
--    internal UUID (`processes.id`) and are correlated by (pid, started_at).
--  * Client session formats differ per agent, so `sessions.source_format`
--    records the adapter that produced a row and no client-specific columns
--    are hard-coded here.
--  * Relations between entities are stored with explicit evidence and a
--    confidence score so inferred links can be reviewed later.
--  * No destructive operations are performed by this migration.

CREATE TABLE IF NOT EXISTS agents (
    id              TEXT PRIMARY KEY,
    name            TEXT NOT NULL,
    vendor          TEXT,
    adapter_id      TEXT,
    executable_path TEXT,
    metadata_json   TEXT NOT NULL DEFAULT '{}',
    created_at      TEXT NOT NULL,
    updated_at      TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS processes (
    id              TEXT PRIMARY KEY,
    agent_id        TEXT REFERENCES agents(id) ON DELETE SET NULL,
    pid             INTEGER NOT NULL,
    started_at      TEXT NOT NULL,
    ended_at        TEXT,
    executable_path TEXT,
    window_title    TEXT,
    is_foreground   INTEGER NOT NULL DEFAULT 0 CHECK (is_foreground IN (0, 1)),
    last_seen_at    TEXT NOT NULL,
    metadata_json   TEXT NOT NULL DEFAULT '{}'
);
CREATE INDEX IF NOT EXISTS idx_processes_pid_started ON processes(pid, started_at);
CREATE INDEX IF NOT EXISTS idx_processes_agent ON processes(agent_id);

CREATE TABLE IF NOT EXISTS agent_events (
    id                  INTEGER PRIMARY KEY AUTOINCREMENT,
    agent_id            TEXT REFERENCES agents(id) ON DELETE SET NULL,
    process_instance_id TEXT REFERENCES processes(id) ON DELETE SET NULL,
    event_type          TEXT NOT NULL,
    occurred_at         TEXT NOT NULL,
    payload_json        TEXT NOT NULL DEFAULT '{}'
);
CREATE INDEX IF NOT EXISTS idx_agent_events_agent_time ON agent_events(agent_id, occurred_at);
CREATE INDEX IF NOT EXISTS idx_agent_events_time ON agent_events(occurred_at);

CREATE TABLE IF NOT EXISTS workspaces (
    id              TEXT PRIMARY KEY,
    name            TEXT NOT NULL,
    path            TEXT NOT NULL,
    normalized_path TEXT NOT NULL UNIQUE,
    first_seen_at   TEXT NOT NULL,
    last_seen_at    TEXT NOT NULL,
    metadata_json   TEXT NOT NULL DEFAULT '{}'
);

CREATE TABLE IF NOT EXISTS sessions (
    id                  TEXT PRIMARY KEY,
    agent_id            TEXT REFERENCES agents(id) ON DELETE SET NULL,
    process_instance_id TEXT REFERENCES processes(id) ON DELETE SET NULL,
    workspace_id        TEXT REFERENCES workspaces(id) ON DELETE SET NULL,
    title               TEXT,
    source_format       TEXT NOT NULL,
    source_path         TEXT,
    started_at          TEXT NOT NULL,
    last_activity_at    TEXT NOT NULL,
    message_count       INTEGER NOT NULL DEFAULT 0,
    metadata_json       TEXT NOT NULL DEFAULT '{}'
);
CREATE INDEX IF NOT EXISTS idx_sessions_agent ON sessions(agent_id);
CREATE INDEX IF NOT EXISTS idx_sessions_workspace ON sessions(workspace_id);
CREATE INDEX IF NOT EXISTS idx_sessions_activity ON sessions(last_activity_at);

CREATE TABLE IF NOT EXISTS messages (
    id              TEXT PRIMARY KEY,
    session_id      TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    sequence        INTEGER NOT NULL,
    role            TEXT NOT NULL,
    created_at      TEXT NOT NULL,
    content_excerpt TEXT,
    token_count     INTEGER,
    metadata_json   TEXT NOT NULL DEFAULT '{}',
    UNIQUE (session_id, sequence)
);
CREATE INDEX IF NOT EXISTS idx_messages_session ON messages(session_id, sequence);

CREATE TABLE IF NOT EXISTS artifacts (
    id              TEXT PRIMARY KEY,
    workspace_id    TEXT REFERENCES workspaces(id) ON DELETE SET NULL,
    session_id      TEXT REFERENCES sessions(id) ON DELETE SET NULL,
    agent_id        TEXT REFERENCES agents(id) ON DELETE SET NULL,
    path            TEXT NOT NULL,
    normalized_path TEXT NOT NULL UNIQUE,
    size_bytes      INTEGER NOT NULL DEFAULT 0,
    created_at      TEXT NOT NULL,
    modified_at     TEXT NOT NULL,
    origin          TEXT NOT NULL DEFAULT 'unknown'
                    CHECK (origin IN ('ai_generated', 'ai_modified', 'ai_deleted', 'unknown')),
    confidence      REAL NOT NULL DEFAULT 0.0 CHECK (confidence >= 0.0 AND confidence <= 1.0),
    metadata_json   TEXT NOT NULL DEFAULT '{}'
);
CREATE INDEX IF NOT EXISTS idx_artifacts_workspace ON artifacts(workspace_id);
CREATE INDEX IF NOT EXISTS idx_artifacts_session ON artifacts(session_id);
CREATE INDEX IF NOT EXISTS idx_artifacts_agent ON artifacts(agent_id);

CREATE TABLE IF NOT EXISTS file_events (
    id                  INTEGER PRIMARY KEY AUTOINCREMENT,
    artifact_id         TEXT REFERENCES artifacts(id) ON DELETE SET NULL,
    agent_id            TEXT REFERENCES agents(id) ON DELETE SET NULL,
    session_id          TEXT REFERENCES sessions(id) ON DELETE SET NULL,
    process_instance_id TEXT REFERENCES processes(id) ON DELETE SET NULL,
    path                TEXT NOT NULL,
    event_type          TEXT NOT NULL,
    occurred_at         TEXT NOT NULL,
    evidence_json       TEXT NOT NULL DEFAULT '{}'
);
CREATE INDEX IF NOT EXISTS idx_file_events_time ON file_events(occurred_at);
CREATE INDEX IF NOT EXISTS idx_file_events_path ON file_events(path);

CREATE TABLE IF NOT EXISTS relations (
    id              TEXT PRIMARY KEY,
    source_type     TEXT NOT NULL,
    source_id       TEXT NOT NULL,
    target_type     TEXT NOT NULL,
    target_id       TEXT NOT NULL,
    relation_type   TEXT NOT NULL,
    confidence      REAL NOT NULL DEFAULT 0.0 CHECK (confidence >= 0.0 AND confidence <= 1.0),
    evidence_json   TEXT NOT NULL DEFAULT '{}',
    created_at      TEXT NOT NULL,
    UNIQUE (source_type, source_id, target_type, target_id, relation_type)
);
CREATE INDEX IF NOT EXISTS idx_relations_source ON relations(source_type, source_id);
CREATE INDEX IF NOT EXISTS idx_relations_target ON relations(target_type, target_id);

CREATE TABLE IF NOT EXISTS quarantine (
    id              TEXT PRIMARY KEY,
    original_path   TEXT NOT NULL,
    quarantine_path TEXT NOT NULL UNIQUE,
    size_bytes      INTEGER NOT NULL DEFAULT 0,
    sha256          TEXT,
    reason          TEXT,
    state           TEXT NOT NULL DEFAULT 'quarantined'
                    CHECK (state IN ('quarantined', 'restored', 'purged')),
    quarantined_at  TEXT NOT NULL,
    restored_at     TEXT,
    metadata_json   TEXT NOT NULL DEFAULT '{}'
);
CREATE INDEX IF NOT EXISTS idx_quarantine_state ON quarantine(state);

CREATE TABLE IF NOT EXISTS protection_rules (
    id              TEXT PRIMARY KEY,
    name            TEXT NOT NULL,
    rule_type       TEXT NOT NULL,
    pattern         TEXT NOT NULL,
    enabled         INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
    priority        INTEGER NOT NULL DEFAULT 100,
    description     TEXT,
    created_at      TEXT NOT NULL,
    updated_at      TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS settings (
    key         TEXT PRIMARY KEY,
    value_json  TEXT NOT NULL,
    updated_at  TEXT NOT NULL
);
