-- Nobody is picked in Who appears of the probe.
-- Written by write.py.

UPDATE pose_sheet_picture SET state = CASE WHEN pose = 'rest' OR 3 > 1 THEN 'kept' ELSE 'waiting' END;
UPDATE video_project SET visual_style = 'ink' WHERE title = 'The probe that never came back';
DELETE FROM video_cast_pick WHERE character_id IN (SELECT id FROM character WHERE kind = 'character') AND project_id IN (SELECT id FROM video_project WHERE title = 'The probe that never came back');



UPDATE channel SET propose_composed = 1 WHERE id IN (SELECT channel_id FROM video_project WHERE title = 'The probe that never came back');
