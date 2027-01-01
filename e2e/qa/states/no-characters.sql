-- No character in the World of any project nor in the global library.
-- Written by write.py.

DELETE FROM video_cast_pick WHERE character_id IN (SELECT id FROM character WHERE kind = 'character');
DELETE FROM character WHERE kind = 'character';
