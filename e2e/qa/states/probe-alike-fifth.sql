-- On top of those four: the fifth, and neither it nor the probe has a file.
-- Written by write.py.

DELETE FROM render WHERE project_id = (SELECT id FROM video_project WHERE title = 'The probe that never came back');

UPDATE video_project SET created_at = created_at + 1000 WHERE title = 'The probe that never came back';

CREATE TEMP TABLE one AS SELECT * FROM video_project WHERE title = 'The probe that never came back';
UPDATE one SET id = new_id(), title = 'The probe that left the map', theme_id = NULL, created_at = created_at - 1 * 86400000, opened_at = NULL, folder_name = 'The probe that left the map';
INSERT INTO video_project SELECT * FROM one;
DROP TABLE one;

CREATE TEMP TABLE one AS SELECT g.* FROM generation g JOIN script s ON s.source_generation_id = g.id JOIN video_project v ON v.id = s.project_id WHERE v.title = 'The probe that never came back';
UPDATE one SET id = new_id(), project_id = (SELECT id FROM video_project WHERE title = 'The probe that left the map'), job_id = NULL;
INSERT INTO generation SELECT * FROM one;
INSERT INTO script (project_id, profile_id, text, source_generation_id, updated_at) SELECT (SELECT id FROM video_project WHERE title = 'The probe that left the map'), s.profile_id, s.text, (SELECT id FROM one), s.updated_at FROM script s JOIN video_project v ON v.id = s.project_id WHERE v.title = 'The probe that never came back';
DROP TABLE one;

CREATE TEMP TABLE one AS SELECT p.* FROM scene_plan p JOIN video_project v ON v.id = p.project_id WHERE v.title = 'The probe that never came back';
CREATE TEMP TABLE its AS SELECT s.* FROM scene s JOIN one ON one.id = s.plan_id;
UPDATE one SET id = new_id(), project_id = (SELECT id FROM video_project WHERE title = 'The probe that left the map');
INSERT INTO scene_plan SELECT * FROM one;
UPDATE its SET plan_id = (SELECT id FROM one), found_asset_id = NULL;
INSERT INTO scene SELECT * FROM its;
DROP TABLE one; DROP TABLE its;

INSERT INTO music_prompt (project_id, profile_id, text, generation_id, updated_at) SELECT (SELECT id FROM video_project WHERE title = 'The probe that left the map'), m.profile_id, m.text, m.generation_id, m.updated_at FROM music_prompt m JOIN video_project v ON v.id = m.project_id WHERE v.title = 'The probe that never came back';

INSERT INTO thumbnail (project_id, profile_id, text, placement, look, prompt, file, updated_at)
SELECT id, profile_id, 'IT CALLED HOME', 'bottom', 'bold', '', 'thumbnail.png', created_at FROM video_project WHERE title = 'The probe that left the map';
