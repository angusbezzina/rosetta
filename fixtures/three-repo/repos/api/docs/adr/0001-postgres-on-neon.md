# 1. Keep subscribers and issues in Postgres on Neon

Date: 2025-09-14

## Status

Accepted

## Context

The `api` needs a relational store for subscribers, issues and delivery
records. We do not want to run a database ourselves.

## Decision

Use a single `postgres` database hosted on Neon. The api repo owns the schema
(`migrations/`); the jobs repo reads and writes the same tables.

## Consequences

Both deployables share one schema, so migrations must stay backwards
compatible for one release.
