-- The video of the custom scenes has a dossier with one confirmed fact, and no entry says 3,000.
-- Written by write.py.

INSERT INTO dossier (video_project_id, marks, created_at) SELECT id, 'fact', created_at FROM video_project WHERE title = 'The cosmonaut who was erased';

INSERT INTO dossier_entry (id, video_project_id, position, mark, kind, text, arrived, origin, state, added_at, changed_at)
SELECT new_id(), id, 0, 'fact', 'point', 'The satellite left in 1977.', 'The satellite left in 1977.', 'typed', 'confirmed', created_at, created_at FROM video_project WHERE title = 'The cosmonaut who was erased';
