from fastapi import APIRouter

from app.db import pool

router = APIRouter()


@router.get("/subscribers/count")
def subscriber_count() -> dict:
    with pool.connection() as conn:
        (count,) = conn.execute("SELECT count(*) FROM subscribers WHERE active").fetchone()
    return {"count": count}
