//! The evaluation study kit (E12.1): keys come from the map and contain
//! what answers are scored on; plans rotate; answers are saved and scored.

use std::path::{Path, PathBuf};
use std::process::Command;

fn study() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/evaluation/study.toml")
}

fn rosetta(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_rosetta"))
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn every_expected_word_is_in_the_maps_own_answer() {
    let o = rosetta(&["study", "keys", study().to_str().unwrap()]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let keys: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    let mut n = 0;
    for (fx, tasks) in keys.as_object().unwrap() {
        assert_eq!(tasks.as_object().unwrap().len(), 5, "{fx}: five questions");
        for (t, v) in tasks.as_object().unwrap() {
            let text = v["key"].to_string().to_lowercase();
            for w in v["expect"].as_array().unwrap() {
                let w = w.as_str().unwrap();
                assert!(text.contains(w), "{fx}/{t}: `{w}` is not in the key {text}");
                n += 1;
            }
        }
    }
    assert!(n >= 15);
}

#[test]
fn plans_rotate_and_answers_score() {
    let s = study();
    let plan = |p: &str| -> serde_json::Value {
        let o = rosetta(&[
            "study",
            "plan",
            s.to_str().unwrap(),
            "--fixture",
            "small-product",
            "--participant",
            p,
        ]);
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        serde_json::from_slice(&o.stdout).unwrap()
    };
    let p0 = plan("0");
    let p1 = plan("1");
    assert_eq!(p0["tasks"][0]["id"], "hosting");
    assert_eq!(p1["tasks"][0]["id"], "checkout");
    assert_eq!(p0["tasks"][1]["view"], "world");
    // Answers in the format `study run` saves, scored.
    let tmp = tempfile::tempdir().unwrap();
    let f = tmp.path().join("small-product-p0.jsonl");
    let mut lines = String::new();
    for (task, view, secs, answer) in [
        ("hosting", "map", 40.0, "Vercel, for previews"),
        (
            "checkout",
            "world",
            30.0,
            "stripe then the webhook, then resend",
        ),
        ("datastore", "outline", 50.0, "mealplot"),
        ("customer-data", "map", 35.0, "no idea"),
        // Saved before the City became the World: still read.
        ("ownership", "city", 20.0, "weekly-digest"),
    ] {
        lines.push_str(&serde_json::json!({"participant": 0, "fixture": "small-product", "task": task, "view": view, "seconds": secs, "answer": answer}).to_string());
        lines.push('\n');
    }
    std::fs::write(&f, lines).unwrap();
    let o = rosetta(&["study", "score", s.to_str().unwrap(), f.to_str().unwrap()]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let r = String::from_utf8_lossy(&o.stdout);
    assert!(r.contains("1 participants, 5 answers"), "{r}");
    assert!(r.contains("| datastore | – | – | 50% · 50s (n=1) |"), "{r}");
    assert!(r.contains("## D9 verdict"), "{r}");
}

/// The installer, against a fake GitHub: checks the checksum, installs.
#[test]
fn install_script_verifies_and_installs() {
    let tmp = tempfile::tempdir().unwrap();
    let t = tmp.path();
    let target = if cfg!(target_os = "macos") {
        "aarch64-apple-darwin"
    } else {
        "x86_64-unknown-linux-gnu"
    };
    if !(cfg!(all(target_os = "macos", target_arch = "aarch64"))
        || cfg!(all(target_os = "linux", target_arch = "x86_64")))
    {
        return;
    }
    // A release archive holding a stand-in binary.
    let name = format!("rosetta-v9.9.9-{target}");
    let pkg = t.join("srv").join(&name);
    std::fs::create_dir_all(&pkg).unwrap();
    std::fs::write(pkg.join("rosetta"), "#!/bin/sh\necho rosetta 9.9.9\n").unwrap();
    let srv = t.join("srv");
    assert!(
        Command::new("tar")
            .args(["czf", &format!("{name}.tar.gz"), &name])
            .current_dir(&srv)
            .status()
            .unwrap()
            .success()
    );
    let sum = Command::new("shasum")
        .args(["-a", "256", &format!("{name}.tar.gz")])
        .current_dir(&srv)
        .output()
        .unwrap();
    std::fs::write(srv.join(format!("{name}.tar.gz.sha256")), &sum.stdout).unwrap();
    // `curl -fsSL URL -o FILE` copies the file named at the end of URL.
    let bin = t.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let curl = bin.join("curl");
    std::fs::write(
        &curl,
        format!("#!/bin/sh\nurl=\"\"; out=\"\"\nwhile [ $# -gt 0 ]; do case \"$1\" in -o) out=\"$2\"; shift 2;; -*) shift;; *) url=\"$1\"; shift;; esac; done\nf=\"{}/${{url##*/}}\"\n[ -f \"$f\" ] || exit 22\ncp \"$f\" \"$out\"\n", srv.display()),
    )
    .unwrap();
    let mut perm = std::fs::metadata(&curl).unwrap().permissions();
    std::os::unix::fs::PermissionsExt::set_mode(&mut perm, 0o755);
    std::fs::set_permissions(&curl, perm.clone()).unwrap();
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../install.sh");
    let run = || {
        Command::new("sh")
            .arg(&script)
            .env(
                "PATH",
                format!("{}:{}", bin.display(), std::env::var("PATH").unwrap()),
            )
            .env("ROSETTA_VERSION", "v9.9.9")
            .env("ROSETTA_INSTALL_DIR", t.join("install"))
            .output()
            .unwrap()
    };
    let o = run();
    assert!(
        o.status.success(),
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    assert!(String::from_utf8_lossy(&o.stdout).contains("rosetta 9.9.9"));
    assert!(t.join("install/rosetta").is_file());
    // A tampered archive installs nothing.
    std::fs::remove_file(t.join("install/rosetta")).unwrap();
    std::fs::write(srv.join(format!("{name}.tar.gz.sha256")), "0000  x\n").unwrap();
    let o = run();
    assert!(!o.status.success());
    assert!(String::from_utf8_lossy(&o.stderr).contains("checksum mismatch"));
    assert!(!t.join("install/rosetta").exists());
}
