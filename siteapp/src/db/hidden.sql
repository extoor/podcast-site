-- The sections a user does not want in the lists (`SectionDef::id`): a wish, no right — their
-- addresses and files work as before. One that is no section any more is no harm.
ALTER TABLE users ADD COLUMN hidden text[] NOT NULL DEFAULT '{}';
