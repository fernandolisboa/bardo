-- Interface styles take the layouts' place (#395, ADR-0053). The column
-- that held the layout holds the style, and both retired layouts move to
-- Bancada. How a video's scenes are shown becomes a setting of its own:
-- the style's way, the table or the gallery. A profile that was on the
-- Studio layout, which listed scenes as a table, starts on the table.
ALTER TABLE user_profile RENAME COLUMN ui_layout TO ui_style;

ALTER TABLE user_profile
    ADD COLUMN scenes_view TEXT NOT NULL DEFAULT 'style';

UPDATE user_profile SET scenes_view = 'table' WHERE ui_style = 'studio';

UPDATE user_profile SET ui_style = 'bancada';
