"""Seed a LOCAL database with fake subscribers. Development only."""
import os
import uuid

import psycopg

with psycopg.connect(os.environ.get("DATABASE_URL", "postgres://inkwell:placeholder@localhost:5432/inkwell")) as conn:
    for n in range(50):
        conn.execute(
            "INSERT INTO subscribers (id, email) VALUES (%s, %s) ON CONFLICT DO NOTHING",
            (f"sub_{uuid.uuid4().hex[:12]}", f"reader{n}@example.com"),
        )
