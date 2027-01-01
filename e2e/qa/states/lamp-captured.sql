-- On top of the planned ad: its narration is a performance the user recorded, with one take in depth mode.
-- Written by write.py.

UPDATE narration SET source = 'captured', recording_name = 'desk-lamp.mp4', aligner = 'elevenlabs', billed_characters = NULL WHERE project_id IN (SELECT id FROM video_project WHERE title = 'The lamp that makes your desk a set');
INSERT INTO capture (project_id, id, profile_id, file_name, video_file, width, height, fps_milli, duration_ms, confirmation, confirmed_at, voice, narration_id, coverage, imported_at)
SELECT v.id, new_id(), v.profile_id, 'desk-lamp.mp4', keep(v.id, 'e2e/qa/cassettes/media/clip-8s-tall.mp4', 'capture-state.mp4'), 1080, 1920, 30000, n.duration_ms,
    'This recording is mine.', v.created_at, 'own', n.id, 1000, v.created_at
FROM video_project v JOIN narration n ON n.project_id = v.id WHERE v.title = 'The lamp that makes your desk a set';
INSERT INTO capture_take (project_id, position, first_word, end_word, start_ms, end_ms, revision, mode)
SELECT v.id, 0, 0, (SELECT COUNT(*) FROM narration_word w WHERE w.narration_id = n.id), 0, n.duration_ms, 1, 'depth'
FROM video_project v JOIN narration n ON n.project_id = v.id WHERE v.title = 'The lamp that makes your desk a set';
