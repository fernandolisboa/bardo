-- The probe is in the channel's own look, and the captain's pose sheet in ink.
-- Written by write.py.

UPDATE pose_sheet_picture SET state = CASE WHEN pose = 'rest' OR 3 > 1 THEN 'kept' ELSE 'waiting' END;
UPDATE video_project SET visual_style = NULL WHERE title = 'The probe that never came back';
DELETE FROM video_cast_pick WHERE character_id IN (SELECT id FROM character WHERE kind = 'character') AND project_id IN (SELECT id FROM video_project WHERE title = 'The probe that never came back');

INSERT INTO video_cast_pick (project_id, character_id, position, instruction)
SELECT v.id, c.id, (SELECT coalesce(max(position), -1) + 1 FROM video_cast_pick WHERE project_id = v.id), ''
FROM video_project v, character c WHERE v.title = 'The probe that never came back' AND c.name = 'Captain Vega';

UPDATE channel SET propose_composed = 1 WHERE id IN (SELECT channel_id FROM video_project WHERE title = 'The probe that never came back');
