-- The AI review of the scenes' pictures (#791, docs/spec/ai-reviews.md):
-- which model of the provider that does the AI checks reads them, the main
-- one unless the user picks the quick one. The reviews themselves are kept
-- where every review is (0160).
ALTER TABLE user_profile
    ADD COLUMN picture_review_model TEXT NOT NULL DEFAULT 'main';
