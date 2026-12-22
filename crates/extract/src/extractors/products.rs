//! What a code unit ships as, when nothing hosts it (E14.1).
//!
//! Hosting is one reason a code unit is a part; being the thing people
//! install or run is another. This extractor marks each unit that has an
//! entry point with a `ships_as` attr:
//!
//! | `ships_as` | Evidence | Kind when promoted |
//! |---|---|---|
//! | `cli` | a binary target with an argument parser; npm `bin`; Python scripts | entry |
//! | `action` | `action.yml` beside the manifest | entry |
//! | `binary` | a binary target with no argument parser | service |
//! | `app` | a UI framework with a page to serve (`index.html`, Next, Vite…) | frontend |
//! | `desktop`, `mobile`, `extension` | Electron, Tauri, Expo, React Native, a browser manifest or WXT | frontend |
//! | `library` | a library target a CI workflow publishes | package |
//! | `pipeline` | a dbt project; a Python unit that depends on Airflow, Dagster, Prefect, Luigi or Kedro | worker |
//! | `notebooks` | a unit with Jupyter notebooks and no other entry point | function |
//!
//! ## Release channels (E14.2)
//!
//! A workflow step that publishes gives the units it ships a `ships_to`
//! connection to a channel: a variant on the `channel` axis. GitHub Releases
//! and Homebrew take the repo's CLIs, binaries and desktop apps; a package
//! registry takes the units of its ecosystem; a container registry takes the
//! units with a Dockerfile; app stores take the mobile apps. Commented
//! lines are skipped.
//!
//! ## Apps built into another unit
//!
//! A web app whose build output lands inside another unit's directory
//! (Vite's `build.outDir`) is served by that unit: an inferred `calls`
//! edge from the app to it, labelled `served by`.
//!
//! [`crate::resolve_unit_stubs`] joins a product stub to the
//! part hosted from the same directory when there is one, and promotes it
//! to a part when there is none. Units with no entry point stay libraries:
//! records, not parts.
//!
//! A part can carry several `platforms`. A nested Tauri host has a
//! `native_host` reference on its UI. An executable with a Docker
//! default and matching alternate Pulumi arguments can have separate
//! `runtime_role` parts linked by the same `executable` attribute.

use crate::unit::{Unit, dockerfile_in, in_dir, units};
use crate::{At, Context, ExtractError, Extractor, Fragment};
use rosetta_ir::{EdgeKind, Family, Id, Kind, Source};

mod roles;

pub struct Products;

/// The attr that says how a unit ships.
pub const SHIPS_AS: &str = "ships_as";

/// The kind a promoted unit takes, from its `ships_as` list.
pub fn kind_for(ships_as: &str, unit_kind: Kind) -> Kind {
    let has = |s: &str| ships_as.split(',').any(|x| x == s);
    if ["app", "desktop", "mobile", "extension"]
        .iter()
        .any(|s| has(s))
    {
        Kind::Frontend
    } else if has("cli") || has("action") {
        Kind::Entry
    } else if has("pipeline") {
        Kind::Worker
    } else if has("notebooks") {
        Kind::Function
    } else if has("binary") {
        unit_kind
    } else {
        Kind::Package
    }
}

const ARG_PARSERS_RUST: &[&str] = &["clap", "structopt", "argh", "pico-args", "lexopt", "bpaf"];
const ARG_PARSERS_GO: &[&str] = &["spf13/cobra", "urfave/cli", "alecthomas/kong"];
const ORCHESTRATORS: &[&str] = &[
    "apache-airflow",
    "dagster",
    "prefect",
    "luigi",
    "kedro",
    "dbt-core",
];
const APP_FRAMEWORKS: &[&str] = &[
    "next",
    "nuxt",
    "react-scripts",
    "@remix-run/react",
    "astro",
    "gatsby",
    "@sveltejs/kit",
    "vite",
];

fn read(cx: &Context, dir: &str, name: &str) -> Option<String> {
    let p = in_dir(dir, name);
    cx.files.contains(&p).then(|| cx.files.read(&p).ok())?
}

fn has(cx: &Context, dir: &str, name: &str) -> bool {
    cx.files.contains(&in_dir(dir, name))
}

