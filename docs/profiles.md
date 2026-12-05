# Profiles

A **profile** is everything about a subject that Rosetta does not assume:
the kinds of part and connection it has, the ID families they use, how
each kind is drawn, and the extractors that read it. Software is the first
profile. The design is in `docs/schema-v3.md`.

## Selecting profiles

```toml
# .rosetta/atlas.toml
[product]
name = "Acme"
profiles = ["software"]   # the default when left out
```

Built in:

| Profile | Reads | Parts | Connections |
|---|---|---|---|
| `software` | code, infrastructure, CI and platform config | 12 kinds, from actor to package | calls, reads, writes, runs_on, ships_to and more |
| `robot` | URDF files, and SRDF files for named poses (`docs/extractors/urdf.md`) | robot, link, joint, sensor | carries, moves |

A product may select several. Only the selected profiles' extractors run. `rosetta check` reports a part
whose kind belongs to a profile the product does not select (rule
`schema`), and an unknown profile name is an error in `atlas.toml`.

## What a profile declares

The vocabulary is a TOML file compiled into the binary:
`crates/profile/data/<id>.toml`.

| Table | Fields | Meaning |
|---|---|---|
| `[[family]]` | `id`, `segments` | An ID prefix. `segments` allows `/` in the slug |
| `[[kind]]` | `id`, `aliases`, `family`, `archetype`, `label`, `height` | A kind of part: its ID family, the shape it is drawn as, what a reader calls it, and its height in the 3D view |
| `[[connection]]` | `id`, `flow`, `to_axis` | A kind of connection. `flow` counts for reach and data flow; `to_axis` makes it point at a variant on that axis (membership) |
| `[[axis]]` | `id`, `family`, `label`, `default` | A way the product has variants: its ID family, what one variant is called, and the names of the variant a reader starts on |
| `[legend]` | one entry per archetype | What each of the nine shapes is called in this profile |

A name means one thing across all profiles: no two may declare the same
kind, connection kind or family. Kinds, connections and families sort in
the order declared.

## What a profile may also bring

Beyond its vocabulary, a profile may use these parts of the general model
(`docs/ir.md`). Software uses the first two; the robot profile uses all.

| | What it is | Software | Robot |
|---|---|---|---|
| Nesting | a part inside a part, to any depth | code modules inside a part (`[view] depth = 2`) | links, joints and sensors inside the robot |
| Variants | named versions of the product on an axis | hosting stages, release channels | named poses |
| Quantities | attributes with units, compared by `[[limit]]` (`docs/limits.md`) | none read yet | masses, joint limits |
| Shapes | a part's real form | none | each link's box, cylinder, sphere or mesh name |
| Given placement | positions from the source, not assigned by Rosetta (`docs/layout.md`) | none | the `body` projection and the 3D Model |
| Anchors | evidence that points inside a file, not only at a line | none | XML paths |

## Archetypes

The views draw nine fixed shapes: `interface`, `compute`, `function`,
`stream`, `store`, `blob`, `library`, `external`, `gate`. Each kind maps to
one. Their colours and glyphs are tested for contrast once, in both
themes, so a profile cannot bring its own.

## In the code

- `rosetta_ir::Kind`, `EdgeKind` and `Family` are names checked against
  the registry. Reading an undeclared name fails. The software profile's
  names are also constants (`Kind::Service`), so software code matches on
  them as before; a `match` on a kind needs a `_` arm.
- The JSON Schemas list every name the built-in profiles declare, and the
  viewer's types are generated from them.
- The bundle carries the selected profiles' vocabulary (`profiles`). The
  viewer takes legend words, 3D heights and flow kinds from it.
- Extractors are registered per profile in
  `crates/extract/src/extractors/mod.rs`.

## Adding a profile

1. Write `crates/profile/data/<id>.toml` and add it to `SOURCES` in
   `crates/profile/src/lib.rs`.
2. Add its extractors and register them in `for_profiles`.
3. Regenerate schemas and types: `./scripts/gen-types.sh`.

4. Add a fixture with a ground truth under `fixtures/` and score it in
   `crates/check/tests` (`docs/truth-format.md`). `fixtures/robot-arm` is
   the model to copy.

Still written in the code rather than declared by a profile: given
placement (`crates/layout/src/given.rs` knows a robot's chain), the robot
profile's pose check, linker rules, glyphs and the glossary's
generic-word list. The robot profile is drawn with the software glyphs
for its archetypes.
