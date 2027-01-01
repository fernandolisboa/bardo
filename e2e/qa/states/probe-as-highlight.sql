-- The probe is a highlight of the showcase's source, and no ad.
-- Written by write.py.

DELETE FROM ad_brief WHERE project_id = (SELECT id FROM video_project WHERE title = 'The probe that never came back');

UPDATE video_project SET product_id = NULL WHERE title = 'The probe that never came back';

CREATE TEMP TABLE one AS SELECT * FROM highlight_video;
UPDATE one SET project_id = (SELECT id FROM video_project WHERE title = 'The probe that never came back'), highlight_id = NULL;
INSERT INTO highlight_video SELECT * FROM one;
DROP TABLE one;
