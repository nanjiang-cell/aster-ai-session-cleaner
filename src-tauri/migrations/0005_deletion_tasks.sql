-- Unified deletion engine: tasks (one row per delete operation, also serves as
-- the deletion history) and per-object items (one row per processed object).
CREATE TABLE IF NOT EXISTS deletion_tasks (
    id            TEXT PRIMARY KEY,
    kind          TEXT NOT NULL,
    mode          TEXT NOT NULL,
    status        TEXT NOT NULL,
    created_at    TEXT NOT NULL,
    finished_at   TEXT,
    total         INTEGER NOT NULL DEFAULT 0,
    completed     INTEGER NOT NULL DEFAULT 0,
    failed        INTEGER NOT NULL DEFAULT 0,
    excluded      INTEGER NOT NULL DEFAULT 0,
    bytes         INTEGER NOT NULL DEFAULT 0,
    request_json  TEXT NOT NULL DEFAULT '{}',
    message       TEXT
);

CREATE TABLE IF NOT EXISTS deletion_task_items (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    task_id       TEXT NOT NULL,
    object_type   TEXT NOT NULL,
    object_id     TEXT NOT NULL,
    agent_id      TEXT,
    label         TEXT,
    path          TEXT,
    mode          TEXT NOT NULL,
    state         TEXT NOT NULL,
    error         TEXT,
    size_bytes    INTEGER NOT NULL DEFAULT 0,
    created_at    TEXT NOT NULL,
    finished_at   TEXT
);

CREATE INDEX IF NOT EXISTS idx_deletion_task_items_task
    ON deletion_task_items (task_id);

CREATE INDEX IF NOT EXISTS idx_deletion_tasks_created
    ON deletion_tasks (created_at);
