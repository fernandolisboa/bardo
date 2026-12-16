-- The motion guide renderers (#624, ADR-0062): each on or off and the
-- default, in Settings › Motion guides. Both on, Rust by default, until
-- the user changes them.
ALTER TABLE user_profile ADD COLUMN guide_rust_on INTEGER NOT NULL DEFAULT 1;
ALTER TABLE user_profile ADD COLUMN guide_cpp_on INTEGER NOT NULL DEFAULT 1;
ALTER TABLE user_profile ADD COLUMN guide_default TEXT NOT NULL DEFAULT 'rust';
