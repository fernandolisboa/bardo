-- A long video of ten drawn scenes.
-- Written by write.py.

DELETE FROM scene_plan WHERE project_id IN (SELECT id FROM video_project WHERE title = 'The cosmonaut who was erased');
DELETE FROM narration WHERE project_id IN (SELECT id FROM video_project WHERE title = 'The cosmonaut who was erased');
INSERT INTO script (project_id, profile_id, text, updated_at)
SELECT id, profile_id, 'A satellite as small as a car left for the edge of the map. Its dish was made to whisper across the dark. For years the whisper was all we had. A dish in the desert turned to follow it. A hundred people slept beside the consoles. Then came the longest night of the year. Old film shows them waiting. Nobody wanted to be the first to leave. Out there the antenna was still turning. And in the morning the needle moved.', created_at FROM video_project WHERE title = 'The cosmonaut who was erased'
ON CONFLICT (project_id) DO UPDATE SET text = excluded.text, source_generation_id = NULL, pending_generation_id = NULL;
INSERT INTO narration (project_id, id, profile_id, text, source, voice_provider, voice_id, voice_name, stability, similarity,
    style, speed, billed_characters, model, audio_file, duration_ms, generated_at)
SELECT id, new_id(), profile_id, 'A satellite as small as a car left for the edge of the map. Its dish was made to whisper across the dark. For years the whisper was all we had. A dish in the desert turned to follow it. A hundred people slept beside the consoles. Then came the longest night of the year. Old film shows them waiting. Nobody wanted to be the first to leave. Out there the antenna was still turning. And in the morning the needle moved.', 'generated', 'elevenlabs', 'voice-archivist', 'Archivist', 50, 75, 0, 100,
    417, 'eleven_v4', keep(id, 'e2e/qa/cassettes/media/voice-moon.mp3', 'narration-state.mp3'), 33000, created_at
FROM video_project WHERE title = 'The cosmonaut who was erased';
INSERT INTO narration_word (narration_id, position, text_start, text_end, start_ms, end_ms)
SELECT n.id, w.key, w.value ->> 0, w.value ->> 1, w.value ->> 2, w.value ->> 3
FROM narration n JOIN video_project v ON v.id = n.project_id, json_each('[[0,1,120,305],[2,11,345,890],[12,14,930,1160],[15,20,1200,1565],[21,23,1605,1835],[24,25,1875,2060],[26,29,2100,2375],[30,34,2415,2735],[35,38,2775,3050],[39,42,3090,3365],[43,47,3405,3725],[48,50,3765,3995],[51,54,4035,4310],[55,59,4350,4670],[60,63,5010,5285],[64,68,5325,5645],[69,72,5685,5960],[73,77,6000,6320],[78,80,6360,6590],[81,88,6630,7085],[89,95,7125,7535],[96,99,7575,7850],[100,105,7890,8255],[106,109,8595,8870],[110,115,8910,9275],[116,119,9315,9590],[120,127,9630,10085],[128,131,10125,10400],[132,135,10440,10715],[136,138,10755,10985],[139,143,11025,11345],[144,145,11685,11870],[146,150,11910,12230],[151,153,12270,12500],[154,157,12540,12815],[158,164,12855,13265],[165,171,13305,13715],[172,174,13755,13985],[175,181,14025,14435],[182,185,14475,14750],[186,187,15090,15275],[188,195,15315,15770],[196,202,15810,16220],[203,208,16260,16625],[209,215,16665,17075],[216,219,17115,17390],[220,229,17430,17975],[230,234,18315,18635],[235,239,18675,18995],[240,243,19035,19310],[244,251,19350,19805],[252,257,19845,20210],[258,260,20250,20480],[261,264,20520,20795],[265,270,20835,21200],[271,274,21540,21815],[275,279,21855,22175],[280,285,22215,22580],[286,290,22620,22940],[291,299,22980,23480],[300,306,23820,24230],[307,313,24270,24680],[314,316,24720,24950],[317,319,24990,25220],[320,323,25260,25535],[324,329,25575,25940],[330,332,25980,26210],[333,339,26250,26660],[340,343,27000,27275],[344,349,27315,27680],[350,353,27720,27995],[354,361,28035,28490],[362,365,28530,28805],[366,371,28845,29210],[372,380,29250,29750],[381,384,30090,30365],[385,387,30405,30635],[388,391,30675,30950],[392,399,30990,31445],[400,403,31485,31760],[404,410,31800,32210],[411,417,32250,32660]]') w WHERE v.title = 'The cosmonaut who was erased';

INSERT INTO generation (id, profile_id, project_id, provider, model, template_version_id, instructions, prompt, output,
    input_tokens, output_tokens, generated_at)
