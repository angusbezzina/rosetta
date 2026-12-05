//! Robots from URDF files (E15.10, `docs/extractors/urdf.md`).
//!
//! A URDF file is XML naming a robot, its links (rigid bodies) and its
//! joints (each joining a parent link to a child link):
//!
//! | URDF | On the map |
//! |---|---|
//! | `<robot name>` | part `robot:<name>`, the root |
//! | `<link>` | part `link:<robot>/<link>`, inside the robot |
//! | `<joint>` | part `joint:<robot>/<joint>`, inside the robot |
//! | a joint's parent and child | `parent link —carries→ joint —moves→ child link` |
//! | `<origin>`, `<axis>` | attributes on the `carries` connection and the joint |
//! | `<limit>`, `<mass>` | quantities: `"150 N·m"`, `"3.14 rad/s"`, `"2.275 kg"` |
//! | a link's `<visual>` geometry | the link's shape; a mesh by reference |
//! | `<gazebo reference><sensor>` | part `sensor:<robot>/<name>`, inside its link |
//!
//! Only plain `.urdf` is read. A `.xacro` file with no `.urdf` beside it is
//! reported: run `xacro` and save the result. Meshes are never opened.

use crate::{At, Context, ExtractError, Extractor, Fragment, WarningCode};
use rosetta_ir::{EdgeKind, Form, Id, Kind, Shape, Source, slugify};
use roxmltree::{Document, Node};

pub struct Urdf;

fn at(file: &str, doc: &Document, n: Node, path: &str) -> At {
    At::new(file, Some(doc.text_pos_at(n.range().start).row)).path(path)
}

fn child<'a>(n: Node<'a, 'a>, tag: &str) -> Option<Node<'a, 'a>> {
    n.children().find(|c| c.has_tag_name(tag))
}

/// A number as URDF writes it, trimmed of trailing zeros: `2.2750` is
/// `2.275`. `None` when it is not a finite number.
fn num(s: &str) -> Option<String> {
    let v: f64 = s.trim().parse().ok()?;
    v.is_finite().then(|| {
        let t = format!("{v:.6}");
        let t = t.trim_end_matches('0').trim_end_matches('.');
        if t == "-0" { "0".into() } else { t.to_string() }
    })
}

/// Three numbers, such as an `xyz` or `rpy` attribute, tidied.
fn triple(s: &str) -> Option<String> {
    let v: Vec<String> = s.split_whitespace().filter_map(num).collect();
    (v.len() == 3).then(|| v.join(" "))
}

/// Three numbers as values.
fn vec3(s: &str) -> Option<[f64; 3]> {
    let v: Vec<f64> = s
        .split_whitespace()
        .filter_map(|x| x.parse::<f64>().ok().filter(|v| v.is_finite()))
        .collect();
    (v.len() == 3).then(|| [v[0], v[1], v[2]])
}

/// A link's shape: its first `<visual>`, else its first `<collision>`.
fn shape(link: Node) -> Option<Shape> {
    let holder = child(link, "visual").or_else(|| child(link, "collision"))?;
    let g = child(holder, "geometry")?
        .children()
        .find(Node::is_element)?;
    let f = |a: &str| {
        g.attribute(a)
            .and_then(|v| v.trim().parse::<f64>().ok())
            .filter(|v| v.is_finite())
    };
    let form = match g.tag_name().name() {
        "box" => Form::Box {
            size: g.attribute("size").and_then(vec3)?,
        },
        "cylinder" => Form::Cylinder {
            r: f("radius")?,
            l: f("length")?,
        },
        "sphere" => Form::Sphere { r: f("radius")? },
        "mesh" => Form::Mesh {
            file: g.attribute("filename")?.to_string(),
            scale: g.attribute("scale").and_then(vec3),
        },
        _ => return None,
    };
    let origin = child(holder, "origin");
    let zero = |v: &[f64; 3]| v.iter().all(|x| *x == 0.0);
    Some(Shape {
        form,
        xyz: origin
            .and_then(|o| o.attribute("xyz"))
            .and_then(vec3)
            .filter(|v| !zero(v)),
        rpy: origin
            .and_then(|o| o.attribute("rpy"))
            .and_then(vec3)
            .filter(|v| !zero(v)),
    })
}

fn part_id(family: &str, robot: &str, name: &str) -> Option<Id> {
    let slug = slugify(name);
    (!slug.is_empty())
        .then(|| Id::parse(&format!("{family}:{robot}/{slug}")).ok())
        .flatten()
}

