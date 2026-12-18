# Schema v3: profiles and the general model (design, for gate G7)

Status: **approved by the owner on 2026-12-04; implementation in progress.** Bead `rosetta-8be.16.1`. Approving
this document is gate G7 (`rosetta-8be.1.17`); tasks `rosetta-8be.16.2` to
`16.11` are blocked on it. It ships as **v0.2.0**.

## Why

Rosetta's model can describe only hosted software. Three things are fixed
in the code today:

- **The vocabulary.** Twelve part kinds and eight connection kinds are
  Rust enums in `crates/ir/src/kind.rs`, and so are the seven ID families
  (`svc`, `store`, `ext`, …). The JSON Schema and the viewer's types are
  generated from them.
- **The picture.** Every part is a rectangle on a grid of lots that
  Rosetta assigns (`crates/layout`). A thing with a shape of its own, such
  as a robot or a floor plan, has nowhere to say so.
- **The alternatives.** The only "other state" a map has is a hosting
  environment (`Environment`: provider, account, region, stage).

Everything else is already neutral: evidence and provenance, domains,
reasons, the glossary, tours, the review queue, `rosetta check`, the
bundle, the three views.

v3 moves the vocabulary behind a **profile** and adds six things to the
core, so that later profiles (documents, buildings, molecules, theories)
need no further schema change. Software becomes the first profile and
behaves as it does today. A real robot, read from a URDF file, is the
second profile and proves the seam.

**Breaking changes are allowed.** Nobody uses Rosetta yet, so there is no
migration tool: this repo's fixtures (and whetstone) are updated by hand.

Each section below gives the proposal, one alternative I rejected, and
why. The points you are approving are listed at the end.

---

## 1. Profiles

### Proposal

A profile is everything subject-specific, in one place:

| A profile holds | Software today (where it lives now) |
|---|---|
| Part kinds, each with its ID family | `Kind`, `Family` in `crates/ir/src/kind.rs` |
| Connection kinds, each with flags | `EdgeKind`; `FLOW_KINDS` in `viewer/src/model.ts` |
| Each kind's archetype, legend label and 3D height | `Archetype::of` in `crates/layout/src/footprint.rs`; `ARCH_LABEL` in `viewer/src/palette.ts`; `HEIGHT` in `viewer/src/world/model.ts` |
| Projections | `Projection::{Logical, Deployment}` in `crates/layout/src/lib.rs` |
| Variant axes (section 7) | `Environment` |
| Extractors | the 14 in `crates/extract/src/extractors/mod.rs` |
| Linker rules | `crates/link/src/linker.rs` |
| Check rules of its own | some of `crates/check/src/rules.rs` |
| Generic words for the glossary | `crates/link/data/background.txt`, `packs.toml` |

The vocabulary is **data**: one TOML file per profile, compiled into the
binary. The extractors, linker rules and check rules are **Rust**,
registered under the profile's name.

```toml
# crates/profile/data/software.toml (abridged)
id = "software"
name = "Software"

[[kind]]
id = "service"
family = "svc"
archetype = "compute"
label = "Service"
height = 2.4

[[kind]]
id = "datastore"
family = "store"
archetype = "store"
label = "Database"

[[connection]]
id = "calls"
flow = true                 # counts for reach, data flow, boundaries

[[connection]]
id = "runs_on"
to_axis = "stage"           # the target is a variant on this axis

[[axis]]
id = "stage"
family = "env"
default = ["prod", "production", "live"]

[[projection]]
id = "logical"
placement = "assigned"      # section 4
group_by = "domain"
locked = true

[[projection]]
id = "deployment"
placement = "assigned"
group_by = ["provider", "account", "region"]
```

A repo chooses its profiles in `atlas.toml`. The default is
`["software"]`, so today's repos need no change:

```toml
[product]
name = "Acme"
profiles = ["software"]
```

**In the code**, `Kind` and `EdgeKind` stop being core enums. In the IR a
kind is a string, checked against the selected profiles when a graph is
validated. Inside the software profile's own code the enums stay (as
`software::Kind`), so the roughly 570 places that match on a kind today
(264 in `extract`, 107 in `link`) keep their compile-time checking.

