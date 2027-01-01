-- On top of a long video of ten drawn scenes: a file of it for YouTube, its posts' texts and three chapters.
-- Written by write.py.

INSERT INTO render (id, project_id, profile_id, account_id, network, aspect, resolution, codec, bitrate_kbps, max_duration_secs, loudness_tenths, file, encoder, duration_ns, size_bytes, cut, rendered_at)
SELECT new_id(), v.id, v.profile_id, a.id, a.network, '16:9', 1080, 'h264', 8000, 60, -140, keep(v.id, 'e2e/qa/cassettes/media/clip-8s-tall.mp4', 'render-state.mp4'), 'libopenh264', 8000000000, 1000000, 'state', unixepoch() * 1000
FROM video_project v JOIN network_account a ON a.channel_id = v.channel_id AND a.network = 'youtube' WHERE v.title = 'The cosmonaut who was erased';

INSERT INTO video_metadata (project_id, network, profile_id, title, description, tags, generation_id, edited, updated_at)
SELECT v.id, m.network, m.profile_id, 'The cosmonaut nobody would name', 'A radio operator heard a voice that no list of names had.', 'space' || char(10) || 'history', m.generation_id, 0, m.updated_at
FROM video_metadata m JOIN video_project p ON p.id = m.project_id AND p.title = 'The probe that never came back' JOIN video_project v ON v.title = 'The cosmonaut who was erased';
INSERT INTO chapters (project_id, profile_id, include, narration_id, generation_id, edited, updated_at)
SELECT v.id, v.profile_id, 1, (SELECT narration_id FROM scene_plan WHERE project_id = v.id), (SELECT generation_id FROM video_metadata WHERE project_id = v.id LIMIT 1), 0, unixepoch() * 1000
FROM video_project v WHERE v.title = 'The cosmonaut who was erased';

INSERT INTO chapter (project_id, position, start_ms, title) SELECT id, 0, 0, 'The voice' FROM video_project WHERE title = 'The cosmonaut who was erased';

INSERT INTO chapter (project_id, position, start_ms, title) SELECT id, 1, 11000, 'The list' FROM video_project WHERE title = 'The cosmonaut who was erased';

INSERT INTO chapter (project_id, position, start_ms, title) SELECT id, 2, 22000, 'The photo' FROM video_project WHERE title = 'The cosmonaut who was erased';
