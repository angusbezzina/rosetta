//! Given placement (E15.4): a robot's body, placed by the file's own
//! numbers.

use rosetta_ir::{Form, Graph, Id};
use rosetta_layout::{Layout, Options, Projection, Slot, body, logical, poses};
use std::path::Path;

fn id(s: &str) -> Id {
    Id::parse(s).unwrap()
}

fn heron() -> Graph {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/robot-arm/repo");
    rosetta_extract::extract_repo(&repo, None, &[])
        .unwrap()
        .graph
}

fn at(l: &Layout, part: &str) -> [i32; 3] {
    l.part(&id(part)).unwrap().pose.as_ref().unwrap().at
}

#[test]
fn links_carry_the_shapes_the_file_gives() {
    let g = heron();
    let shape = |p: &str| g.node(&id(p)).unwrap().shape.clone().unwrap();
    assert_eq!(
        shape("link:heron/forearm-link").form,
        Form::Box {
            size: [0.07, 0.07, 0.38]
        }
    );
    assert_eq!(shape("link:heron/forearm-link").xyz, Some([0.0, 0.0, 0.19]));
    assert_eq!(
        shape("link:heron/base-link").form,
        Form::Cylinder { r: 0.09, l: 0.10 }
    );
    assert!(g.node(&id("joint:heron/elbow")).unwrap().shape.is_none());
    // The shape survives JSON.
    assert_eq!(Graph::from_json(&g.to_json()).unwrap(), g);
}

#[test]
fn the_body_is_placed_by_the_chain_of_joint_origins() {
    let g = heron();
    let l = body(&g, &Options::default()).unwrap();
    assert_eq!(l.projection, Projection::Body);
    assert_eq!(l.unit.as_deref(), Some("mm"));
    assert_eq!(l.parts.len(), g.nodes.len());
    assert_eq!(
        l,
        body(&g, &Options::default()).unwrap(),
        "a pure function of the source"
    );
    // The base is at the origin; the shoulder 100 mm above it.
    assert_eq!(at(&l, "link:heron/base-link"), [0, 0, 0]);
    assert_eq!(at(&l, "link:heron/shoulder-link"), [0, 0, 100]);
    // The shoulder-lift origin tips the arm over (rpy 0 1.5708 0): the
    // elbow is 420 mm along x, not above.
    assert_eq!(at(&l, "joint:heron/elbow"), [420, 70, 180]);
    assert_eq!(at(&l, "link:heron/wrist-link"), [800, 70, 180]);
    // The forearm's 70 x 70 x 380 mm box, seen from the side.
    let r = l.part(&id("link:heron/forearm-link")).unwrap().rect;
    assert_eq!((r.x, r.w, r.h), (420, 380, 70));
    // A sensor has no frame of its own: it sits on its link.
    assert_eq!(
        at(&l, "sensor:heron/wrist-camera"),
        at(&l, "link:heron/camera-link")
    );
    for p in &l.parts {
        let q = p.pose.as_ref().unwrap().rot;
        let n = q.iter().map(|v| v * v).sum::<f64>().sqrt();
        assert!((n - 1.0).abs() < 1e-4, "{}: {q:?}", p.id);
        assert!(p.rect.w >= 1 && p.rect.h >= 1);
    }
    // The robot is the frame around its parts.
    let robot = l.part(&id("robot:heron")).unwrap();
    assert_eq!(robot.slot, Slot::Lot);
    for p in l.parts.iter().filter(|p| p.id != robot.id) {
        assert_eq!(p.slot, Slot::Inside);
        assert!(robot.rect.contains(&p.rect), "{}", p.id);
    }
    assert_eq!(l.bounds, robot.rect);
}