**The software profile's output does not change** apart from the schema
number: every existing fixture must produce the same parts, connections,
layout and rendered files. That is the acceptance test for `16.2`.

**More than one profile** may be selected (a robot repo also holds its
control software). Parts of every selected profile appear in the default
projection. In v0.2 a connection joins two parts of the same profile;
connections across profiles wait for a real need.

### Rejected: profiles as files a user writes, loaded at run time

It sounds more open, but a profile is mostly extractors, and those are
code. Loading code at run time needs a plugin interface, sandboxing and
versioning that nothing yet justifies. With built-in profiles the
vocabulary file is still data, so adding a profile is one TOML file plus
its extractors, in this repo. Run-time profiles can be added later
without another schema change, because the IR already treats kinds as
strings.

### Rejected: keep one enum and add kinds to it for each profile

Every new profile would change the schema, the generated viewer types
and every `match` in every crate.

---

## 2. Archetypes stay fixed; profiles map onto them

### Proposal

The viewer draws nine **archetypes**, not kinds: `interface`, `compute`,
`function`, `stream`, `store`, `blob`, `library`, `external`, `gate`.
Each has a colour-blind-safe colour, a glyph and a base footprint, and
the colours are contrast-tested (`viewer/test/palette.test.ts`).

These nine stay as the fixed drawing contract. A profile maps each of
its kinds to one and supplies the word shown in the legend. The names
are internal; a reader of a robot map sees "Link" and "Joint", never
"compute".

Two archetypes also decide placement in assigned layouts: `external`
parts stand on the east edge (docks) and `gate` parts on the west
(gates). A profile's projection may turn the edges off.

### Rejected: each profile brings its own colours and glyphs

Colour and contrast are tested once, for nine slots in two themes. Free
colours per profile would need that testing repeated for each, and maps
that mix profiles could clash. The cost of the proposal is that a
profile can tell at most nine classes apart by colour; kinds beyond that
share a slot and differ by label.

---

## 3. IDs: families become profile-defined

### Proposal

An ID stays `<family>:<slug>`, and the rules in `docs/ir.md` stay:
declared names, never paths; a content hash when nothing declares a
name; the family, not the kind, is in the ID.

What changes is who owns the list of families. Each profile declares
its own, on its kinds and its variant axes:

| Profile | Families |
|---|---|
| software | `svc`, `store`, `ext`, `pkg`, `mod`, `actor` (parts); `env`, `channel` (variants) |
| robot | `robot`, `link`, `joint`, `sensor`, `actuator` (parts); `pose` (variants) |

Software keeps its families exactly, so existing IDs such as
`svc:portal` do not change. Two profiles may not declare the same
family; since profiles are built in, this is checked at compile time.

A family may allow `/`-separated segments, as `pkg` and `mod` do today.
The robot profile uses that to keep names unique across robots:
`link:ur5/forearm_link`. The first segment is the name the model
declares (`<robot name="ur5">`), so it is still a declared name, not a
path.

### Rejected: drop families and use bare slugs

Families do real work: `[check] why_required = ["ext"]` selects by
family, rename detection only pairs IDs within one family
(`reconcile` in `crates/ir/src/id.rs`), and an ID is readable on its
own. Losing them would weaken all three.

### Rejected: keep the seven families for every profile

A robot's forearm would be `svc:forearm_link`. The prefix would mislead
in every file a person reads.

---

## 4. Parts inside parts

### Proposal

A part gains one optional field, `parent`, naming another part. That
gives a tree of any depth. `Graph::validate` checks that every parent
exists and that there are no cycles.

```json
{ "id": "link:ur5/forearm_link", "kind": "link", "name": "Forearm",
  "parent": "robot:ur5" }
```

- **Domains stay** as the top-level grouping a person curates. A nested
  part belongs to its root's domain; the overlay lists only roots as
  domain members.
