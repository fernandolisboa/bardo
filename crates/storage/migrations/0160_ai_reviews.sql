-- AI reviews of what was made (#789, #790, docs/spec/ai-reviews.md,
-- ADR-0071): what one thing of a video read like to the model that does the
-- AI checks. One table holds the reviews of every kind of thing (a script,
-- a picture, a clip, a scene plan, a dossier, a narration, the post texts):
-- a review to come is new codes, not a new table.
CREATE TABLE content_review (
    video_project_id TEXT NOT NULL
        REFERENCES video_project (id) ON DELETE CASCADE,
    -- What was reviewed: 'script', 'pictures' and so on. The domain checks
    -- the codes, so a new kind needs no migration.
    kind             TEXT NOT NULL,
    -- Which of the video's things of that kind: 'current' or 'pending'
    -- for its scripts.
    thing            TEXT NOT NULL,
    -- What the review read: a text whole, or a file's fingerprint. Once
    -- the thing reads otherwise the review is out of date.
    subject          TEXT NOT NULL,
    -- The findings, in order, as JSON: place, kind, weight, what, why,
    -- mend, and whether the user put it aside.
    findings         TEXT NOT NULL,
    -- Unix time in milliseconds.
    reviewed_at      INTEGER NOT NULL,
    model            TEXT NOT NULL,
    -- The job that reviewed it, so a resumed job does not pay twice.
    job_id           TEXT,
    PRIMARY KEY (video_project_id, kind, thing)
) STRICT, WITHOUT ROWID;

-- A review that starts by itself once the work it reads ends: noted when
-- that work is asked for, gone when the review is queued. One that could
-- not start stays, with why, until another takes its place. No foreign
-- keys: the note comes before its job, and a version being made has no
-- video yet.
CREATE TABLE content_review_due (
    after_job        TEXT NOT NULL,
    kind             TEXT NOT NULL,
    video_project_id TEXT NOT NULL,
    -- 1 when the user saw the estimate, the review in it, and went past a
    -- limit.
    confirmed        INTEGER NOT NULL CHECK (confirmed IN (0, 1)),
    -- Why it did not start; NULL while it waits.
    held             TEXT,
    PRIMARY KEY (after_job, kind)
) STRICT, WITHOUT ROWID;

-- Which reviews run by themselves: their codes, apart by commas, on a
-- channel and on a loose video ('script,clips'); what a video says for
-- itself ('script=off'). Empty is none, and following the channel.
ALTER TABLE channel ADD COLUMN reviews TEXT NOT NULL DEFAULT '';
ALTER TABLE video_settings ADD COLUMN reviews TEXT NOT NULL DEFAULT '';
ALTER TABLE video_project ADD COLUMN own_reviews TEXT NOT NULL DEFAULT '';
