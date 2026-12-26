-- Migration 0003: session source identity, source availability, content support.
--
-- Adds:
--   * sessions.source_session_id  — stable client-side session id (never a PID),
--     unique together with source_format so a re-indexed session is de-duplicated
--     instead of duplicated. Entries without a source id are kept as-is.
--   * sessions.source_status / source_status_reason / content_support — explicit
--     state for missing / unreadable / unsupported sources; no fabricated content.
--   * workspaces.source / path_accessible — how the workspace root was
--     identified and whether it is currently accessible.
--
-- Existing rows keep their data; new columns use safe defaults.

ALTER TABLE sessions ADD COLUMN source_session_id TEXT;
ALTER TABLE sessions ADD COLUMN source_status TEXT NOT NULL DEFAULT 'unknown'
    CHECK (source_status IN ('available', 'missing', 'unreadable', 'unsupported', 'unknown'));
ALTER TABLE sessions ADD COLUMN source_status_reason TEXT NOT NULL DEFAULT '';
ALTER TABLE sessions ADD COLUMN content_support TEXT NOT NULL DEFAULT 'unsupported'
    CHECK (content_support IN ('supported', 'unsupported', 'unavailable'));

CREATE UNIQUE INDEX IF NOT EXISTS idx_sessions_source_identity
    ON sessions(source_format, source_session_id)
    WHERE source_session_id IS NOT NULL;

ALTER TABLE workspaces ADD COLUMN source TEXT NOT NULL DEFAULT 'unknown'
    CHECK (source IN ('metadata', 'manual', 'instance_cwd', 'unknown'));
ALTER TABLE workspaces ADD COLUMN path_accessible INTEGER NOT NULL DEFAULT 1
    CHECK (path_accessible IN (0, 1));
