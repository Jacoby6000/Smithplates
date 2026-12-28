-- example#Account
CREATE TABLE accounts (
    pk UUID NOT NULL DEFAULT gen_random_uuid(),
    parent UUID /* FK -> accounts (pk) */,
    token UUID NOT NULL,
    contacts JSONB NOT NULL,
    external_id TEXT,

    PRIMARY KEY (pk)
);

-- example#Account
CREATE UNIQUE INDEX uidx_accounts_token ON accounts (token);

-- example#Account
ALTER TABLE accounts
    ADD CONSTRAINT fk_accounts_parent
    FOREIGN KEY (parent) REFERENCES accounts (pk);