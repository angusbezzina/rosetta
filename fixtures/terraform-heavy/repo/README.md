# parcelbeam

Shipment-tracking API. Carriers and merchants call the public API; status
changes are queued and a Lambda texts recipients through Twilio.

- `services/api`: FastAPI service, runs on ECS Fargate behind an ALB and CloudFront.
- `functions/notifier`: Lambda that consumes the shipment-events queue.
- `infra/`: Terraform. `infra/envs/staging` is the live environment.
  `infra/envs/prod` is scaffolded for launch but has not been applied yet.
- `docker-compose.yml`: local development stand-ins only.
