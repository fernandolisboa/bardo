-- The channel's learned style gives the look too, the captain has a portrait in that look from the channel's first
-- video, and a second video of the channel picks the captain.

UPDATE channel_style SET sections = sections || ',visual' WHERE sections NOT LIKE '%visual%';
UPDATE reference_picture SET look = 'learned', look_channel = NULL,
    look_notes = (SELECT l.render_line FROM channel_style s JOIN learned_style l ON l.id = s.style_id),
    prompt = prompt || char(10, 10) || 'Render this whole image in this visual style:' || char(10) || (SELECT l.render_line FROM channel_style s JOIN learned_style l ON l.id = s.style_id) || char(10)
WHERE character_id = (SELECT id FROM character WHERE name = 'Captain Vega') AND look = 'notes';
INSERT INTO video_cast_pick (project_id, character_id, position, instruction)
SELECT v.id, c.id, 0, '' FROM video_project v, character c
WHERE v.title = 'The station that fell on Australia' AND c.name = 'Captain Vega';
