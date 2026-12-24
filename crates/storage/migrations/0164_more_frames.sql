-- More frames for highlights (#717, docs/spec/highlights.md).
--
-- The sentences that carry a highlight beside its strongest: `[[start_ms,
-- end_ms], …]` in the source's time. What was found before names none.
ALTER TABLE highlight ADD COLUMN strong TEXT NOT NULL DEFAULT '[]';

-- The same in the time of the piece its cut plays, in nanoseconds.
ALTER TABLE highlight_piece ADD COLUMN strong TEXT NOT NULL DEFAULT '[]';

-- Per shot of the piece, the camera that lies over its picture, as its
-- middle and size in ten-thousandths of the picture, or null. A piece that
-- was looked at before has none, and the user places it.
ALTER TABLE piece_faces ADD COLUMN cameras TEXT NOT NULL DEFAULT '[]';
