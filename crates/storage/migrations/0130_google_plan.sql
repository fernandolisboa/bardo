-- The Google AI plan (#577, ADR-0061): the Antigravity command line file
-- the user chose, which wins over the installations Bardo finds (NULL
-- until they choose one), and when they ticked that they read what
-- Google's terms say and want Bardo to use the plan (Unix milliseconds;
-- NULL until they tick it, and again once they untick it).
ALTER TABLE user_profile
    ADD COLUMN antigravity_path TEXT;
ALTER TABLE user_profile
    ADD COLUMN google_plan_terms_at INTEGER;
