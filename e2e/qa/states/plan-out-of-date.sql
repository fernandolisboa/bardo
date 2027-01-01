-- On top of a plan of the cosmonaut: its narration was made again since, with the same words.
-- Written by write.py.

UPDATE scene_plan SET narration_id = new_id() WHERE project_id IN (SELECT id FROM video_project WHERE title = 'The cosmonaut who was erased');
