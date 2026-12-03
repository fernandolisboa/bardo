-- The style in use (#383, docs/spec/learned-styles.md, ADR-0052): a
-- channel's optional default style and a video's choice of style.
--
-- A channel with no row, or whose style was deleted (`style_id` NULL),
-- has no default.
--
-- A video with no row follows its channel. `choice` is kept apart from
-- the style it points at: `own` with its style and switched-on sections,
-- or `none`. A video whose own style was deleted (`own`, `style_id` NULL)
-- has no style and does not start following its channel.
--
-- `sections` holds the codes of the switched-on sections, joined by
-- commas.
CREATE TABLE channel_style (
    channel_id TEXT PRIMARY KEY NOT NULL REFERENCES channel (id) ON DELETE CASCADE,
    style_id   TEXT REFERENCES learned_style (id) ON DELETE SET NULL,
    sections   TEXT NOT NULL DEFAULT ''
) STRICT;

CREATE INDEX channel_style_style ON channel_style (style_id);

CREATE TABLE video_style (
    video_project_id TEXT PRIMARY KEY NOT NULL
        REFERENCES video_project (id) ON DELETE CASCADE,
    choice           TEXT NOT NULL CHECK (choice IN ('own', 'none')),
    style_id         TEXT REFERENCES learned_style (id) ON DELETE SET NULL,
    sections         TEXT NOT NULL DEFAULT ''
) STRICT;

CREATE INDEX video_style_style ON video_style (style_id);
