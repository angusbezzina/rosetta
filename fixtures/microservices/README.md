# Fixture: microservices

**Larder**, a synthetic online grocery store run as microservices on Kubernetes.
Six services in three languages (Go, Python, TypeScript) talk gRPC (contracts
in `repo/proto/`); the frontend serves shoppers over HTTP behind an nginx
Ingress. Redis holds sessions and carts, one Postgres holds products, orders
and shipments, and NATS JetStream carries `orders.placed` from `checkout` to
the `fulfillment` worker. `payment` calls Stripe and receives Stripe webhooks.
Deployment is `skaffold run` (kustomize) from GitHub Actions, modelled in the
`delivery` layer.

Service addresses come from the `service-addresses` ConfigMap and env vars, so
an extractor has to join code (`process.env.CART_ADDR`, `os.Getenv`) with
manifests to draw the gRPC edges.

## Traps

- `src/loadgenerator`, `k8s/loadgenerator.yaml`: a Locust load tester that
  calls the frontend. Test tooling, only applied by the skaffold `loadtest`
  profile. Not a product part.
- `src/recommendations`, `k8s/recommendations.yaml`, `proto/recommendations.proto`:
  a deprecated service with `replicas: 0`, missing from `kustomization.yaml`.
  The frontend still has a client for it, behind a flag that is never set.
- `docs/architecture-2021.md`: stale prose that describes RabbitMQ, a mailer
  and an SMTP relay that no longer exist.

Ground truth: `truth.toml` (12 nodes, 28 edges, 6 traps).