fn robot(f: &mut Fragment, file: &str, doc: &Document) {
    let root = doc.root_element();
    if !root.has_tag_name("robot") {
        return;
    }
    let name = root.attribute("name").unwrap_or("robot");
    let slug = slugify(name);
    let (Some(kind), Ok(rid)) = (Kind::parse("robot"), Id::parse(&format!("robot:{slug}"))) else {
        return;
    };
    let (Some(link_kind), Some(joint_kind), Some(sensor_kind)) = (
        Kind::parse("link"),
        Kind::parse("joint"),
        Kind::parse("sensor"),
    ) else {
        return;
    };
    let (Some(carries), Some(moves)) = (EdgeKind::parse("carries"), EdgeKind::parse("moves"))
    else {
        return;
    };
    let dir = crate::files::parent(file).to_string();
    let n = f.node(
        rid.clone(),
        kind,
        name,
        Source::Declared,
        &at(file, doc, root, "robot"),
    );
    n.path = Some(dir);

    for l in root.children().filter(|c| c.has_tag_name("link")) {
        let Some(lname) = l.attribute("name") else {
            continue;
        };
        let Some(id) = part_id("link", &slug, lname) else {
            continue;
        };
        let here = at(file, doc, l, &format!("robot/link[@name='{lname}']"));
        let n = f.node(id, link_kind, lname, Source::Declared, &here);
        n.parent = Some(rid.clone());
        n.shape = shape(l);
        if let Some(m) = child(l, "inertial")
            .and_then(|i| child(i, "mass"))
            .and_then(|m| m.attribute("value"))
            .and_then(num)
        {
            n.attrs.insert("mass".into(), format!("{m} kg"));
        }
    }

    for j in root.children().filter(|c| c.has_tag_name("joint")) {
        let Some(jname) = j.attribute("name") else {
            continue;
        };
        let Some(id) = part_id("joint", &slug, jname) else {
            continue;
        };
        let path = format!("robot/joint[@name='{jname}']");
        let here = at(file, doc, j, &path);
        let ty = j.attribute("type").unwrap_or("fixed");
        // A sliding joint is limited in metres and newtons; a turning one
        // in radians and newton metres.
        let (pos, force, speed) = if ty == "prismatic" {
            ("m", "N", "m/s")
        } else {
            ("rad", "N·m", "rad/s")
        };
        let n = f.node(id.clone(), joint_kind, jname, Source::Declared, &here);
        n.parent = Some(rid.clone());
        n.attrs.insert("type".into(), ty);
        if let Some(a) = child(j, "axis")
            .and_then(|a| a.attribute("xyz"))
            .and_then(triple)
        {
            n.attrs.insert("axis".into(), a);
        }
        if let Some(lim) = child(j, "limit") {
            for (attr, key, unit) in [
                ("lower", "lower", pos),
                ("upper", "upper", pos),
                ("effort", "effort", force),
                ("velocity", "velocity", speed),
            ] {
                // A continuous joint has no range, whatever the file says.
                if ty == "continuous" && (attr == "lower" || attr == "upper") {
                    continue;
                }
                if let Some(v) = lim.attribute(attr).and_then(num) {
                    n.attrs.insert(key.into(), format!("{v} {unit}"));
                }
            }
        }
        if let Some(m) = child(j, "mimic").and_then(|m| m.attribute("joint")) {
            n.attrs.insert("mimics".into(), m);
        }
        let end = |tag: &str| {
            child(j, tag)
                .and_then(|c| c.attribute("link"))
                .and_then(|l| part_id("link", &slug, l))
                .filter(|l| f.has(l))
        };
        let (parent, kid) = (end("parent"), end("child"));
        if let Some(p) = parent {
            let e = f.edge(&p, carries, &id, Source::Declared, &here);
            if let Some(o) = child(j, "origin") {
                if let Some(xyz) = o.attribute("xyz").and_then(triple) {
                    e.attrs.insert("origin_xyz".into(), xyz);
                }
                if let Some(rpy) = o.attribute("rpy").and_then(triple) {
                    e.attrs.insert("origin_rpy".into(), rpy);
                }
            }
        } else {
            f.warn(
                WarningCode::Unparsed,
                &here,
                format!("joint `{jname}` names no parent link in this file"),
            );
        }
        if let Some(k) = kid {
            f.edge(&id, moves, &k, Source::Declared, &here);
        } else {
            f.warn(
                WarningCode::Unparsed,
                &here,
                format!("joint `{jname}` names no child link in this file"),
            );
        }
    }

    // Gazebo's extension is where a URDF names its sensors.
    for g in root.children().filter(|c| c.has_tag_name("gazebo")) {
        let Some(link) = g
            .attribute("reference")
            .and_then(|l| part_id("link", &slug, l))
            .filter(|l| f.has(l))
        else {
            continue;
        };
        for s in g.children().filter(|c| c.has_tag_name("sensor")) {
            let Some(sname) = s.attribute("name") else {
                continue;
            };
            let Some(id) = part_id("sensor", &slug, sname) else {
                continue;
            };
            let here = at(
                file,
                doc,
                s,
                &format!("robot/gazebo/sensor[@name='{sname}']"),
            );
            let n = f.node(id, sensor_kind, sname, Source::Declared, &here);
            n.parent = Some(link.clone());
            if let Some(t) = s.attribute("type") {
                n.attrs.insert("type".into(), t);
            }
            if let Some(r) = child(s, "update_rate").and_then(|r| r.text()).and_then(num) {
                n.attrs.insert("update_rate".into(), format!("{r} Hz"));
            }
        }
    }
}

