-- Whether the user put the steps of the first use away for good with *Skip*
-- (#902). A profile that already has a video never sees them, so every
-- profile starts at 0.
ALTER TABLE user_profile
    ADD COLUMN first_steps_skipped INTEGER NOT NULL DEFAULT 0;
