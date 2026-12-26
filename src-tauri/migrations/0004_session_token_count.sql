-- Migration 0004: token total on sessions.
--
-- The live scanner records the client-reported token total of a session
-- (Codex `token_count` events, DeepSeek Harness token usage totals) so the
-- session detail can show it. Existing rows keep NULL (unknown).

ALTER TABLE sessions ADD COLUMN token_count INTEGER;
