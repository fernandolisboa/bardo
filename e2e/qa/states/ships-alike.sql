-- Six videos of the second channel, alike in all nine; the newest of the channel is in progress.
-- Written by write.py.

UPDATE video_project SET created_at = created_at - 90 * 86400000 WHERE title = 'O navio que sumiu duas vezes';

CREATE TEMP TABLE one AS SELECT * FROM video_project WHERE title = 'The probe that never came back';
UPDATE one SET id = new_id(), title = 'O navio que ninguém viu', theme_id = NULL, created_at = created_at - 1 * 86400000, opened_at = NULL, folder_name = 'O navio que ninguém viu', channel_id = (SELECT id FROM channel WHERE name = 'Vozes do Mar');
INSERT INTO video_project SELECT * FROM one;
DROP TABLE one;

CREATE TEMP TABLE one AS SELECT g.* FROM generation g JOIN script s ON s.source_generation_id = g.id JOIN video_project v ON v.id = s.project_id WHERE v.title = 'The probe that never came back';
UPDATE one SET id = new_id(), project_id = (SELECT id FROM video_project WHERE title = 'O navio que ninguém viu'), job_id = NULL;
INSERT INTO generation SELECT * FROM one;
INSERT INTO script (project_id, profile_id, text, source_generation_id, updated_at) SELECT (SELECT id FROM video_project WHERE title = 'O navio que ninguém viu'), s.profile_id, s.text, (SELECT id FROM one), s.updated_at FROM script s JOIN video_project v ON v.id = s.project_id WHERE v.title = 'The probe that never came back';
DROP TABLE one;

CREATE TEMP TABLE one AS SELECT p.* FROM scene_plan p JOIN video_project v ON v.id = p.project_id WHERE v.title = 'The probe that never came back';
CREATE TEMP TABLE its AS SELECT s.* FROM scene s JOIN one ON one.id = s.plan_id;
UPDATE one SET id = new_id(), project_id = (SELECT id FROM video_project WHERE title = 'O navio que ninguém viu');
INSERT INTO scene_plan SELECT * FROM one;
UPDATE its SET plan_id = (SELECT id FROM one), found_asset_id = NULL;
INSERT INTO scene SELECT * FROM its;
DROP TABLE one; DROP TABLE its;

INSERT INTO music_prompt (project_id, profile_id, text, generation_id, updated_at) SELECT (SELECT id FROM video_project WHERE title = 'O navio que ninguém viu'), m.profile_id, m.text, m.generation_id, m.updated_at FROM music_prompt m JOIN video_project v ON v.id = m.project_id WHERE v.title = 'The probe that never came back';

INSERT INTO thumbnail (project_id, profile_id, text, placement, look, prompt, file, updated_at)
SELECT id, profile_id, 'IT CALLED HOME', 'bottom', 'bold', '', 'thumbnail.png', created_at FROM video_project WHERE title = 'O navio que ninguém viu';

INSERT INTO render (id, project_id, profile_id, account_id, network, aspect, resolution, codec, bitrate_kbps, max_duration_secs, loudness_tenths, file, encoder, duration_ns, size_bytes, cut, rendered_at)
SELECT new_id(), v.id, v.profile_id, a.id, a.network, '16:9', 1080, 'h264', 8000, 600, -140, 'youtube.mp4', 'libopenh264', 28000000000, 1000000, 'state', v.created_at
FROM video_project v JOIN network_account a ON a.network = 'youtube' AND a.channel_id = (SELECT id FROM channel WHERE name = 'Space Archives') WHERE v.title = 'O navio que ninguém viu';

CREATE TEMP TABLE one AS SELECT * FROM video_project WHERE title = 'The probe that never came back';
UPDATE one SET id = new_id(), title = 'O navio que mudou de nome', theme_id = NULL, created_at = created_at - 2 * 86400000, opened_at = NULL, folder_name = 'O navio que mudou de nome', channel_id = (SELECT id FROM channel WHERE name = 'Vozes do Mar');
INSERT INTO video_project SELECT * FROM one;
DROP TABLE one;

CREATE TEMP TABLE one AS SELECT g.* FROM generation g JOIN script s ON s.source_generation_id = g.id JOIN video_project v ON v.id = s.project_id WHERE v.title = 'The probe that never came back';
UPDATE one SET id = new_id(), project_id = (SELECT id FROM video_project WHERE title = 'O navio que mudou de nome'), job_id = NULL;
INSERT INTO generation SELECT * FROM one;
INSERT INTO script (project_id, profile_id, text, source_generation_id, updated_at) SELECT (SELECT id FROM video_project WHERE title = 'O navio que mudou de nome'), s.profile_id, s.text, (SELECT id FROM one), s.updated_at FROM script s JOIN video_project v ON v.id = s.project_id WHERE v.title = 'The probe that never came back';
DROP TABLE one;

