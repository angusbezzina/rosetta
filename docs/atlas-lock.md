# The atlas lock: the committed shape of the map (E4.1)

<!-- Generated from crates/check/src/shape.rs; edit the module docs there. -->

`.rosetta/atlas.lock` lists every part, edge and environment of the
built atlas, one per line, with nothing that changes when code merely
moves (no evidence, no line numbers, no fingerprints). It is what "the
map" means for change control:

- `rosetta atlas build` writes it; nobody edits it by hand.
- It is reviewed like code. A PR that changes the map changes this file,
  and `.rosetta/` is owned through CODEOWNERS (D2).
- `rosetta check` regenerates it and compares (see `rules`).

The same inputs always give the same bytes: parts, edges and
variants (environments and release channels) are sorted by ID, and the `digest` line is the SHA-256 of
everything below it, so CI can compare hashes.

```toml
schema = 1
digest = "sha256:5f1c…"

[parts]
"svc:api" = { kind = "service", name = "API", domain = "billing" }

[edges]
"svc:api reads store:db" = {}
"svc:api calls ext:stripe" = { confidence = 80 }
"svc:api runs_on env:fly-iad" = {}

[variants]
"env:fly-iad" = { provider = "fly", region = "iad" }
```

An edge with a `confidence` was inferred; one without was declared.
