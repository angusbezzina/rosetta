import json
import os

import boto3

_sqs = boto3.client(
    "sqs",
    region_name=os.environ.get("AWS_REGION", "us-east-1"),
    endpoint_url=os.environ.get("SQS_ENDPOINT_URL"),  # LocalStack in development
)
SEND_QUEUE_URL = os.environ["SEND_QUEUE_URL"]


def enqueue_send(issue_id: str, subscriber_ids: list[str]) -> None:
    """One message per batch of up to 100 subscribers."""
    for i in range(0, len(subscriber_ids), 100):
        _sqs.send_message(
            QueueUrl=SEND_QUEUE_URL,
            MessageBody=json.dumps({"issue_id": issue_id, "subscriber_ids": subscriber_ids[i : i + 100]}),
        )
