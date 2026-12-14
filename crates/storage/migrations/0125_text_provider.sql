-- Who does Bardo's text and research (#570, ADR-0061): the text provider,
-- the main model picked for it (empty for its default) and the research
-- provider. Both providers join the profile as Claude, which changes
-- nothing for who never opens the setting.
ALTER TABLE user_profile
    ADD COLUMN text_provider TEXT NOT NULL DEFAULT 'claude';
ALTER TABLE user_profile
    ADD COLUMN text_model TEXT NOT NULL DEFAULT '';
ALTER TABLE user_profile
    ADD COLUMN research_provider TEXT NOT NULL DEFAULT 'claude';
