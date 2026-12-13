-- The Claude plan (#547, ADR-0060): the Claude Code file the user chose,
-- which wins over the installations Bardo finds. NULL until they choose
-- one, and again once they ask to use the one found automatically.
ALTER TABLE user_profile
    ADD COLUMN claude_code_path TEXT;
