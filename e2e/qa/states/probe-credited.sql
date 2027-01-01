-- The third scene of the video with its plan shows a found picture, which its posts credit.
-- Written by write.py.

INSERT INTO media_asset (id, project_id, profile_id, kind, source, file, name, duration_ns, width, height, imported_at)
SELECT new_id(), id, profile_id, 'picture', 'found', keep(id, 'e2e/qa/cassettes/media/picture-tall.png', 'credited-state.png'), 'A dish at night', 0, 720, 1280, created_at
FROM video_project WHERE title = 'The probe that never came back';
INSERT INTO licence_record (id, project_id, asset_id, bank, result_id, page, raw_licence, title, author, licence, stated, credit_line, conditions,
    found_at, downloaded_at, size, checksum)
SELECT new_id(), project_id, id, 'openverse', 'state-1', 'https://example.org/page/1', 'cc-by-4.0', 'A dish at night', 'Ana Lima', 'cc-by-4.0', 'cc-by-4.0',
    '“A dish at night” by Ana Lima, CC BY 4.0', 'technological-measures', imported_at, imported_at, 1000, '0000000000000000000000000000000000000000000000000000000000000000'
FROM media_asset WHERE file = 'credited-state.png';
UPDATE scene SET kind = 'found', found_asset_id = (SELECT id FROM media_asset WHERE file = 'credited-state.png')
WHERE position = 2 AND plan_id IN (SELECT p.id FROM scene_plan p JOIN video_project v ON v.id = p.project_id WHERE v.title = 'The probe that never came back');
