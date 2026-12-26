-- User-registered custom AI clients (fallback for clients without a built-in
-- adapter). Only registration data is stored here — no client files are
-- modified, and Aster never deletes anything for a custom agent.
CREATE TABLE IF NOT EXISTS custom_agents (
    id                TEXT PRIMARY KEY,
    name              TEXT NOT NULL,
    vendor            TEXT NOT NULL DEFAULT '自定义',
    executable_path   TEXT,
    data_dir          TEXT,
    icon_path         TEXT,
    created_at        TEXT NOT NULL
);
