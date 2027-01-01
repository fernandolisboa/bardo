-- The month's budgets of ElevenLabs, Gemini, Claude and X, and the project's own of Claude, are already spent, and no video has a cap.
INSERT INTO budget (profile_id, provider, monthly_micros) SELECT profile_id, 'elevenlabs', 1 FROM budget LIMIT 1 ON CONFLICT DO UPDATE SET monthly_micros = 1;
INSERT INTO budget (profile_id, provider, monthly_micros) SELECT profile_id, 'gemini', 1 FROM budget LIMIT 1 ON CONFLICT DO UPDATE SET monthly_micros = 1;
INSERT INTO budget (profile_id, provider, monthly_micros) SELECT profile_id, 'x', 1 FROM budget LIMIT 1 ON CONFLICT DO UPDATE SET monthly_micros = 1;
INSERT INTO budget (profile_id, provider, monthly_micros) SELECT profile_id, 'claude', 1 FROM budget LIMIT 1 ON CONFLICT DO UPDATE SET monthly_micros = 1;
UPDATE project_budget SET monthly_micros = 1 WHERE provider = 'claude';
UPDATE video_project SET spend_cap_kind = 'off';
