-- The lamp's ad and the angle it came from, as a loose ad's: a loose audience, no channel.
-- Written by write.py.

INSERT INTO loose_audience (id, profile_id, product_id, name, who, language, country, created_at)
SELECT new_id(), profile_id, id, 'Desk filmers', 'Students who film their desk', 'en', 'US', (SELECT MIN(suggested_at) FROM ad_angle) FROM product WHERE name = 'Orbit Desk Lamp';
UPDATE ad_angle SET channel_id = NULL, theme_id = NULL, audience_id = (SELECT id FROM loose_audience WHERE name = 'Desk filmers') WHERE title = 'The lamp that makes your desk a set';
UPDATE video_project SET channel_id = NULL, theme_id = NULL WHERE title = 'The lamp that makes your desk a set';

CREATE TEMP TABLE its AS SELECT * FROM video_settings WHERE project_id = (SELECT id FROM video_project WHERE title = 'Why the Moon drifts away');
UPDATE its SET project_id = (SELECT id FROM video_project WHERE title = 'The lamp that makes your desk a set'), name = 'The lamp that makes your desk a set';
INSERT INTO video_settings SELECT * FROM its;
DROP TABLE its;
UPDATE video_project SET loose_folder = (SELECT folder FROM project WHERE id = folder_project_id), folder_project_id = NULL WHERE title = 'The lamp that makes your desk a set';
UPDATE render SET account_id = (SELECT substr(v.id, 1, 28) || substr('0123456789abcdef', ((instr('0123456789abcdef', substr(v.id, 29, 1)) - 1) | 15) - ((instr('0123456789abcdef', substr(v.id, 29, 1)) - 1) & 15) + 1, 1) || substr('0123456789abcdef', ((instr('0123456789abcdef', substr(v.id, 30, 1)) - 1) | 1) - ((instr('0123456789abcdef', substr(v.id, 30, 1)) - 1) & 1) + 1, 1) || substr('0123456789abcdef', ((instr('0123456789abcdef', substr(v.id, 31, 1)) - 1) | 1) - ((instr('0123456789abcdef', substr(v.id, 31, 1)) - 1) & 1) + 1, 1) || substr('0123456789abcdef', ((instr('0123456789abcdef', substr(v.id, 32, 1)) - 1) | 14) - ((instr('0123456789abcdef', substr(v.id, 32, 1)) - 1) & 14) + 1, 1) || substr('0123456789abcdef', ((instr('0123456789abcdef', substr(v.id, 33, 1)) - 1) | 0) - ((instr('0123456789abcdef', substr(v.id, 33, 1)) - 1) & 0) + 1, 1) || substr('0123456789abcdef', ((instr('0123456789abcdef', substr(v.id, 34, 1)) - 1) | 0) - ((instr('0123456789abcdef', substr(v.id, 34, 1)) - 1) & 0) + 1, 1) || substr('0123456789abcdef', ((instr('0123456789abcdef', substr(v.id, 35, 1)) - 1) | 0) - ((instr('0123456789abcdef', substr(v.id, 35, 1)) - 1) & 0) + 1, 1) || substr('0123456789abcdef', ((instr('0123456789abcdef', substr(v.id, 36, 1)) - 1) | 1) - ((instr('0123456789abcdef', substr(v.id, 36, 1)) - 1) & 1) + 1, 1) FROM video_project v WHERE v.id = render.project_id) WHERE project_id = (SELECT id FROM video_project WHERE title = 'The lamp that makes your desk a set');
