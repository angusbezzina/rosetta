# robot-arm

Heron: a six-axis arm with a two-finger gripper and a wrist camera, as one
plain URDF file. It was written for Rosetta's tests and describes no real
product (CC0). It exercises the robot profile: nested parts three levels
deep, the `carries` and `moves` connections, quantities with units, limits
(`.rosetta/atlas.toml` has two) and evidence with XML paths.

`truth.toml` is the answer key, written from the URDF by hand.
