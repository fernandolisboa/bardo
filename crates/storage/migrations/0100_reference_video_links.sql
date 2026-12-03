-- YouTube links as reference videos (#386, docs/spec/learned-styles.md,
-- ADR-0052): the analysis model reads a public YouTube video from its
-- address; Bardo keeps the video's id alone and rebuilds the address from
-- it. A link's row has no file: `file_name` is empty, `length_ms` is 0
-- (its length is not known), `source` is NULL and `confirmed_at` is 0,
-- since a link asks for no confirmation.
--
-- `failure_reason` holds the provider's own words for the last failed
-- analysis (a private video), shown as they are once redacted.
ALTER TABLE reference_video ADD COLUMN youtube_id TEXT;
ALTER TABLE reference_video ADD COLUMN failure_reason TEXT;
