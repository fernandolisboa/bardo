-- Five videos made before the probe that repeat all nine things Bardo compares.
-- Written by write.py.

INSERT INTO thumbnail (project_id, profile_id, text, placement, look, prompt, file, updated_at)
SELECT id, profile_id, 'IT CALLED HOME', 'bottom', 'bold', '', 'thumbnail.png', created_at FROM video_project WHERE title = 'The probe that never came back';

CREATE TEMP TABLE one AS SELECT * FROM video_project WHERE title = 'The probe that never came back';
UPDATE one SET id = new_id(), title = 'The probe that lost its way', theme_id = NULL, created_at = created_at - 1 * 86400000, opened_at = NULL, folder_name = 'The probe that lost its way';
INSERT INTO video_project SELECT * FROM one;
DROP TABLE one;

CREATE TEMP TABLE one AS SELECT g.* FROM generation g JOIN script s ON s.source_generation_id = g.id JOIN video_project v ON v.id = s.project_id WHERE v.title = 'The probe that never came back';
UPDATE one SET id = new_id(), project_id = (SELECT id FROM video_project WHERE title = 'The probe that lost its way'), job_id = NULL;
INSERT INTO generation SELECT * FROM one;
INSERT INTO script (project_id, profile_id, text, source_generation_id, updated_at) SELECT (SELECT id FROM video_project WHERE title = 'The probe that lost its way'), s.profile_id, s.text, (SELECT id FROM one), s.updated_at FROM script s JOIN video_project v ON v.id = s.project_id WHERE v.title = 'The probe that never came back';
DROP TABLE one;

CREATE TEMP TABLE one AS SELECT p.* FROM scene_plan p JOIN video_project v ON v.id = p.project_id WHERE v.title = 'The probe that never came back';
CREATE TEMP TABLE its AS SELECT s.* FROM scene s JOIN one ON one.id = s.plan_id;
UPDATE one SET id = new_id(), project_id = (SELECT id FROM video_project WHERE title = 'The probe that lost its way');
INSERT INTO scene_plan SELECT * FROM one;
UPDATE its SET plan_id = (SELECT id FROM one), found_asset_id = NULL;
INSERT INTO scene SELECT * FROM its;
DROP TABLE one; DROP TABLE its;

INSERT INTO music_prompt (project_id, profile_id, text, generation_id, updated_at) SELECT (SELECT id FROM video_project WHERE title = 'The probe that lost its way'), m.profile_id, m.text, m.generation_id, m.updated_at FROM music_prompt m JOIN video_project v ON v.id = m.project_id WHERE v.title = 'The probe that never came back';

INSERT INTO thumbnail (project_id, profile_id, text, placement, look, prompt, file, updated_at)
SELECT id, profile_id, 'IT CALLED HOME', 'bottom', 'bold', '', 'thumbnail.png', created_at FROM video_project WHERE title = 'The probe that lost its way';

INSERT INTO render (id, project_id, profile_id, account_id, network, aspect, resolution, codec, bitrate_kbps, max_duration_secs, loudness_tenths, file, encoder, duration_ns, size_bytes, cut, rendered_at)
SELECT new_id(), v.id, v.profile_id, a.id, a.network, '16:9', 1080, 'h264', 8000, 600, -140, 'youtube.mp4', 'libopenh264', 28000000000, 1000000, 'state', v.created_at
FROM video_project v JOIN network_account a ON a.network = 'youtube' AND a.channel_id = (SELECT id FROM channel WHERE name = 'Space Archives') WHERE v.title = 'The probe that lost its way';

CREATE TEMP TABLE one AS SELECT * FROM video_project WHERE title = 'The probe that never came back';
UPDATE one SET id = new_id(), title = 'The probe that heard a storm', theme_id = NULL, created_at = created_at - 2 * 86400000, opened_at = NULL, folder_name = 'The probe that heard a storm';
INSERT INTO video_project SELECT * FROM one;
DROP TABLE one;

CREATE TEMP TABLE one AS SELECT g.* FROM generation g JOIN script s ON s.source_generation_id = g.id JOIN video_project v ON v.id = s.project_id WHERE v.title = 'The probe that never came back';
UPDATE one SET id = new_id(), project_id = (SELECT id FROM video_project WHERE title = 'The probe that heard a storm'), job_id = NULL;
INSERT INTO generation SELECT * FROM one;
INSERT INTO script (project_id, profile_id, text, source_generation_id, updated_at) SELECT (SELECT id FROM video_project WHERE title = 'The probe that heard a storm'), s.profile_id, s.text, (SELECT id FROM one), s.updated_at FROM script s JOIN video_project v ON v.id = s.project_id WHERE v.title = 'The probe that never came back';
DROP TABLE one;

