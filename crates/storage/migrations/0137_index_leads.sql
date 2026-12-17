-- The indexes of primary sources a dossier's research looks up for leads
-- before each pass (#672, ADR-0063), in Settings › Dossier. Both on; a
-- switch only counts while a Firecrawl key is saved.
ALTER TABLE user_profile ADD COLUMN index_papers_on INTEGER NOT NULL DEFAULT 1;
ALTER TABLE user_profile ADD COLUMN index_government_on INTEGER NOT NULL DEFAULT 1;
