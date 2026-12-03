-- Learned styles (#382, docs/spec/learned-styles.md, ADR-0052): a way of
-- making videos as written text. A library item: owned by a project, or
-- by the global library when `owner_project_id` is NULL, its name unique
-- per owner ignoring case, with the sharing columns of migration 85 (a
-- linked copy follows its original's text through the triggers of
-- `sharing.rs`).
--
-- `visual` holds the Visual section's framing notes; what a drawing model
-- reads is `render_line`, apart. `suggested_settings` is kept for the
-- settings a style points to (#390) and is empty until then. Times are
-- Unix time in milliseconds.
CREATE TABLE learned_style (
    id                 TEXT PRIMARY KEY NOT NULL,
    profile_id         TEXT NOT NULL REFERENCES user_profile (id) ON DELETE CASCADE,
    owner_project_id   TEXT REFERENCES project (id) ON DELETE CASCADE,
    name               TEXT NOT NULL,
    render_line        TEXT NOT NULL DEFAULT '',
    visual             TEXT NOT NULL DEFAULT '',
    pacing             TEXT NOT NULL DEFAULT '',
    script             TEXT NOT NULL DEFAULT '',
    music              TEXT NOT NULL DEFAULT '',
    narration          TEXT NOT NULL DEFAULT '',
    themes             TEXT NOT NULL DEFAULT '',
    suggested_settings TEXT NOT NULL DEFAULT '',
    created_at         INTEGER NOT NULL,
    updated_at         INTEGER NOT NULL,
    shareable          INTEGER NOT NULL DEFAULT 0 CHECK (shareable IN (0, 1)),
    linked_from        TEXT REFERENCES learned_style (id) ON DELETE SET NULL,
    follows_name       TEXT,
    follows_project    TEXT
) STRICT;

CREATE UNIQUE INDEX learned_style_name
    ON learned_style (profile_id, IFNULL(owner_project_id, ''), name COLLATE NOCASE);
CREATE INDEX learned_style_linked_from ON learned_style (linked_from);
