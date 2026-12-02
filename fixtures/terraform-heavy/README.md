# terraform-heavy

**Parcelbeam** is a shipment-tracking API on AWS whose architecture is
declared mostly in Terraform. A FastAPI service runs on ECS Fargate behind an
ALB and CloudFront, writes to RDS Postgres, caches in ElastiCache Redis,
stores label PDFs in S3 and publishes status changes to SQS. A Lambda
consumes the queue and texts recipients through Twilio, which calls back with
delivery status. Datadog receives traces from both runtimes and its monitors
are managed by Terraform.

- `repo/` is the input repository.
- `truth.toml` is the expected graph (format: `docs/truth-format.md`).

## What it tests

- Reading parts out of Terraform modules wired together in
  `infra/envs/staging/main.tf`.
- Folding plumbing into the part it serves: IAM roles and policies, security
  groups, ACM certificates, ALB listener and target group, ECR, SSM
  parameters, event source mapping. The VPC module is not a part.
- Corroborating Terraform with code: boto3 SQS and S3 calls, psycopg, redis,
  Twilio SDK and webhook route, ddtrace and datadog_lambda.
- Webhook direction: Twilio calls the API.
- Delivery layer: GitHub Actions, Terraform and its S3 state backend.

## Traps

- `infra/envs/prod`: declared, never applied (CI job disabled, no state bucket).
- `infra/modules/search`: used only with `count = 0`.
- Commented-out `analytics_firehose` module in the staging env.
- `legacy/worker-ec2`: retired EC2 poller, referenced nowhere.
- `docker-compose.yml`: local stand-ins, not extra parts.
