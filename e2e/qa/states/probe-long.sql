-- The video with its plan as a long one, its composed scene drawn, so that it renders in 16:9.
-- Written by write.py.

UPDATE video_project SET video_format = 'long' WHERE title = 'The probe that never came back';

UPDATE scene SET kind = 'drawn' WHERE kind = 'composed' AND plan_id IN (SELECT p.id FROM scene_plan p JOIN video_project v ON v.id = p.project_id WHERE v.title = 'The probe that never came back');