- **The ID does not encode the parent.** Moving a part to another
  parent keeps its ID, as moving a directory does today.
- **`members`** (the grouped resources folded into a part, which set
  its size bucket) stay as they are. They are names, not parts.
- **Assigned layouts** draw a part that has children as a small
  district of its own inside its parent's, with the same vacancy rule,
  so the stability guarantees in `docs/layout.md` hold at every level.
- **The views** open one level at a time: the Outline as a tree, the
  Map and World through the existing semantic zoom.

**Software.** Code modules are records today, not parts
(`RecordKind::Module`). I propose they become nested `mod:` parts, but
only when a view asks: `[view] depth = 1` is the default and shows what
the map shows now; `depth = 2` opens parts into their modules. With the
default, software output is unchanged.

### Rejected: a `contains` connection kind

Connections are many-to-many and are keyed by `(from, kind, to)`. A tree
needs exactly one parent per part, and the layout, the Outline and
every query would have to rebuild the tree from the edges and check it
each time. A field on the part makes the invalid shapes unrepresentable.

---

## 5. Placement: assigned or given

### Proposal

Each projection states where positions come from:

| | Assigned | Given |
|---|---|---|
| Who decides positions | Rosetta | the source file |
| Used by | software (both projections); the robot's structure view | the robot's body view |
| Coordinates | lots on a grid | real units, in 3D |
| `layout.lock` | yes, when the projection is `locked` | never: it is a pure function of the source |
| Pins in `atlas.toml` | yes | an error |
| Stability | the guarantees in `docs/layout.md` | the source's; Rosetta moves nothing |

A **given** layout places each part with a position and a rotation, in
whole thousandths of the unit the profile names (millimetres for a
robot), so the file is byte-identical on every machine:

```json
{ "id": "link:ur5/forearm_link", "kind": "link", "archetype": "compute",
  "rect": { "x": -60, "y": -425, "w": 120, "h": 500 },
  "pose": { "at": [-425, 0, 121], "rot": [0.707107, 0, 0.707107, 0] },
  "unit": "mm" }
```

`rect` is still there: the part's bounding rectangle in the plane the
Map draws (the profile says which: top-down by default, side-on for an
arm). So everything that works on rectangles today keeps working on
given layouts unchanged: the Map, picking, search, glide-to, PR images.

The layout document goes to version 2 and its two-value `Projection`
enum becomes the profile's projection ID.

### Rejected: snap given positions onto the lot grid

It would let the layout engine stay as it is, but it destroys the one
thing a given layout is for: showing the thing's true shape.

### Rejected: a separate viewer for physical things

Selection, search, layers, tours, the panel and live updates would have
to be built twice, and a map that mixes a robot with its control
software could not be shown in one place.

---

## 6. Shapes

### Proposal

A part may carry a **shape**. Extractors set it from the source; nobody
writes it by hand.

```json
"shape": { "cylinder": { "r": 0.06, "l": 0.425 } }
```

| Shape | Fields |
|---|---|
| `box` | size `[x, y, z]` |
| `cylinder` | radius, length |
| `sphere` | radius |
| `extrusion` | a 2D outline and a height (a room, a slab) |
| `mesh` | a file in the repo, an optional scale |

**The skin contract** (`viewer/src/world/skins.ts`) changes in two ways:

- `geometry(kind)` becomes `geometry(archetype)`, since kinds are no
  longer a fixed list. The city skin's twelve buildings become the
  software profile's skin.
- A part that has a shape is drawn as that shape. The skin supplies
  only its material and colour.

Picking stays on boxes, never on skin meshes (`viewer/src/world/pick.ts`):
layout boxes for assigned layouts, rotated bounding boxes for given
ones. The rule in `docs/world.md` (what you hover is what the Map would
select) holds.

**Meshes** are served by `rosetta atlas serve` through the same path
guard as other repo files. The viewer loads glTF and STL in v0.2; any
other format, a missing file, or a single-file export falls back to the
part's bounding box. A map is never blank because a mesh is.

The 3D view's tab is named by the profile: "World" for software, "Model"
for a robot.

