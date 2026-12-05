# Attributes, quantities and limits

Schema v3 (`docs/schema-v3.md` sections 8 to 10).

## Attributes

A part and a connection each carry `attrs`: named facts with a type.

| Type | In JSON | Example |
|---|---|---|
| text | string | `"protocol": "grpc"` |
| number | number | `"port": 8443` |
| yes/no | boolean | `"signed": true` |
| quantity | string | `"timeout": "30 s"` |

Attributes never make a second connection: a connection is still
identified by `(from, kind, to)`. When two sources describe the same
connection, the first value found for an attribute stands. `label` is still
the short text drawn on a connection.

The details panel shows a part's attributes under **Facts** and a
connection's beside it. A redacted bundle keeps a connection's numbers,
booleans and quantities and drops its text.

## Quantities

Text that is a number followed by a unit from this table is a quantity. A
bare number is a count.

| Measures | Units |
|---|---|
| length | `m`, `mm`, `cm`, `km` |
| mass | `kg`, `g` |
| angle | `rad`, `deg` |
| time | `s`, `ms`, `min`, `h` |
| force | `N` |
| torque | `N·m` (also written `N*m` or `Nm`) |
| speed | `m/s` |
| angular speed | `rad/s`, `deg/s` |
| frequency | `Hz`, `kHz` |
| data | `B`, `KB`, `MB`, `GB` (powers of 1000), `KiB`, `MiB`, `GiB` (powers of 1024) |

Rosetta converts within a row (`0.5 m` is more than `300 mm`) and refuses
to compare across rows. The table is fixed in `crates/ir/src/value.rs` and
grows one unit at a time; there is no compound-unit algebra.

## Limits

A limit bounds a measured attribute. It is written in `atlas.toml` beside
boundaries and reported by `rosetta check` as the `limit` rule (an error by
default; change it with `[check] severity`).

```toml
[[limit]]
id = "api-memory"                 # a slug, unique in the file
text = "The node pool has 2 GB per pod."
select = { kind = "service", domain = "billing" }
attr = "memory"
max = "2 GB"                      # and/or `min`
```

`select` chooses what the limit applies to. Every condition given must
hold; with none, it applies to every part.

| Key | Selects |
|---|---|
| `kind` | parts of this kind |
| `domain` | parts in this domain |
| `ids` | these parts only |
| `connection` | connections of this kind, instead of parts |
| `with` | only those whose attributes have exactly these values: `with = { type = "prismatic" }` |

A selected part or connection without the attribute is skipped. One whose
value is not a quantity, or measures something else than the bound, is a
finding. A bound that is not a number or a known quantity, a `min` above
its `max`, and a duplicate id are errors in the file itself.

```text
api/Dockerfile:1: error[limit]: svc:shop-api: `ports` is 8080, over the limit of 1023 (`low-ports`): The proxy only forwards ports below 1024.
```

The robot profile adds one check of its own to the same rule: a named
pose that sets a joint outside the `lower` and `upper` its URDF declares
(`docs/extractors/urdf.md`).

## Evidence anchors

Evidence may carry an `anchor`: a position in the source's own terms.

```json
{ "file": "urdf/ur5.urdf", "line": 212,
  "anchor": { "path": "robot/joint[@name='elbow_joint']/limit" } }
```

| Anchor | For |
|---|---|
| `path` | an element in a structured file (XML, JSON, YAML) |
| `heading` | a section of a document |
| `id` | an element with an ID of its own |
| `page` | a page of a paged file, from 1 |

When the file is text, the extractor also gives the line, so open-in-editor
links, staleness and redaction work as before. The anchor is what survives
an edit that shifts lines; the panel shows it beside the file and line. A
redacted bundle drops anchors, because they quote names from the source.
