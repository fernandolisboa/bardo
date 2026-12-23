-- Who does the AI checks, apart from who writes (#787, ADR-0061 point 13):
-- 'writer' for the same model as the writer's, or a provider and its main
-- model ('openai:gpt-6.3-astra'). NULL follows the level above: the video
-- its channel (or what a loose video holds), the channel Settings, and
-- Settings the writer. NULL everywhere until the user picks, so every check
-- runs as before. The domain checks what the text says.
ALTER TABLE user_profile ADD COLUMN checker TEXT;
ALTER TABLE channel ADD COLUMN checker TEXT;
ALTER TABLE video_settings ADD COLUMN checker TEXT;
ALTER TABLE video_project ADD COLUMN own_checker TEXT;
