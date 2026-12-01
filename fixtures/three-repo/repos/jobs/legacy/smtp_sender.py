"""Pre-2024 sender that talked SMTP to a self-hosted relay.

Not imported anywhere and not in the Docker image. Kept for reference.
"""
import smtplib
from email.message import EmailMessage

SMTP_HOST = "smtp.internal.inkwell.example"


def send(to: str, subject: str, body: str) -> None:
    msg = EmailMessage()
    msg["From"] = "newsletter@inkwell.example"
    msg["To"] = to
    msg["Subject"] = subject
    msg.set_content(body)
    with smtplib.SMTP(SMTP_HOST, 587) as s:
        s.starttls()
        s.send_message(msg)
