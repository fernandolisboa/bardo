-- The Claude route (#548, ADR-0060): which route Claude text takes first,
-- the API key ('api-key', the default) or the user's own Claude plan
-- ('claude-plan'). An unknown code reads as the API key.
ALTER TABLE user_profile
    ADD COLUMN claude_route TEXT NOT NULL DEFAULT 'api-key';
