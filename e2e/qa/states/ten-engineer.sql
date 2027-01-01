-- The same woman comes back in the first two of the ten scenes, drawn from the words alone.
-- Written by write.py.

INSERT INTO scene_cast (plan_id, position, name, generated_description, description, kind, described_only)
SELECT p.id, 0, 'the engineer', 'a woman of about fifty with grey hair in a bun', 'a woman of about fifty with grey hair in a bun', 'person', 1 FROM scene_plan p JOIN video_project v ON v.id = p.project_id WHERE v.title = 'The cosmonaut who was erased';
UPDATE scene SET cast_members = '0' WHERE position IN (0, 1) AND plan_id IN (SELECT p.id FROM scene_plan p JOIN video_project v ON v.id = p.project_id WHERE v.title = 'The cosmonaut who was erased');
