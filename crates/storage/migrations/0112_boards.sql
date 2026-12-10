-- Boards of reference videos (#389, docs/spec/learned-styles.md,
-- ADR-0052): what the user can look at to remember a reference video,
-- made only when they tick *Make a board* while adding it.
--
-- `reference_video.board` is that tick; it travels with the reference
-- video. `reference_board` is the board made once the video is analysed
-- (for a link, its moments, which the analysis holds); `board_still` the
-- stills of a file's frame board, each a file in the `Boards` folder of
-- the style's owner (a project's folder, or the global library's). Both
-- tables are left out of project packages by name, and copies of a style
-- do not carry them: a reference video ticked and analysed with no
-- board row arrived without its board. Times are Unix time in
-- milliseconds; `at_ms` is from the video's start.
ALTER TABLE reference_video ADD COLUMN board INTEGER NOT NULL DEFAULT 0;

CREATE TABLE reference_board (
    video_id TEXT PRIMARY KEY NOT NULL
        REFERENCES reference_video (id) ON DELETE CASCADE,
    made_at  INTEGER NOT NULL
) STRICT;

CREATE TABLE board_still (
    id        TEXT PRIMARY KEY NOT NULL,
    video_id  TEXT NOT NULL REFERENCES reference_board (video_id) ON DELETE CASCADE,
    at_ms     INTEGER NOT NULL,
    file      TEXT NOT NULL
) STRICT;

CREATE INDEX board_still_video ON board_still (video_id, at_ms);
