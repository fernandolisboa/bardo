-- The probe has a file for YouTube, so Publish is open.
-- Written by write.py.

INSERT INTO render (id, project_id, profile_id, account_id, network, aspect, resolution, codec, bitrate_kbps, max_duration_secs, loudness_tenths, file, encoder, duration_ns, size_bytes, cut, rendered_at)
SELECT new_id(), v.id, v.profile_id, a.id, a.network, '9:16', 1080, 'h264', 8000, 60, -140, keep(v.id, 'e2e/qa/cassettes/media/clip-8s-tall.mp4', 'render-state.mp4'), 'libopenh264', 8000000000, 1000000, 'state', unixepoch() * 1000
FROM video_project v JOIN network_account a ON a.channel_id = v.channel_id AND a.network = 'youtube' WHERE v.title = 'The probe that never came back';
