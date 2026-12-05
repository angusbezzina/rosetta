# ur5-real

A real robot, tested without redistributing it. The UR5 description lives
in [Gepetto/example-robot-data](https://github.com/Gepetto/example-robot-data)
(BSD-3-Clause). Its file is **not in this repo**: `scripts/real-robot.sh`
downloads the one URDF file (about 13 KB) at a pinned commit, verifies its
checksum, and runs Rosetta on it. The meshes it names are never fetched.

Here are only our own files:

- `truth.toml`: the answer key, 22 parts and 20 connections, in the file's
  own names.
- `atlas.toml`: the `.rosetta/atlas.toml` the script gives the download,
  with two limits.

```bash
./scripts/real-robot.sh        # needs the network; CI runs it as its own job
```

It checks that every part and connection is found and nothing extra, the
joint limits and masses, that `rosetta init`, `check` and a body export
work, and that the tool flange is where the UR5's published dimensions put
it: 817 mm out from the base axis at the zero pose (0.425 m upper arm plus
0.39225 m forearm). Its links are meshes, so it also checks they are drawn
as bones between the right joints.

`cargo test` does not need the network: without the download the test
passes without running, and this truth is still validated.
