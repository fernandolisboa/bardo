-- An audience with no project has an angle of the product, proposed already.
INSERT INTO loose_audience (id, profile_id, product_id, name, who, language, country, narrator_id, created_at) SELECT '5b0c8f0e-6f0e-4f0b-9a51-7d4b6b1f2c11', profile_id, product_id, 'Students in Brazil', 'Students who share a room and study at night.', 'en', 'US', NULL, suggested_at FROM ad_angle LIMIT 1;
UPDATE ad_angle SET channel_id = NULL, audience_id = '5b0c8f0e-6f0e-4f0b-9a51-7d4b6b1f2c11' WHERE status = 'suggested';
