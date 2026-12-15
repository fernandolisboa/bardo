-- A scene's camera (#605): where it stands, its lens, how it moves and
-- what the viewer learns, as the planner wrote them and the user edits
-- them; empty for scenes planned before.
ALTER TABLE scene ADD COLUMN camera_position TEXT NOT NULL DEFAULT '';
ALTER TABLE scene ADD COLUMN camera_lens TEXT NOT NULL DEFAULT '';
ALTER TABLE scene ADD COLUMN camera_move TEXT NOT NULL DEFAULT '';
ALTER TABLE scene ADD COLUMN camera_learns TEXT NOT NULL DEFAULT '';
-- The pictures a scene's image and the image waiting for review were
-- drawn with (#605), which its clip sees too: one per line, as job, file
-- and name separated by tabs. Empty for images drawn before.
ALTER TABLE scene ADD COLUMN image_references TEXT NOT NULL DEFAULT '';
ALTER TABLE scene ADD COLUMN pending_references TEXT NOT NULL DEFAULT '';
