-- The catalog's folders and files under lasting ids, whatever becomes of their names and
-- places: what a user keeps (favourites, playlists) points here. The scan says what is in
-- the libraries; what is gone from them stays, `gone` since when, and is itself again when
-- it comes back. An id says its own time (UUID version 7): the older one comes first.
CREATE TABLE folders (
    id              uuid PRIMARY KEY DEFAULT uuidv7(),
    -- the library and the directory in it: `media/KissFM`
    dir             text NOT NULL UNIQUE,
    title           text NOT NULL,
    gone            bigint
);

CREATE TABLE tracks (
    id              uuid PRIMARY KEY DEFAULT uuidv7(),
    -- whose it is (NULL: the site's own libraries)
    owner           bigint REFERENCES users,
    folder          uuid NOT NULL REFERENCES folders,
    -- its path on the site; of one that is gone, the last one (NULL: another file is there
    -- now). Checked at the end: files may change places with each other
    path            text UNIQUE DEFERRABLE INITIALLY DEFERRED,
    -- what its content is told by (podscan's `scan::prints`); empty: not a file here
    print           text NOT NULL DEFAULT '',
    title           text NOT NULL,
    artist          text,
    album           text,
    duration        bigint,
    gone            bigint
);
CREATE INDEX tracks_folder ON tracks (folder);
