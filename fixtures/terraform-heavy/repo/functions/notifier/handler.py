"""SQS consumer: texts the recipient when a shipment changes status."""
import json
import os

import boto3
import psycopg
from datadog_lambda.wrapper import datadog_lambda_wrapper
from twilio.rest import Client

ssm = boto3.client("ssm")


def _param(name: str) -> str:
    return ssm.get_parameter(Name=name, WithDecryption=True)["Parameter"]["Value"]


TWILIO = Client(os.environ["TWILIO_ACCOUNT_SID"], _param(os.environ["TWILIO_AUTH_TOKEN_PARAM"]))
FROM_NUMBER = os.environ["TWILIO_FROM_NUMBER"]
STATUS_CALLBACK_URL = os.environ["STATUS_CALLBACK_URL"]
DATABASE_URL = _param(os.environ["DATABASE_URL_PARAM"])


@datadog_lambda_wrapper
def handler(event, context):
    failures = []
    with psycopg.connect(DATABASE_URL) as conn:
        for record in event["Records"]:
            try:
                msg = json.loads(record["body"])
                row = conn.execute(
                    "select recipient_phone from shipments where tracking_id = %s",
                    (msg["tracking_id"],),
                ).fetchone()
                if not row or not row[0]:
                    continue
                sms = TWILIO.messages.create(
                    to=row[0],
                    from_=FROM_NUMBER,
                    body=f"Parcel {msg['tracking_id']} is now {msg['status']}.",
                    status_callback=STATUS_CALLBACK_URL,
                )
                conn.execute(
                    "insert into notifications (tracking_id, provider_message_id, delivery_status) values (%s, %s, %s)",
                    (msg["tracking_id"], sms.sid, sms.status),
                )
            except Exception:
                failures.append({"itemIdentifier": record["messageId"]})
    return {"batchItemFailures": failures}
