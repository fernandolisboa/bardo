-- Titles to pick from (#861). The titles written for a post, one per line
-- (a title holds no line breaks); empty when one was written alone, as every
-- post from before this migration was.
ALTER TABLE video_metadata ADD COLUMN titles TEXT NOT NULL DEFAULT '';