/// A place releases go.
struct Channel {
    slug: &'static str,
    name: &'static str,
    provider: &'static str,
    /// Any of these in a workflow line means a release to the channel.
    needles: &'static [&'static str],
    /// Whether a unit with these shapes and manifests goes there.
    takes: fn(&[&str], &Shipped) -> bool,
}

/// What the channel rules know about a unit.
struct Shipped {
    cargo: bool,
    npm: bool,
    python: bool,
    dockerfile: bool,
}

fn installable(s: &[&str], _: &Shipped) -> bool {
    s.iter().any(|x| ["cli", "binary", "desktop"].contains(x))
}

const CHANNELS: &[Channel] = &[
    Channel {
        slug: "github-releases",
        name: "GitHub Releases",
        provider: "github",
        needles: &[
            "action-gh-release",
            "gh release create",
            "gh release upload",
            "goreleaser",
            "release-please",
            "cargo-dist",
            "ncipollo/release-action",
        ],
        takes: installable,
    },
    Channel {
        slug: "homebrew",
        name: "Homebrew",
        provider: "homebrew",
        needles: &[
            "bump-homebrew-formula",
            "brew bump-formula-pr",
            "homebrew-releaser",
        ],
        takes: installable,
    },
    Channel {
        slug: "crates-io",
        name: "crates.io",
        provider: "crates.io",
        needles: &["cargo publish"],
        takes: |s, u| u.cargo && !s.is_empty(),
    },
    Channel {
        slug: "npm",
        name: "npm",
        provider: "npm",
        needles: &[
            "npm publish",
            "pnpm publish",
            "yarn publish",
            "yarn npm publish",
        ],
        takes: |s, u| u.npm && s.iter().any(|x| ["cli", "library"].contains(x)),
    },
    Channel {
        slug: "pypi",
        name: "PyPI",
        provider: "pypi",
        needles: &[
            "twine upload",
            "pypi-publish",
            "uv publish",
            "poetry publish",
            "flit publish",
        ],
        takes: |s, u| u.python && !s.is_empty(),
    },
    Channel {
        slug: "container-registry",
        name: "Container registry",
        provider: "registry",
        needles: &[
            "docker/build-push-action",
            "docker push",
            "docker buildx build --push",
            "ko publish",
        ],
        takes: |_, u| u.dockerfile,
    },
    Channel {
        slug: "app-stores",
        name: "App stores",
        provider: "app-store",
        needles: &[
            "fastlane",
            "upload-google-play",
            "upload-testflight",
            "eas submit",
            "apple-actions/upload",
        ],
        takes: |s, _| s.contains(&"mobile"),
    },
    Channel {
        slug: "vs-code-marketplace",
        name: "VS Code Marketplace",
        provider: "vs-code",
        needles: &["vsce publish", "HaaLeo/publish-vscode-extension"],
        takes: |_, u| u.npm,
    },
    Channel {
        slug: "browser-stores",
        name: "Browser extension stores",
        provider: "browser-store",
        needles: &[
            "chrome-webstore-upload",
            "web-ext sign",
            "chrome-extension-upload",
        ],
        takes: |s, _| s.contains(&"extension"),
    },
];

