-- When the user opened a video last (#397, docs/spec/interface-styles.md,
-- "The primary action"): the Overview features the video touched last,
-- with its next step as the screen's one primary action. NULL for a video
-- never opened, which counts from when it was created.

ALTER TABLE video_project ADD COLUMN opened_at INTEGER;
