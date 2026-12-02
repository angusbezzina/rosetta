# Larder architecture (2021, superseded)

> Written before the move to Kubernetes. Kept for history.

The monolith `larder-web` handles browsing and checkout. Orders are put on a
RabbitMQ exchange `orders` and picked up by the `mailer` service, which sends
confirmation emails through an SMTP relay. Recommendations are computed nightly
by the `recommendations` service.
