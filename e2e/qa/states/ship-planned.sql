-- The video of the other channel narrated and planned in two scenes with no picture yet.
-- Written by write.py.

DELETE FROM scene_plan WHERE project_id IN (SELECT id FROM video_project WHERE title = 'O navio que sumiu duas vezes');
DELETE FROM narration WHERE project_id IN (SELECT id FROM video_project WHERE title = 'O navio que sumiu duas vezes');
INSERT INTO script (project_id, profile_id, text, updated_at)
SELECT id, profile_id, 'O navio deixou o porto antes do amanhecer. Dois anos depois, outra tripulação o viu no mesmo lugar.', created_at FROM video_project WHERE title = 'O navio que sumiu duas vezes'
ON CONFLICT (project_id) DO UPDATE SET text = excluded.text, source_generation_id = NULL, pending_generation_id = NULL;
INSERT INTO narration (project_id, id, profile_id, text, source, voice_provider, voice_id, voice_name, stability, similarity,
    style, speed, billed_characters, model, audio_file, duration_ms, generated_at)
SELECT id, new_id(), profile_id, 'O navio deixou o porto antes do amanhecer. Dois anos depois, outra tripulação o viu no mesmo lugar.', 'generated', 'elevenlabs', 'voice-archivist', 'Archivist', 50, 75, 0, 100,
    99, 'eleven_v4', keep(id, 'e2e/qa/cassettes/media/voice-moon.mp3', 'narration-state.mp3'), 7650, created_at
FROM video_project WHERE title = 'O navio que sumiu duas vezes';
INSERT INTO narration_word (narration_id, position, text_start, text_end, start_ms, end_ms)
SELECT n.id, w.key, w.value ->> 0, w.value ->> 1, w.value ->> 2, w.value ->> 3
FROM narration n JOIN video_project v ON v.id = n.project_id, json_each('[[0,1,120,305],[2,7,345,710],[8,14,750,1160],[15,16,1200,1385],[17,22,1425,1790],[23,28,1830,2195],[29,31,2235,2465],[32,42,2505,3095],[43,47,3435,3755],[48,52,3795,4115],[53,60,4155,4610],[61,66,4650,5015],[67,79,5055,5645],[80,81,5685,5870],[82,85,5910,6185],[86,88,6225,6455],[89,94,6495,6860],[95,101,6900,7310]]') w WHERE v.title = 'O navio que sumiu duas vezes';

INSERT INTO generation (id, profile_id, project_id, provider, model, template_version_id, instructions, prompt, output,
    input_tokens, output_tokens, generated_at)
SELECT new_id(), v.profile_id, v.id, 'claude', 'claude-opus-5-6', g.template_version_id, '', '', 'state-plan', 0, 0, v.created_at
FROM video_project v, scene_plan p JOIN generation g ON g.id = p.generation_id JOIN video_project o ON o.id = p.project_id
WHERE v.title = 'O navio que sumiu duas vezes' AND o.title = 'The probe that never came back';
INSERT INTO scene_plan (project_id, id, profile_id, narration_id, generation_id, updated_at)
SELECT v.id, new_id(), v.profile_id, n.id, g.id, v.created_at
FROM video_project v JOIN narration n ON n.project_id = v.id JOIN generation g ON g.project_id = v.id AND g.output = 'state-plan'
WHERE v.title = 'O navio que sumiu duas vezes';

INSERT INTO scene (plan_id, position, start_ms, end_ms, text, generated_prompt, prompt, motion_prompt, planned_motion_prompt)
SELECT p.id, 0, 0, 3435, 'O navio deixou o porto antes do amanhecer.', 'A dark steamship leaving a harbour before dawn, seen from the pier', 'A dark steamship leaving a harbour before dawn, seen from the pier', 'Slow push in', 'Slow push in'
FROM video_project v JOIN scene_plan p ON p.project_id = v.id WHERE v.title = 'O navio que sumiu duas vezes';

INSERT INTO scene (plan_id, position, start_ms, end_ms, text, generated_prompt, prompt, motion_prompt, planned_motion_prompt)
SELECT p.id, 1, 3435, 7650, 'Dois anos depois, outra tripulação o viu no mesmo lugar.', 'The same steamship still and silent in fog, seen from a small boat', 'The same steamship still and silent in fog, seen from a small boat', 'Slow push in', 'Slow push in'
FROM video_project v JOIN scene_plan p ON p.project_id = v.id WHERE v.title = 'O navio que sumiu duas vezes';
