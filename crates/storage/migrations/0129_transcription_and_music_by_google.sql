-- Transcription and music by Google (#574, ADR-0061). Who writes down a
-- recording's words: ElevenLabs, as before, until the user picks Google.
ALTER TABLE user_profile ADD COLUMN transcription_provider TEXT NOT NULL DEFAULT 'elevenlabs';
-- What the music provider wrote beside a track (Lyria's structure or
-- lyrics; NULL for ElevenLabs), and when the user first played it: a track
-- that may have vocals cannot be chosen before it was heard.
ALTER TABLE music_track ADD COLUMN structure TEXT;
ALTER TABLE music_track ADD COLUMN heard_at INTEGER;
