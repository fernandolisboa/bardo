-- A product cut out of its photo on the computer (#300, ADR-0070).
--
-- The cutout a photo keeps, a PNG, once the user saw it and chose it.
-- NULL for a photo without one, which stands as a card.
ALTER TABLE product_image ADD COLUMN cutout BLOB;

-- A cutout waiting for the user to look at it, one per photo.
CREATE TABLE product_cutout (
    image_id        TEXT PRIMARY KEY NOT NULL REFERENCES product_image (id) ON DELETE CASCADE,
    picture         BLOB NOT NULL,
    -- Why the card is chosen beforehand, by code, one per line; empty when
    -- the mask shows no reason.
    doubts          TEXT NOT NULL,
    -- The job that cut it.
    job_id          TEXT,
    -- Unix time in milliseconds.
    made_at         INTEGER NOT NULL
) STRICT;
