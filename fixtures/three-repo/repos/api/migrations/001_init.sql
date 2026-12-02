CREATE TABLE subscribers (
    id         TEXT PRIMARY KEY,
    email      TEXT NOT NULL UNIQUE,
    active     BOOLEAN NOT NULL DEFAULT true,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE issues (
    id         TEXT PRIMARY KEY,
    subject    TEXT NOT NULL,
    body       TEXT NOT NULL,
    status     TEXT NOT NULL DEFAULT 'draft',
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- Written by the jobs worker as each email is handed to the email vendor.
CREATE TABLE deliveries (
    issue_id      TEXT REFERENCES issues(id),
    subscriber_id TEXT REFERENCES subscribers(id),
    status        TEXT NOT NULL,
    vendor_ref    TEXT,
    sent_at       TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (issue_id, subscriber_id)
);
