-- Writing a learned style from its analyses (#385,
-- docs/spec/learned-styles.md, ADR-0052).
--
-- `names` is the style's list of the names its analyses met, with the
-- names the user allowed per section, as JSON (empty for none). It is a
-- column of the style's row, so a linked copy follows it and an
-- independent copy keeps it. `suggested_settings` (migration 94) holds
-- what the last writing suggested, as JSON.
ALTER TABLE learned_style ADD COLUMN names TEXT NOT NULL DEFAULT '';

-- Pending text: what the learning job wrote for a field (the render line
-- or a section), or what arrived in an item file, waiting for the user
-- to accept or discard it. One per field; a newer one replaces it. It is
-- a table of its own so that a linked copy never follows it and an
-- independent copy starts without it; a move and a project package keep
-- it with its style. `written_at` is Unix time in milliseconds.
CREATE TABLE style_pending (
    style_id   TEXT NOT NULL REFERENCES learned_style (id) ON DELETE CASCADE,
    field      TEXT NOT NULL,
    text       TEXT NOT NULL,
    written_at INTEGER NOT NULL,
    PRIMARY KEY (style_id, field)
) STRICT;
