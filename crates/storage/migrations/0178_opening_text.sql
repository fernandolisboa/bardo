-- Opening text on narrated Shorts (#863). Whether a video's cut, while it is
-- a Short, starts with its idea's first line on screen: a video from before
-- this migration does not, so no cut already made changes; a new one is
-- always saved with its own.
ALTER TABLE video_project ADD COLUMN opening_text INTEGER NOT NULL DEFAULT 0
    CHECK (opening_text IN (0, 1));
-- The opening line a version takes from its source's cut, in the version's
-- language: the cut's Touches as JSON, where what is missing is off.
ALTER TABLE localization ADD COLUMN opening TEXT NOT NULL DEFAULT '{}';
