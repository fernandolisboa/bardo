-- Every scene with a clip in use, on a model of Higgsfield.
UPDATE video_project SET production_mode = 'premium', spend_cap_kind = 'off' WHERE title = 'The probe that never came back';
UPDATE scene_clip SET slot = 'current';
UPDATE scene SET pending_file = NULL, pending_generation_id = NULL;
UPDATE scene SET clip_provider = 'higgsfield', clip_model = 'kling-video/v3.0/std/image-to-video' WHERE position IN (0, 2);
UPDATE scene SET clip_provider = 'higgsfield', clip_model = 'bytedance/seedance-2.0/image-to-video' WHERE position = 1;
UPDATE scene SET clip_provider = 'higgsfield', clip_model = 'wan/v2.6/image-to-video' WHERE position = 3;
