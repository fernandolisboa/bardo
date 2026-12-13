-- The Appearance choices (#404, ADR-0053): the accent, the density, the
-- sidebar and the start screen join the profile, each at the default that
-- changes nothing for who never opens them. The theme preference keeps
-- both of its themes and gains a mode: a stored `fixed:<theme>` still
-- reads, as that theme's mode with the other slot at its default, and is
-- rewritten in the new form the next time the profile is saved.
ALTER TABLE user_profile
    ADD COLUMN ui_accent TEXT NOT NULL DEFAULT 'auto';

ALTER TABLE user_profile
    ADD COLUMN ui_density TEXT NOT NULL DEFAULT 'comfortable';

ALTER TABLE user_profile
    ADD COLUMN ui_sidebar TEXT NOT NULL DEFAULT 'auto';

ALTER TABLE user_profile
    ADD COLUMN start_screen TEXT NOT NULL DEFAULT 'overview';
