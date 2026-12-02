# Pre-Lambda notifier: a long-running poller on a single EC2 box.
# Replaced by functions/notifier in 2025. Kept for reference only.
import json
import os
import time

import boto3

sqs = boto3.client("sqs")
sns = boto3.client("sns")
QUEUE_URL = os.environ["QUEUE_URL"]

while True:
    resp = sqs.receive_message(QueueUrl=QUEUE_URL, WaitTimeSeconds=20, MaxNumberOfMessages=10)
    for m in resp.get("Messages", []):
        body = json.loads(m["Body"])
        sns.publish(PhoneNumber=body["phone"], Message=f"Parcel {body['tracking_id']}: {body['status']}")
        sqs.delete_message(QueueUrl=QUEUE_URL, ReceiptHandle=m["ReceiptHandle"])
    time.sleep(1)