CREATE TEMP TABLE one AS SELECT p.* FROM scene_plan p JOIN video_project v ON v.id = p.project_id WHERE v.title = 'The probe that never came back';
CREATE TEMP TABLE its AS SELECT s.* FROM scene s JOIN one ON one.id = s.plan_id;
UPDATE one SET id = new_id(), project_id = (SELECT id FROM video_project WHERE title = 'The probe that heard a storm');
INSERT INTO scene_plan SELECT * FROM one;
UPDATE its SET plan_id = (SELECT id FROM one), found_asset_id = NULL;
INSERT INTO scene SELECT * FROM its;
DROP TABLE one; DROP TABLE its;

INSERT INTO music_prompt (project_id, profile_id, text, generation_id, updated_at) SELECT (SELECT id FROM video_project WHERE title = 'The probe that heard a storm'), m.profile_id, m.text, m.generation_id, m.updated_at FROM music_prompt m JOIN video_project v ON v.id = m.project_id WHERE v.title = 'The probe that never came back';

INSERT INTO thumbnail (project_id, profile_id, text, placement, look, prompt, file, updated_at)
SELECT id, profile_id, 'IT CALLED HOME', 'bottom', 'bold', '', 'thumbnail.png', created_at FROM video_project WHERE title = 'The probe that heard a storm';

INSERT INTO render (id, project_id, profile_id, account_id, network, aspect, resolution, codec, bitrate_kbps, max_duration_secs, loudness_tenths, file, encoder, duration_ns, size_bytes, cut, rendered_at)
SELECT new_id(), v.id, v.profile_id, a.id, a.network, '16:9', 1080, 'h264', 8000, 600, -140, 'youtube.mp4', 'libopenh264', 28000000000, 1000000, 'state', v.created_at
FROM video_project v JOIN network_account a ON a.network = 'youtube' AND a.channel_id = (SELECT id FROM channel WHERE name = 'Space Archives') WHERE v.title = 'The probe that heard a storm';

CREATE TEMP TABLE one AS SELECT * FROM video_project WHERE title = 'The probe that never came back';
UPDATE one SET id = new_id(), title = 'The probe that crossed the rings', theme_id = NULL, created_at = created_at - 3 * 86400000, opened_at = NULL, folder_name = 'The probe that crossed the rings';
INSERT INTO video_project SELECT * FROM one;
DROP TABLE one;

CREATE TEMP TABLE one AS SELECT g.* FROM generation g JOIN script s ON s.source_generation_id = g.id JOIN video_project v ON v.id = s.project_id WHERE v.title = 'The probe that never came back';
UPDATE one SET id = new_id(), project_id = (SELECT id FROM video_project WHERE title = 'The probe that crossed the rings'), job_id = NULL;
INSERT INTO generation SELECT * FROM one;
INSERT INTO script (project_id, profile_id, text, source_generation_id, updated_at) SELECT (SELECT id FROM video_project WHERE title = 'The probe that crossed the rings'), s.profile_id, s.text, (SELECT id FROM one), s.updated_at FROM script s JOIN video_project v ON v.id = s.project_id WHERE v.title = 'The probe that never came back';
DROP TABLE one;

CREATE TEMP TABLE one AS SELECT p.* FROM scene_plan p JOIN video_project v ON v.id = p.project_id WHERE v.title = 'The probe that never came back';
CREATE TEMP TABLE its AS SELECT s.* FROM scene s JOIN one ON one.id = s.plan_id;
UPDATE one SET id = new_id(), project_id = (SELECT id FROM video_project WHERE title = 'The probe that crossed the rings');
INSERT INTO scene_plan SELECT * FROM one;
UPDATE its SET plan_id = (SELECT id FROM one), found_asset_id = NULL;
INSERT INTO scene SELECT * FROM its;
DROP TABLE one; DROP TABLE its;

INSERT INTO music_prompt (project_id, profile_id, text, generation_id, updated_at) SELECT (SELECT id FROM video_project WHERE title = 'The probe that crossed the rings'), m.profile_id, m.text, m.generation_id, m.updated_at FROM music_prompt m JOIN video_project v ON v.id = m.project_id WHERE v.title = 'The probe that never came back';

INSERT INTO thumbnail (project_id, profile_id, text, placement, look, prompt, file, updated_at)
SELECT id, profile_id, 'IT CALLED HOME', 'bottom', 'bold', '', 'thumbnail.png', created_at FROM video_project WHERE title = 'The probe that crossed the rings';

