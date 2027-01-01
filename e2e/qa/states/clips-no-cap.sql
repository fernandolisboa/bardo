-- The video of the seed with two new clips has no spending cap.
UPDATE video_project SET spend_cap_kind = 'off' WHERE title = 'The probe that never came back';
