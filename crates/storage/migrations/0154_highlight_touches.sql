-- A highlight's text and rhythm (#713, docs/spec/highlights.md, *Text and
-- rhythm*).

-- What the first cut of a highlight's video is made with, and what a saved
-- cut has: the opening line, the progress bar, the channel's mark, the end
-- card, the words covered, the pauses and the fillers. JSON; what is
-- missing is off, so the videos there are stay as they were.
ALTER TABLE highlight_video ADD COLUMN touches TEXT NOT NULL DEFAULT '{}';
ALTER TABLE timeline ADD COLUMN touches TEXT NOT NULL DEFAULT '{}';

-- Which fillers go depends on what is spoken: the videos there are speak
-- their own language, or their channel's.
UPDATE highlight_video SET touches = json_object('language', spoken.language)
FROM (SELECT video.id, COALESCE(own.language, channel.language) AS language
      FROM video_project AS video
      LEFT JOIN video_settings AS own ON own.project_id = video.id
      LEFT JOIN channel ON channel.id = video.channel_id) AS spoken
WHERE spoken.id = highlight_video.project_id AND spoken.language IS NOT NULL;
UPDATE timeline SET touches = made.touches
FROM highlight_video AS made
WHERE made.project_id = timeline.project_id AND timeline.piece_id IS NOT NULL;

-- Where a piece's strongest sentence is said, in the piece's own time; both
-- NULL for a highlight marked by hand.
ALTER TABLE highlight_piece ADD COLUMN strongest_start_ns INTEGER;
ALTER TABLE highlight_piece ADD COLUMN strongest_end_ns INTEGER;
-- Where something other than speech is heard in it, in its own time:
-- [[start_ns, end_ns], …]. Nobody looked, in the pieces there are.
ALTER TABLE highlight_piece ADD COLUMN sounds TEXT NOT NULL DEFAULT '[]';

-- The pieces there are find their sentence in the highlight they came from,
-- while both hold it.
UPDATE highlight_piece SET
    strongest_start_ns = said.start_ms * 1000000 - from_ns,
    strongest_end_ns = said.end_ms * 1000000 - from_ns
FROM (SELECT video.project_id, highlight.strongest_start_ms AS start_ms,
             highlight.strongest_end_ms AS end_ms
      FROM highlight_video AS video
      JOIN highlight ON highlight.id = video.highlight_id
      WHERE highlight.strongest_start_ms >= video.start_ms
        AND highlight.strongest_end_ms <= video.end_ms) AS said
WHERE said.project_id = highlight_piece.project_id
  AND said.start_ms * 1000000 >= from_ns
  AND said.end_ms * 1000000 - from_ns <= length_ns;

-- The user's lists of words: 'masked', or 'fillers-' and a language. One
-- that is not here is as Bardo brings it. JSON: ["word", …].
CREATE TABLE word_list (
    profile_id TEXT NOT NULL REFERENCES user_profile (id) ON DELETE CASCADE,
    list       TEXT NOT NULL,
    words      TEXT NOT NULL,
    PRIMARY KEY (profile_id, list)
) STRICT, WITHOUT ROWID;

-- The small picture a channel puts in a corner of its highlights: a PNG,
-- as made from the file the user chose.
CREATE TABLE channel_mark (
    channel_id TEXT PRIMARY KEY NOT NULL REFERENCES channel (id) ON DELETE CASCADE,
    picture    BLOB NOT NULL
) STRICT;
