-- A run ahead through the render (#508, docs/spec/run-ahead.md).

-- The job that rendered a file, which tells whose it is to look at; NULL
-- for one rendered before.
ALTER TABLE render ADD COLUMN job_id TEXT;
-- What the gates of its review warned of as it was rendered, JSON.
ALTER TABLE render ADD COLUMN warnings TEXT NOT NULL DEFAULT '[]';

-- The networks a gate left without a file, JSON.
ALTER TABLE run_ahead ADD COLUMN left_out TEXT NOT NULL DEFAULT '[]';

-- When the user last opened the video's cut in the editor; NULL for never.
-- Milliseconds since 1970. A cut kept so far was changed there, or made
-- where the user was at work on it.
ALTER TABLE video_project ADD COLUMN cut_opened_at INTEGER;
UPDATE video_project SET cut_opened_at = COALESCE(opened_at, created_at)
WHERE id IN (SELECT project_id FROM timeline);
