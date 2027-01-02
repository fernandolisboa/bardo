-- The compass and the bridge of the space project have a picture in the look of its channel.
-- Written by write.py.

INSERT INTO reference_picture (id, character_id, look, look_channel, look_notes, file, provider, model, prompt, origin, generated_at, kept)
SELECT new_id(), c.id, 'notes', r.look_channel, r.look_notes, keep_in((SELECT folder || '/World' FROM project WHERE name = 'Archives'), 'e2e/qa/cassettes/media/cast-compass.png', 'character-state-compass.png'), r.provider, r.model, c.appearance, r.origin, r.generated_at, 1
FROM character c, reference_picture r JOIN character v ON v.id = r.character_id
WHERE c.name = 'Brass compass' AND v.name = 'Captain Vega' AND r.look = 'notes';

INSERT INTO reference_picture (id, character_id, look, look_channel, look_notes, file, provider, model, prompt, origin, generated_at, kept)
SELECT new_id(), c.id, 'notes', r.look_channel, r.look_notes, keep_in((SELECT folder || '/World' FROM project WHERE name = 'Archives'), 'e2e/qa/cassettes/media/cast-bridge.png', 'character-state-bridge.png'), r.provider, r.model, c.appearance, r.origin, r.generated_at, 1
FROM character c, reference_picture r JOIN character v ON v.id = r.character_id
WHERE c.name = 'The bridge' AND v.name = 'Captain Vega' AND r.look = 'notes';