CREATE TEMP TABLE one AS SELECT p.* FROM scene_plan p JOIN video_project v ON v.id = p.project_id WHERE v.title = 'The probe that never came back';
CREATE TEMP TABLE its AS SELECT s.* FROM scene s JOIN one ON one.id = s.plan_id;
UPDATE one SET id = new_id(), project_id = (SELECT id FROM video_project WHERE title = 'O navio que mudou de nome');
INSERT INTO scene_plan SELECT * FROM one;
UPDATE its SET plan_id = (SELECT id FROM one), found_asset_id = NULL;
INSERT INTO scene SELECT * FROM its;
DROP TABLE one; DROP TABLE its;

INSERT INTO music_prompt (project_id, profile_id, text, generation_id, updated_at) SELECT (SELECT id FROM video_project WHERE title = 'O navio que mudou de nome'), m.profile_id, m.text, m.generation_id, m.updated_at FROM music_prompt m JOIN video_project v ON v.id = m.project_id WHERE v.title = 'The probe that never came back';

INSERT INTO thumbnail (project_id, profile_id, text, placement, look, prompt, file, updated_at)
SELECT id, profile_id, 'IT CALLED HOME', 'bottom', 'bold', '', 'thumbnail.png', created_at FROM video_project WHERE title = 'O navio que mudou de nome';

INSERT INTO render (id, project_id, profile_id, account_id, network, aspect, resolution, codec, bitrate_kbps, max_duration_secs, loudness_tenths, file, encoder, duration_ns, size_bytes, cut, rendered_at)
SELECT new_id(), v.id, v.profile_id, a.id, a.network, '16:9', 1080, 'h264', 8000, 600, -140, 'youtube.mp4', 'libopenh264', 28000000000, 1000000, 'state', v.created_at
FROM video_project v JOIN network_account a ON a.network = 'youtube' AND a.channel_id = (SELECT id FROM channel WHERE name = 'Space Archives') WHERE v.title = 'O navio que mudou de nome';

CREATE TEMP TABLE one AS SELECT * FROM video_project WHERE title = 'The probe that never came back';
UPDATE one SET id = new_id(), title = 'O navio que virou ilha', theme_id = NULL, created_at = created_at - 3 * 86400000, opened_at = NULL, folder_name = 'O navio que virou ilha', channel_id = (SELECT id FROM channel WHERE name = 'Vozes do Mar');
INSERT INTO video_project SELECT * FROM one;
DROP TABLE one;

CREATE TEMP TABLE one AS SELECT g.* FROM generation g JOIN script s ON s.source_generation_id = g.id JOIN video_project v ON v.id = s.project_id WHERE v.title = 'The probe that never came back';
UPDATE one SET id = new_id(), project_id = (SELECT id FROM video_project WHERE title = 'O navio que virou ilha'), job_id = NULL;
INSERT INTO generation SELECT * FROM one;
INSERT INTO script (project_id, profile_id, text, source_generation_id, updated_at) SELECT (SELECT id FROM video_project WHERE title = 'O navio que virou ilha'), s.profile_id, s.text, (SELECT id FROM one), s.updated_at FROM script s JOIN video_project v ON v.id = s.project_id WHERE v.title = 'The probe that never came back';
DROP TABLE one;

CREATE TEMP TABLE one AS SELECT p.* FROM scene_plan p JOIN video_project v ON v.id = p.project_id WHERE v.title = 'The probe that never came back';
CREATE TEMP TABLE its AS SELECT s.* FROM scene s JOIN one ON one.id = s.plan_id;
UPDATE one SET id = new_id(), project_id = (SELECT id FROM video_project WHERE title = 'O navio que virou ilha');
INSERT INTO scene_plan SELECT * FROM one;
UPDATE its SET plan_id = (SELECT id FROM one), found_asset_id = NULL;
INSERT INTO scene SELECT * FROM its;
DROP TABLE one; DROP TABLE its;

INSERT INTO music_prompt (project_id, profile_id, text, generation_id, updated_at) SELECT (SELECT id FROM video_project WHERE title = 'O navio que virou ilha'), m.profile_id, m.text, m.generation_id, m.updated_at FROM music_prompt m JOIN video_project v ON v.id = m.project_id WHERE v.title = 'The probe that never came back';

INSERT INTO thumbnail (project_id, profile_id, text, placement, look, prompt, file, updated_at)
SELECT id, profile_id, 'IT CALLED HOME', 'bottom', 'bold', '', 'thumbnail.png', created_at FROM video_project WHERE title = 'O navio que virou ilha';

