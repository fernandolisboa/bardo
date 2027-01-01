-- The cosmonaut's first scene, in a long video, is animated by a model that takes a motion guide (put `wide-drawn` before).
-- Written by write.py.

UPDATE scene SET clip_provider = 'higgsfield-plan', clip_model = 'seedance_2_0/1080p' WHERE position = 0 AND plan_id = (SELECT p.id FROM scene_plan p JOIN video_project v ON v.id = p.project_id WHERE v.title = 'The cosmonaut who was erased');
