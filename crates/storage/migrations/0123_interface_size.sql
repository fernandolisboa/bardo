-- The interface size (#408, ADR-0053): how large type and spacing are
-- drawn, together, as a percentage (90, 100, 110 or 125). It joins the
-- profile at 100, which changes nothing for who never opens it.
ALTER TABLE user_profile
    ADD COLUMN ui_size TEXT NOT NULL DEFAULT '100';
