-- Migration 0002: session ownership, agent product / instance clarity.
--
-- Product hierarchy:
--   agents (agent products) -> processes (run instances) -> workspaces
--   -> sessions -> messages / artifacts
--
-- Existing tables are REUSED and extended instead of being duplicated:
--   * agents     = agent products      (+ icon_key, product_key)
--   * processes  = run instances       (+ instance_status)
--   * sessions   = sessions            (+ attribution, status, favorite, tags, sources)
--   * messages   = session messages    (+ session/created index)
--   * relations  = session relations   (polymorphic, already carries evidence_json + confidence)
--   * new: session_attribution_history — evidence and change history for manual/system attribution
--
-- Existing rows are preserved. Sessions that already have an agent_id keep their
-- agent (attribution = 'attributed'); sessions without one are marked unassigned
-- and are never guessed into an agent.

ALTER TABLE agents ADD COLUMN icon_key TEXT NOT NULL DEFAULT 'generic';
ALTER TABLE agents ADD COLUMN product_key TEXT;
CREATE UNIQUE INDEX IF NOT EXISTS idx_agents_product_key
    ON agents(product_key) WHERE product_key IS NOT NULL;

ALTER TABLE processes ADD COLUMN instance_status TEXT NOT NULL DEFAULT 'unknown'
    CHECK (instance_status IN ('running', 'exited', 'unknown'));
UPDATE processes
SET instance_status = CASE WHEN ended_at IS NULL THEN 'running' ELSE 'exited' END;

ALTER TABLE sessions ADD COLUMN attribution TEXT NOT NULL DEFAULT 'unassigned'
    CHECK (attribution IN ('attributed', 'unassigned'));
ALTER TABLE sessions ADD COLUMN attribution_source TEXT NOT NULL DEFAULT 'unknown'
    CHECK (attribution_source IN ('adapter', 'manual', 'unknown'));
ALTER TABLE sessions ADD COLUMN attribution_confidence REAL NOT NULL DEFAULT 0.0
    CHECK (attribution_confidence >= 0.0 AND attribution_confidence <= 1.0);
ALTER TABLE sessions ADD COLUMN workspace_source TEXT NOT NULL DEFAULT 'unknown'
    CHECK (workspace_source IN ('metadata', 'manual', 'unknown'));
ALTER TABLE sessions ADD COLUMN session_status TEXT NOT NULL DEFAULT 'unknown'
    CHECK (session_status IN ('active', 'idle', 'ended', 'unknown'));
ALTER TABLE sessions ADD COLUMN is_favorite INTEGER NOT NULL DEFAULT 0
    CHECK (is_favorite IN (0, 1));
ALTER TABLE sessions ADD COLUMN tags_json TEXT NOT NULL DEFAULT '[]';

-- Backfill: a session with an agent_id is attributed to that agent; a session
-- without one stays unassigned (never inferred).
UPDATE sessions
SET attribution = CASE WHEN agent_id IS NOT NULL THEN 'attributed' ELSE 'unassigned' END,
    attribution_source = CASE WHEN agent_id IS NOT NULL THEN 'adapter' ELSE 'unknown' END,
    attribution_confidence = CASE WHEN agent_id IS NOT NULL THEN 1.0 ELSE 0.0 END,
    workspace_source = CASE WHEN workspace_id IS NOT NULL THEN 'metadata' ELSE 'unknown' END;

CREATE INDEX IF NOT EXISTS idx_sessions_agent_activity
    ON sessions(agent_id, last_activity_at DESC);
CREATE INDEX IF NOT EXISTS idx_sessions_workspace_activity
    ON sessions(workspace_id, last_activity_at DESC);
CREATE INDEX IF NOT EXISTS idx_sessions_attribution
    ON sessions(attribution);

CREATE INDEX IF NOT EXISTS idx_messages_session_created
    ON messages(session_id, created_at);

-- Attribution change history: who changed the session -> agent (or workspace)
-- link, from what to what, and with which evidence.
CREATE TABLE IF NOT EXISTS session_attribution_history (
    id                    INTEGER PRIMARY KEY AUTOINCREMENT,
    session_id            TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    actor                 TEXT NOT NULL DEFAULT 'system' CHECK (actor IN ('system', 'user')),
    action                TEXT NOT NULL
                          CHECK (action IN ('assigned', 'reassigned', 'unassigned', 'workspace_linked', 'workspace_unlinked')),
    previous_agent_id     TEXT REFERENCES agents(id) ON DELETE SET NULL,
    new_agent_id          TEXT REFERENCES agents(id) ON DELETE SET NULL,
    previous_workspace_id TEXT REFERENCES workspaces(id) ON DELETE SET NULL,
    new_workspace_id      TEXT REFERENCES workspaces(id) ON DELETE SET NULL,
    evidence_json         TEXT NOT NULL DEFAULT '{}',
    created_at            TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_session_attr_history_session
    ON session_attribution_history(session_id, created_at);
CREATE INDEX IF NOT EXISTS idx_session_attr_history_agent
    ON session_attribution_history(new_agent_id);
