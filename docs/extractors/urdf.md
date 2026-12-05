# Robots from URDF files

The robot profile's extractor (`crates/extract/src/extractors/urdf.rs`). It
runs when `atlas.toml` selects the profile:

```toml
[product]
name = "Heron"
profiles = ["robot"]
```

`rosetta init` writes that line itself when the repo has `.urdf` files
(`["software", "robot"]` when it also finds software to map).

## What it reads

Every `*.urdf` file. A URDF file is XML naming a robot, its links (rigid
bodies) and its joints (each joining a parent link to a child link).

| URDF | On the map |
|---|---|
| `<robot name>` | part `robot:<name>`, the root |
| `<link>` | part `link:<robot>/<link>`, inside the robot |
| `<joint>` | part `joint:<robot>/<joint>`, inside the robot |
| a joint's `<parent>` and `<child>` | `parent link —carries→ joint —moves→ child link` |
| a joint's `<origin>` | `origin_xyz` and `origin_rpy` on the `carries` connection |
| a joint's `type`, `<axis>`, `<mimic>` | attributes `type`, `axis`, `mimics` on the joint |
| `<limit>` | quantities `lower`, `upper`, `effort`, `velocity` on the joint |
| `<inertial><mass>` | quantity `mass` on the link |
| a link's first `<visual>` (else `<collision>`) | the link's `shape`: a box, cylinder or sphere, or a mesh by its file name |
| `<gazebo reference="link"><sensor>` | part `sensor:<robot>/<name>`, inside that link |

A joint is a part, not a connection, so a reason, a tour step or a
glossary term can point at it.

Units follow the URDF convention (SI): a turning joint is limited in
`rad`, `N·m` and `rad/s`; a `prismatic` joint in `m`, `N` and `m/s`; mass
is in `kg`. A `continuous` joint has no `lower` or `upper`, whatever the
file says. Limits can then be checked (`docs/limits.md`):

```toml
[[limit]]
id = "finger-travel"
text = "The fingers must not open wider than the 70 mm tray slot."
select = { kind = "joint", with = { type = "prismatic" } }
attr = "upper"
max = "35 mm"
```

Every part and connection carries evidence with the line and the XML
path, such as `robot/joint[@name='elbow']`.

## Three views

- **3D Model**: the links as solids in three dimensions, in any named
  pose (`docs/viewer.md`).
- **Structure** (group by domain): the robot as a box around its links and
  joints, like any other map. Good for reasons, ownership and review.
- **Real shape** (the `body` projection): each link where the file puts
  it, at its real size, seen from the side, with a mark at each joint and
  a scale bar. Positions come from multiplying the joint origins down the
  chain from the base; every joint is at zero. That is arithmetic on the
  file's own numbers, not simulation. See `docs/layout.md`.

```bash
rosetta atlas export --format png --projection body
rosetta atlas export --format png --projection body --pose reach
```

## Poses

URDF has no poses. They are read from an SRDF file (`*.srdf`, MoveIt's
`group_state`) when the repo has one:

```xml
<group_state name="reach" group="arm">
  <joint name="shoulder_lift" value="-0.6"/>
  <joint name="elbow" value="1.2"/>
</group_state>
```

Each named state is a variant on the `pose` axis (`pose:<robot>/<name>`)
that sets joint positions, in `rad` or, for a sliding joint, `m`. States
of the same name in several groups are one pose. The body is laid out
once per pose (`layouts.poses` in the bundle), and the viewer's **Pose**
menu switches between them: parts move, the scale and the camera stay.

`rosetta check` reports a pose that sets a joint outside the range its
URDF declares, as the `limit` rule:

```text
arm.srdf:1: error[limit]: pose `up` sets joint:arm/elbow to 1.5 rad, over its upper limit of 1 rad
```

A joint a pose names that no URDF here defines is a warning. Poses written
by hand in `.rosetta/` are not supported yet.

## Tested on a real robot

`fixtures/robot-arm` (Heron) is written for the tests. A real one, the UR5
description from Gepetto/example-robot-data, is tested too without being
copied here: `./scripts/real-robot.sh` downloads the one file at a pinned
commit and scores Rosetta against `fixtures/ur5-real/truth.toml`. CI runs
it as its own job.

Real descriptions give most links as meshes. Rosetta names the mesh and
never opens it, so those links are drawn as **bones**
(`docs/layout.md`): the UR5 reads as an arm, with every joint in the right
place, but its links are bars, not their true outlines.

## What it does not read

- **xacro.** Only plain URDF is read. For a `.xacro` file with no `.urdf`
  in the repo, and for a `.urdf` that still has `xacro:` elements, it
  warns: run `xacro` and save the result.
- **Meshes.** Mesh files are never opened.
- Transmissions, Gazebo plugins and materials.

A file that is not well-formed XML is reported with its line and nothing
is drawn from it.

## Fixture

`fixtures/robot-arm`: Heron, a six-axis arm with a two-finger gripper and a
wrist camera, written for these tests (it describes no real product), with
an answer key in `truth.toml`.
