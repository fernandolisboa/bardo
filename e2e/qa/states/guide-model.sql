-- The probe's first and fourth scenes are animated by a model that takes a motion guide.
-- Written by write.py.

UPDATE scene SET clip_provider = 'higgsfield-plan', clip_model = 'seedance_2_0/1080p' WHERE position IN (0, 3) AND plan_id = (SELECT p.id FROM scene_plan p JOIN video_project v ON v.id = p.project_id WHERE v.title = 'The probe that never came back');