#[test]
fn a_pose_turns_and_slides_joints_and_moves_only_what_hangs_off_them() {
    let g = heron();
    let rest = body(&g, &Options::default()).unwrap();
    let mut o = Options::default();
    o.pose
        .insert(id("joint:heron/elbow"), std::f64::consts::FRAC_PI_2);
    o.pose.insert(id("joint:heron/finger-left-slide"), 0.02);
    let posed = body(&g, &o).unwrap();
    // Upstream of the elbow nothing moves.
    for p in [
        "link:heron/base-link",
        "link:heron/upper-arm-link",
        "joint:heron/elbow",
    ] {
        assert_eq!(rest.part(&id(p)), posed.part(&id(p)), "{p}");
    }
    // The forearm turns a quarter about the elbow, so the wrist is no
    // longer 380 mm further along x.
    let (a, b) = (
        at(&rest, "link:heron/wrist-link"),
        at(&posed, "link:heron/wrist-link"),
    );
    assert_eq!(a, [800, 70, 180]);
    assert_eq!(b[0], 420, "the wrist is now in line with the elbow in x");
    assert_eq!((b[2] - 180).abs(), 380, "and 380 mm away in z");
    // The finger slides 20 mm along its axis, relative to the gripper.
    let rel = |l: &Layout| {
        let (f, gb) = (
            at(l, "link:heron/finger-left"),
            at(l, "link:heron/gripper-base"),
        );
        (((f[0] - gb[0]).pow(2) + (f[1] - gb[1]).pow(2) + (f[2] - gb[2]).pow(2)) as f64).sqrt()
    };
    let (r0, r1) = (rel(&rest), rel(&posed));
    assert!((r1 - r0).abs() > 5.0, "{r0} -> {r1}");
}

#[test]
fn software_has_no_body_and_a_robot_still_has_its_structure() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/small-product/repo");
    let sw = rosetta_extract::extract_repo(&repo, None, &[])
        .unwrap()
        .graph;
    assert!(body(&sw, &Options::default()).is_none());
    let g = heron();
    let l = logical(&g, &Options::default(), None);
    assert!(l.unit.is_none());
    assert!(l.parts.iter().all(|p| p.pose.is_none()));
}

#[test]
fn each_named_pose_has_a_layout_and_a_tilted_link_a_tilted_outline() {
    let g = heron();
    let o = Options::default();
    let rest = body(&g, &o).unwrap();
    let all = poses(&g, &o);
    assert_eq!(
        all.keys().map(String::as_str).collect::<Vec<_>>(),
        ["pose:heron/home", "pose:heron/open", "pose:heron/reach"]
    );
    // At rest the forearm lies along x: its outline is its rectangle.
    let flat = rest.part(&id("link:heron/forearm-link")).unwrap();
    assert_eq!(flat.outline.len(), 4);
    assert_eq!(i64::from(flat.rect.w) * i64::from(flat.rect.h), 380 * 70);
    // Reaching, it is tilted: still a 380 x 70 mm quadrilateral, inside a
    // much larger bounding rectangle.
    let tilted = all["pose:heron/reach"]
        .part(&id("link:heron/forearm-link"))
        .unwrap();
    assert_eq!(tilted.outline.len(), 4);
    let area: i64 = (0..4)
        .map(|i| {
            let (a, b) = (tilted.outline[i], tilted.outline[(i + 1) % 4]);
            i64::from(a[0]) * i64::from(b[1]) - i64::from(b[0]) * i64::from(a[1])
        })
        .sum::<i64>()
        .abs()
        / 2;
    assert!((area - 380 * 70).abs() < 700, "{area}");
    assert!(i64::from(tilted.rect.w) * i64::from(tilted.rect.h) > 2 * area);
    for p in &tilted.outline {
        assert!(p[0] >= tilted.rect.x && p[0] <= tilted.rect.right());
    }
    // Opening the gripper moves only the fingers.
    let open = &all["pose:heron/open"];
    assert_eq!(
        open.part(&id("link:heron/wrist-link")),
        rest.part(&id("link:heron/wrist-link"))
    );
    assert_ne!(
        open.part(&id("link:heron/finger-left")),
        rest.part(&id("link:heron/finger-left"))
    );
    // Software has no poses.
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/small-product/repo");
    let sw = rosetta_extract::extract_repo(&repo, None, &[])
        .unwrap()
        .graph;
    assert!(poses(&sw, &o).is_empty());
}

