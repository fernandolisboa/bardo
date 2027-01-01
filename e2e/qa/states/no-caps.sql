-- No video has a cap, so a paid step asks nothing about one.
UPDATE video_project SET spend_cap_kind = 'off', spend_cap_micros = NULL;
