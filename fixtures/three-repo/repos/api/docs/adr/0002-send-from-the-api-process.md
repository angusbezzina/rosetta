# 2. Send emails from the API process

Date: 2025-09-20

## Status

Superseded by [3. Fan out sends over SQS](0003-fan-out-sends-over-sqs.md)

## Context

Early issues went to a few hundred subscribers.

## Decision

The `api` sends each email synchronously in a background thread after
`POST /v1/issues/{id}/send`.

## Consequences

Large lists time out and a deploy drops in-flight sends.
