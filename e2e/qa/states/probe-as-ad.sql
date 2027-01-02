-- The probe sells the lamp, and has a file.
-- Written by write.py.

INSERT INTO render (id, project_id, profile_id, account_id, network, aspect, resolution, codec, bitrate_kbps, max_duration_secs, loudness_tenths, file, encoder, duration_ns, size_bytes, cut, rendered_at)
SELECT new_id(), v.id, v.profile_id, a.id, a.network, '9:16', 1080, 'h264', 8000, 60, -140, keep(v.id, 'e2e/qa/cassettes/media/clip-8s-tall.mp4', 'render-state.mp4'), 'libopenh264', 8000000000, 1000000, 'state', unixepoch() * 1000
FROM video_project v JOIN network_account a ON a.channel_id = v.channel_id AND a.network = 'youtube' WHERE v.title = 'The probe that never came back';

UPDATE video_project SET product_id = (SELECT id FROM product WHERE name = 'Orbit Desk Lamp' LIMIT 1) WHERE title = 'The probe that never came back';

INSERT INTO ad_brief (project_id, product_id, angle_id, offer, call_to_action, link, confirmed_at, changed_at, concept) SELECT (SELECT id FROM video_project WHERE title = 'The probe that never came back'), b.product_id, b.angle_id, b.offer, b.call_to_action, b.link, b.changed_at, b.changed_at, b.concept FROM ad_brief b JOIN video_project v ON v.id = b.project_id WHERE v.title = 'The lamp that makes your desk a set';