#[test]
fn a_link_with_a_mesh_or_no_shape_is_a_bone_to_the_joints_it_carries() {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(tmp.path().join(".rosetta")).unwrap();
    std::fs::write(
        tmp.path().join(".rosetta/atlas.toml"),
        "schema = 1\n\n[product]\nname = \"Twig\"\nprofiles = [\"robot\"]\n",
    )
    .unwrap();
    std::fs::write(
        tmp.path().join("twig.urdf"),
        r#"<robot name="twig">
  <link name="base"><visual><geometry><mesh filename="package://twig/base.stl"/></geometry></visual></link>
  <link name="arm"/>
  <link name="tip"><visual><geometry><box size="0.05 0.05 0.05"/></geometry></visual></link>
  <link name="lamp"><visual><geometry><mesh filename="package://twig/lamp.stl"/></geometry></visual></link>
  <joint name="lift" type="revolute"><parent link="base"/><child link="arm"/><origin xyz="0 0 0.1"/><axis xyz="0 1 0"/><limit lower="-1" upper="1" effort="1" velocity="1"/></joint>
  <joint name="reach" type="fixed"><parent link="arm"/><child link="tip"/><origin xyz="0.3 0 0"/></joint>
  <joint name="side" type="fixed"><parent link="arm"/><child link="lamp"/><origin xyz="0 0.2 0"/></joint>
</robot>"#,
    )
    .unwrap();
    let g = rosetta_extract::extract_repo(tmp.path(), None, &[])
        .unwrap()
        .graph;
    let l = body(&g, &Options::default()).unwrap();
    let part = |p: &str| l.part(&id(p)).unwrap().clone();
    // The base is a mesh: a 40 mm bar up to the joint it carries.
    let base = part("link:twig/base");
    assert_eq!(base.bones, [[0, 0, 100]]);
    assert_eq!(
        (base.rect.x, base.rect.y, base.rect.w, base.rect.h),
        (-20, -100, 40, 100)
    );
    // The arm has no shape and carries two joints: one bar along x, and
    // one straight at the reader, which is a square from the side.
    let arm = part("link:twig/arm");
    assert_eq!(arm.bones, [[0, 200, 100], [300, 0, 100]]);
    assert_eq!(
        (arm.rect.x, arm.rect.y, arm.rect.w, arm.rect.h),
        (-20, -120, 320, 40)
    );
    // A real shape is not a bone, and a mesh with nothing to reach to
    // stays a mark.
    assert!(part("link:twig/tip").bones.is_empty());
    let lamp = part("link:twig/lamp");
    assert!(lamp.bones.is_empty());
    assert_eq!((lamp.rect.w, lamp.rect.h), (40, 40));
    assert!(
        l.parts
            .iter()
            .filter(|p| p.kind.as_str() == "joint")
            .all(|p| p.bones.is_empty())
    );
    // A pose moves the far end of the bones past the joint, not the base's.
    let mut o = Options::default();
    o.pose
        .insert(id("joint:twig/lift"), -std::f64::consts::FRAC_PI_2);
    let up = body(&g, &o).unwrap();
    assert_eq!(up.part(&id("link:twig/base")).unwrap().bones, [[0, 0, 100]]);
    assert_eq!(
        up.part(&id("link:twig/arm")).unwrap().bones,
        [[0, 0, 400], [0, 200, 100]]
    );
    // Heron's links all have shapes: no bones.
    assert!(
        body(&heron(), &Options::default())
            .unwrap()
            .parts
            .iter()
            .all(|p| p.bones.is_empty())
    );
}
