-- No scene has a clip.
UPDATE video_project SET production_mode = 'premium', spend_cap_kind = 'off' WHERE title = 'The probe that never came back';
DELETE FROM scene_clip;
UPDATE scene SET pending_file = NULL, pending_generation_id = NULL;
