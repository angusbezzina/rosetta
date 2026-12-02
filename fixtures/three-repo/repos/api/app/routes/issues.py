import uuid

from fastapi import APIRouter, HTTPException
from pydantic import BaseModel

from app.db import pool
from app.queue import enqueue_send

router = APIRouter()


class NewIssue(BaseModel):
    subject: str
    body: str


@router.get("/issues")
def list_issues() -> list[dict]:
    with pool.connection() as conn:
        rows = conn.execute(
            "SELECT id, subject, body, status FROM issues ORDER BY created_at DESC"
        ).fetchall()
    return [dict(zip(("id", "subject", "body", "status"), r)) for r in rows]


@router.post("/issues")
def create_issue(issue: NewIssue) -> dict:
    issue_id = f"iss_{uuid.uuid4().hex[:12]}"
    with pool.connection() as conn:
        conn.execute(
            "INSERT INTO issues (id, subject, body) VALUES (%s, %s, %s)",
            (issue_id, issue.subject, issue.body),
        )
    return {"id": issue_id, "subject": issue.subject, "body": issue.body, "status": "draft"}


@router.post("/issues/{issue_id}/send")
def send_issue(issue_id: str) -> dict:
    with pool.connection() as conn:
        found = conn.execute("SELECT 1 FROM issues WHERE id = %s", (issue_id,)).fetchone()
        if not found:
            raise HTTPException(404)
        subs = [r[0] for r in conn.execute("SELECT id FROM subscribers WHERE active").fetchall()]
        conn.execute("UPDATE issues SET status = 'scheduled' WHERE id = %s", (issue_id,))
    enqueue_send(issue_id, subs)
    return {"queued": len(subs)}
