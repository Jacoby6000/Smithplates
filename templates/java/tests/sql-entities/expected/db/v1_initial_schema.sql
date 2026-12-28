-- example.accounts#Status
CREATE TYPE example_accounts_status AS ENUM ('ACTIVE', 'new-account');

-- example.accounts#Account
CREATE TABLE accounts (
    account_id UUID NOT NULL DEFAULT gen_random_uuid(),
    label VARCHAR(80) NOT NULL,
    sponsor UUID /* FK -> accounts (account_id) */,
    status example_accounts_status,
    tier INTEGER CHECK(tier IN (10, 40000)),
    metadata JSONB,
    jakarta TEXT,
    preferences JSONB,
    created TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated DECIMAL(13, 3) NOT NULL DEFAULT ROUND(EXTRACT(EPOCH FROM CURRENT_TIMESTAMP)::numeric, 3),

    PRIMARY KEY (account_id)
);

-- example.accounts#Account
CREATE INDEX account_label_idx ON accounts (label);

-- example.profiles#Membership
CREATE TABLE memberships (
    account UUID NOT NULL /* FK -> accounts (account_id) */,
    organization UUID NOT NULL,

    PRIMARY KEY (account, organization)
);

-- example.profiles#Profile
CREATE TABLE profiles (
    id INTEGER GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    owner_id UUID NOT NULL /* FK -> accounts (account_id) */
);

-- example.profiles#Profile
CREATE UNIQUE INDEX uidx_profiles_owner_id ON profiles (owner_id);

-- example.accounts#Account
ALTER TABLE accounts
    ADD CONSTRAINT fk_accounts_sponsor
    FOREIGN KEY (sponsor) REFERENCES accounts (account_id);

-- example.profiles#Membership
ALTER TABLE memberships
    ADD CONSTRAINT fk_memberships_account
    FOREIGN KEY (account) REFERENCES accounts (account_id);

-- example.profiles#Profile
ALTER TABLE profiles
    ADD CONSTRAINT fk_profiles_owner_id
    FOREIGN KEY (owner_id) REFERENCES accounts (account_id);