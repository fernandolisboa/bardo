-- Composed scenes proposed by the scene planner (#474,
-- docs/spec/composed-scenes.md § *Proposed by the planner*): whether a
-- scene's composition is the planner's own, left as it proposed it.
-- Planning the scenes again says how many of the others, made or edited by
-- hand, it replaces. Every composition from before was made by hand.
ALTER TABLE scene ADD COLUMN composition_proposed INTEGER NOT NULL DEFAULT 0
    CHECK (composition_proposed IN (0, 1));