/// Each channel a workflow releases to, with the first line that says so.
fn releases(cx: &Context) -> Vec<(&'static Channel, At)> {
    let mut out: Vec<(&'static Channel, At)> = Vec::new();
    let mut files: Vec<&str> = cx.files.under(".github/workflows").collect();
    files.sort();
    for rel in files {
        let Ok(src) = cx.files.read(rel) else {
            continue;
        };
        for (i, line) in src.lines().enumerate() {
            if line.trim_start().starts_with('#') {
                continue;
            }
            for c in CHANNELS {
                if c.needles.iter().any(|n| line.contains(n))
                    && !out.iter().any(|(have, _)| have.slug == c.slug)
                {
                    out.push((c, At::new(rel, Some(i as u32 + 1))));
                }
            }
        }
    }
    out
}

/// Which ecosystems a CI workflow publishes to a registry.
struct Published {
    crates: bool,
    npm: bool,
    pypi: bool,
}

fn published(cx: &Context) -> Published {
    let mut p = Published {
        crates: false,
        npm: false,
        pypi: false,
    };
    for rel in cx.files.under(".github/workflows") {
        let Ok(src) = cx.files.read(rel) else {
            continue;
        };
        p.crates |= src.contains("cargo publish");
        p.npm |= [
            "npm publish",
            "pnpm publish",
            "yarn publish",
            "yarn npm publish",
        ]
        .iter()
        .any(|c| src.contains(c));
        p.pypi |= [
            "twine upload",
            "pypi-publish",
            "uv publish",
            "poetry publish",
            "flit publish",
        ]
        .iter()
        .any(|c| src.contains(c));
    }
    p
}

fn rust(cx: &Context, dir: &str, pubd: &Published, out: &mut Vec<&'static str>) {
    let Some(src) = read(cx, dir, "Cargo.toml") else {
        return;
    };
    let Ok(t) = src.parse::<toml::Table>() else {
        return;
    };
    if !t.contains_key("package") {
        return;
    }
    let src_bin = in_dir(dir, "src/bin");
    let bin = t.get("bin").is_some_and(|b| b.is_array())
        || has(cx, dir, "src/main.rs")
        || cx.files.under(&src_bin).next().is_some();
    if bin {
        let deps = t.get("dependencies").and_then(|d| d.as_table());
        let parser = deps.is_some_and(|d| ARG_PARSERS_RUST.iter().any(|p| d.contains_key(*p)));
        out.push(if parser { "cli" } else { "binary" });
    } else if pubd.crates
        && (t.contains_key("lib") || has(cx, dir, "src/lib.rs"))
        && t["package"].get("publish").and_then(|p| p.as_bool()) != Some(false)
    {
        out.push("library");
    }
}

/// Only emit target names from a closed vocabulary. Never copy commands or config values.
#[derive(Default)]
struct Targets {
    platforms: std::collections::BTreeSet<&'static str>,
    evidence: Vec<At>,
}

impl Targets {
    fn add(&mut self, platform: &'static str, at: At) {
        self.platforms.insert(platform);
        self.evidence.push(at);
    }

    fn tauri(&mut self, cx: &Context, dir: &str, scripts: &[(String, At)]) {
        let rel = in_dir(dir, "src-tauri/tauri.conf.json");
        if let Ok(src) = cx.files.read(&rel)
            && let Ok(config) = serde_json::from_str::<serde_json::Value>(&src)
            && let Some(bundle) = config.get("bundle")
        {
            for (field, platform) in [
                ("iOS", "ios"),
                ("android", "android"),
                ("macOS", "desktop"),
                ("windows", "desktop"),
                ("linux", "desktop"),
            ] {
                if bundle.get(field).is_some_and(|v| v.is_object()) {
                    self.add(
                        platform,
                        At::find(&rel, &src, &format!("\"{field}\""))
                            .path(format!("bundle.{field}")),
                    );
                }
            }
            if let Some(targets) = bundle.get("targets").and_then(|v| v.as_array())
                && targets.iter().filter_map(|v| v.as_str()).any(|t| {
                    matches!(
                        t,
                        "dmg" | "app" | "deb" | "appimage" | "rpm" | "msi" | "nsis"
                    )
                })
            {
                self.add(
                    "desktop",
                    At::find(&rel, &src, "\"targets\"").path("bundle.targets"),
                );
            }
        }
        for (command, at) in scripts {
            let args = command.split_whitespace().collect::<Vec<_>>();
            match args.as_slice() {
                ["tauri", "ios", "build" | "dev", ..] => self.add("ios", at.clone()),
                ["tauri", "android", "build" | "dev", ..] => self.add("android", at.clone()),
                ["tauri", "build" | "dev", ..] => self.add("desktop", at.clone()),
                _ => (),
            }
        }
        // Traditional desktop Tauri apps often omit platform overrides.
        if self.platforms.is_empty() {
            self.add("desktop", At::new(rel, Some(1)));
        }
    }

    fn wxt(&mut self, cx: &Context, dir: &str, scripts: &[(String, At)]) -> bool {
        let config = [
            "wxt.config.ts",
            "wxt.config.js",
            "wxt.config.mjs",
            "wxt.config.mts",
        ]
        .into_iter()
        .find(|file| has(cx, dir, file));
        let entry = ["entrypoints", "src/entrypoints"].iter().find_map(|path| {
            cx.files
                .under(&in_dir(dir, path))
                .find(|p| {
                    matches!(
                        p.rsplit('.').next(),
                        Some("ts" | "js" | "tsx" | "jsx" | "html")
                    )
                })
                .map(str::to_string)
        });
        if config.is_none() && entry.is_none() {
            return false;
        }
        let mut build = false;
        for (command, at) in scripts {
            let args = command.split_whitespace().collect::<Vec<_>>();
            let ["wxt", "build" | "zip", flags @ ..] = args.as_slice() else {
                continue;
            };
            build = true;
            self.evidence.push(at.clone());
            let mut browser = "chrome";
            for (i, flag) in flags.iter().enumerate() {
                if matches!(*flag, "-b" | "--browser") {
                    browser = flags.get(i + 1).copied().unwrap_or("");
                } else if let Some(value) = flag.strip_prefix("--browser=") {
                    browser = value;
                }
            }
            if let Some(target) = ["chrome", "firefox", "safari", "edge", "opera"]
                .into_iter()
                .find(|t| *t == browser)
            {
                self.platforms.insert(target);
            }
        }
        if !build && (config.is_none() || entry.is_none()) {
            return false;
        }
        if let Some(path) = config {
            self.evidence.push(At::new(in_dir(dir, path), Some(1)));
        }
        if let Some(path) = entry {
            self.evidence.push(At::new(path, Some(1)));
        }
        true
    }
}

/// Read npm commands and directly referenced in-tree shell scripts as data.
fn build_commands(cx: &Context, dir: &str, src: &str, v: &serde_json::Value) -> Vec<(String, At)> {
    let mut commands = Vec::new();
    let Some(scripts) = v.get("scripts").and_then(|v| v.as_object()) else {
        return commands;
    };
    for (name, script) in scripts {
        let Some(script) = script.as_str() else {
            continue;
        };
        let at = At::find(&in_dir(dir, "package.json"), src, &format!("\"{name}\""));
        for command in script.split(['&', ';', '|']).map(str::trim) {
            let mut words = command.split_whitespace();
            if matches!(words.next(), Some("bash" | "sh"))
                && let Some(path) = words.next()
                && path.ends_with(".sh")
                && !path.contains("..")
                && let Some(body) = read(cx, dir, path)
            {
                for (i, line) in body.lines().enumerate() {
                    commands.push((
                        line.trim().to_string(),
                        At::new(in_dir(dir, path), Some(i as u32 + 1)),
                    ));
                }
            } else {
                commands.push((command.to_string(), at.clone()));
            }
        }
    }
    for (cmd, _) in &mut commands {
        for prefix in ["npx ", "bunx ", "pnpm ", "yarn ", "cargo "] {
            if let Some(s) = cmd.strip_prefix(prefix) {
                *cmd = s.trim().to_string();
                break;
            }
        }
    }
    commands
}

fn npm(
    cx: &Context,
    dir: &str,
    pubd: &Published,
    out: &mut Vec<&'static str>,
    targets: &mut Targets,
) {
    let Some(src) = read(cx, dir, "package.json") else {
        return;
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&src) else {
        return;
    };
    let dep = |name: &str| {
        ["dependencies", "devDependencies"]
            .iter()
            .any(|k| v.get(k).and_then(|d| d.get(name)).is_some())
    };
    if v.get("bin").is_some_and(|b| !b.is_null()) {
        out.push("cli");
    }
    let ui = crate::unit::is_frontend_dir(cx, dir);
    let at = |needle| At::find(&in_dir(dir, "package.json"), &src, needle);
    if dep("electron") {
        out.push("desktop");
        targets.add("desktop", at("electron"));
    } else if has(cx, dir, "src-tauri/tauri.conf.json") {
        targets.tauri(cx, dir, &build_commands(cx, dir, &src, &v));
        if targets.platforms.contains("desktop") {
            out.push("desktop");
        }
        if targets.platforms.contains("ios") || targets.platforms.contains("android") {
            out.push("mobile");
        }
    } else if dep("expo") || dep("react-native") {
        out.push("mobile");
        targets.add(
            "mobile",
            at(if dep("expo") { "expo" } else { "react-native" }),
        );
    } else if let Some((file, manifest)) =
        ["manifest.json", "public/manifest.json", "src/manifest.json"]
            .iter()
            .filter_map(|m| Some((m, read(cx, dir, m)?)))
            .find(|(_, s)| {
                serde_json::from_str::<serde_json::Value>(s)
                    .ok()
                    .is_some_and(|v| matches!(v["manifest_version"].as_u64(), Some(2 | 3)))
            })
    {
        out.push("extension");
        targets.add(
            "browser",
            At::find(&in_dir(dir, file), &manifest, "manifest_version"),
        );
    } else if dep("wxt") && targets.wxt(cx, dir, &build_commands(cx, dir, &src, &v)) {
        out.push("extension");
    } else if ui
        && (APP_FRAMEWORKS.iter().any(|f| dep(f))
            || has(cx, dir, "index.html")
            || has(cx, dir, "public/index.html"))
    {
        out.push("app");
        targets.platforms.insert("web");
    }
    let private = v.get("private").and_then(|p| p.as_bool()) == Some(true);
    let entry = ["main", "module", "exports"]
        .iter()
        .any(|k| v.get(k).is_some());
    if out.is_empty() && pubd.npm && !private && entry {
        out.push("library");
    }
}

fn python(cx: &Context, dir: &str, pubd: &Published, out: &mut Vec<&'static str>) {
    let Some(src) = read(cx, dir, "pyproject.toml") else {
        return;
    };
    let Ok(t) = src.parse::<toml::Table>() else {
        return;
    };
    let scripts = |path: &[&str]| {
        let mut v: Option<&toml::Value> = None;
        for (i, k) in path.iter().enumerate() {
            v = if i == 0 {
                t.get(*k)
            } else {
                v.and_then(|x| x.get(*k))
            };
        }
        v.and_then(|s| s.as_table()).is_some_and(|s| !s.is_empty())
    };
    let lower = src.to_lowercase();
    if ORCHESTRATORS.iter().any(|o| lower.contains(o)) {
        out.push("pipeline");
    } else if scripts(&["project", "scripts"]) || scripts(&["tool", "poetry", "scripts"]) {
        out.push("cli");
    } else if pubd.pypi && (t.contains_key("project") || scripts(&["tool", "poetry"])) {
        out.push("library");
    }
}

fn go(cx: &Context, dir: &str, out: &mut Vec<&'static str>) {
    let Some(gomod) = read(cx, dir, "go.mod") else {
        return;
    };
    let cmd = in_dir(dir, "cmd");
    let main = has(cx, dir, "main.go") || cx.files.under(&cmd).any(|p| p.ends_with("/main.go"));
    if main {
        let parser = ARG_PARSERS_GO.iter().any(|p| gomod.contains(p));
        out.push(if parser { "cli" } else { "binary" });
    }
}

/// The unit a web app is built into: where its Vite `outDir` lands, when
/// that is another unit's directory. Returns the unit and the config line.
fn built_into(cx: &Context, unit: &Unit) -> Option<(Unit, At)> {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let re = RE.get_or_init(|| {
        regex::Regex::new(r#"outDir\s*:\s*["'`]([^"'`$]+)["'`]"#).expect("valid regex")
    });
    [
        "vite.config.ts",
        "vite.config.js",
        "vite.config.mts",
        "vite.config.mjs",
    ]
    .iter()
    .find_map(|name| {
        let rel = in_dir(&unit.dir, name);
        let src = read(cx, &unit.dir, name)?;
        let m = re.captures(&src)?.get(1)?;
        let out = crate::files::join(&unit.dir, m.as_str())?;
        let host = crate::unit::owner_of(cx, &out)?;
        let line = src[..m.start()].lines().count() as u32;
        (host.id != unit.id).then(|| (host, At::new(&rel, Some(line.max(1)))))
    })
}

/// How a unit ships, most specific first; empty when it has no entry point.
fn ships_as(
    cx: &Context,
    unit: &Unit,
    pubd: &Published,
    targets: &mut Targets,
) -> Vec<&'static str> {
    let mut out = Vec::new();
    npm(cx, &unit.dir, pubd, &mut out, targets);
    rust(cx, &unit.dir, pubd, &mut out);
    python(cx, &unit.dir, pubd, &mut out);
    go(cx, &unit.dir, &mut out);
    if has(cx, &unit.dir, "action.yml") || has(cx, &unit.dir, "action.yaml") {
        out.push("action");
    }
    if out.iter().all(|s| *s == "library")
        && cx
            .files
            .ending(".ipynb")
            .any(|p| crate::unit::part_of(cx, p).is_some_and(|u| u.id == unit.id))
    {
        out.push("notebooks");
    }
    // An entry point outranks the library the same package also offers.
    if out.len() > 1 {
        out.retain(|s| *s != "library");
    }
    out.dedup();
    out
}

impl Extractor for Products {
    fn name(&self) -> &'static str {
        "products"
    }

    fn extract(&self, cx: &Context) -> Result<Fragment, ExtractError> {
        let mut f = cx.fragment(self.name());
        let pubd = published(cx);
        let released = releases(cx);
        let all = units(cx);
        for unit in &all {
            // Some hosts have the exact same manifest identity as their UI.
            // The parent already owns the product shape in that case.
            if has(cx, &unit.dir, "tauri.conf.json")
                && unit.dir.rsplit('/').next() == Some("src-tauri")
                && all
                    .iter()
                    .any(|ui| ui.dir == crate::files::parent(&unit.dir) && ui.id == unit.id)
            {
                continue;
            }
            let mut targets = Targets::default();
            let ships = ships_as(cx, unit, &pubd, &mut targets);
            if ships.contains(&"cli")
                && let Some(main) = read(cx, &unit.dir, "src/main.rs")
                && let Some(line) = main.lines().position(|line| {
                    line.trim_start().split_once("=>").is_some_and(|(pat, _)| {
                        pat.contains("::Mcp(") || pat.trim_end().ends_with("::Mcp")
                    })
                })
            {
                targets.add(
                    "mcp",
                    At::new(in_dir(&unit.dir, "src/main.rs"), Some(line as u32 + 1)),
                );
            }
            let facts = Shipped {
                cargo: has(cx, &unit.dir, "Cargo.toml"),
                npm: has(cx, &unit.dir, "package.json"),
                python: has(cx, &unit.dir, "pyproject.toml"),
                dockerfile: dockerfile_in(cx, &unit.dir).is_some(),
            };
            let to: Vec<&(&Channel, At)> = released
                .iter()
                .filter(|(c, _)| (c.takes)(&ships, &facts))
                .collect();
            if ships.is_empty() && to.is_empty() {
                continue;
            }
            let node = unit.stub_in(&mut f);
            if !ships.is_empty() {
                node.attrs.insert(SHIPS_AS.into(), ships.join(","));
            }
            if has(cx, &unit.dir, "src-tauri/tauri.conf.json") {
                node.attrs.insert("host".into(), "Tauri");
            }
            if !targets.platforms.is_empty() {
                node.attrs.insert(
                    "platforms".into(),
                    targets.platforms.into_iter().collect::<Vec<_>>().join(","),
                );
            }
            if has(cx, &unit.dir, "src-tauri/tauri.conf.json")
                && let Some(native) = crate::unit::unit_at(cx, &in_dir(&unit.dir, "src-tauri"))
                && native.id != unit.id
            {
                node.attrs
                    .insert("native_host".into(), native.id.to_string());
            }
            for at in targets.evidence {
                f.node(
                    unit.id.clone(),
                    unit.kind,
                    &unit.name,
                    Source::Declared,
                    &at,
                );
            }
            if let Some((host, at)) = built_into(cx, unit) {
                host.stub_in(&mut f);
                let e = f.edge(&unit.id, EdgeKind::Calls, &host.id, Source::Inferred, &at);
                e.label = Some("served by".into());
            }
            for (c, at) in to {
                let env = Id::from_name(Family::Channel, c.slug).expect("channel slugs are valid");
                let e = f.environment(env.clone(), c.name, Source::Declared, at);
                e.put("provider", Some(c.provider.to_string()));

                f.edge(&unit.id, EdgeKind::ShipsTo, &env, Source::Declared, at);
            }
        }
        roles::discover(cx, &all, &mut f);
        // A dbt project is a pipeline even with no package manifest.
        let mut dbt: Vec<&str> = cx.files.named("dbt_project.yml").collect();
        dbt.sort();
        for rel in dbt {
            let dir = crate::files::parent(rel);
            if crate::unit::unit_at(cx, dir).is_some() {
                continue;
            }
            let Ok(src) = cx.files.read(rel) else {
                continue;
            };
            let name = src
                .lines()
                .find_map(|l| l.strip_prefix("name:"))
                .map(|v| v.trim().trim_matches(['"', '\'']).to_string());
            let Some(id) = name.as_deref().and_then(|n| Id::from_name(Family::Svc, n)) else {
                continue;
            };
            let at = At::new(rel, crate::line_of(&src, "name:"));
            let shown = name.unwrap_or_default();
            let node = f.node(id, Kind::Worker, &shown, Source::Declared, &at);
            node.path = Some(dir.to_string());
            node.attrs.insert(SHIPS_AS.into(), "pipeline");
        }
        Ok(f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cx(files: &[(&str, &str)]) -> (tempfile::TempDir, Context) {
        let tmp = tempfile::tempdir().unwrap();
        for (p, s) in files {
            let f = tmp.path().join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, s).unwrap();
        }
        let cx = Context::scan(tmp.path(), None, &[]).unwrap();
        (tmp, cx)
    }

    fn shapes(files: &[(&str, &str)]) -> Vec<(String, String)> {
        let (_tmp, cx) = cx(files);
        let f = Products.extract(&cx).unwrap();
        f.graph
            .nodes
            .iter()
            .map(|n| {
                assert!(n.stub, "{} is only a stub until nothing hosts it", n.id);
                (n.id.to_string(), n.attrs[SHIPS_AS].to_string())
            })
            .collect()
    }

    fn shapes_any(files: &[(&str, &str)]) -> Vec<(String, String)> {
        let (_tmp, cx) = cx(files);
        let f = Products.extract(&cx).unwrap();
        let mut got: Vec<(String, String)> = f
            .graph
            .nodes
            .iter()
            .map(|n| (n.id.to_string(), n.attrs[SHIPS_AS].to_string()))
            .collect();
        got.sort();
        got
    }

    #[test]
    fn rust_cli_with_action_and_dashboard() {
        let got = shapes(&[
            (
                "Cargo.toml",
                "[package]\nname = \"sharpen\"\n[dependencies]\nclap = \"4\"\n",
            ),
            ("src/main.rs", "fn main() {}"),
            ("src/lib.rs", ""),
            ("action.yml", "name: Sharpen\nruns:\n  using: composite\n"),
            (
                "web/package.json",
                r#"{"name":"sharpen-dashboard","private":true,"dependencies":{"react-dom":"19"},"devDependencies":{"vite":"6"}}"#,
            ),
            ("web/index.html", "<div id=root></div>"),
        ]);
        assert_eq!(
            got,
            [
                ("svc:sharpen".to_string(), "cli,action".to_string()),
                ("svc:sharpen-dashboard".to_string(), "app".to_string()),
            ]
        );
    }

    #[test]
    fn libraries_need_a_publish_step() {
        let lib = ("Cargo.toml", "[package]\nname = \"tokens\"\n");
        let src = ("src/lib.rs", "");
        assert!(shapes(&[lib, src]).is_empty());
        let ci = (
            ".github/workflows/release.yml",
            "jobs:\n  p:\n    steps:\n      - run: cargo publish\n",
        );
        assert_eq!(
            shapes(&[lib, src, ci]),
            [("svc:tokens".to_string(), "library".to_string())]
        );
    }

    #[test]
    fn ui_component_libraries_are_not_apps() {
        let got = shapes(&[(
            "packages/ui/package.json",
            r#"{"name":"ui","main":"index.js","dependencies":{"react-dom":"19"}}"#,
        )]);
        assert!(got.is_empty(), "{got:?}");
    }

    #[test]
    fn npm_python_and_go_entry_points() {
        let got = shapes(&[
            ("a/package.json", r#"{"name":"a","bin":{"a":"cli.js"}}"#),
            (
                "b/pyproject.toml",
                "[project]\nname = \"b\"\n[project.scripts]\nb = \"b:main\"\n",
            ),
            (
                "c/go.mod",
                "module example.com/c\nrequire github.com/spf13/cobra v1\n",
            ),
            ("c/main.go", "package main"),
            ("d/go.mod", "module example.com/d\n"),
            ("d/cmd/d/main.go", "package main"),
            (
                "e/package.json",
                r#"{"name":"e","dependencies":{"react-native":"0.76","expo":"52"}}"#,
            ),
        ]);
        let got: Vec<(&str, &str)> = got.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
        assert_eq!(
            got,
            [
                ("svc:a", "cli"),
                ("svc:b", "cli"),
                ("svc:c", "cli"),
                ("svc:d", "binary"),
                ("svc:e", "mobile"),
            ]
        );
    }

    #[test]
    fn release_steps_name_channels() {
        let (_tmp, cx) = cx(&[
            (
                "Cargo.toml",
                "[package]\nname = \"sharpen\"\n[dependencies]\nclap = \"4\"\n",
            ),
            ("src/main.rs", "fn main() {}"),
            (
                "web/package.json",
                r#"{"name":"dash","private":true,"dependencies":{"react-dom":"19","vite":"6"}}"#,
            ),
            (
                ".github/workflows/release.yml",
                "jobs:\n  r:\n    steps:\n      # - run: npm publish\n      - run: cargo publish\n      - uses: softprops/action-gh-release@v2\n",
            ),
        ]);
        let f = Products.extract(&cx).unwrap();
        let edges: Vec<String> = f
            .graph
            .edges
            .iter()
            .map(|e| format!("{} {} {}", e.from, e.kind, e.to))
            .collect();
        assert_eq!(
            edges,
            [
                "svc:sharpen ships_to channel:crates-io",
                "svc:sharpen ships_to channel:github-releases",
            ]
        );
        assert!(f.graph.variants.iter().all(|e| e.is_channel()));
        let line = f.graph.variants[1].provenance[0].evidence[0].line;
        assert_eq!(line, Some(6), "evidence at the release step");
    }

    #[test]
    fn an_app_built_into_another_unit_is_served_by_it() {
        let (_tmp, cx) = cx(&[
            ("Cargo.toml", "[package]\nname = \"sharpen\"\n"),
            ("src/main.rs", "fn main() {}"),
            (
                "web/package.json",
                r#"{"name":"dash","dependencies":{"react-dom":"19","vite":"6"}}"#,
            ),
            (
                "web/vite.config.ts",
                "export default {\n  build: {\n    outDir: \"../assets/dashboard\",\n  },\n};\n",
            ),
        ]);
        let f = Products.extract(&cx).unwrap();
        let e = &f.graph.edges[0];
        assert_eq!(
            format!("{} {} {}", e.from, e.kind, e.to),
            "svc:dash calls svc:sharpen"
        );
        assert_eq!(e.label.as_deref(), Some("served by"));
        assert_eq!(e.provenance[0].evidence[0].line, Some(3));
    }

    #[test]
    fn pipelines_and_notebooks() {
        let got = shapes_any(&[
            (
                "warehouse/dbt_project.yml",
                "name: 'analytics'\nversion: '1'\n",
            ),
            (
                "flows/pyproject.toml",
                "[project]\nname = \"flows\"\ndependencies = [\"dagster>=1\"]\n",
            ),
            (
                "research/pyproject.toml",
                "[project]\nname = \"research\"\n",
            ),
            ("research/explore.ipynb", "{}"),
        ]);
        let got: Vec<(&str, &str)> = got.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
        assert_eq!(
            got,
            [
                ("svc:analytics", "pipeline"),
                ("svc:flows", "pipeline"),
                ("svc:research", "notebooks"),
            ]
        );
    }

    #[test]
    fn kinds() {
        assert_eq!(kind_for("cli,action", Kind::Service), Kind::Entry);
        assert_eq!(kind_for("app", Kind::Frontend), Kind::Frontend);
        assert_eq!(kind_for("binary", Kind::Service), Kind::Service);
        assert_eq!(kind_for("library", Kind::Service), Kind::Package);
    }
}
