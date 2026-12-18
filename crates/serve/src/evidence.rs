//! Resolve only evidence already present in a local graph. There is no file
//! read API. A preview can quote a declaration name, never its arguments,
//! body, comments, configuration values or neighbouring lines.
use regex::Regex;
use rosetta_extract::{RepoFiles, files::is_secret_path};
use rosetta_ir::{Evidence, Graph};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path};
use std::sync::OnceLock;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Resolution {
    Located,
    Moved,
    RangeOnly,
    Multiple,
    Missing,
    Stale,
    Withheld,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Location {
    /// The original reference. Different claims can share a location.
    pub file: String,
    pub line: Option<u32>,
    pub end_line: Option<u32>,
    pub symbol: Option<String>,
    pub status: Resolution,
    /// Short SHA-256 of this file, including whitespace.
    pub revision: Option<String>,
    pub actual: Option<u32>,
    pub declaration: Option<String>,
}

impl Location {
    fn new(e: &Evidence) -> Self {
        Self {
            file: e.file.clone(),
            line: e.line,
            end_line: e.end_line,
            symbol: e.anchor.as_ref().and_then(|a| a.id.clone()),
            status: Resolution::Withheld,
            revision: None,
            actual: None,
            declaration: None,
        }
    }
}

fn inspect(files: &RepoFiles, file: &str, refs: &mut [Location]) {
    let path = Path::new(file);
    if file.is_empty()
        || file.contains(['\\', ':'])
        || file
            .split('/')
            .any(|s| s.is_empty() || s == "." || s == ".aws")
        || !path.components().all(|c| matches!(c, Component::Normal(_)))
        || is_secret_path(file)
    {
        return;
    }
    let full = files.root().join(path);
    if !files.contains(file) {
        if full
            .symlink_metadata()
            .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
        {
            for r in refs {
                r.status = Resolution::Missing;
            }
        }
        return;
    }
    if !full.canonicalize().is_ok_and(|p| p == full) {
        return;
    }
    let Ok(text) = files.read(file) else { return };
    let digest = format!("{:x}", Sha256::digest(text.as_bytes()));
    let code = matches!(
        path.extension().and_then(|s| s.to_str()),
        Some("rs" | "ts" | "tsx" | "js" | "jsx" | "mjs" | "py" | "go" | "swift")
    );
    static DECL: OnceLock<Regex> = OnceLock::new();
    let decl = DECL.get_or_init(|| Regex::new(
        r"^\s*(?:(?:export|default|pub(?:\(crate\))?|public|private|async|static|unsafe)\s+)*(fn|function|def|func|class|struct|enum|interface)\s+([a-zA-Z_][a-zA-Z_0-9]{0,95})\b"
    ).expect("valid declaration"));
    let mut names: BTreeMap<&str, Vec<u32>> = BTreeMap::new();
    let mut declarations = BTreeMap::new();
    let mut count = 0;
    for line in text.lines() {
        count += 1;
        if code && let Some(c) = decl.captures(line) {
            let name = c.get(2).expect("name capture").as_str();
            names.entry(name).or_default().push(count);
            declarations.insert(count, format!("{} {name} …", &c[1]));
        }
    }
    for r in refs {
        r.revision = Some(digest[..12].to_owned());
        if code && let Some(symbol) = &r.symbol {
            match names.get(symbol.as_str()).map(Vec::as_slice) {
                Some([line]) => {
                    r.actual = Some(*line);
                    r.declaration = declarations.get(line).cloned();
                    r.status = if r.line.is_some_and(|l| l != *line) {
                        Resolution::Moved
                    } else {
                        Resolution::Located
                    };
                }
                Some(_) => r.status = Resolution::Multiple,
                None => r.status = Resolution::Stale,
            }
        } else if let Some(line) = r.line {
            let end = r.end_line.unwrap_or(line);
            if line == 0 || end < line || end > count {
                r.status = Resolution::Stale;
            } else {
                r.actual = Some(line);
                r.status = Resolution::RangeOnly;
                // A line number alone cannot establish a symbol match.
            }
        } else {
            r.status = Resolution::RangeOnly;
        }
    }
}

pub fn resolve(root: &Path, graph: &Graph) -> Vec<Location> {
    resolve_in(RepoFiles::scan(root, &[]).ok().as_ref(), graph, &[])
}

pub(crate) fn resolve_in(
    files: Option<&RepoFiles>,
    graph: &Graph,
    tours: &[crate::bundle::TourInfo],
) -> Vec<Location> {
    let mut by_file: BTreeMap<&str, Vec<Location>> = BTreeMap::new();
    let mut seen = BTreeSet::new();
    for ev in graph
        .nodes
        .iter()
        .flat_map(|n| &n.provenance)
        .chain(graph.edges.iter().flat_map(|e| &e.provenance))
        .flat_map(|p| &p.evidence)
        .chain(
            tours
                .iter()
                .flat_map(|t| t.steps.iter())
                .filter_map(|s| s.evidence.as_ref()),
        )
        .filter(|e| e.repo.is_none())
    {
        let symbol = ev.anchor.as_ref().and_then(|a| a.id.as_ref());
        if seen.insert((&ev.file, ev.line, ev.end_line, symbol)) {
            by_file.entry(&ev.file).or_default().push(Location::new(ev));
        }
    }
    if let Some(files) = files {
        for (file, refs) in &mut by_file {
            inspect(files, file, refs);
        }
    }
    by_file.into_values().flatten().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rosetta_ir::Anchor;
    use std::fs;

    fn check(root: &Path, file: &str, symbol: Option<&str>) -> Location {
        let mut loc = Location::new(&Evidence {
            file: file.into(),
            repo: None,
            line: Some(1),
            end_line: None,
            excerpt: None,
            anchor: symbol.map(|s| Anchor {
                id: Some(s.into()),
                ..Default::default()
            }),
        });
        let files = RepoFiles::scan(&root.canonicalize().unwrap(), &[]).unwrap();
        inspect(&files, file, std::slice::from_mut(&mut loc));
        loc
    }

    #[test]
    fn relocate_only_unique_declarations_even_beyond_the_old_prefix() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("source.rs");
        let read = || check(tmp.path(), "source.rs", Some("send"));
        let line = "pub async fn send() { let value = \"CANARY\"; }";
        fs::write(&p, line).unwrap();
        let first = read();
        assert_eq!(first.status, Resolution::Located);
        fs::write(&p, format!("{}\n{line}", " ".repeat(150_000))).unwrap();
        let moved = read();
        assert_eq!(moved.status, Resolution::Moved);
        assert_ne!(first.revision, moved.revision);
        assert_eq!(moved.actual, Some(2));
        assert_eq!(moved.declaration.as_deref(), Some("fn send …"));
        fs::write(&p, format!("{line}\n{line}")).unwrap();
        assert_eq!(read().status, Resolution::Multiple);
        assert_eq!(read().actual, None);
        fs::write(&p, "fn send_new() {}").unwrap();
        assert_eq!(read().status, Resolution::Stale);
        assert_eq!(read().declaration, None);
        assert_eq!(
            check(tmp.path(), "source.rs", None).status,
            Resolution::RangeOnly
        );
        fs::remove_file(&p).unwrap();
        assert_eq!(read().status, Resolution::Missing);
    }

    #[test]
    fn no_preview_for_secrets_unlisted_or_escaping_paths() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(tmp.path().join(".env"), "VALUE=CANARY").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(tmp.path().join(".env"), tmp.path().join("alias.rs")).unwrap();
        for file in [
            ".env",
            ".aws/config",
            "/tmp/outside",
            "../secret",
            "dir/../../secret",
            "dir\\file",
        ] {
            assert_eq!(check(tmp.path(), file, None).status, Resolution::Withheld);
        }
        #[cfg(unix)]
        assert_eq!(
            check(tmp.path(), "alias.rs", None).status,
            Resolution::Withheld
        );
    }
}
