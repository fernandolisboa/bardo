-- On top of eight drawn scenes: three pieces of found footage, the fifth scene showing one and the seventh one with a person in it.
-- Written by write.py.

INSERT INTO dossier (video_project_id, marks, created_at) SELECT id, 'fact', created_at FROM video_project WHERE title = 'The cosmonaut who was erased';

INSERT INTO media_asset (id, project_id, profile_id, kind, source, file, name, duration_ns, width, height, imported_at)
SELECT new_id(), id, profile_id, 'video', 'found', keep(id, 'e2e/qa/cassettes/media/clip-8s-tall.mp4', 'found-Control room.mp4'), 'Control room',
    8000000000, 720, 1280, created_at FROM video_project WHERE title = 'The cosmonaut who was erased';
INSERT INTO media_candidate (id, project_id, bank, result_id, kind, page, file, thumbnail, title, author, width, height, seconds,
    licence, stated, raw_licence, term, state, found_at, asset_id, reviewed_at, review_model, summary, look_line, fit, fit_reason, illustrates, warnings)
SELECT new_id(), project_id, 'nasa', 'Control room', 'footage', 'https://images.nasa.gov/state/control-room', 'https://images-assets.nasa.gov/state/control-room.mp4',
    'https://images-assets.nasa.gov/state/control-room-thumb.jpg', name, 'NASA', 720, 1280, 8.0, 'us-gov', 'us-gov', 'us-gov', 'control room',
    'approved', imported_at, id, imported_at, 'claude-opus-5-6', name, 'Grainy black and white film of the sixties, soft edges.', 80, 'It shows the room.', '', ''
FROM media_asset WHERE file = 'found-Control room.mp4';
INSERT INTO licence_record (id, project_id, asset_id, bank, result_id, page, raw_licence, title, author, licence, stated, credit_line, conditions,
    found_at, downloaded_at, size, checksum)
SELECT new_id(), project_id, id, 'nasa', 'Control room', 'https://images.nasa.gov/state/control-room', 'us-gov', name, 'NASA', 'us-gov', 'us-gov',
    '“Control room”, NASA, https://images.nasa.gov/state/control-room', 'no-agency-insignia,no-endorsement,no-astronaut-promotion', imported_at, imported_at, 44171, '202d98b9068c81fd80f31254b1407b0aa929f43aeca9bb22d46831598e84c8ec'
FROM media_asset WHERE file = 'found-Control room.mp4';

INSERT INTO media_asset (id, project_id, profile_id, kind, source, file, name, duration_ns, width, height, imported_at)
SELECT new_id(), id, profile_id, 'video', 'found', keep(id, 'e2e/qa/cassettes/media/clip-2s-tall.mp4', 'found-Tape reel.mp4'), 'Tape reel',
    1500000000, 720, 1280, created_at FROM video_project WHERE title = 'The cosmonaut who was erased';
INSERT INTO media_candidate (id, project_id, bank, result_id, kind, page, file, thumbnail, title, author, width, height, seconds,
    licence, stated, raw_licence, term, state, found_at, asset_id, reviewed_at, review_model, summary, look_line, fit, fit_reason, illustrates, warnings)
SELECT new_id(), project_id, 'nasa', 'Tape reel', 'footage', 'https://images.nasa.gov/state/tape-reel', 'https://images-assets.nasa.gov/state/tape-reel.mp4',
    'https://images-assets.nasa.gov/state/tape-reel-thumb.jpg', name, 'NASA', 720, 1280, 1.5, 'us-gov', 'us-gov', 'us-gov', 'control room',
    'approved', imported_at, id, imported_at, 'claude-opus-5-6', name, 'Hard colors of a test card.', 80, 'It shows the room.', '', ''
FROM media_asset WHERE file = 'found-Tape reel.mp4';
INSERT INTO licence_record (id, project_id, asset_id, bank, result_id, page, raw_licence, title, author, licence, stated, credit_line, conditions,
    found_at, downloaded_at, size, checksum)
SELECT new_id(), project_id, id, 'nasa', 'Tape reel', 'https://images.nasa.gov/state/tape-reel', 'us-gov', name, 'NASA', 'us-gov', 'us-gov',
    '“Tape reel”, NASA, https://images.nasa.gov/state/tape-reel', 'no-agency-insignia,no-endorsement,no-astronaut-promotion', imported_at, imported_at, 171768, '2fd261f394d1b7f2b1164c22f5b209c863dc95625bb80a8d113cdad8e3d17a74'
FROM media_asset WHERE file = 'found-Tape reel.mp4';

INSERT INTO media_asset (id, project_id, profile_id, kind, source, file, name, duration_ns, width, height, imported_at)
SELECT new_id(), id, profile_id, 'video', 'found', keep(id, 'e2e/qa/cassettes/media/clip-8s-tall.mp4', 'found-Operator at a desk.mp4'), 'Operator at a desk',
    8000000000, 720, 1280, created_at FROM video_project WHERE title = 'The cosmonaut who was erased';
INSERT INTO media_candidate (id, project_id, bank, result_id, kind, page, file, thumbnail, title, author, width, height, seconds,
    licence, stated, raw_licence, term, state, found_at, asset_id, reviewed_at, review_model, summary, look_line, fit, fit_reason, illustrates, warnings)
SELECT new_id(), project_id, 'nasa', 'Operator at a desk', 'footage', 'https://images.nasa.gov/state/operator-at-a-desk', 'https://images-assets.nasa.gov/state/operator-at-a-desk.mp4',
    'https://images-assets.nasa.gov/state/operator-at-a-desk-thumb.jpg', name, 'NASA', 720, 1280, 8.0, 'us-gov', 'us-gov', 'us-gov', 'control room',
    'approved', imported_at, id, imported_at, 'claude-opus-5-6', name, 'Warm home film.', 80, 'It shows the room.', '', 'person'
FROM media_asset WHERE file = 'found-Operator at a desk.mp4';
INSERT INTO licence_record (id, project_id, asset_id, bank, result_id, page, raw_licence, title, author, licence, stated, credit_line, conditions,
    found_at, downloaded_at, size, checksum)
SELECT new_id(), project_id, id, 'nasa', 'Operator at a desk', 'https://images.nasa.gov/state/operator-at-a-desk', 'us-gov', name, 'NASA', 'us-gov', 'us-gov',
    '“Operator at a desk”, NASA, https://images.nasa.gov/state/operator-at-a-desk', 'no-agency-insignia,no-endorsement,no-astronaut-promotion', imported_at, imported_at, 44171, '202d98b9068c81fd80f31254b1407b0aa929f43aeca9bb22d46831598e84c8ec'
FROM media_asset WHERE file = 'found-Operator at a desk.mp4';

UPDATE scene SET kind = 'found', found_asset_id = (SELECT id FROM media_asset WHERE file = 'found-Control room.mp4'), found_in_point_ns = 0
WHERE position = 4 AND plan_id IN (SELECT p.id FROM scene_plan p JOIN video_project v ON v.id = p.project_id WHERE v.title = 'The cosmonaut who was erased');

UPDATE scene SET kind = 'found', found_asset_id = (SELECT id FROM media_asset WHERE file = 'found-Operator at a desk.mp4'), found_in_point_ns = 0
WHERE position = 6 AND plan_id IN (SELECT p.id FROM scene_plan p JOIN video_project v ON v.id = p.project_id WHERE v.title = 'The cosmonaut who was erased');