### Rejected: shapes belong to the skin, one per kind

That is today's design and it suits software, where a service has no
shape and the skin invents one. A robot's forearm and its wrist are the
same kind and different shapes; the shape is a fact about the part.

---

## 7. Variants generalise environments

### Proposal

An environment is one case of a **variant**: an alternative state of
the same thing. Variants are grouped by **axis**, and the profile
declares the axes.

| Axis | Profile | A variant is | What differs between variants |
|---|---|---|---|
| `stage` | software | a hosting stage: `env:gcp-prod` | which parts exist |
| `channel` | software | a release channel: `channel:crates-io` | which parts exist |
| `pose` | robot | a named pose: `pose:ur5/home` | values (joint angles) |
| option | later (buildings) | a design option | both |

A variant can differ in two ways:

- **Membership.** A part points at a variant with a connection the
  profile flags `to_axis` (`runs_on`, `ships_to`). This is how
  environments work today.
- **Overrides.** A variant carries new values for parts' attributes.
  New in v3.

```json
"variants": [
  { "id": "env:gcp-prod", "axis": "stage", "name": "GCP production",
    "attrs": { "provider": "gcp", "account": "acme-prod", "region": "europe-west1", "stage": "prod" } },
  { "id": "pose:ur5/stowed", "axis": "pose", "name": "Stowed",
    "set": { "joint:ur5/elbow_joint": { "position": "2.6 rad" } } }
]
```

`Graph.environments` becomes `Graph.variants`. The environment
switcher becomes a variant switcher, one per axis that has more than one
variant, and the existing "differences from the default" view
(`docs/layers.md`) works on any axis. The deployment projection keeps
grouping by provider, account and region, now read from the variant's
attributes.

**Release channels from E14.** E14 runs first, on schema v2, and adds
release channels (GitHub Releases, crates.io, npm) as destinations. To
make the move to v3 a rename and nothing more, I suggest E14 adds one
optional field `axis` to `Environment` (default `stage`), gives channels
`axis = "channel"` with the channel as `provider`, and adds a
`ships_to` connection kind beside `runs_on`. In v3 that is exactly a
variant on the `channel` axis. The stage switcher ignores other axes, so
a channel never shows up as a missing stage.

### Rejected: one mechanism per case

Keeping environments and adding "channels", then "poses", then "design
options" as separate things means a new switcher, a new difference view
and a new schema change each time.

---

## 8. Typed attributes, on parts and on connections

### Proposal

Today a part has `attrs`, a map of strings, and a connection has only a
`label`. In v3 both have `attrs`, and a value is typed:

| Type | Example |
|---|---|
| text | `"postgres"` |
| number | `6` |
| yes/no | `true` |
| quantity | `"150 N·m"` (section 9) |

```json
{ "from": "svc:portal", "kind": "calls", "to": "svc:billing",
  "attrs": { "protocol": "grpc", "port": 8443 } }
```

A profile may declare the attributes a kind is expected to have, with
their types, so a typo in an extractor is caught when the graph is
validated. Attributes show in the details panel and are available to
`rosetta atlas query` and to checks. `label` stays as the short text
drawn on a connection.

Connections are still identified by `(from, kind, to)`, so attributes
never create a second connection between the same two parts.

### Rejected: keep strings and parse them where needed

Each check and each view would parse `"150"` in its own way, and nothing
could tell a number from a name. Section 9 depends on typed values.

---

## 9. Quantities with units, and checks over them

### Proposal

A quantity is a number with a unit from a **small fixed table**: length
(m, mm), mass (kg, g), angle (rad, deg), time (s, ms), force (N), torque
(N·m), speed (m/s, rad/s), frequency (Hz), data (B, KB, MB, GB), plus
plain counts. Each unit has a dimension. Rosetta converts within a
dimension and refuses to compare across them.

A new core check rule, `limit`, compares quantities. It is written in
`atlas.toml` beside boundaries, and reported by `rosetta check` like any
other rule:

