-- A scene's motion guide (#625): the guide the text model wrote, what drew
-- it, its two files and whether the user approved it, as JSON; empty for a
-- scene without one.
ALTER TABLE scene ADD COLUMN motion_guide TEXT NOT NULL DEFAULT '';
