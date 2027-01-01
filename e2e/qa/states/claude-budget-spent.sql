-- The month's Claude budget is a cent, the profile's and each project's own:
-- everything Claude is asked for goes over it.
INSERT INTO budget (profile_id, provider, monthly_micros) SELECT id, 'claude', 10000 FROM user_profile WHERE true
ON CONFLICT DO UPDATE SET monthly_micros = excluded.monthly_micros;
UPDATE project_budget SET monthly_micros = 10000 WHERE provider = 'claude';