/// Named poses from an SRDF file (MoveIt's `group_state`): each is a
/// variant on the `pose` axis that sets joint positions. A joint this
/// repo's URDF does not define is skipped.
fn poses(f: &mut Fragment, file: &str, doc: &Document) {
    let root = doc.root_element();
    if !root.has_tag_name("robot") {
        return;
    }
    let slug = slugify(root.attribute("name").unwrap_or("robot"));
    for gs in root.children().filter(|c| c.has_tag_name("group_state")) {
        let Some(name) = gs.attribute("name") else {
            continue;
        };
        let Some(id) = part_id("pose", &slug, name) else {
            continue;
        };
        let here = at(file, doc, gs, &format!("robot/group_state[@name='{name}']"));
        let mut set = Vec::new();
        for j in gs.children().filter(|c| c.has_tag_name("joint")) {
            let (Some(jname), Some(v)) = (j.attribute("name"), j.attribute("value").and_then(num))
            else {
                continue;
            };
            let Some(jid) = part_id("joint", &slug, jname) else {
                continue;
            };
            let Some(joint) = f.graph.nodes.iter().find(|n| n.id == jid) else {
                f.warn(
                    WarningCode::Unparsed,
                    &here,
                    format!("pose `{name}` sets joint `{jname}`, which no URDF here defines"),
                );
                continue;
            };
            let unit = if joint.attrs.text("type") == Some("prismatic") {
                "m"
            } else {
                "rad"
            };
            set.push((jid, format!("{v} {unit}")));
        }
        let v = f.environment(id, name, Source::Declared, &here);
        for (jid, value) in set {
            v.set
                .entry(jid)
                .or_default()
                .insert("position".into(), value);
        }
    }
}

impl Extractor for Urdf {
    fn name(&self) -> &'static str {
        "urdf"
    }

    fn extract(&self, cx: &Context) -> Result<Fragment, ExtractError> {
        let mut f = cx.fragment(self.name());
        let files: Vec<String> = cx.files.ending(".urdf").map(str::to_string).collect();
        for file in &files {
            let Ok(src) = cx.files.read(file) else {
                continue;
            };
            match Document::parse(&src) {
                Ok(doc) => {
                    // xacro left in a `.urdf` means it was not expanded.
                    let macros = doc.descendants().any(|n| {
                        n.tag_name()
                            .namespace()
                            .is_some_and(|ns| ns.contains("xacro"))
                    });
                    if macros {
                        f.warn(
                            WarningCode::Unparsed,
                            &At::new(file, None),
                            "this URDF still has xacro macros: run `xacro` on it and save the result",
                        );
                        continue;
                    }
                    robot(&mut f, file, &doc);
                }
                Err(e) => f.warn(
                    WarningCode::Unparsed,
                    &At::new(file, Some(e.pos().row)),
                    format!("not well-formed XML: {e}"),
                ),
            }
        }
        let srdf: Vec<String> = cx.files.ending(".srdf").map(str::to_string).collect();
        for file in &srdf {
            let Ok(src) = cx.files.read(file) else {
                continue;
            };
            match Document::parse(&src) {
                Ok(doc) => poses(&mut f, file, &doc),
                Err(e) => f.warn(
                    WarningCode::Unparsed,
                    &At::new(file, Some(e.pos().row)),
                    format!("not well-formed XML: {e}"),
                ),
            }
        }
        if files.is_empty() {
            for x in cx.files.ending(".xacro").take(1) {
                f.warn(
                    WarningCode::Unparsed,
                    &At::new(x, None),
                    "xacro is not read: run `xacro` and save the result as a `.urdf` file beside it",
                );
            }
        }
        Ok(f)
    }
}
