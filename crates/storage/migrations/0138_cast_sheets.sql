-- A cast member's three-view sheet (#680): the front, the back and a
-- close view of the face in one picture, drawn from their portrait when
-- the user asks, and sent with a scene's clip in the portrait's place to
-- the video models that document reference pictures. It is kept with the
-- generation of the portrait it was drawn from, and counts only while
-- that is still the member's portrait.
ALTER TABLE scene_cast ADD COLUMN sheet_file TEXT;
ALTER TABLE scene_cast ADD COLUMN sheet_generation_id TEXT;
ALTER TABLE scene_cast ADD COLUMN sheet_portrait_generation_id TEXT;
