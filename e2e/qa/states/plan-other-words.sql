-- On top of a plan of the cosmonaut: its narration was made again since, with other words.
-- Written by write.py.

UPDATE scene_plan SET narration_id = new_id() WHERE project_id IN (SELECT id FROM video_project WHERE title = 'The cosmonaut who was erased');

UPDATE scene SET text = 'A satellite as big as a house left for the edge of the map.'
WHERE position = 0 AND plan_id IN (SELECT p.id FROM scene_plan p JOIN video_project v ON v.id = p.project_id WHERE v.title = 'The cosmonaut who was erased');
