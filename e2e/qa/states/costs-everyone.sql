-- A month with something spent at OpenAI and at Gemini on each kind of work
-- they do, and runs on the Claude and the Google AI plans.

DELETE FROM cost_record;
INSERT INTO cost_record (id, profile_id, provider, model, purpose, input_tokens, output_tokens, image_tokens, characters,
    audio_seconds, searches, tracks, basis, amount_micros, channel_id, project_id, owner_project_id, project_name, channel_name, video_title, at)
SELECT new_id(), v.profile_id, w.value ->> 0, w.value ->> 1, w.value ->> 2, w.value ->> 3, w.value ->> 4, w.value ->> 5, w.value ->> 6,
    w.value ->> 7, w.value ->> 8, w.value ->> 9, w.value ->> 10, w.value ->> 11, c.id, v.id, c.owner_project_id, p.name, c.name, v.title,
    1000 * CAST(strftime('%s', 'now') AS INTEGER) - 60000 * w.key
FROM video_project v JOIN channel c ON c.id = v.channel_id JOIN project p ON p.id = c.owner_project_id, json_each('[
    ["openai", "gpt-6.2-sol", "script", 4200, 1800, 0, 0, 0, 0, 0, "reported", 61000],
    ["openai", "gpt-6.2-sol", "dossier_research", 52000, 6100, 0, 0, 0, 9, 0, "reported", 498000],
    ["openai", "gpt-image-2.6-sunburst/high", "scene_image", 900, 0, 6200, 0, 0, 0, 0, "reported", 204000],
    ["openai", "gpt-6.2-sol", "scene_plan", 6100, 3900, 0, 0, 0, 0, 0, "reported", 118000],
    ["gemini", "gemini-4-neon", "script", 4100, 1900, 0, 0, 0, 0, 0, "reported", 27000],
    ["gemini", "gemini-nano-banana-3", "scene_image", 800, 0, 1120, 0, 0, 0, 0, "reported", 134000],
    ["gemini", "gemini-transcribe-1", "source_reading", 19200, 2400, 0, 0, 600, 0, 0, "reported", 31000],
    ["gemini", "lyria-4", "music", 0, 0, 0, 0, 0, 0, 1, "estimated", 100000],
    ["gemini", "gemini-3.8-flash-tts", "narration", 320, 1100, 0, 0, 0, 0, 0, "estimated", 22000],
    ["claude-plan", "claude-opus-5-6", "script", 4700, 1700, 0, 0, 0, 0, 0, "reported", 0],
    ["claude-plan", "claude-opus-5-6", "scene_plan", 7200, 4100, 0, 0, 0, 0, 0, "reported", 0],
    ["google-plan", "gemini-4-neon", "script", 4300, 1900, 0, 0, 0, 0, 0, "reported", 0]
]') w
WHERE v.title = 'The probe that never came back';
