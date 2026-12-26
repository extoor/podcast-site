-- What a user listened to: a file once, when last and where it was left, for "recent" and
-- "go on from there". A user may keep none (`history`).
CREATE TABLE listened (
    user_id         bigint NOT NULL REFERENCES users ON DELETE CASCADE,
    item            uuid NOT NULL REFERENCES tracks ON DELETE CASCADE,
    at              bigint NOT NULL,
    -- seconds from its start; 0: heard to its end, or a stream without a place
    pos             bigint NOT NULL DEFAULT 0,
    -- how many times it was put on
    times           bigint NOT NULL DEFAULT 1,
    -- the list it was played from: `<section>/<folders or podcasts>/<slug>`; empty: none
    place           text NOT NULL DEFAULT '',
    PRIMARY KEY (user_id, item)
);
CREATE INDEX listened_user ON listened (user_id, at DESC);
CREATE INDEX listened_item ON listened (item);
ALTER TABLE users ADD COLUMN history boolean NOT NULL DEFAULT true;
