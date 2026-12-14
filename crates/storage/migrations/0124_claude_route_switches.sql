-- The Claude route's switches (#549, ADR-0060 §4): whether the other
-- route takes over a request the first one refused. One for each
-- direction, both off until the user turns them on.
ALTER TABLE user_profile
    ADD COLUMN claude_switch_to_plan INTEGER NOT NULL DEFAULT 0;
ALTER TABLE user_profile
    ADD COLUMN claude_switch_to_key INTEGER NOT NULL DEFAULT 0;
