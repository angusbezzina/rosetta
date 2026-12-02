"""Inbound webhooks from vendors."""
import os

from fastapi import APIRouter, Form, HTTPException, Request
from twilio.request_validator import RequestValidator

from .deps import pool

router = APIRouter()
validator = RequestValidator(os.environ["TWILIO_AUTH_TOKEN"])


@router.post("/webhooks/twilio/status")
async def twilio_status(request: Request, MessageSid: str = Form(...), MessageStatus: str = Form(...)):
    form = dict(await request.form())
    signature = request.headers.get("X-Twilio-Signature", "")
    if not validator.validate(str(request.url), form, signature):
        raise HTTPException(403)
    with pool.connection() as conn:
        conn.execute(
            "update notifications set delivery_status = %s where provider_message_id = %s",
            (MessageStatus, MessageSid),
        )
    return {"ok": True}
