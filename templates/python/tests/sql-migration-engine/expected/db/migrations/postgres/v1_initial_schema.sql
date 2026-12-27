-- records#Item
CREATE TABLE items (
    id UUID NOT NULL DEFAULT gen_random_uuid(),
    label TEXT,

    PRIMARY KEY (id)
);