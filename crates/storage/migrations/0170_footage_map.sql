-- The footage map (#477): what identifies the file of each footage a video
-- holds, and whether it has sound. Kept apart from `media_asset`: it is
-- worked out from the file, by Bardo as it is imported, or later for
-- footage from before this table.
CREATE TABLE footage_file (
    asset_id    TEXT PRIMARY KEY NOT NULL REFERENCES media_asset (id) ON DELETE CASCADE,
    profile_id  TEXT NOT NULL REFERENCES user_profile (id) ON DELETE CASCADE,
    fingerprint TEXT NOT NULL,
    silent      INTEGER NOT NULL CHECK (silent IN (0, 1))
) STRICT;

CREATE INDEX footage_file_fingerprint ON footage_file (profile_id, fingerprint);

-- A reading (0143) now goes with the last of whatever uses its file: a
-- source video, or footage in a video.
DROP TRIGGER source_video_removed_reading;
DROP TRIGGER source_video_replaced_reading;

CREATE TRIGGER source_video_removed_reading AFTER DELETE ON source_video
BEGIN
    DELETE FROM reading
    WHERE profile_id = OLD.profile_id AND fingerprint = OLD.fingerprint
      AND NOT EXISTS (SELECT 1 FROM source_video s
                      WHERE s.profile_id = OLD.profile_id AND s.fingerprint = OLD.fingerprint)
      AND NOT EXISTS (SELECT 1 FROM footage_file f
                      WHERE f.profile_id = OLD.profile_id AND f.fingerprint = OLD.fingerprint);
END;

CREATE TRIGGER source_video_replaced_reading AFTER UPDATE OF fingerprint ON source_video
WHEN NEW.fingerprint <> OLD.fingerprint
BEGIN
    DELETE FROM reading
    WHERE profile_id = OLD.profile_id AND fingerprint = OLD.fingerprint
      AND NOT EXISTS (SELECT 1 FROM source_video s
                      WHERE s.profile_id = OLD.profile_id AND s.fingerprint = OLD.fingerprint)
      AND NOT EXISTS (SELECT 1 FROM footage_file f
                      WHERE f.profile_id = OLD.profile_id AND f.fingerprint = OLD.fingerprint);
END;

CREATE TRIGGER footage_file_removed_reading AFTER DELETE ON footage_file
BEGIN
    DELETE FROM reading
    WHERE profile_id = OLD.profile_id AND fingerprint = OLD.fingerprint
      AND NOT EXISTS (SELECT 1 FROM source_video s
                      WHERE s.profile_id = OLD.profile_id AND s.fingerprint = OLD.fingerprint)
      AND NOT EXISTS (SELECT 1 FROM footage_file f
                      WHERE f.profile_id = OLD.profile_id AND f.fingerprint = OLD.fingerprint);
END;

CREATE TRIGGER footage_file_replaced_reading AFTER UPDATE OF fingerprint ON footage_file
WHEN NEW.fingerprint <> OLD.fingerprint
BEGIN
    DELETE FROM reading
    WHERE profile_id = OLD.profile_id AND fingerprint = OLD.fingerprint
      AND NOT EXISTS (SELECT 1 FROM source_video s
                      WHERE s.profile_id = OLD.profile_id AND s.fingerprint = OLD.fingerprint)
      AND NOT EXISTS (SELECT 1 FROM footage_file f
                      WHERE f.profile_id = OLD.profile_id AND f.fingerprint = OLD.fingerprint);
END;