SELECT new_id(), v.profile_id, v.id, 'claude', 'claude-opus-5-6', g.template_version_id, '', '', 'state-plan', 0, 0, v.created_at
FROM video_project v, scene_plan p JOIN generation g ON g.id = p.generation_id JOIN video_project o ON o.id = p.project_id
WHERE v.title = 'The cosmonaut who was erased' AND o.title = 'The probe that never came back';
INSERT INTO scene_plan (project_id, id, profile_id, narration_id, generation_id, updated_at)
SELECT v.id, new_id(), v.profile_id, n.id, g.id, v.created_at
FROM video_project v JOIN narration n ON n.project_id = v.id JOIN generation g ON g.project_id = v.id AND g.output = 'state-plan'
WHERE v.title = 'The cosmonaut who was erased';

INSERT INTO generation (id, profile_id, project_id, provider, model, template_version_id, instructions, prompt, output,
    input_tokens, output_tokens, generated_at)
SELECT new_id(), v.profile_id, v.id, 'gemini', 'gemini-nano-banana-3', g.template_version_id, '', 'An astronaut waving beside a small satellite with 1977 painted on its hull, wide', 'state-scene-1.png', 0, 1290, v.created_at
FROM video_project v, (SELECT template_version_id FROM generation WHERE model = 'image-fixture' LIMIT 1) g
WHERE v.title = 'The cosmonaut who was erased';

INSERT INTO scene (plan_id, position, start_ms, end_ms, text, generated_prompt, prompt, motion_prompt, planned_motion_prompt, kind, composition, image_file, image_generation_id)
SELECT p.id, 0, 0, 5010, 'A satellite as small as a car left for the edge of the map.', 'An astronaut waving beside a small satellite with 1977 painted on its hull, wide', 'An astronaut waving beside a small satellite with 1977 painted on its hull, wide', 'Slow push in', 'Slow push in', 'drawn', NULL, keep(v.id, 'e2e/qa/cassettes/media/picture-wide.png', 'scene-1.png'), (SELECT id FROM generation WHERE project_id = v.id AND output = 'state-scene-1.png')
FROM video_project v JOIN scene_plan p ON p.project_id = v.id WHERE v.title = 'The cosmonaut who was erased';

INSERT INTO generation (id, profile_id, project_id, provider, model, template_version_id, instructions, prompt, output,
    input_tokens, output_tokens, generated_at)
SELECT new_id(), v.profile_id, v.id, 'gemini', 'gemini-nano-banana-3', g.template_version_id, '', 'A gold dish antenna against black space, close', 'state-scene-2.png', 0, 1290, v.created_at
FROM video_project v, (SELECT template_version_id FROM generation WHERE model = 'image-fixture' LIMIT 1) g
WHERE v.title = 'The cosmonaut who was erased';

INSERT INTO scene (plan_id, position, start_ms, end_ms, text, generated_prompt, prompt, motion_prompt, planned_motion_prompt, kind, composition, image_file, image_generation_id)
SELECT p.id, 1, 5010, 8595, 'Its dish was made to whisper across the dark.', 'A gold dish antenna against black space, close', 'A gold dish antenna against black space, close', 'Slow push in', 'Slow push in', 'drawn', NULL, keep(v.id, 'e2e/qa/cassettes/media/picture-wide.png', 'scene-2.png'), (SELECT id FROM generation WHERE project_id = v.id AND output = 'state-scene-2.png')
FROM video_project v JOIN scene_plan p ON p.project_id = v.id WHERE v.title = 'The cosmonaut who was erased';

INSERT INTO generation (id, profile_id, project_id, provider, model, template_version_id, instructions, prompt, output,
    input_tokens, output_tokens, generated_at)
SELECT new_id(), v.profile_id, v.id, 'gemini', 'gemini-nano-banana-3', g.template_version_id, '', 'Lines of a radio wave on dark paper', 'state-scene-3.png', 0, 1290, v.created_at
FROM video_project v, (SELECT template_version_id FROM generation WHERE model = 'image-fixture' LIMIT 1) g
WHERE v.title = 'The cosmonaut who was erased';

INSERT INTO scene (plan_id, position, start_ms, end_ms, text, generated_prompt, prompt, motion_prompt, planned_motion_prompt, kind, composition, image_file, image_generation_id)
SELECT p.id, 2, 8595, 11685, 'For years the whisper was all we had.', 'Lines of a radio wave on dark paper', 'Lines of a radio wave on dark paper', 'Slow push in', 'Slow push in', 'drawn', NULL, keep(v.id, 'e2e/qa/cassettes/media/picture-wide.png', 'scene-3.png'), (SELECT id FROM generation WHERE project_id = v.id AND output = 'state-scene-3.png')
FROM video_project v JOIN scene_plan p ON p.project_id = v.id WHERE v.title = 'The cosmonaut who was erased';

