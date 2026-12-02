# API contracts: protobuf/gRPC, OpenAPI, GraphQL and AsyncAPI (E2.9)

<!-- Generated from crates/extract/src/extractors/contracts.rs; edit the module docs there. -->

Contracts are not parts. They describe a part's doors, so they become
`entry_point` records, and for gRPC they also tell us who calls whom:
- **Protobuf** (`*.proto`): every `rpc` of every `service` is an entry
  point named by its full gRPC method, `larder.catalog.v1.CatalogService/ListProducts`.
  The part that *implements* service `S` is the one whose code registers
  a server (Go `RegisterSServer(`, Python `add_SServicer_to_server(`,
  Node `server.addService(… S …)`); a part that *uses* it builds a client
  (Go `NewSClient(`, Python `SStub(`, Node `new SClient(`, or
  `new (….S)(` for `@grpc/proto-loader` packages). Each client part gets
  an inferred `calls` edge to each server part, with evidence at the
  client line. A service nobody serves gets an `inactive` warning and no
  edges. Generated stubs and test files are not scanned.
- **OpenAPI / Swagger** (YAML or JSON with a top-level `openapi:` or
  `swagger:`): every operation is an entry point, `GET /users/{id}`.
- **GraphQL** (`*.graphql`, `*.gql`, `*.graphqls`): every field of the
  query, mutation and subscription root types is an entry point,
  `Query.products`.
- **AsyncAPI** (top-level `asyncapi:`): every channel is an entry point.

A code file or spec belongs to the nearest directory holding a Dockerfile
or manifest, with IDs minted exactly as the Dockerfile extractor does
(see `crate::parts`).

Source: [`crates/extract/src/extractors/contracts.rs`](../../crates/extract/src/extractors/contracts.rs)
