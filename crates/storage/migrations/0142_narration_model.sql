-- The model ElevenLabs' voices read narration with (#732): Multilingual v2,
-- as before, until the user picks Eleven v4.
ALTER TABLE user_profile ADD COLUMN narration_model TEXT NOT NULL DEFAULT 'eleven_multilingual_v2';