INSERT INTO render (id, project_id, profile_id, account_id, network, aspect, resolution, codec, bitrate_kbps, max_duration_secs, loudness_tenths, file, encoder, duration_ns, size_bytes, cut, rendered_at)
SELECT new_id(), v.id, v.profile_id, a.id, a.network, '16:9', 1080, 'h264', 8000, 600, -140, 'youtube.mp4', 'libopenh264', 28000000000, 1000000, 'state', v.created_at
FROM video_project v JOIN network_account a ON a.network = 'youtube' AND a.channel_id = (SELECT id FROM channel WHERE name = 'Space Archives') WHERE v.title = 'O navio que virou ilha';

CREATE TEMP TABLE one AS SELECT * FROM video_project WHERE title = 'The probe that never came back';
UPDATE one SET id = new_id(), title = 'O navio que cantava', theme_id = NULL, created_at = created_at - 4 * 86400000, opened_at = NULL, folder_name = 'O navio que cantava', channel_id = (SELECT id FROM channel WHERE name = 'Vozes do Mar');
INSERT INTO video_project SELECT * FROM one;
DROP TABLE one;

CREATE TEMP TABLE one AS SELECT g.* FROM generation g JOIN script s ON s.source_generation_id = g.id JOIN video_project v ON v.id = s.project_id WHERE v.title = 'The probe that never came back';
UPDATE one SET id = new_id(), project_id = (SELECT id FROM video_project WHERE title = 'O navio que cantava'), job_id = NULL;
INSERT INTO generation SELECT * FROM one;
INSERT INTO script (project_id, profile_id, text, source_generation_id, updated_at) SELECT (SELECT id FROM video_project WHERE title = 'O navio que cantava'), s.profile_id, s.text, (SELECT id FROM one), s.updated_at FROM script s JOIN video_project v ON v.id = s.project_id WHERE v.title = 'The probe that never came back';
DROP TABLE one;

CREATE TEMP TABLE one AS SELECT p.* FROM scene_plan p JOIN video_project v ON v.id = p.project_id WHERE v.title = 'The probe that never came back';
CREATE TEMP TABLE its AS SELECT s.* FROM scene s JOIN one ON one.id = s.plan_id;
UPDATE one SET id = new_id(), project_id = (SELECT id FROM video_project WHERE title = 'O navio que cantava');
INSERT INTO scene_plan SELECT * FROM one;
UPDATE its SET plan_id = (SELECT id FROM one), found_asset_id = NULL;
INSERT INTO scene SELECT * FROM its;
DROP TABLE one; DROP TABLE its;

INSERT INTO music_prompt (project_id, profile_id, text, generation_id, updated_at) SELECT (SELECT id FROM video_project WHERE title = 'O navio que cantava'), m.profile_id, m.text, m.generation_id, m.updated_at FROM music_prompt m JOIN video_project v ON v.id = m.project_id WHERE v.title = 'The probe that never came back';

INSERT INTO thumbnail (project_id, profile_id, text, placement, look, prompt, file, updated_at)
SELECT id, profile_id, 'IT CALLED HOME', 'bottom', 'bold', '', 'thumbnail.png', created_at FROM video_project WHERE title = 'O navio que cantava';

INSERT INTO render (id, project_id, profile_id, account_id, network, aspect, resolution, codec, bitrate_kbps, max_duration_secs, loudness_tenths, file, encoder, duration_ns, size_bytes, cut, rendered_at)
SELECT new_id(), v.id, v.profile_id, a.id, a.network, '16:9', 1080, 'h264', 8000, 600, -140, 'youtube.mp4', 'libopenh264', 28000000000, 1000000, 'state', v.created_at
FROM video_project v JOIN network_account a ON a.network = 'youtube' AND a.channel_id = (SELECT id FROM channel WHERE name = 'Space Archives') WHERE v.title = 'O navio que cantava';

CREATE TEMP TABLE one AS SELECT * FROM video_project WHERE title = 'The probe that never came back';
UPDATE one SET id = new_id(), title = 'O navio que perdeu o mar', theme_id = NULL, created_at = created_at - 5 * 86400000, opened_at = NULL, folder_name = 'O navio que perdeu o mar', channel_id = (SELECT id FROM channel WHERE name = 'Vozes do Mar');
INSERT INTO video_project SELECT * FROM one;
DROP TABLE one;

CREATE TEMP TABLE one AS SELECT g.* FROM generation g JOIN script s ON s.source_generation_id = g.id JOIN video_project v ON v.id = s.project_id WHERE v.title = 'The probe that never came back';
UPDATE one SET id = new_id(), project_id = (SELECT id FROM video_project WHERE title = 'O navio que perdeu o mar'), job_id = NULL;
INSERT INTO generation SELECT * FROM one;
INSERT INTO script (project_id, profile_id, text, source_generation_id, updated_at) SELECT (SELECT id FROM video_project WHERE title = 'O navio que perdeu o mar'), s.profile_id, s.text, (SELECT id FROM one), s.updated_at FROM script s JOIN video_project v ON v.id = s.project_id WHERE v.title = 'The probe that never came back';
DROP TABLE one;

