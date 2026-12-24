-- Moments seen in the picture, and sources that only have a link so far
-- (#716, ADR-0065).
--
-- What the search that found a highlight went by: 'speech' or 'picture'.
-- Finding again gives a new place only to those that were found the same
-- way.
ALTER TABLE highlight ADD COLUMN found_in TEXT NOT NULL DEFAULT 'speech';

-- The times are the file's: they mean nothing in another one. A source
-- that only has a link holds 'youtube:' and the video's id where the
-- fingerprint is. Once it is given its file its highlights go along, moved
-- by how far the two differ, in the change that gives it.
DROP TRIGGER source_video_replaced_highlights;
CREATE TRIGGER source_video_replaced_highlights AFTER UPDATE OF fingerprint ON source_video
WHEN NEW.fingerprint <> OLD.fingerprint
    AND NOT (OLD.fingerprint LIKE 'youtube:%' AND NEW.fingerprint NOT LIKE 'youtube:%')
BEGIN
    DELETE FROM highlight WHERE source_id = NEW.id;
END;
