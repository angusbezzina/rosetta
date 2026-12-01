# inkwell-jobs

Background sender for Inkwell. Long-polls the `inkwell-send` SQS queue (created
by the api repo's Terraform), looks up each subscriber in the Inkwell Postgres
database (schema owned by the api repo), sends the email through Postmark and
records the delivery. Deployed to Fly.io as `inkwell-jobs` (no HTTP service).

`legacy/` is the pre-Postmark SMTP sender, kept for reference only.
