//! E15.10: a robot read from a URDF file, through the robot profile.

use rosetta_extract::extract_repo;
use rosetta_ir::{EdgeKind, Graph, Id, Kind, Source};
use std::path::Path;

fn id(s: &str) -> Id {
    Id::parse(s).unwrap()
}

fn heron() -> (Graph, Vec<String>) {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/robot-arm/repo");
    let x = extract_repo(&repo, None, &[]).unwrap();
    let warnings = x.warnings.iter().map(|w| w.message.clone()).collect();
    (x.graph, warnings)
}

#[test]
fn a_urdf_becomes_a_robot_with_links_and_joints_inside_it() {
    let (g, warnings) = heron();
    g.validate().unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let count = |k: &str| g.nodes.iter().filter(|n| n.kind.as_str() == k).count();
    assert_eq!(
        (
            count("robot"),
            count("link"),
            count("joint"),
            count("sensor")
        ),
        (1, 10, 9, 1)
    );
    assert!(g.nodes.iter().all(|n| n.kind.profile() == "robot"));

    let robot = id("robot:heron");
    for n in g
        .nodes
        .iter()
        .filter(|n| matches!(n.kind.as_str(), "link" | "joint"))
    {
        assert_eq!(n.parent.as_ref(), Some(&robot), "{}", n.id);
        assert_eq!(n.domain, g.node(&robot).unwrap().domain, "{}", n.id);
    }
    // A sensor is inside its link: three levels.
    let cam = id("sensor:heron/wrist-camera");
    assert_eq!(
        g.node(&cam).unwrap().parent,
        Some(id("link:heron/camera-link"))
    );
    assert_eq!(g.depth_of(&cam), 3);
    assert_eq!(
        g.node(&cam).unwrap().attrs.text("update_rate"),
        Some("30 Hz")
    );
}

#[test]
fn limits_and_masses_are_quantities_with_units() {
    let (g, _) = heron();
    let attr = |part: &str, key: &str| {
        g.node(&id(part))
            .unwrap()
            .attrs
            .text(key)
            .map(str::to_string)
    };
    assert_eq!(
        attr("link:heron/forearm-link", "mass").as_deref(),
        Some("2.3 kg")
    );
    assert_eq!(
        attr("joint:heron/elbow", "effort").as_deref(),
        Some("80 N·m")
    );
    assert_eq!(
        attr("joint:heron/elbow", "upper").as_deref(),
        Some("2.7925 rad")
    );
    assert_eq!(
        attr("joint:heron/elbow", "type").as_deref(),
        Some("revolute")
    );
    // A sliding joint is limited in metres and newtons.
    assert_eq!(
        attr("joint:heron/finger-left-slide", "upper").as_deref(),
        Some("0.035 m")
    );
    assert_eq!(
        attr("joint:heron/finger-left-slide", "effort").as_deref(),
        Some("40 N")
    );
    assert_eq!(
        attr("joint:heron/finger-right-slide", "mimics").as_deref(),
        Some("finger_left_slide")
    );
    // A continuous joint has no range.
    assert_eq!(attr("joint:heron/wrist-roll", "upper"), None);
    assert_eq!(
        attr("joint:heron/flange-mount", "type").as_deref(),
        Some("fixed")
    );
    for n in &g.nodes {
        for (k, v) in n
            .attrs
            .iter()
            .filter(|(k, _)| ["mass", "effort", "upper", "lower", "velocity"].contains(&k.as_str()))
        {
            assert!(v.quantity().is_some(), "{} {k} = {v}", n.id);
        }
    }
}

#[test]
fn the_chain_runs_link_carries_joint_moves_link() {
    let (g, _) = heron();
    let (carries, moves) = (
        EdgeKind::parse("carries").unwrap(),
        EdgeKind::parse("moves").unwrap(),
    );
    assert!(carries.is_flow() && moves.is_flow());
    let has = |from: &str, kind: EdgeKind, to: &str| {
        g.edges
            .iter()
            .find(|e| e.from == id(from) && e.kind == kind && e.to == id(to))
    };
    let mount = has("link:heron/upper-arm-link", carries, "joint:heron/elbow").unwrap();
    assert_eq!(mount.attrs.text("origin_xyz"), Some("0 -0.01 0.42"));
    assert_eq!(mount.attrs.text("origin_rpy"), Some("0 0 0"));
    assert!(has("joint:heron/elbow", moves, "link:heron/forearm-link").is_some());
    assert_eq!(g.edges.iter().filter(|e| e.kind == carries).count(), 9);
    assert_eq!(g.edges.iter().filter(|e| e.kind == moves).count(), 9);
    // From the base, the chain reaches the fingers.
    let mut seen = vec![id("link:heron/base-link")];
    let mut i = 0;
    while i < seen.len() {
        let next: Vec<Id> = g
            .edges
            .iter()
            .filter(|e| e.from == seen[i])
            .map(|e| e.to.clone())
            .collect();
        for n in next {
            if !seen.contains(&n) {
                seen.push(n);
            }
        }
        i += 1;
    }
    assert_eq!(seen.len(), 19, "every link and joint hangs off the base");
}

