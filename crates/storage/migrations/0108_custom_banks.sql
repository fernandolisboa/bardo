-- Custom media banks described by a file (#443, docs/spec/dossier.md
-- *Bank description format (version 1)*, ADR-0056 point 2).
--
-- A profile's custom bank keeps its description as Bardo writes it (YAML,
-- read and validated again on every read) and whether its *Test search*
-- found results since that description was added: only then may it be
-- switched on. Its switch is a `media_bank_switch` row under its code
-- (`custom-` and its id), and its key, when it takes one, is in Windows
-- Credential Manager.
-- Its id is the profile's: a settings file brought into another profile
-- of the same install keeps the id the file gives.
CREATE TABLE custom_bank (
    id          TEXT NOT NULL,
    profile_id  TEXT NOT NULL REFERENCES user_profile (id) ON DELETE CASCADE,
    -- The description's name, kept to refuse a second bank of one name.
    name        TEXT NOT NULL,
    description TEXT NOT NULL,
    tested      INTEGER NOT NULL DEFAULT 0 CHECK (tested IN (0, 1)),
    -- Unix time in milliseconds.
    added_at    INTEGER NOT NULL,
    PRIMARY KEY (profile_id, id)
) STRICT;

CREATE UNIQUE INDEX custom_bank_name ON custom_bank (profile_id, name COLLATE NOCASE);
