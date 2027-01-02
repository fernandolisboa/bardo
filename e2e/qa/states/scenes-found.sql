-- Two scenes show found footage, one with its licence on record and one with none, and the scenes after them are made with Gemini Omni.
UPDATE video_project SET production_mode = 'premium', spend_cap_kind = 'off' WHERE title = 'The probe that never came back';
DELETE FROM scene_clip WHERE position = 3;
UPDATE scene_clip SET slot = 'current';
UPDATE scene SET pending_file = NULL, pending_generation_id = NULL;
UPDATE media_asset SET source = 'found' WHERE name IN ('press-kit-antenna.mp4', 'drone over antennas.mp4');
INSERT INTO licence_record (id, project_id, asset_id, bank, result_id, page, raw_licence, title, author, licence, stated, credit_line, conditions, found_at, downloaded_at, size, checksum) SELECT '5b1f6d0e-3c1b-4f52-9c0e-6a3d5f0e9a11', project_id, id, 'wikimedia-commons', 'antennas', 'https://commons.wikimedia.org/seed/antennas', 'cc-by-4.0', 'Drone over antennas', 'J. Rivera', 'cc-by-4.0', 'cc-by-4.0', '"Drone over antennas" by J. Rivera, CC BY 4.0', '', imported_at, imported_at, 1000, 'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa' FROM media_asset WHERE name = 'drone over antennas.mp4';
UPDATE media_candidate SET asset_id = (SELECT id FROM media_asset WHERE name = 'drone over antennas.mp4'), state = 'approved' WHERE result_id = 'seed-1';
UPDATE scene SET kind = 'found', found_asset_id = (SELECT id FROM media_asset WHERE name = 'press-kit-antenna.mp4') WHERE position = 1;
UPDATE scene SET kind = 'found', found_asset_id = (SELECT id FROM media_asset WHERE name = 'drone over antennas.mp4') WHERE position = 3;
UPDATE scene SET kind = 'drawn', composition = NULL, composed_file = NULL, composed_fingerprint = NULL, composed_aspect = NULL, composed_length_ns = NULL WHERE position = 4;
UPDATE scene SET clip_provider = 'gemini', clip_model = 'gemini-omni-1.2-flash/720p' WHERE position IN (2, 4);