INSERT INTO generation (id, profile_id, project_id, provider, model, template_version_id, instructions, prompt, output,
    input_tokens, output_tokens, generated_at)
SELECT new_id(), v.profile_id, v.id, 'gemini', 'gemini-nano-banana-3', g.template_version_id, '', 'A white dish in a desert at dusk, seen from its left side', 'state-scene-4.png', 0, 1290, v.created_at
FROM video_project v, (SELECT template_version_id FROM generation WHERE model = 'image-fixture' LIMIT 1) g
WHERE v.title = 'The cosmonaut who was erased';

INSERT INTO scene (plan_id, position, start_ms, end_ms, text, generated_prompt, prompt, motion_prompt, planned_motion_prompt, kind, composition, image_file, image_generation_id)
SELECT p.id, 3, 11685, 15090, 'A dish in the desert turned to follow it.', 'A white dish in a desert at dusk, seen from its left side', 'A white dish in a desert at dusk, seen from its left side', 'Slow push in', 'Slow push in', 'drawn', NULL, keep(v.id, 'e2e/qa/cassettes/media/picture-wide.png', 'scene-4.png'), (SELECT id FROM generation WHERE project_id = v.id AND output = 'state-scene-4.png')
FROM video_project v JOIN scene_plan p ON p.project_id = v.id WHERE v.title = 'The cosmonaut who was erased';

INSERT INTO generation (id, profile_id, project_id, provider, model, template_version_id, instructions, prompt, output,
    input_tokens, output_tokens, generated_at)
SELECT new_id(), v.profile_id, v.id, 'gemini', 'gemini-nano-banana-3', g.template_version_id, '', 'The white dish in the desert from its left side, with a hundred technicians at its foot', 'state-scene-5.png', 0, 1290, v.created_at
FROM video_project v, (SELECT template_version_id FROM generation WHERE model = 'image-fixture' LIMIT 1) g
WHERE v.title = 'The cosmonaut who was erased';

INSERT INTO scene (plan_id, position, start_ms, end_ms, text, generated_prompt, prompt, motion_prompt, planned_motion_prompt, kind, composition, image_file, image_generation_id)
SELECT p.id, 4, 15090, 18315, 'A hundred people slept beside the consoles.', 'The white dish in the desert from its left side, with a hundred technicians at its foot', 'The white dish in the desert from its left side, with a hundred technicians at its foot', 'Slow push in', 'Slow push in', 'drawn', NULL, keep(v.id, 'e2e/qa/cassettes/media/picture-wide.png', 'scene-5.png'), (SELECT id FROM generation WHERE project_id = v.id AND output = 'state-scene-5.png')
FROM video_project v JOIN scene_plan p ON p.project_id = v.id WHERE v.title = 'The cosmonaut who was erased';

INSERT INTO generation (id, profile_id, project_id, provider, model, template_version_id, instructions, prompt, output,
    input_tokens, output_tokens, generated_at)
SELECT new_id(), v.profile_id, v.id, 'gemini', 'gemini-nano-banana-3', g.template_version_id, '', 'A wall clock at ten past three in a dark corridor', 'state-scene-6.png', 0, 1290, v.created_at
FROM video_project v, (SELECT template_version_id FROM generation WHERE model = 'image-fixture' LIMIT 1) g
WHERE v.title = 'The cosmonaut who was erased';

INSERT INTO scene (plan_id, position, start_ms, end_ms, text, generated_prompt, prompt, motion_prompt, planned_motion_prompt, kind, composition, image_file, image_generation_id)
SELECT p.id, 5, 18315, 21540, 'Then came the longest night of the year.', 'A wall clock at ten past three in a dark corridor', 'A wall clock at ten past three in a dark corridor', 'Slow push in', 'Slow push in', 'drawn', NULL, keep(v.id, 'e2e/qa/cassettes/media/picture-wide.png', 'scene-6.png'), (SELECT id FROM generation WHERE project_id = v.id AND output = 'state-scene-6.png')
FROM video_project v JOIN scene_plan p ON p.project_id = v.id WHERE v.title = 'The cosmonaut who was erased';

INSERT INTO generation (id, profile_id, project_id, provider, model, template_version_id, instructions, prompt, output,
    input_tokens, output_tokens, generated_at)
SELECT new_id(), v.profile_id, v.id, 'gemini', 'gemini-nano-banana-3', g.template_version_id, '', 'Archive film of a control room', 'state-scene-7.png', 0, 1290, v.created_at
FROM video_project v, (SELECT template_version_id FROM generation WHERE model = 'image-fixture' LIMIT 1) g
WHERE v.title = 'The cosmonaut who was erased';

