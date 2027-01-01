-- The ad with a file for YouTube and its texts for an ad manager.
-- Written by write.py.


INSERT INTO render (id, project_id, profile_id, account_id, network, aspect, resolution, codec, bitrate_kbps, max_duration_secs,
    loudness_tenths, file, encoder, duration_ns, size_bytes, cut, rendered_at)
SELECT new_id(), v.id, a.profile_id, a.id, a.network, '9:16', 1080, 'h264', 8000, 60, -140,
    keep(v.id, 'e2e/qa/cassettes/media/clip-8s-tall.mp4', 'youtube-state.mp4'), 'libopenh264', 17000000000, 1, 'state', v.created_at
FROM network_account a JOIN video_project v ON v.channel_id = a.channel_id WHERE v.title = 'The lamp that makes your desk a set' AND a.network = 'youtube';
INSERT INTO ad_texts (project_id, primary_text, headline, edited)
SELECT id, 'Your desk at eleven at night, and one small planet of light.', 'A small planet for your desk', 0 FROM video_project WHERE title = 'The lamp that makes your desk a set';

