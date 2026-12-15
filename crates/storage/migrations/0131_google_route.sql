-- The Google route (#578, ADR-0061): which way Google's text goes first,
-- the Gemini key (the default) or the user's Google AI plan through their
-- Antigravity command line, and the switch each way, both off until the
-- user turns them on.
ALTER TABLE user_profile
    ADD COLUMN google_route TEXT NOT NULL DEFAULT 'gemini-key';
ALTER TABLE user_profile
    ADD COLUMN google_switch_to_plan INTEGER NOT NULL DEFAULT 0;
ALTER TABLE user_profile
    ADD COLUMN google_switch_to_key INTEGER NOT NULL DEFAULT 0;