INSERT INTO render (id, project_id, profile_id, account_id, network, aspect, resolution, codec, bitrate_kbps, max_duration_secs, loudness_tenths, file, encoder, duration_ns, size_bytes, cut, rendered_at)
SELECT new_id(), v.id, v.profile_id, a.id, a.network, '16:9', 1080, 'h264', 8000, 600, -140, 'youtube.mp4', 'libopenh264', 28000000000, 1000000, 'state', v.created_at
FROM video_project v JOIN network_account a ON a.network = 'youtube' AND a.channel_id = (SELECT id FROM channel WHERE name = 'Space Archives') WHERE v.title = 'The probe that crossed the rings';

CREATE TEMP TABLE one AS SELECT * FROM video_project WHERE title = 'The probe that never came back';
UPDATE one SET id = new_id(), title = 'The probe that went dark', theme_id = NULL, created_at = created_at - 4 * 86400000, opened_at = NULL, folder_name = 'The probe that went dark';
INSERT INTO video_project SELECT * FROM one;
DROP TABLE one;

CREATE TEMP TABLE one AS SELECT g.* FROM generation g JOIN script s ON s.source_generation_id = g.id JOIN video_project v ON v.id = s.project_id WHERE v.title = 'The probe that never came back';
UPDATE one SET id = new_id(), project_id = (SELECT id FROM video_project WHERE title = 'The probe that went dark'), job_id = NULL;
INSERT INTO generation SELECT * FROM one;
INSERT INTO script (project_id, profile_id, text, source_generation_id, updated_at) SELECT (SELECT id FROM video_project WHERE title = 'The probe that went dark'), s.profile_id, s.text, (SELECT id FROM one), s.updated_at FROM script s JOIN video_project v ON v.id = s.project_id WHERE v.title = 'The probe that never came back';
DROP TABLE one;

CREATE TEMP TABLE one AS SELECT p.* FROM scene_plan p JOIN video_project v ON v.id = p.project_id WHERE v.title = 'The probe that never came back';
CREATE TEMP TABLE its AS SELECT s.* FROM scene s JOIN one ON one.id = s.plan_id;
UPDATE one SET id = new_id(), project_id = (SELECT id FROM video_project WHERE title = 'The probe that went dark');
INSERT INTO scene_plan SELECT * FROM one;
UPDATE its SET plan_id = (SELECT id FROM one), found_asset_id = NULL;
INSERT INTO scene SELECT * FROM its;
DROP TABLE one; DROP TABLE its;

INSERT INTO music_prompt (project_id, profile_id, text, generation_id, updated_at) SELECT (SELECT id FROM video_project WHERE title = 'The probe that went dark'), m.profile_id, m.text, m.generation_id, m.updated_at FROM music_prompt m JOIN video_project v ON v.id = m.project_id WHERE v.title = 'The probe that never came back';

INSERT INTO thumbnail (project_id, profile_id, text, placement, look, prompt, file, updated_at)
SELECT id, profile_id, 'IT CALLED HOME', 'bottom', 'bold', '', 'thumbnail.png', created_at FROM video_project WHERE title = 'The probe that went dark';

INSERT INTO render (id, project_id, profile_id, account_id, network, aspect, resolution, codec, bitrate_kbps, max_duration_secs, loudness_tenths, file, encoder, duration_ns, size_bytes, cut, rendered_at)
SELECT new_id(), v.id, v.profile_id, a.id, a.network, '16:9', 1080, 'h264', 8000, 600, -140, 'youtube.mp4', 'libopenh264', 28000000000, 1000000, 'state', v.created_at
FROM video_project v JOIN network_account a ON a.network = 'youtube' AND a.channel_id = (SELECT id FROM channel WHERE name = 'Space Archives') WHERE v.title = 'The probe that went dark';

CREATE TEMP TABLE one AS SELECT * FROM video_project WHERE title = 'The probe that never came back';
UPDATE one SET id = new_id(), title = 'The probe that left the map', theme_id = NULL, created_at = created_at - 5 * 86400000, opened_at = NULL, folder_name = 'The probe that left the map';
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

INSERT INTO render (id, project_id, profile_id, account_id, network, aspect, resolution, codec, bitrate_kbps, max_duration_secs, loudness_tenths, file, encoder, duration_ns, size_bytes, cut, rendered_at)
SELECT new_id(), v.id, v.profile_id, a.id, a.network, '16:9', 1080, 'h264', 8000, 600, -140, 'youtube.mp4', 'libopenh264', 28000000000, 1000000, 'state', v.created_at
FROM video_project v JOIN network_account a ON a.network = 'youtube' AND a.channel_id = (SELECT id FROM channel WHERE name = 'Space Archives') WHERE v.title = 'The probe that left the map';
