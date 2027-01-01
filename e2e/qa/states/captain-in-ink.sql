-- The probe is drawn in ink, as the captain's pose sheet is, with three poses in use; the bridge has a picture in ink too.
-- Written by write.py.

UPDATE video_project SET visual_style = 'ink' WHERE title = 'The probe that never came back';
UPDATE pose_sheet_picture SET state = 'kept' WHERE pose = 'point';

INSERT INTO reference_picture (id, character_id, look, look_channel, look_notes, file, provider, model, prompt, origin, generated_at, kept)
SELECT new_id(), c.id, 'ink', NULL, NULL, keep_in((SELECT folder || '/World' FROM project WHERE name = 'Archives'), 'e2e/qa/cassettes/media/cast-bridge.png', 'character-state-bridge-ink.png'), r.provider, r.model, c.appearance, r.origin, r.generated_at, 1
FROM character c, reference_picture r JOIN character v ON v.id = r.character_id
WHERE c.name = 'The bridge' AND v.name = 'Captain Vega' AND r.look = 'notes';
