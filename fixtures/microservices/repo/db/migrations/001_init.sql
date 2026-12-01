CREATE TABLE products (
    id          TEXT PRIMARY KEY,
    name        TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    price_cents INTEGER NOT NULL,
    category    TEXT NOT NULL
);

CREATE TABLE orders (
    id            UUID PRIMARY KEY,
    user_id       TEXT NOT NULL,
    total_cents   INTEGER NOT NULL,
    payment_ref   TEXT NOT NULL,
    status        TEXT NOT NULL DEFAULT 'placed',
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE order_items (
    order_id   UUID REFERENCES orders(id),
    product_id TEXT REFERENCES products(id),
    quantity   INTEGER NOT NULL
);

CREATE TABLE shipments (
    id         UUID PRIMARY KEY,
    order_id   UUID REFERENCES orders(id),
    status     TEXT NOT NULL DEFAULT 'pending',
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
