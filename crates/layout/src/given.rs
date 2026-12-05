//! Given placement (schema v3, section 5): positions the source decides.
//!
//! An assigned layout puts parts on lots. A **given** layout puts each part
//! where its source says it is, in real units: Rosetta moves nothing and
//! keeps no lock, because the layout is a pure function of the source.
//!
//! The robot profile's body is the one given layout so far. A link's place
//! is found by multiplying the joint origins down the chain from the base
//! (and, when a pose sets joint positions, turning or sliding each joint by
//! its value). That is arithmetic on the file's own numbers, not
//! simulation.
//!
//! Every part still has a `rect`: its bounding rectangle seen from the
//! side (x across, z up), in whole millimetres, so the Map, picking and
//! exported images work on a given layout as on any other.

use crate::{Layout, Options, Placed, Pose, Projection, Rect, SCHEMA_VERSION, Slot};
use rosetta_ir::{Edge, Graph, Id, Node};
use std::collections::{BTreeMap, BTreeSet};

type V3 = [f64; 3];
/// A rotation matrix, row-major.
type M3 = [[f64; 3]; 3];

const I3: M3 = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

fn mul(a: &M3, b: &M3) -> M3 {
    let mut m = [[0.0; 3]; 3];
    for (i, row) in m.iter_mut().enumerate() {
        for (j, c) in row.iter_mut().enumerate() {
            *c = (0..3).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    m
}

fn apply(m: &M3, v: V3) -> V3 {
    [
        m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
        m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
        m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
    ]
}

fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// Roll, pitch, yaw (about fixed x, y, z), as URDF writes rotations.
fn rpy(r: V3) -> M3 {
    let (sr, cr) = r[0].sin_cos();
    let (sp, cp) = r[1].sin_cos();
    let (sy, cy) = r[2].sin_cos();
    [
        [cy * cp, cy * sp * sr - sy * cr, cy * sp * cr + sy * sr],
        [sy * cp, sy * sp * sr + cy * cr, sy * sp * cr - cy * sr],
        [-sp, cp * sr, cp * cr],
    ]
}

/// A turn of `angle` about `axis` (Rodrigues).
fn about(axis: V3, angle: f64) -> M3 {
    let n = (axis[0] * axis[0] + axis[1] * axis[1] + axis[2] * axis[2]).sqrt();
    if n == 0.0 || angle == 0.0 {
        return I3;
    }
    let (x, y, z) = (axis[0] / n, axis[1] / n, axis[2] / n);
    let (s, c) = angle.sin_cos();
    let t = 1.0 - c;
    [
        [t * x * x + c, t * x * y - s * z, t * x * z + s * y],
        [t * x * y + s * z, t * y * y + c, t * y * z - s * x],
        [t * x * z - s * y, t * y * z + s * x, t * z * z + c],
    ]
}

/// The rotation as a unit quaternion `[w, x, y, z]`, rounded so the file
/// is the same on every machine.
fn quat(m: &M3) -> [f64; 4] {
    let tr = m[0][0] + m[1][1] + m[2][2];
    let q = if tr > 0.0 {
        let s = (tr + 1.0).sqrt() * 2.0;
        [
            s / 4.0,
            (m[2][1] - m[1][2]) / s,
            (m[0][2] - m[2][0]) / s,
            (m[1][0] - m[0][1]) / s,
        ]
    } else if m[0][0] > m[1][1] && m[0][0] > m[2][2] {
        let s = (1.0 + m[0][0] - m[1][1] - m[2][2]).sqrt() * 2.0;
        [
            (m[2][1] - m[1][2]) / s,
            s / 4.0,
            (m[0][1] + m[1][0]) / s,
            (m[0][2] + m[2][0]) / s,
        ]
    } else if m[1][1] > m[2][2] {
        let s = (1.0 + m[1][1] - m[0][0] - m[2][2]).sqrt() * 2.0;
        [
            (m[0][2] - m[2][0]) / s,
            (m[0][1] + m[1][0]) / s,
            s / 4.0,
            (m[1][2] + m[2][1]) / s,
        ]
    } else {
        let s = (1.0 + m[2][2] - m[0][0] - m[1][1]).sqrt() * 2.0;
        [
            (m[1][0] - m[0][1]) / s,
            (m[0][2] + m[2][0]) / s,
            (m[1][2] + m[2][1]) / s,
            s / 4.0,
        ]
    };
    // One sign for each rotation, and no negative zero.
    let sign = if q[0] < 0.0 { -1.0 } else { 1.0 };
    q.map(|v| {
        let r = (v * sign * 1e6).round() / 1e6;
        if r == 0.0 { 0.0 } else { r }
    })
}

/// A frame: where a part is and how it is turned.
#[derive(Clone, Copy)]
struct Frame {
    at: V3,
    rot: M3,
}

impl Frame {
    /// This frame, moved by `xyz` and turned by `rot`, both in its own terms.
    fn then(&self, xyz: V3, rot: &M3) -> Frame {
        Frame {
            at: add(self.at, apply(&self.rot, xyz)),
            rot: mul(&self.rot, rot),
        }
    }
}

fn mm(v: f64) -> i32 {
    (v * 1000.0).round() as i32
}

fn vec3(e: &Edge, key: &str) -> V3 {
    let v: Vec<f64> = e
        .attrs
        .text(key)
        .map(|s| {
            s.split_whitespace()
                .filter_map(|x| x.parse().ok())
                .collect()
        })
        .unwrap_or_default();
    if v.len() == 3 {
        [v[0], v[1], v[2]]
    } else {
        [0.0; 3]
    }
}

fn axis(n: &Node) -> V3 {
    let v: Vec<f64> = n
        .attrs
        .text("axis")
        .map(|s| {
            s.split_whitespace()
                .filter_map(|x| x.parse().ok())
                .collect()
        })
        .unwrap_or_default();
    // URDF's default axis is x.
    if v.len() == 3 {
        [v[0], v[1], v[2]]
    } else {
        [1.0, 0.0, 0.0]
    }
}

/// Smallest drawn size, so a part with no shape can still be picked.
const MARK: f64 = 0.04;

/// The outline, seen from the side (x across, z up, so y on the Map runs
/// down), of a box of half-extent `half` centred on `frame`: the convex
/// hull of its corners, in whole millimetres.
fn side_outline(frame: &Frame, half: V3) -> Vec<[i32; 2]> {
    let mut pts: Vec<[i32; 2]> = Vec::with_capacity(8);
    for sx in [-1.0, 1.0] {
        for sy in [-1.0, 1.0] {
            for sz in [-1.0, 1.0] {
                let p = add(
                    frame.at,
                    apply(&frame.rot, [sx * half[0], sy * half[1], sz * half[2]]),
                );
                pts.push([mm(p[0]), mm(-p[2])]);
            }
        }
    }
    hull(pts)
}

/// The outline, seen from the side, of bars of half-width `r` from `from`
/// to each of `to`: the convex hull of the bars' corners. A bar running
/// straight at the reader is a square.
fn bone_outline(from: V3, to: &[V3], r: f64) -> Vec<[i32; 2]> {
    let mut pts: Vec<[i32; 2]> = Vec::new();
    for b in to {
        let (ax, ay, bx, by) = (from[0], -from[2], b[0], -b[2]);
        let len = (bx - ax).hypot(by - ay);
        if len < 1e-6 {
            for (sx, sy) in [(-r, -r), (r, -r), (r, r), (-r, r)] {
                pts.push([mm(ax + sx), mm(ay + sy)]);
            }
            continue;
        }
        // Across the bar, in the plane drawn.
        let (nx, ny) = (-(by - ay) / len * r, (bx - ax) / len * r);
        for (x, y) in [(ax, ay), (bx, by)] {
            pts.push([mm(x + nx), mm(y + ny)]);
            pts.push([mm(x - nx), mm(y - ny)]);
        }
    }
    hull(pts)
}

/// Convex hull (monotone chain), starting from the lowest x then y.
fn hull(mut pts: Vec<[i32; 2]>) -> Vec<[i32; 2]> {
    pts.sort();
    pts.dedup();
    if pts.len() < 3 {
        return pts;
    }
    let cross = |o: [i32; 2], a: [i32; 2], b: [i32; 2]| {
        i64::from(a[0] - o[0]) * i64::from(b[1] - o[1])
            - i64::from(a[1] - o[1]) * i64::from(b[0] - o[0])
    };
    let mut out: Vec<[i32; 2]> = Vec::new();
    for pass in 0..2 {
        let start = out.len();
        let iter: Box<dyn Iterator<Item = &[i32; 2]>> = if pass == 0 {
            Box::new(pts.iter())
        } else {
            Box::new(pts.iter().rev())
        };
        for p in iter {
            while out.len() >= start + 2 && cross(out[out.len() - 2], out[out.len() - 1], *p) <= 0 {
                out.pop();
            }
            out.push(*p);
        }
        out.pop();
    }
    out
}

/// The bounding rectangle of an outline, at least 1 mm each way.
fn bounds(outline: &[[i32; 2]]) -> Rect {
    let x0 = outline.iter().map(|p| p[0]).min().unwrap_or(0);
    let x1 = outline.iter().map(|p| p[0]).max().unwrap_or(0);
    let y0 = outline.iter().map(|p| p[1]).min().unwrap_or(0);
    let y1 = outline.iter().map(|p| p[1]).max().unwrap_or(0);
    Rect::new(x0, y0, (x1 - x0).max(1), (y1 - y0).max(1))
}

/// Whether the graph has anything a given layout can place.
pub(crate) fn applies(graph: &Graph) -> bool {
    graph.nodes.iter().any(|n| n.kind.as_str() == "robot")
}

/// The body projection: every robot in its real shape.
pub(crate) fn body(graph: &Graph, options: &Options) -> Layout {
    let hidden: BTreeSet<&Id> = options.hidden.iter().collect();
    let nodes: BTreeMap<&Id, &Node> = graph.nodes.iter().map(|n| (&n.id, n)).collect();
    let kind = |id: &Id| nodes.get(id).map(|n| n.kind.as_str());
    // link → the joints mounted on it; joint → the link it moves.
    let mut carries: BTreeMap<&Id, Vec<&Edge>> = BTreeMap::new();
    let mut moves: BTreeMap<&Id, &Id> = BTreeMap::new();
    let mut moved: BTreeSet<&Id> = BTreeSet::new();
    for e in &graph.edges {
        match e.kind.as_str() {
            "carries" if kind(&e.from) == Some("link") && kind(&e.to) == Some("joint") => {
                carries.entry(&e.from).or_default().push(e);
            }
            "moves" if kind(&e.from) == Some("joint") && kind(&e.to) == Some("link") => {
                moves.insert(&e.from, &e.to);
                moved.insert(&e.to);
            }
            _ => {}
        }
    }

    let mut frames: BTreeMap<&Id, Frame> = BTreeMap::new();
    let mut parts: Vec<Placed> = Vec::new();
    let mut offset = 0.0;
    let mut robots: Vec<&Node> = graph
        .nodes
        .iter()
        .filter(|n| n.kind.as_str() == "robot" && !hidden.contains(&n.id))
        .collect();
    robots.sort_by(|a, b| a.id.cmp(&b.id));
    for robot in robots {
        // Each robot stands at its own origin; a second one stands beside
        // the first, not on top of it.
        let base = Frame {
            at: [offset, 0.0, 0.0],
            rot: I3,
        };
        let mut todo: Vec<(&Id, Frame)> = graph
            .nodes
            .iter()
            .filter(|n| {
                n.kind.as_str() == "link"
                    && n.parent.as_ref() == Some(&robot.id)
                    && !moved.contains(&n.id)
            })
            .map(|n| (&n.id, base))
            .collect();
        let start = parts.len();
        while let Some((link, frame)) = todo.pop() {
            if frames.insert(link, frame).is_some() {
                continue; // A loop in the file: place a link once.
            }
            for e in carries.get(link).map_or(&[][..], Vec::as_slice) {
                let Some(joint) = nodes.get(&e.to) else {
                    continue;
                };
                let mount = frame.then(vec3(e, "origin_xyz"), &rpy(vec3(e, "origin_rpy")));
                frames.insert(&joint.id, mount);
                // A pose turns or slides the joint by its value.
                let q = options.pose.get(&joint.id).copied().unwrap_or(0.0);
                let after = match joint.attrs.text("type") {
                    Some("revolute" | "continuous") => mount.then([0.0; 3], &about(axis(joint), q)),
                    Some("prismatic") => {
                        let a = axis(joint);
                        mount.then([a[0] * q, a[1] * q, a[2] * q], &I3)
                    }
                    _ => mount,
                };
                if let Some(next) = moves.get(&joint.id) {
                    todo.push((next, after));
                }
            }
        }
        // Everything inside the robot, at any depth, in ID order.
        let mut inside: Vec<&Node> = graph
            .nodes
            .iter()
            .filter(|n| n.id != robot.id && graph.root_of(&n.id) == &robot.id)
            .filter(|n| !hidden.contains(&n.id))
            .collect();
        inside.sort_by(|a, b| a.id.cmp(&b.id));
        for n in inside {
            // A part with no frame of its own (a sensor) sits on its parent's.
            let frame = frames
                .get(&n.id)
                .or_else(|| n.parent.as_ref().and_then(|p| frames.get(p)))
                .copied()
                .unwrap_or(base);
            let (drawn, half) = match &n.shape {
                Some(s) => (
                    frame.then(s.xyz.unwrap_or([0.0; 3]), &rpy(s.rpy.unwrap_or([0.0; 3]))),
                    s.half_extent().unwrap_or([MARK / 2.0; 3]),
                ),
                None => (frame, [MARK / 2.0; 3]),
            };
            // A link with no shape to draw (none, or a mesh, which is never
            // opened) is a bone: a bar to each joint it carries.
            let drawable = n.shape.as_ref().is_some_and(|s| s.half_extent().is_some());
            let reach: Vec<V3> = if drawable {
                Vec::new()
            } else {
                let ends: Vec<V3> = carries
                    .get(&n.id)
                    .map_or(&[][..], Vec::as_slice)
                    .iter()
                    .filter_map(|e| frames.get(&e.to))
                    .map(|f| f.at)
                    .filter(|at| {
                        (0..3)
                            .map(|i| (at[i] - frame.at[i]).powi(2))
                            .sum::<f64>()
                            .sqrt()
                            >= 0.001
                    })
                    .collect();
                ends
            };
            let outline = if reach.is_empty() {
                side_outline(&drawn, half)
            } else {
                bone_outline(frame.at, &reach, MARK / 2.0)
            };
            // In whole units and sorted, so the order never hangs on a
            // rounding error.
            let mut bones: Vec<[i32; 3]> = reach
                .iter()
                .map(|p| [mm(p[0]), mm(p[1]), mm(p[2])])
                .collect();
            bones.sort();
            bones.dedup();
            parts.push(Placed {
                id: n.id.clone(),
                kind: n.kind,
                archetype: n.kind.archetype(),
                slot: Slot::Inside,
                region: n.parent.as_ref().unwrap_or(&robot.id).to_string(),
                rect: bounds(&outline),
                outline,
                bones,
                pinned: false,
                pose: Some(Pose {
                    at: [mm(frame.at[0]), mm(frame.at[1]), mm(frame.at[2])],
                    rot: quat(&frame.rot),
                }),
            });
        }
        let around = parts[start..]
            .iter()
            .map(|p| p.rect)
            .reduce(|a, b| a.union(&b))
            .unwrap_or_else(|| bounds(&side_outline(&base, [MARK / 2.0; 3])));
        // The robot itself is the box around its parts, with a margin.
        let pad = 20;
        let rect = Rect::new(
            around.x - pad,
            around.y - pad,
            around.w + 2 * pad,
            around.h + 2 * pad,
        );
        parts.push(Placed {
            id: robot.id.clone(),
            kind: robot.kind,
            archetype: robot.kind.archetype(),
            slot: Slot::Lot,
            region: String::new(),
            rect,
            outline: Vec::new(),
            bones: Vec::new(),
            pinned: false,
            pose: Some(Pose {
                at: [mm(base.at[0]), 0, 0],
                rot: quat(&I3),
            }),
        });
        offset = f64::from(rect.right()) / 1000.0 + 0.3;
    }
    let width = parts.iter().map(|p| p.rect.right()).max().unwrap_or(0);
    Layout {
        schema: SCHEMA_VERSION,
        projection: Projection::Body,
        width,
        bounds: Rect::default(),
        regions: Vec::new(),
        parts,
        warnings: Vec::new(),
        unit: Some("mm".into()),
    }
    .finish()
}
