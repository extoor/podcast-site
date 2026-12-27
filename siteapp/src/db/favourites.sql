-- What a user marked as a favourite: files and folders by their lasting ids. One that left the
-- libraries stays marked (the hourly sweep forgets no file or folder that is somebody's
-- favourite) and is there again when it comes back.
CREATE TABLE favourite_tracks (
    user_id         bigint NOT NULL REFERENCES users ON DELETE CASCADE,
    item            uuid NOT NULL REFERENCES tracks,
    added           bigint NOT NULL,
    PRIMARY KEY (user_id, item)
);
CREATE INDEX favourite_tracks_item ON favourite_tracks (item);

CREATE TABLE favourite_folders (
    user_id         bigint NOT NULL REFERENCES users ON DELETE CASCADE,
    item            uuid NOT NULL REFERENCES folders,
    added           bigint NOT NULL,
    PRIMARY KEY (user_id, item)
);
CREATE INDEX favourite_folders_item ON favourite_folders (item);
