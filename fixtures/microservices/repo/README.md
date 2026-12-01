# Larder

Larder is a small online grocery store built as a set of microservices on Kubernetes.

| Service | Language | Talks |
|---|---|---|
| frontend | TypeScript (Express) | HTTP to shoppers; gRPC to catalog, cart, checkout |
| catalog | Go | gRPC; reads products from Postgres |
| cart | Python | gRPC; carts in Redis |
| checkout | Go | gRPC; places orders, publishes `orders.placed` to NATS |
| payment | TypeScript | gRPC; charges cards with Stripe, receives Stripe webhooks |
| fulfillment | Python | NATS consumer; creates shipments in Postgres |

Local development: `skaffold dev`. Load testing: `skaffold run -p loadtest`.
