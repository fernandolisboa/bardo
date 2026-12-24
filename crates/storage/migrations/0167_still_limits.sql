-- The pacing check's limits (#475): how many seconds one picture may stay
-- unchanged before Edit and the render review list it, for each video
-- format. Bardo's rule of thumb until the user changes it.
ALTER TABLE user_profile ADD COLUMN still_limit_short INTEGER NOT NULL DEFAULT 5;
ALTER TABLE user_profile ADD COLUMN still_limit_long INTEGER NOT NULL DEFAULT 10;
