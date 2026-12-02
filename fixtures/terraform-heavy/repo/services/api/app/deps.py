"""Clients for the API's backing services. Endpoints and names come from the
ECS task definition (infra/modules/ecs-service)."""
import os

import boto3
import redis
from psycopg_pool import ConnectionPool

pool = ConnectionPool(os.environ["DATABASE_URL"], min_size=1, max_size=10)
cache = redis.Redis.from_url(os.environ["REDIS_URL"], decode_responses=True)

s3 = boto3.client("s3")
sqs = boto3.client("sqs")

LABELS_BUCKET = os.environ["LABELS_BUCKET"]
EVENTS_QUEUE_URL = os.environ["EVENTS_QUEUE_URL"]