```toml
[[limit]]
id = "wrist-torque"
text = "Wrist joints are rated to 28 N·m; the gearbox fails above it."
select = { kind = "joint", under = "link:ur5/forearm_link" }
attr = "effort"
max = "28 N·m"
```

Software gets use from this too: memory, instance counts, timeouts.

A profile may add rules of its own. The robot profile adds one: a pose
that sets a joint outside its declared limits.

### Rejected: free-text units

`"150 Nm"`, `"150 N·m"` and `"150 newton metres"` would not compare, and
"is 0.5 m more than 300 mm" could not be answered. A fixed table can
grow one unit at a time.

### Rejected: a full units library

It would bring compound-unit algebra and hundreds of units that no check
needs yet.

---

## 10. Evidence anchors beyond file and line

### Proposal

Evidence today is `{file, repo?, line?, end_line?, excerpt?}`. It gains
an optional **anchor**: a position that means something in the source's
own terms.

```json
{ "file": "urdf/ur5.urdf", "line": 212,
  "anchor": { "path": "robot/joint[@name='elbow_joint']/limit" } }
```

| Anchor | For |
|---|---|
| `path` | an element in a structured file (XML, JSON, YAML) |
| `heading` | a section of a document |
| `id` | an element with an ID of its own (IFC, a figure label) |
| `page` | a page of a paged file |

The rule: **when the file is text, the extractor also gives the line**,
so open-in-editor links, staleness and redaction work exactly as now.
The anchor is what survives an edit that shifts lines, and what a person
reads. Only binary files (later profiles) have an anchor without a line.

### Rejected: byte offsets

They are exact and they break on any edit above them, and they mean
nothing to a person reading the panel.

---

## 11. The second profile: a robot from a URDF file

This is task `rosetta-8be.16.10`. It is shipped as a usable profile, not
a test double.

### What a URDF file says

A URDF file is XML. It names a robot, its **links** (rigid bodies, each
with shapes and mass) and its **joints** (each joining a parent link to
a child link, with a position, an axis, a type and limits).

```xml
<robot name="ur5">
  <link name="forearm_link">
    <visual><geometry><cylinder radius="0.06" length="0.39"/></geometry></visual>
    <inertial><mass value="2.275"/></inertial>
  </link>
  <joint name="elbow_joint" type="revolute">
    <parent link="upper_arm_link"/> <child link="forearm_link"/>
    <origin xyz="-0.425 0 0" rpy="0 0 0"/> <axis xyz="0 0 1"/>
    <limit lower="-3.1416" upper="3.1416" effort="150" velocity="3.1416"/>
  </joint>
</robot>
```

### How it maps

| URDF | In Rosetta | Uses |
|---|---|---|
| `<robot name>` | part `robot:ur5`, the root | |
| `<link>` | part `link:ur5/forearm_link`, child of the robot | nesting (4) |
| `<joint>` | part `joint:ur5/elbow_joint`, child of the robot | nesting (4) |
| joint's parent and child | connections `upper_arm_link —carries→ elbow_joint —moves→ forearm_link` | connection kinds (1) |
| joint `<origin>`, `<axis>` | attributes on the `carries` connection | connection attributes (8) |
| `<visual>` geometry | the link's shape; a mesh by reference | shapes (6) |
| the chain of joint origins | each link's position and rotation | given placement (5) |
| `<limit>`, `<mass>` | quantities: `"150 N·m"`, `"3.1416 rad/s"`, `"2.275 kg"` | quantities (9) |
| sensors and transmissions | parts nested under their link or joint | deeper nesting (4) |
| each element | evidence with a line and an XML path | anchors (10) |
| named poses | variants on the `pose` axis | variants (7) |

**Joints are parts, not connections.** People will want to ask "why is
this joint limited to ±90°?", put a joint in a tour, and attach a
glossary term to it. Reasons, tour steps and terms all point at part
IDs. The rejected alternative is a joint as one attributed connection
between two links: it is closer to the file, but nothing could be said
*about* the joint without making connections addressable everywhere in
the overlay.

