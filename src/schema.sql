PRAGMA application_id = 1280262478;
PRAGMA user_version = 1;
CREATE TABLE state (
    id INTEGER PRIMARY KEY CHECK(id=1),
    revision TEXT NOT NULL
) STRICT;
INSERT INTO state VALUES(1, hex(randomblob(16)));

CREATE TABLE copies (
    code TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    author TEXT NOT NULL,
    shelf TEXT NOT NULL
) STRICT;
CREATE TABLE readers (
    card TEXT PRIMARY KEY,
    name TEXT NOT NULL
) STRICT;
CREATE TABLE loans (
    id INTEGER PRIMARY KEY,
    code TEXT REFERENCES copies ON DELETE SET NULL,
    card TEXT REFERENCES readers ON DELETE SET NULL,
    issued TEXT NOT NULL,
    due TEXT NOT NULL CHECK(due >= issued),
    closed TEXT CHECK(closed >= issued),
    CHECK(closed IS NOT NULL OR (code IS NOT NULL AND card IS NOT NULL))
) STRICT;

CREATE UNIQUE INDEX one_loan ON loans(code) WHERE closed IS NULL;
CREATE INDEX by_card ON loans(card);
CREATE INDEX by_copy ON loans(code);
CREATE INDEX latest ON loans(closed DESC, id DESC);
