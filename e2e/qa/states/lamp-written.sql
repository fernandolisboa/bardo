-- The ad's post texts written, as the showcase's own video has them.
-- Written by write.py.

INSERT INTO generation (id, profile_id, project_id, provider, model, template_version_id, instructions, prompt, output,
    input_tokens, output_tokens, generated_at)
SELECT new_id(), v.profile_id, v.id, 'claude', 'claude-opus-5-6', g.template_version_id, '', '', 'state-metadata', 0, 0, v.created_at
FROM video_project v, (SELECT g.template_version_id FROM video_metadata m JOIN generation g ON g.id = m.generation_id LIMIT 1) g
WHERE v.title = 'The lamp that makes your desk a set';
INSERT INTO video_metadata (project_id, network, profile_id, title, description, tags, generation_id, edited, updated_at)
SELECT v.id, m.network, v.profile_id, 'A desk lit in one move', 'Turn the ring and the light dims. It runs on USB-C.', 'desk', g.id, 0, v.created_at
FROM video_project v JOIN generation g ON g.project_id = v.id AND g.output = 'state-metadata',
    video_metadata m JOIN video_project o ON o.id = m.project_id AND o.title = 'The probe that never came back'
WHERE v.title = 'The lamp that makes your desk a set';