INSERT INTO scene (plan_id, position, start_ms, end_ms, text, generated_prompt, prompt, motion_prompt, planned_motion_prompt, kind, composition, image_file, image_generation_id)
SELECT p.id, 6, 21540, 23820, 'Old film shows them waiting.', 'Archive film of a control room', 'Archive film of a control room', 'Slow push in', 'Slow push in', 'drawn', NULL, keep(v.id, 'e2e/qa/cassettes/media/picture-wide.png', 'scene-7.png'), (SELECT id FROM generation WHERE project_id = v.id AND output = 'state-scene-7.png')
FROM video_project v JOIN scene_plan p ON p.project_id = v.id WHERE v.title = 'The cosmonaut who was erased';

INSERT INTO generation (id, profile_id, project_id, provider, model, template_version_id, instructions, prompt, output,
    input_tokens, output_tokens, generated_at)
SELECT new_id(), v.profile_id, v.id, 'gemini', 'gemini-nano-banana-3', g.template_version_id, '', 'An empty chair with a coat on it, a console glowing behind', 'state-scene-8.png', 0, 1290, v.created_at
FROM video_project v, (SELECT template_version_id FROM generation WHERE model = 'image-fixture' LIMIT 1) g
WHERE v.title = 'The cosmonaut who was erased';

INSERT INTO scene (plan_id, position, start_ms, end_ms, text, generated_prompt, prompt, motion_prompt, planned_motion_prompt, kind, composition, image_file, image_generation_id)
SELECT p.id, 7, 23820, 27000, 'Nobody wanted to be the first to leave.', 'An empty chair with a coat on it, a console glowing behind', 'An empty chair with a coat on it, a console glowing behind', 'Slow push in', 'Slow push in', 'drawn', NULL, keep(v.id, 'e2e/qa/cassettes/media/picture-wide.png', 'scene-8.png'), (SELECT id FROM generation WHERE project_id = v.id AND output = 'state-scene-8.png')
FROM video_project v JOIN scene_plan p ON p.project_id = v.id WHERE v.title = 'The cosmonaut who was erased';

INSERT INTO generation (id, profile_id, project_id, provider, model, template_version_id, instructions, prompt, output,
    input_tokens, output_tokens, generated_at)
SELECT new_id(), v.profile_id, v.id, 'gemini', 'gemini-nano-banana-3', g.template_version_id, '', 'A white dish antenna turning in black space', 'state-scene-9.png', 0, 1290, v.created_at
FROM video_project v, (SELECT template_version_id FROM generation WHERE model = 'image-fixture' LIMIT 1) g
WHERE v.title = 'The cosmonaut who was erased';

INSERT INTO scene (plan_id, position, start_ms, end_ms, text, generated_prompt, prompt, motion_prompt, planned_motion_prompt, kind, composition, image_file, image_generation_id)
SELECT p.id, 8, 27000, 30090, 'Out there the antenna was still turning.', 'A white dish antenna turning in black space', 'A white dish antenna turning in black space', 'Slow push in', 'Slow push in', 'drawn', NULL, keep(v.id, 'e2e/qa/cassettes/media/picture-wide.png', 'scene-9.png'), (SELECT id FROM generation WHERE project_id = v.id AND output = 'state-scene-9.png')
FROM video_project v JOIN scene_plan p ON p.project_id = v.id WHERE v.title = 'The cosmonaut who was erased';

INSERT INTO generation (id, profile_id, project_id, provider, model, template_version_id, instructions, prompt, output,
    input_tokens, output_tokens, generated_at)
SELECT new_id(), v.profile_id, v.id, 'gemini', 'gemini-nano-banana-3', g.template_version_id, '', 'The needle of a gauge leaving zero, macro', 'state-scene-10.png', 0, 1290, v.created_at
FROM video_project v, (SELECT template_version_id FROM generation WHERE model = 'image-fixture' LIMIT 1) g
WHERE v.title = 'The cosmonaut who was erased';

INSERT INTO scene (plan_id, position, start_ms, end_ms, text, generated_prompt, prompt, motion_prompt, planned_motion_prompt, kind, composition, image_file, image_generation_id)
SELECT p.id, 9, 30090, 33000, 'And in the morning the needle moved.', 'The needle of a gauge leaving zero, macro', 'The needle of a gauge leaving zero, macro', 'Slow push in', 'Slow push in', 'drawn', NULL, keep(v.id, 'e2e/qa/cassettes/media/picture-wide.png', 'scene-10.png'), (SELECT id FROM generation WHERE project_id = v.id AND output = 'state-scene-10.png')
FROM video_project v JOIN scene_plan p ON p.project_id = v.id WHERE v.title = 'The cosmonaut who was erased';

UPDATE video_project SET video_format = 'long' WHERE title = 'The cosmonaut who was erased';
