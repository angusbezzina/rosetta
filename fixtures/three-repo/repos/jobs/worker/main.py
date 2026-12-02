import json
import logging
import os

import boto3

from worker import db, email

log = logging.getLogger("inkwell.jobs")
sqs = boto3.client("sqs", region_name=os.environ.get("AWS_REGION", "us-east-1"))
QUEUE_URL = os.environ["SEND_QUEUE_URL"]


def handle(message: dict) -> None:
    payload = json.loads(message["Body"])
    issue = db.get_issue(payload["issue_id"])
    for sub_id, address in db.get_subscribers(payload["subscriber_ids"]):
        ref = email.send(address, issue["subject"], issue["body"])
        db.record_delivery(issue["id"], sub_id, "sent", ref)


def run() -> None:
    while True:
        resp = sqs.receive_message(QueueUrl=QUEUE_URL, MaxNumberOfMessages=10, WaitTimeSeconds=20)
        for message in resp.get("Messages", []):
            try:
                handle(message)
            except Exception:
                log.exception("send failed; leaving message for retry")
                continue
            sqs.delete_message(QueueUrl=QUEUE_URL, ReceiptHandle=message["ReceiptHandle"])


if __name__ == "__main__":
    logging.basicConfig(level=logging.INFO)
    run()
