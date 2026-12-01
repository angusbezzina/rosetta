import os

import httpx

POSTMARK_URL = "https://api.postmarkapp.com/email"
_client = httpx.Client(
    timeout=10,
    headers={
        "Accept": "application/json",
        "X-Postmark-Server-Token": os.environ.get("POSTMARK_SERVER_TOKEN", "placeholder-token"),
    },
)


def send(to: str, subject: str, html_body: str) -> str:
    resp = _client.post(
        POSTMARK_URL,
        json={
            "From": "newsletter@inkwell.example",
            "To": to,
            "Subject": subject,
            "HtmlBody": html_body,
            "MessageStream": os.environ.get("POSTMARK_MESSAGE_STREAM", "broadcast"),
        },
    )
    resp.raise_for_status()
    return resp.json()["MessageID"]
