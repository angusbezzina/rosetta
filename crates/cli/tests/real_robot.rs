//! A real robot (the UR5), scored against `fixtures/ur5-real/truth.toml`.
//! The file is not in this repo: `scripts/real-robot.sh` downloads it and
//! sets `ROSETTA_REAL_UR5` to its directory. Without that this passes
//! without running, so `cargo test` needs no network.

use rosetta_check::{eval, truth};
use rosetta_ir::{Form, Graph, Id};
use rosetta_layout::{Options, body};
use std::path::{Path, PathBuf};

fn id(s: &str) -> Id {
    Id::parse(s).unwrap()
}

fn ur5() -> Option<Graph> {
    let dir = PathBuf::from(std::env::var("ROSETTA_REAL_UR5").ok()?);
    let x = rosetta_extract::extract_repo(&dir, None, &[]).unwrap();
    assert!(x.warnings.is_empty(), "{:?}", x.warnings);
    Some(x.graph)
}

#[test]
fn every_part_and_connection_is_found_and_nothing_else() {
    let Some(g) = ur5() else { return };
    g.validate().unwrap();
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/ur5-real/truth.toml");
    let t = truth::load(&path).unwrap_or_else(|e| panic!("{e:?}"));
    let s = eval::score(&g, &t.value, None);
    assert!(s.missing_nodes.is_empty(), "{s}");
    assert_eq!(s.edge_precision.value(), 1.0, "{s}");
    assert_eq!(s.edge_recall.value(), 1.0, "{s}");
    assert_eq!(
        g.nodes.len(),
        t.value.nodes.len(),
        "no part the truth lacks"
    );
    assert_eq!(g.edges.len(), t.value.edges.len());
    assert!(
        g.nodes
            .iter()
            .all(|n| n.id == id("robot:ur5") || n.parent == Some(id("robot:ur5")))
    );
}

#[test]
fn limits_masses_and_shapes_are_the_files_own() {
    let Some(g) = ur5() else { return };
    let attr = |p: &str, k: &str| g.node(&id(p)).unwrap().attrs.text(k).map(str::to_string);
    assert_eq!(
        attr("joint:ur5/shoulder-pan-joint", "effort").as_deref(),
        Some("150 N·m")
    );
    assert_eq!(
        attr("joint:ur5/wrist-3-joint", "effort").as_deref(),
        Some("28 N·m")
    );
    assert_eq!(
        attr("joint:ur5/elbow-joint", "upper").as_deref(),
        Some("3.141593 rad")
    );
    assert_eq!(
        attr("joint:ur5/elbow-joint", "type").as_deref(),
        Some("revolute")
    );
    assert_eq!(
        attr("joint:ur5/world-joint", "type").as_deref(),
        Some("fixed")
    );
    assert_eq!(
        attr("link:ur5/upper-arm-link", "mass").as_deref(),
        Some("8.393 kg")
    );
    // A joint named inside a <transmission> is not a second joint.
    assert_eq!(
        g.nodes
            .iter()
            .filter(|n| n.kind.as_str() == "joint")
            .count(),
        10
    );
    // Real links are meshes, named and never opened.
    let Form::Mesh { file, .. } = &g
        .node(&id("link:ur5/forearm-link"))
        .unwrap()
        .shape
        .as_ref()
        .unwrap()
        .form
    else {
        panic!("the forearm is a mesh")
    };
    assert!(file.ends_with("visual/forearm.dae"), "{file}");
    assert!(g.node(&id("link:ur5/world")).unwrap().shape.is_none());
}

#[test]
fn the_body_matches_the_ur5s_published_dimensions() {
    let Some(g) = ur5() else { return };
    let l = body(&g, &Options::default()).unwrap();
    let at = |p: &str| l.part(&id(p)).unwrap().pose.as_ref().unwrap().at;
    // The chain starts at a `world` link, not at the base.
    assert_eq!(at("link:ur5/world"), [0, 0, 0]);
    assert_eq!(at("link:ur5/shoulder-link"), [0, 0, 89]);
    // At the zero pose the arm lies along x: 425 mm of upper arm, then
    // 392.25 mm of forearm.
    assert_eq!(at("link:ur5/forearm-link"), [425, 16, 89]);
    assert_eq!(at("link:ur5/wrist-1-link"), [817, 16, 89]);
    assert_eq!(at("link:ur5/tool0"), [817, 191, -5]);
    assert_eq!(l.parts.len(), g.nodes.len());
    // Its links are meshes, so each is a bone to the joint it carries: the
    // upper arm runs from the shoulder to the elbow.
    let upper = l.part(&id("link:ur5/upper-arm-link")).unwrap();
    assert_eq!(upper.pose.as_ref().unwrap().at, [0, 136, 89]);
    assert_eq!(upper.bones, [[425, 16, 89]]);
    assert_eq!((upper.rect.x, upper.rect.w, upper.rect.h), (0, 425, 40));
    let forearm = l.part(&id("link:ur5/forearm-link")).unwrap();
    assert_eq!(forearm.bones, [[817, 16, 89]]);
    let boned = l.parts.iter().filter(|p| !p.bones.is_empty()).count();
    assert_eq!(boned, 7, "the seven links of the arm, base to wrist");
    // Turning the shoulder a quarter swings the flange round the base axis.
    let mut o = Options::default();
    o.pose.insert(
        id("joint:ur5/shoulder-pan-joint"),
        std::f64::consts::FRAC_PI_2,
    );
    let turned = body(&g, &o).unwrap();
    let t = turned
        .part(&id("link:ur5/tool0"))
        .unwrap()
        .pose
        .as_ref()
        .unwrap()
        .at;
    assert_eq!(t, [-191, 817, -5]);
}
