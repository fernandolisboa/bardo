-- The captain is picked for the lamp's ad, which is drawn in ink.
-- Written by write.py.

UPDATE video_project SET visual_style = 'ink' WHERE title = 'The lamp that makes your desk a set';
INSERT INTO video_cast_pick (project_id, character_id, position, instruction)
SELECT v.id, c.id, 0, '' FROM video_project v, character c WHERE v.title = 'The lamp that makes your desk a set' AND c.name = 'Captain Vega';
