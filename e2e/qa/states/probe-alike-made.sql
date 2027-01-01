-- On top of the fifth: its file.
-- Written by write.py.

INSERT INTO render (id, project_id, profile_id, account_id, network, aspect, resolution, codec, bitrate_kbps, max_duration_secs, loudness_tenths, file, encoder, duration_ns, size_bytes, cut, rendered_at)
SELECT new_id(), v.id, v.profile_id, a.id, a.network, '16:9', 1080, 'h264', 8000, 600, -140, 'youtube.mp4', 'libopenh264', 28000000000, 1000000, 'state', v.created_at
FROM video_project v JOIN network_account a ON a.network = 'youtube' AND a.channel_id = (SELECT id FROM channel WHERE name = 'Space Archives') WHERE v.title = 'The probe that left the map';
