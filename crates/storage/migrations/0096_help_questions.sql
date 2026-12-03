-- Ask Bardo (issue #421, docs/spec/ask-bardo.md "What is kept"): each
-- question asked, with its checked answer, per profile. A conversation is
-- the questions that share its id; the profile keeps its 50 most recently
-- asked conversations. Backups carry these rows with the database; the
-- settings file and project packages never do.
CREATE TABLE help_question (
    id              TEXT PRIMARY KEY NOT NULL,
    profile_id      TEXT NOT NULL REFERENCES user_profile (id) ON DELETE CASCADE,
    conversation_id TEXT NOT NULL,
    -- What was sent: as typed, with saved keys masked.
    question        TEXT NOT NULL,
    -- The place it was asked from, by its code; NULL when none.
    asked_from      TEXT,
    language        TEXT NOT NULL,
    -- The checked answer, as JSON in the form the app writes.
    answer          TEXT NOT NULL,
    -- The model that answered and Bardo's version then.
    model           TEXT NOT NULL,
    version         TEXT NOT NULL,
    -- The ids of its calls' records in Costs, separated by commas.
    costs           TEXT NOT NULL DEFAULT '',
    -- What its calls were billed, in millionths of a US dollar; NULL when
    -- a call had no rate.
    billed_micros   INTEGER CHECK (billed_micros >= 0),
    -- The help job that answered it. No foreign key: finished jobs are
    -- cleared.
    job_id          TEXT,
    -- Unix time in milliseconds.
    asked_at        INTEGER NOT NULL
) STRICT;

CREATE INDEX help_question_conversation ON help_question (conversation_id, asked_at);
CREATE INDEX help_question_profile ON help_question (profile_id, asked_at);
CREATE UNIQUE INDEX help_question_job ON help_question (job_id) WHERE job_id IS NOT NULL;

-- Which model answers Ask Bardo: the quick one until the user picks the
-- main one. A profile setting, carried by the settings file.
ALTER TABLE user_profile
    ADD COLUMN help_model TEXT NOT NULL DEFAULT 'quick';
