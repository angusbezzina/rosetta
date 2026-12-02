# Domain assignment (E3.6): every part lands in a domain without config

<!-- Generated from crates/link/src/domains.rs; edit the module docs there. -->

The first rule that names a domain wins; `attrs.domain_from` records
which:

| Rule | Domain |
|---|---|
| `overlay` | the `.rosetta/domains/<id>.toml` that lists the part (or one of its aliases) |
| `backstage` | the Backstage `system` the part belongs to |
| `namespace` | its Kubernetes namespace (`default` and `kube-*` do not count) |
| `compose` | its compose project (`attrs.compose_project`) |
| `repo` | its repo, in a multi-repo product (runtimes and stores only) |
| `folder` | the first segment of its code path, unless that is a generic container (`src`, `apps`, `services`, `packages`...); runtimes and stores only |
| `neighbours` | the most common domain among the parts it is connected to (ties: alphabetical) |
| `product` | the fallback for anything left: the product's name |

Folder domains only count when the repo has at least two of them;
otherwise every part would sit alone in a domain named after itself.
Delivery-layer parts take their neighbours' domain only through
delivery edges, and fall back to the product like everything else.
