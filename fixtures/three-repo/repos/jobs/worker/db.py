import os

import psycopg

# Same database the api owns (schema in inkwell-api/migrations).
_conn = psycopg.connect(os.environ["DATABASE_URL"], autocommit=True)


def get_issue(issue_id: str) -> dict:
    row = _conn.execute("SELECT id, subject, body FROM issues WHERE id = %s", (issue_id,)).fetchone()
    return {"id": row[0], "subject": row[1], "body": row[2]}


def get_subscribers(ids: list[str]) -> list[tuple[str, str]]:
    return _conn.execute(
        "SELECT id, email FROM subscribers WHERE id = ANY(%s) AND active", (ids,)
    ).fetchall()


def record_delivery(issue_id: str, subscriber_id: str, status: str, vendor_ref: str) -> None:
    _conn.execute(
        """INSERT INTO deliveries (issue_id, subscriber_id, status, vendor_ref)
           VALUES (%s, %s, %s, %s)
           ON CONFLICT (issue_id, subscriber_id) DO UPDATE SET status = EXCLUDED.status""",
        (issue_id, subscriber_id, status, vendor_ref),
    )
    _conn.execute("UPDATE issues SET status = 'sent' WHERE id = %s", (issue_id,))