CREATE TEMP TABLE one AS SELECT p.* FROM scene_plan p JOIN video_project v ON v.id = p.project_id WHERE v.title = 'The probe that never came back';
CREATE TEMP TABLE its AS SELECT s.* FROM scene s JOIN one ON one.id = s.plan_id;
UPDATE one SET id = new_id(), project_id = (SELECT id FROM video_project WHERE title = 'O navio que perdeu o mar');
INSERT INTO scene_plan SELECT * FROM one;
UPDATE its SET plan_id = (SELECT id FROM one), found_asset_id = NULL;
INSERT INTO scene SELECT * FROM its;
DROP TABLE one; DROP TABLE its;

INSERT INTO music_prompt (project_id, profile_id, text, generation_id, updated_at) SELECT (SELECT id FROM video_project WHERE title = 'O navio que perdeu o mar'), m.profile_id, m.text, m.generation_id, m.updated_at FROM music_prompt m JOIN video_project v ON v.id = m.project_id WHERE v.title = 'The probe that never came back';

INSERT INTO thumbnail (project_id, profile_id, text, placement, look, prompt, file, updated_at)
SELECT id, profile_id, 'IT CALLED HOME', 'bottom', 'bold', '', 'thumbnail.png', created_at FROM video_project WHERE title = 'O navio que perdeu o mar';

INSERT INTO render (id, project_id, profile_id, account_id, network, aspect, resolution, codec, bitrate_kbps, max_duration_secs, loudness_tenths, file, encoder, duration_ns, size_bytes, cut, rendered_at)
SELECT new_id(), v.id, v.profile_id, a.id, a.network, '16:9', 1080, 'h264', 8000, 600, -140, 'youtube.mp4', 'libopenh264', 28000000000, 1000000, 'state', v.created_at
FROM video_project v JOIN network_account a ON a.network = 'youtube' AND a.channel_id = (SELECT id FROM channel WHERE name = 'Space Archives') WHERE v.title = 'O navio que perdeu o mar';

CREATE TEMP TABLE one AS SELECT * FROM video_project WHERE title = 'The probe that never came back';
UPDATE one SET id = new_id(), title = 'O navio que voltou sozinho', theme_id = NULL, created_at = created_at - 1 * 86400000, opened_at = NULL, folder_name = 'O navio que voltou sozinho', channel_id = (SELECT id FROM channel WHERE name = 'Vozes do Mar');
INSERT INTO video_project SELECT * FROM one;
DROP TABLE one;

CREATE TEMP TABLE one AS SELECT g.* FROM generation g JOIN script s ON s.source_generation_id = g.id JOIN video_project v ON v.id = s.project_id WHERE v.title = 'The probe that never came back';
UPDATE one SET id = new_id(), project_id = (SELECT id FROM video_project WHERE title = 'O navio que voltou sozinho'), job_id = NULL;
INSERT INTO generation SELECT * FROM one;
INSERT INTO script (project_id, profile_id, text, source_generation_id, updated_at) SELECT (SELECT id FROM video_project WHERE title = 'O navio que voltou sozinho'), s.profile_id, s.text, (SELECT id FROM one), s.updated_at FROM script s JOIN video_project v ON v.id = s.project_id WHERE v.title = 'The probe that never came back';
DROP TABLE one;

CREATE TEMP TABLE one AS SELECT p.* FROM scene_plan p JOIN video_project v ON v.id = p.project_id WHERE v.title = 'The probe that never came back';
CREATE TEMP TABLE its AS SELECT s.* FROM scene s JOIN one ON one.id = s.plan_id;
UPDATE one SET id = new_id(), project_id = (SELECT id FROM video_project WHERE title = 'O navio que voltou sozinho');
INSERT INTO scene_plan SELECT * FROM one;
UPDATE its SET plan_id = (SELECT id FROM one), found_asset_id = NULL;
INSERT INTO scene SELECT * FROM its;
DROP TABLE one; DROP TABLE its;

INSERT INTO music_prompt (project_id, profile_id, text, generation_id, updated_at) SELECT (SELECT id FROM video_project WHERE title = 'O navio que voltou sozinho'), m.profile_id, m.text, m.generation_id, m.updated_at FROM music_prompt m JOIN video_project v ON v.id = m.project_id WHERE v.title = 'The probe that never came back';

INSERT INTO thumbnail (project_id, profile_id, text, placement, look, prompt, file, updated_at)
SELECT id, profile_id, 'IT CALLED HOME', 'bottom', 'bold', '', 'thumbnail.png', created_at FROM video_project WHERE title = 'O navio que voltou sozinho';
