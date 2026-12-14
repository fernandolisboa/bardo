-- The OpenAI route (#572, ADR-0061 §5): which way OpenAI's text goes
-- first, the API key (the default) or the user's ChatGPT plan, and the
-- switch each way, both off until the user turns them on. Read only while
-- the ChatGPT plan's route is built switched on.
ALTER TABLE user_profile
    ADD COLUMN openai_route TEXT NOT NULL DEFAULT 'api-key';
ALTER TABLE user_profile
    ADD COLUMN openai_switch_to_plan INTEGER NOT NULL DEFAULT 0;
ALTER TABLE user_profile
    ADD COLUMN openai_switch_to_key INTEGER NOT NULL DEFAULT 0;
