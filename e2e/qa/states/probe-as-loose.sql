-- The probe belongs to no channel, and is no highlight.
-- Written by write.py.

DELETE FROM highlight_video WHERE project_id = (SELECT id FROM video_project WHERE title = 'The probe that never came back');

UPDATE video_project SET channel_id = NULL, theme_id = NULL WHERE title = 'The probe that never came back';
