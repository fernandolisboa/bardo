-- Where the scene chat opens (#371): beside the scene (in the
-- inspector), at the bottom (a dock under the scenes) or floating (a box
-- next to the picked scene). A profile setting, like the layout.
ALTER TABLE user_profile
    ADD COLUMN chat_placement TEXT NOT NULL DEFAULT 'beside';
