"""Fulfillment worker: turns placed orders into shipments.

Consumes the `orders.placed` subject on the ORDERS JetStream stream with a
durable consumer, reads the order lines and records a pending shipment.
"""
import asyncio
import json
import os
import uuid

import nats
import psycopg

DATABASE_URL = os.environ["DATABASE_URL"]
NATS_URL = os.environ.get("NATS_URL", "nats://nats:4222")


def create_shipment(order_id: str) -> None:
    with psycopg.connect(DATABASE_URL) as conn, conn.cursor() as cur:
        cur.execute("SELECT status FROM orders WHERE id = %s", (order_id,))
        row = cur.fetchone()
        if row is None or row[0] != "placed":
            return
        cur.execute(
            "INSERT INTO shipments (id, order_id) VALUES (%s, %s)",
            (str(uuid.uuid4()), order_id),
        )
        cur.execute("UPDATE orders SET status = 'fulfilling' WHERE id = %s", (order_id,))


async def main() -> None:
    nc = await nats.connect(NATS_URL)
    js = nc.jetstream()
    sub = await js.pull_subscribe("orders.placed", durable="fulfillment")
    while True:
        try:
            msgs = await sub.fetch(10, timeout=5)
        except nats.errors.TimeoutError:
            continue
        for msg in msgs:
            event = json.loads(msg.data)
            await asyncio.to_thread(create_shipment, event["order_id"])
            await msg.ack()


if __name__ == "__main__":
    asyncio.run(main())