**Poses.** URDF has no poses. They come from an SRDF file beside it
when there is one (MoveIt's `group_state`), or a person writes them in
the overlay. A pose sets joint positions; Rosetta then places each link
by multiplying the transforms down the chain. That is arithmetic on the
file's own numbers, not simulation: no dynamics, no collision, no
motion.

**Two projections:**

- **Structure** (assigned): the robot as districts and lots, like
  software. Good for reasons, ownership and review.
- **Body** (given): the robot in its real shape, in 3D ("Model") and as
  a side-on drawing on the Map.

**Glossary.** The profile's generic words include *link, joint, gripper,
end effector, torque, payload*, so they are never proposed as project
terms.

### The fixture

A real, public robot description, vendored with its licence and an
answer key (a truth file), and gated in CI like the software fixtures.
Two candidates:

1. **Universal Robots UR5e**, from `Universal_Robots_ROS2_Description`
   (BSD-3-Clause, as I recall it). A six-joint arm: ten links, six
   moving joints and some fixed ones. Small, well known, and it has
   limits on every joint. **Recommended.**
2. **TurtleBot3 Burger**, from ROBOTIS's `turtlebot3` (Apache-2.0, as I
   recall it). A wheeled base with a lidar and an IMU: a branching tree,
   continuous joints and sensors, which the arm lacks. A good second
   fixture.

Two cautions, both to settle before vendoring:

- **Licences need checking at the source.** I have not verified them in
  this session. In particular, I believe the UR *mesh files* carry
  separate terms from the BSD-licensed description. The fixture should
  vendor the URDF only and let meshes fall back to bounding boxes, or use
  a robot whose meshes are clearly permissive.
- **Both projects publish xacro, a macro language, not plain URDF.** The
  extractor reads plain `.urdf` only. For xacro it warns and says to run
  `xacro` and save the result, the same pattern as saving `pulumi preview
  --json` today. The fixture vendors the expanded URDF and records how
  it was produced.

A plain URDF nests only two or three levels deep. The "any depth"
property is therefore also tested on generated graphs, as the layout's
stability already is (`crates/layout/tests/stability.rs`).

---

## 12. Paper sketch: a Markdown report (not built in v0.2)

To show prose fits the same model later (E16):

| In a report | In Rosetta |
|---|---|
| Sections and subsections | nested parts: `sec:method/sampling` |
| Claims, figures, tables | parts nested in their section |
| Sources | `external` parts on the docks, as vendors are now |
| "supports", "cites", "derives from" | connection kinds, flagged as flows |
| Draft, submitted, published | variants on a `revision` axis |
| Where a claim is made | evidence with a line and a `heading` anchor |
| Word counts, sample sizes | quantities; a limit could cap a section's length |
| Reading order | an assigned projection ordered by position in the file |

Structure (headings, citations, cross-references) is read from the
file. Meaning ("this claim supports that one") would arrive as agent
proposals for a person to accept, using the existing `agent` source and
review queue. Whether to allow that is E16's decision, not this one's.
Nothing in v3 needs to change for it.

---

## 13. Boundaries

These hold for every profile:

- **Rosetta reads models; it does not author them.** Geometry is edited
  in the tool that owns the file. Rosetta watches, redraws and holds the
  explanation. The viewer's edits stay what they are now: reasons,
  domains, tours, terms.
- **No simulation.** Checks are static rules over declared values.
  Composing transforms to place a pose is in; dynamics, collision,
  reachability and chemistry are out.
- **No plotting engine.** Rosetta draws parts with the shapes in
  section 6. It does not generate surfaces or graphs of functions; such
  visuals are linked or embedded.

---

## 14. What changes where

