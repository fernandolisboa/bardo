-- Loose audiences (#692, ADR-0064): who a loose ad of a global product
-- speaks to, described by the user. An ad angle is written for a channel
-- or for one of these, so `ad_angle.channel_id` becomes optional and the
-- table is rebuilt; its columns keep their order and meaning, and
-- `audience_id` comes last.

-- Who a loose ad of the product speaks to. It names no channel: the
-- channel a loose ad's settings are copied from is asked when an angle
-- is approved. Codes and limits are checked by the domain.
CREATE TABLE loose_audience (
    id          TEXT PRIMARY KEY NOT NULL,
    profile_id  TEXT NOT NULL REFERENCES user_profile (id) ON DELETE CASCADE,
    product_id  TEXT NOT NULL REFERENCES product (id) ON DELETE CASCADE,
    name        TEXT NOT NULL,
    -- Who they are, as the user described them.
    who         TEXT NOT NULL,
    -- Content language and country codes, as a channel's.
    language    TEXT NOT NULL,
    country     TEXT NOT NULL,
    -- A global narrator; NULL follows the video's settings.
    narrator_id TEXT REFERENCES persona (id) ON DELETE SET NULL,
    -- Unix time in milliseconds.
    created_at  INTEGER NOT NULL
) STRICT;

-- A name once per product, whatever the case.
CREATE UNIQUE INDEX loose_audience_name ON loose_audience (product_id, name COLLATE NOCASE);

CREATE INDEX loose_audience_narrator ON loose_audience (narrator_id)
    WHERE narrator_id IS NOT NULL;

CREATE TABLE ad_angle_new (
    id                 TEXT PRIMARY KEY NOT NULL,
    profile_id         TEXT NOT NULL REFERENCES user_profile (id) ON DELETE CASCADE,
    product_id         TEXT NOT NULL REFERENCES product (id) ON DELETE CASCADE,
    -- NULL for a loose audience's angle.
    channel_id         TEXT REFERENCES channel (id) ON DELETE CASCADE,
    title              TEXT NOT NULL,
    angle              TEXT NOT NULL,
    framework          TEXT NOT NULL,
    segment            TEXT NOT NULL,
    hook               TEXT NOT NULL,
    status             TEXT NOT NULL,
    suggested_at       INTEGER NOT NULL,
    position           INTEGER NOT NULL CHECK (position >= 0),
    suggestion_job     TEXT,
    fit_score          INTEGER CHECK (fit_score BETWEEN 0 AND 100),
    fit_confidence     REAL,
    hook_score         INTEGER CHECK (hook_score BETWEEN 0 AND 100),
    hook_confidence    REAL,
    clarity_score      INTEGER CHECK (clarity_score BETWEEN 0 AND 100),
    clarity_confidence REAL,
    ranked_by          TEXT,
    ranked_at          INTEGER,
    -- The theme a channel's angle became when approved.
    theme_id           TEXT REFERENCES theme (id) ON DELETE SET NULL,
    -- The loose audience it is written for; NULL for a channel's angle.
    audience_id        TEXT REFERENCES loose_audience (id) ON DELETE CASCADE,
    -- One target: a channel or a loose audience.
    CHECK ((channel_id IS NULL) <> (audience_id IS NULL))
) STRICT;

INSERT INTO ad_angle_new
    (id, profile_id, product_id, channel_id, title, angle, framework, segment, hook, status,
     suggested_at, position, suggestion_job, fit_score, fit_confidence, hook_score,
     hook_confidence, clarity_score, clarity_confidence, ranked_by, ranked_at, theme_id,
     audience_id)
SELECT id, profile_id, product_id, channel_id, title, angle, framework, segment, hook, status,
       suggested_at, position, suggestion_job, fit_score, fit_confidence, hook_score,
       hook_confidence, clarity_score, clarity_confidence, ranked_by, ranked_at, theme_id,
       NULL
FROM ad_angle;

DROP TABLE ad_angle;

ALTER TABLE ad_angle_new RENAME TO ad_angle;

CREATE INDEX ad_angle_product_channel ON ad_angle (product_id, channel_id, suggested_at);
CREATE INDEX ad_angle_theme ON ad_angle (theme_id) WHERE theme_id IS NOT NULL;
CREATE INDEX ad_angle_audience ON ad_angle (audience_id, suggested_at)
    WHERE audience_id IS NOT NULL;

-- Finding an angle's video: the one whose brief names it.
CREATE INDEX ad_brief_angle ON ad_brief (angle_id);
