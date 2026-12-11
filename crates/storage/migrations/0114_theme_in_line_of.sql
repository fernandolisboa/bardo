-- The learned style a theme was suggested in the line of (#391,
-- docs/spec/learned-styles.md, Themes section): the style's name as it
-- was when the ideas were proposed, shown on the idea's card. NULL for a
-- plain suggestion and an idea the user wrote. Set once, when the theme
-- is saved first; a later save never changes it.

ALTER TABLE theme ADD COLUMN in_line_of TEXT;