| Where | Change |
|---|---|
| `crates/profile` (new) | The profile type, the vocabulary files, the registry of built-in profiles |
| `crates/ir` | Schema 3. Kinds and connection kinds as checked strings. `parent`, `shape`, typed `attrs` on parts and connections, quantities and the unit table, `variants` in place of `environments`, `anchor` on evidence. Validation takes the selected profiles |
| `crates/extract` | Extractors grouped by profile; software's keep their typed enums. New URDF extractor. Module records can become nested parts |
| `crates/link` | Linker rules registered per profile. Background word list and packs per profile |
| `crates/overlay` | `atlas.toml` schema 2: `profiles`, `[[limit]]`, `[view] depth`, poses. Domain members are roots. Reasons, tours and terms unchanged |
| `crates/check` | New core rule `limit`. Profile rules registered by name; `[check] severity` already keys rules by name |
| `crates/layout` | Layout document 2. Nested districts. Projections from the profile. A `given` provider beside the district packer. The lock applies to locked, assigned projections only |
| `crates/render` | SVG and PNG draw given layouts through `rect` and shape outlines. ATLAS.md and Mermaid take kinds and labels from the profile and show nesting |
| `crates/serve` | Bundle schema bump: profiles' vocabulary, variants, shapes. Mesh files served under the path guard. Patches cover the new fields. Query and MCP gain `children` and `variants` |
| `viewer` | Types regenerated. Legend, heights and flow kinds from the bundle, not constants. Skins keyed by archetype. Shapes and given placement in the 3D view. A switcher per axis. Outline as a tree |
| Schemas and fixtures | `schema/*.json` regenerated. Every fixture's truth and lock files updated by hand |

## 15. Suggested order

Each step leaves `main` releasable and the software fixtures passing.

1. **`16.2` Profile format; software as the first profile.** Everything
   else builds on it. Done when every fixture's output is unchanged
   apart from the schema number.
2. **`16.8` Variants.** Early, because E14's release channels land on
   it and it renames a field every crate reads.
3. **`16.6` Connection attributes**, then **`16.7` Quantities**. One
   value type, then units and the `limit` rule.
4. **`16.9` Evidence anchors.** Small and independent.
5. **`16.3` Nesting.** The largest change to layout and the views.
6. **`16.4` Placement providers**, then **`16.5` Shapes.**
7. **`16.10` The robot profile.** Its extractor can start after step 5;
   the body view needs steps 6.
8. **`16.11` Docs and v0.2.0.**

---

## What you are approving

1. **Profiles are built in.** Vocabulary is a TOML file compiled into
   the binary; extractors and rules are Rust. No run-time plugins in
   v0.2.
2. **A repo selects profiles** in `atlas.toml`; the default is
   `["software"]`. Several may be selected; connections across profiles
   wait.
3. **Software output is unchanged** apart from the schema number, and
   that is the test for the first step.
4. **Nine archetypes stay fixed.** Profiles map kinds onto them and
   supply legend words; no per-profile colours.
5. **ID families become profile-defined.** Software keeps `svc:`,
   `store:`, `ext:`, `pkg:`, `mod:`, `actor:`, `env:` unchanged.
6. **Nesting is a `parent` field**, not a connection. Domains stay and
   hold roots.
7. **Software modules become nested parts only at `[view] depth = 2`**;
   the default view is as now.
8. **Placement is per projection: assigned or given.** `layout.lock`
   and pins apply to assigned only. Given positions are whole
   thousandths of a named unit.
9. **Shapes are facts on parts** (four primitives or a mesh reference).
   Skins are keyed by archetype. Meshes fall back to boxes.
10. **Variants replace environments**, grouped by axis, differing by
    membership or by overrides. E14's release channels are the
    `channel` axis.
11. **Attributes are typed**, on parts and connections.
12. **Quantities use a small fixed unit table**, and a new `limit` rule
    checks them.
13. **Evidence gains an anchor**; text files still give a line.
14. **The robot profile models joints as parts**, has a structure view
    and a body view, reads plain URDF only, and takes poses from SRDF or
    the overlay.
15. **The fixture is the UR5e** (URDF only, no meshes), licence to be
    verified before vendoring; TurtleBot3 Burger as a second if wanted.
16. **The boundaries** in section 13.
17. **No migration tool**; fixtures are updated by hand. Ships as
    v0.2.0, in the order in section 15.
