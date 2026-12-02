import json

from fastapi import FastAPI, HTTPException
from pydantic import BaseModel

from .deps import EVENTS_QUEUE_URL, LABELS_BUCKET, cache, pool, s3, sqs
from .webhooks import router as webhooks_router

app = FastAPI(title="parcelbeam")
app.include_router(webhooks_router)


class StatusUpdate(BaseModel):
    status: str
    location: str | None = None


@app.get("/healthz")
def healthz():
    return {"ok": True}


@app.get("/v1/shipments/{tracking_id}")
def get_shipment(tracking_id: str):
    cached = cache.get(f"shipment:{tracking_id}")
    if cached:
        return json.loads(cached)
    with pool.connection() as conn:
        row = conn.execute(
            "select tracking_id, status, location, updated_at from shipments where tracking_id = %s",
            (tracking_id,),
        ).fetchone()
    if row is None:
        raise HTTPException(404)
    body = {"tracking_id": row[0], "status": row[1], "location": row[2], "updated_at": row[3].isoformat()}
    cache.setex(f"shipment:{tracking_id}", 60, json.dumps(body))
    return body


@app.post("/v1/shipments/{tracking_id}/status")
def update_status(tracking_id: str, update: StatusUpdate):
    with pool.connection() as conn:
        conn.execute(
            "update shipments set status = %s, location = %s, updated_at = now() where tracking_id = %s",
            (update.status, update.location, tracking_id),
        )
    cache.delete(f"shipment:{tracking_id}")
    sqs.send_message(
        QueueUrl=EVENTS_QUEUE_URL,
        MessageBody=json.dumps({"tracking_id": tracking_id, "status": update.status}),
    )
    return {"ok": True}


@app.put("/v1/shipments/{tracking_id}/label")
def upload_label(tracking_id: str, pdf_base64: str):
    import base64

    s3.put_object(
        Bucket=LABELS_BUCKET,
        Key=f"labels/{tracking_id}.pdf",
        Body=base64.b64decode(pdf_base64),
        ContentType="application/pdf",
    )
    return {"key": f"labels/{tracking_id}.pdf"}
