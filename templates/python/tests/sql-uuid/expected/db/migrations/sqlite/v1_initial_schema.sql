-- example#Account
CREATE TABLE accounts (
    pk TEXT NOT NULL DEFAULT (lower(hex(randomblob(4))) || '-' || lower(hex(randomblob(2))) || '-4' || substr(lower(hex(randomblob(2))),2) || '-' || substr('89ab',abs(random()) % 4 + 1, 1) || substr(lower(hex(randomblob(2))),2) || '-' || lower(hex(randomblob(6)))),
    parent TEXT /* FK -> accounts (pk) */,
    token TEXT NOT NULL,
    contacts TEXT NOT NULL,
    external_id TEXT,

    PRIMARY KEY (pk),
    FOREIGN KEY (parent) REFERENCES accounts (pk)
);

-- example#Account
CREATE UNIQUE INDEX uidx_accounts_token ON accounts (token);