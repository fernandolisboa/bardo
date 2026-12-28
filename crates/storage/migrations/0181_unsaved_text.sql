-- What the user typed on a video's Script stage and neither saved nor
-- discarded (#951): kept apart from the script and the music prompt, which
-- everything else reads, so that opening another video or closing Bardo
-- loses none of it.
CREATE TABLE unsaved_text (
    project_id TEXT NOT NULL REFERENCES video_project (id) ON DELETE CASCADE,
    -- 'script', 'script_note' or 'music_prompt'.
    field      TEXT NOT NULL,
    text       TEXT NOT NULL,
    -- The saved text the typing started from.
    typed_over TEXT NOT NULL,
    PRIMARY KEY (project_id, field)
) STRICT;
