-- The lamp's ad and the angle it came from, as a loose ad's: a loose audience, no channel.
-- Written by write.py.

INSERT INTO loose_audience (id, profile_id, product_id, name, who, language, country, created_at)
SELECT new_id(), profile_id, id, 'Desk filmers', 'Students who film their desk', 'en', 'US', (SELECT MIN(suggested_at) FROM ad_angle) FROM product WHERE name = 'Orbit Desk Lamp';
UPDATE ad_angle SET channel_id = NULL, theme_id = NULL, audience_id = (SELECT id FROM loose_audience WHERE name = 'Desk filmers') WHERE title = 'The lamp that makes your desk a set';
UPDATE video_project SET channel_id = NULL, theme_id = NULL WHERE title = 'The lamp that makes your desk a set';
