---
status: accepted
date: 2026-02-03
deciders: inkwell-team
---

# Fan out sends over SQS

## Context and Problem Statement

Sending from the API process (ADR-0002) does not survive deploys or large
lists. How should a send be handed to a separate worker?

## Considered Options

* SQS queue with a dead-letter queue
* Postgres `LISTEN/NOTIFY`
* Redis list

## Decision Outcome

Chosen option: "SQS queue with a dead-letter queue", because Fly machines can
restart at any time and SQS keeps undelivered work. The `api` publishes one
message per 100 subscribers to `send-queue` (`inkwell-send`, declared in
`infra/main.tf`); the `send-worker` in the jobs repo consumes it.

### Consequences

* Good, because sends survive restarts and retry on failure.
* Bad, because we now run one more piece of AWS alongside Fly.io.
