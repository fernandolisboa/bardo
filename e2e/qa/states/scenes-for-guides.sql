-- GPT-6.2 Sol does the AI checks, and scene 4 is made with a model that takes reference videos; the video has no cap.
UPDATE user_profile SET checker = 'openai:gpt-6.2-sol';
UPDATE scene SET clip_provider = 'higgsfield-plan', clip_model = 'seedance_2_5/1080p' WHERE position IN (1, 3);
UPDATE video_project SET spend_cap_kind = 'off' WHERE title = 'The probe that never came back';