#[test]
fn evidence_gives_the_line_and_the_xml_path() {
    let (g, _) = heron();
    let elbow = g.node(&id("joint:heron/elbow")).unwrap();
    assert_eq!(elbow.kind, Kind::parse("joint").unwrap());
    let p = &elbow.provenance[0];
    assert_eq!(p.source, Source::Declared);
    assert_eq!(p.by.as_deref(), Some("urdf"));
    let ev = &p.evidence[0];
    assert_eq!(ev.file, "urdf/heron.urdf");
    assert_eq!(
        ev.anchor.as_ref().unwrap().path.as_deref(),
        Some("robot/joint[@name='elbow']")
    );
    let src = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/robot-arm/repo/urdf/heron.urdf"),
    )
    .unwrap();
    let line = src.lines().nth(ev.line.unwrap() as usize - 1).unwrap();
    assert!(line.contains(r#"<joint name="elbow""#), "{line}");
}

#[test]
fn xacro_and_broken_files_are_reported_not_guessed() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    std::fs::create_dir_all(d.join(".rosetta")).unwrap();
    std::fs::write(
        d.join(".rosetta/atlas.toml"),
        "schema = 1\n[product]\nname = \"x\"\nprofiles = [\"robot\"]\n",
    )
    .unwrap();
    std::fs::write(d.join("arm.urdf.xacro"), "<robot/>").unwrap();
    let x = extract_repo(d, None, &[]).unwrap();
    assert!(x.graph.nodes.is_empty());
    assert!(
        x.warnings
            .iter()
            .any(|w| w.message.contains("run `xacro` and save the result")),
        "{:?}",
        x.warnings
    );

    std::fs::write(
        d.join("arm.urdf"),
        "<robot name=\"a\" xmlns:xacro=\"http://ros.org/wiki/xacro\"><xacro:arg name=\"n\"/><link name=\"l\"/></robot>",
    )
    .unwrap();
    std::fs::write(d.join("bad.urdf"), "<robot name=\"b\"><link></robot>").unwrap();
    let x = extract_repo(d, None, &[]).unwrap();
    assert!(
        x.graph.nodes.is_empty(),
        "nothing is drawn from a file that is not plain URDF"
    );
    assert!(
        x.warnings
            .iter()
            .any(|w| w.message.contains("still has xacro macros"))
    );
    assert!(
        x.warnings
            .iter()
            .any(|w| w.file == "bad.urdf" && w.message.contains("not well-formed XML"))
    );
}

#[test]
fn a_software_repo_does_not_read_urdf() {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::write(
        tmp.path().join("arm.urdf"),
        "<robot name=\"a\"><link name=\"l\"/></robot>",
    )
    .unwrap();
    let x = extract_repo(tmp.path(), None, &[]).unwrap();
    assert!(x.graph.nodes.is_empty());
}

#[test]
fn named_poses_come_from_the_srdf_as_variants() {
    let (g, warnings) = heron();
    assert!(warnings.is_empty(), "{warnings:?}");
    let names: Vec<&str> = g.variants.iter().map(|v| v.name.as_str()).collect();
    assert_eq!(names, ["home", "open", "reach"]);
    assert!(g.variants.iter().all(|v| v.axis == "pose"));
    let reach = g.variants.iter().find(|v| v.name == "reach").unwrap();
    assert_eq!(reach.id, id("pose:heron/reach"));
    assert_eq!(reach.set[&id("joint:heron/elbow")]["position"], "1.2 rad");
    // A sliding joint's position is a length.
    let open = g.variants.iter().find(|v| v.name == "open").unwrap();
    assert_eq!(
        open.set[&id("joint:heron/finger-left-slide")]["position"],
        "0.035 m"
    );
    let ev = &reach.provenance[0].evidence[0];
    assert_eq!(ev.file, "urdf/heron.srdf");
    assert_eq!(
        ev.anchor.as_ref().unwrap().path.as_deref(),
        Some("robot/group_state[@name='reach']")
    );
}
