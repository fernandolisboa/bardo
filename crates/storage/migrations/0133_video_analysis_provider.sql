-- Who analyses a reference video's file (#588): Google, as before, until
-- the user picks OpenAI in Settings › API keys › Who does the AI work.
-- YouTube links are analysed by Google whatever it says.
ALTER TABLE user_profile ADD COLUMN video_analysis_provider TEXT NOT NULL DEFAULT 'google';
