-- The video's recording is a real file of eight seconds, and its narrator has a look: its take can be made into a performed clip.
-- Written by write.py.

UPDATE capture SET duration_ms = 8000, video_file = keep(project_id, 'e2e/qa/cassettes/media/clip-8s-tall.mp4', 'capture-state.mp4')
WHERE project_id IN (SELECT id FROM video_project WHERE title = 'The probe that never came back');
SELECT keep(project_id, 'e2e/qa/cassettes/media/voice-moon.mp3', 'narration-' || narration_id || '.mp3') FROM capture;
UPDATE capture_take SET end_ms = 8000;
INSERT INTO persona_look (persona_id, slot, image, format, width, height, source, realistic, made_at)
SELECT id, 'current', bytes_of('e2e/qa/cassettes/media/picture-tall.png'), 'png', 720, 1280, 'imported', 1, 1767225600000 FROM persona;
