-- Highlights in other languages (#718, docs/spec/highlights.md,
-- *Languages*).

-- What the captions of a cut say in their other language: which it is, how
-- it is shown and the opening line in it, JSON; NULL for captions in none.
ALTER TABLE timeline ADD COLUMN caption_translation TEXT;
-- What a line says in it; NULL until it is translated.
ALTER TABLE timeline_caption ADD COLUMN translation TEXT;

-- What was translated of a video's captions, so a sentence its cut gives up
-- and takes back is not paid for again. It goes wherever the video goes.
CREATE TABLE caption_translation (
    project_id  TEXT NOT NULL REFERENCES video_project (id) ON DELETE CASCADE,
    language    TEXT NOT NULL,
    -- The order they were made in: the latest of a sentence counts.
    position    INTEGER NOT NULL,
    source      TEXT NOT NULL,
    text        TEXT NOT NULL,
    PRIMARY KEY (project_id, language, position)
) STRICT;

-- The other language a highlight's first cut shows its captions in, and
-- how: off, instead, under.
ALTER TABLE highlight_video ADD COLUMN captions_in TEXT NOT NULL DEFAULT 'en';
ALTER TABLE highlight_video ADD COLUMN captions_show TEXT NOT NULL DEFAULT 'off';

-- What a dub says and when, in the piece's time, JSON:
-- [[text, start_ns, end_ns], …]; empty for any other voice.
ALTER TABLE piece_voice ADD COLUMN said TEXT NOT NULL DEFAULT '[]';
