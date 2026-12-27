-- Ideas made for a format, with the first line of their video (#859).

-- The format an idea was made for, 'short' or 'long' (VideoFormat): its
-- video starts in it. NULL for an idea from before this migration, whose
-- video follows its channel. Set once, when the theme is saved first; a
-- later save never changes it.
ALTER TABLE theme ADD COLUMN video_format TEXT
    CHECK (video_format IN ('short', 'long'));
-- The first words the narrator says; empty for an idea that has none.
ALTER TABLE theme ADD COLUMN first_line TEXT NOT NULL DEFAULT '';

-- The ranking's reason about the first line: the engine's 0-100 score on
-- whether it would hold a viewer, and how sure it was, 0-1. Both NULL when
-- the idea had no first line to judge (and on every ranking made before
-- this migration), both set otherwise.
ALTER TABLE theme ADD COLUMN hook_score INTEGER
    CHECK (hook_score BETWEEN 0 AND 100);
ALTER TABLE theme ADD COLUMN hook_confidence REAL
    CHECK (
        (hook_confidence IS NULL OR hook_confidence BETWEEN 0 AND 1)
        AND (hook_score IS NULL) = (hook_confidence IS NULL)
        AND (hook_score IS NULL OR ranked_at IS NOT NULL)
    );
