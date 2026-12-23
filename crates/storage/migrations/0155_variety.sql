-- The variety notice's settings (#476): the share of compared aspects that
-- may repeat across a channel's last videos before the notice shows, in
-- percent, and how many of those videos it reads. Both are Bardo's rule of
-- thumb until the user changes them.
ALTER TABLE user_profile ADD COLUMN variety_threshold INTEGER NOT NULL DEFAULT 75;
ALTER TABLE user_profile ADD COLUMN variety_look_back INTEGER NOT NULL DEFAULT 5;
