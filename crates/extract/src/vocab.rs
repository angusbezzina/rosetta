//! The product's own words, for the glossary (E10.1): names declared in
//! code, headings, bold terms and definitions in its docs, commit subjects,
//! issue titles and the names in its overlay. Each comes with where it was
//! found. Dependencies are collected too, so a framework's own vocabulary
//! can be set aside (E10.2).
//!
//! Everything is read through [`RepoFiles`](crate::files::RepoFiles), so
//! secret files are never opened. Commit subjects are read only when the
//! root is a git repository's top level (never a parent repo's history).

use crate::Context;
use regex::Regex;
use rosetta_ir::Evidence;
use rosetta_link::glossary::{TextName, Vocab};
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::OnceLock;

const CODE: &[&str] = &[
    ".ts", ".tsx", ".js", ".jsx", ".mjs", ".py", ".go", ".rs", ".java", ".kt", ".rb", ".cs",
    ".php", ".swift",
];
/// Files read at most, by kind, so a huge repo stays quick.
const MAX_CODE_FILES: usize = 2000;
const MAX_DOC_FILES: usize = 500;

fn ev(file: &str, line: usize, excerpt: Option<&str>) -> Evidence {
    Evidence {
        file: file.to_string(),
        repo: None,
        line: Some(line as u32),
        end_line: None,
        excerpt: excerpt.map(|e| e.chars().take(120).collect()),
        anchor: None,
    }
}

fn line_of(src: &str, byte: usize) -> usize {
    src[..byte.min(src.len())]
        .bytes()
        .filter(|b| *b == b'\n')
        .count()
        + 1
}

fn declarations() -> &'static [Regex] {
    static R: OnceLock<Vec<Regex>> = OnceLock::new();
    R.get_or_init(|| {
        [
            // class, interface, type, enum, struct, trait (TS, Java, Kotlin, C#, Swift, Rust)
            r"(?m)^\s*(?:export\s+)?(?:default\s+)?(?:public\s+|pub(?:\(crate\))?\s+)?(?:abstract\s+|sealed\s+|data\s+)?(?:class|interface|type|enum|struct|trait|record)\s+([A-Z][A-Za-z0-9_]{2,})",
            // functions (TS/JS, Rust, Python, Go)
            r"(?m)^\s*(?:export\s+)?(?:async\s+)?function\s+([A-Za-z_][A-Za-z0-9_]{3,})",
            r"(?m)^\s*(?:pub(?:\(crate\))?\s+)?(?:async\s+)?fn\s+([a-z_][a-z0-9_]{3,})",
            r"(?m)^\s*(?:async\s+)?def\s+([a-z_][a-z0-9_]{3,})",
            r"(?m)^func\s+(?:\([^)]*\)\s*)?([A-Za-z_][A-Za-z0-9_]{3,})",
            // Go types
            r"(?m)^type\s+([A-Z][A-Za-z0-9_]{2,})\s+(?:struct|interface)",
        ]
        .iter()
        .map(|p| Regex::new(p).expect("valid"))
        .collect()
    })
}

fn is_test(rel: &str) -> bool {
    let r = rel.to_ascii_lowercase();
    r.contains("/test/")
        || r.contains("/tests/")
        || r.contains("__tests__")
        || r.contains(".test.")
        || r.contains(".spec.")
        || r.ends_with("_test.go")
        || r.starts_with("test")
}

/// Names declared in code.
fn code(cx: &Context, out: &mut Vec<TextName>) {
    let files: Vec<&String> = cx
        .files
        .all()
        .iter()
        .filter(|p| CODE.iter().any(|e| p.ends_with(e)) && !is_test(p))
        .take(MAX_CODE_FILES)
        .collect();
    for rel in files {
        let Ok(src) = cx.files.read(rel) else {
            continue;
        };
        for re in declarations() {
            for c in re.captures_iter(&src) {
                let m = c.get(1).expect("group");
                out.push(TextName {
                    text: m.as_str().to_string(),
                    kind: "identifier",
                    evidence: ev(rel, line_of(&src, m.start()), None),
                    definition: None,
                });
            }
        }
    }
}

fn markdown_res() -> &'static (Regex, Regex, Regex, Regex) {
    static R: OnceLock<(Regex, Regex, Regex, Regex)> = OnceLock::new();
    R.get_or_init(|| {
        (
            // # Heading
            Regex::new(r"(?m)^#{1,6}\s+(.+?)\s*#*\s*$").expect("valid"),
            // **bold** or __bold__
            Regex::new(r"(?:\*\*|__)([A-Za-z][A-Za-z0-9 _/-]{2,40}?)(?:\*\*|__)").expect("valid"),
            // "A ledger is a …" / "**Ledger** means …": a defining sentence.
            Regex::new(r"(?m)(?:^|[.!?]\s+)(?:An?\s+|The\s+)?(?:\*\*|_|`)?([A-Za-z][A-Za-z0-9 -]{2,30}?)(?:\*\*|_|`)?\s+(?:is|are|means)\s+((?:a|an|the|our|what|when|how|where|one|any|each)\b[^.\n]{5,200}\.)").expect("valid"),
            // "- **Term**: definition" glossary-style lists
            Regex::new(r"(?m)^\s*[-*]\s+(?:\*\*|`)([^*`]{2,40})(?:\*\*|`)\s*[:—–-]\s+(.{5,200})$").expect("valid"),
        )
    })
}

/// Headings, bold terms and definitions in the docs.
fn docs(cx: &Context, out: &mut Vec<TextName>) {
    let (heading, bold, defines, listed) = markdown_res();
    let files: Vec<&String> = cx
        .files
        .all()
        .iter()
        .filter(|p| p.ends_with(".md") || p.ends_with(".mdx"))
        // `.rosetta/` holds generated guides, not the product's docs.
        .filter(|p| !p.starts_with(".rosetta/"))
        .filter(|p| {
            !p.eq_ignore_ascii_case("GLOSSARY.md")
                && !p.to_ascii_lowercase().ends_with("/glossary.md")
        })
        .filter(|p| !p.to_ascii_lowercase().contains("changelog"))
        .take(MAX_DOC_FILES)
        .collect();
    for rel in files {
        let Ok(src) = cx.files.read(rel) else {
            continue;
        };
        // Generated documents say nothing new.
        if src.contains("Generated by `rosetta") {
            continue;
        }
        let code_free = strip_code_blocks(&src);
        for c in heading.captures_iter(&code_free) {
            let m = c.get(1).expect("group");
            out.push(TextName {
                text: m
                    .as_str()
                    .trim_matches(|c: char| !c.is_alphanumeric())
                    .to_string(),
                kind: "heading",
                evidence: ev(rel, line_of(&code_free, m.start()), Some(m.as_str())),
                definition: None,
            });
        }
        for c in bold.captures_iter(&code_free) {
            let m = c.get(1).expect("group");
            out.push(TextName {
                text: m.as_str().to_string(),
                kind: "emphasis",
                evidence: ev(rel, line_of(&code_free, m.start()), None),
                definition: None,
            });
        }
        for re in [defines, listed] {
            for c in re.captures_iter(&code_free) {
                let (t, d) = (c.get(1).expect("term"), c.get(2).expect("definition"));
                if t.as_str().split_whitespace().count() > 3 {
                    continue;
                }
                // Part of a file name or path (`docker-compose.yml is …`).
                let before = code_free[..t.start()].chars().next_back();
                let after = code_free[t.end()..].chars().next();
                if matches!(before, Some('.' | '/' | '-' | '_'))
                    || matches!(after, Some('.' | '/' | '-' | '_'))
                {
                    continue;
                }
                let sentence = format!("{} {}", t.as_str().trim(), d.as_str().trim());
                out.push(TextName {
                    text: t.as_str().trim().to_string(),
                    kind: "definition",
                    evidence: ev(rel, line_of(&code_free, t.start()), Some(&sentence)),
                    definition: Some(sentence),
                });
            }
        }
    }
}

/// Blank out fenced code blocks, keeping line numbers.
fn strip_code_blocks(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let mut fenced = false;
    for line in src.split_inclusive('\n') {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
            out.push('\n');
            continue;
        }
        if fenced {
            out.push('\n');
        } else {
            out.push_str(line);
        }
    }
    out
}

/// Commit subjects, when `root` is the top of its own git repository.
fn commits(root: &Path, out: &mut Vec<TextName>) {
    if !root.join(".git").exists() {
        return;
    }
    let Ok(o) = std::process::Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["log", "--no-merges", "--format=%s", "-n", "300"])
        .output()
    else {
        return;
    };
    if !o.status.success() {
        return;
    }
    for (i, subject) in String::from_utf8_lossy(&o.stdout).lines().enumerate() {
        // Conventional-commit prefixes are process, not product.
        let s = subject
            .split_once(':')
            .filter(|(p, _)| p.len() < 20 && !p.contains(' '))
            .map_or(subject, |(_, rest)| rest);
        out.push(TextName {
            text: s.trim().to_string(),
            kind: "commit",
            evidence: ev("git log", i + 1, Some(subject)),
            definition: None,
        });
    }
}

/// Names in the overlay: domains, decisions, tours.
fn overlay(cx: &Context, out: &mut Vec<TextName>) {
    let dir = cx.root.join(".rosetta");
    let Ok(o) = rosetta_overlay::load(&dir) else {
        return;
    };
    let rel = |p: &Path| {
        p.strip_prefix(&cx.root)
            .unwrap_or(p)
            .to_string_lossy()
            .replace('\\', "/")
    };
    for d in &o.domains {
        out.push(TextName {
            text: d.value.name.clone(),
            kind: "overlay",
            evidence: ev(&rel(&d.path), 1, None),
            definition: None,
        });
        for dec in &d.value.decisions {
            out.push(TextName {
                text: dec.title.clone(),
                kind: "overlay",
                evidence: ev(&rel(&d.path), 1, None),
                definition: None,
            });
        }
    }
    for t in &o.tours {
        out.push(TextName {
            text: t.value.title.clone(),
            kind: "overlay",
            evidence: ev(&rel(&t.path), 1, None),
            definition: None,
        });
    }
}

/// Dependency names declared in manifests (runtime and development).
fn deps(cx: &Context) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for rel in cx.files.all() {
        let name = rel.rsplit('/').next().unwrap_or(rel);
        let Ok(src) = (match name {
            "package.json" | "requirements.txt" | "pyproject.toml" | "go.mod" | "Cargo.toml"
            | "Gemfile" => cx.files.read(rel),
            _ => continue,
        }) else {
            continue;
        };
        match name {
            "package.json" => {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&src) {
                    for k in ["dependencies", "devDependencies", "peerDependencies"] {
                        if let Some(o) = v.get(k).and_then(|x| x.as_object()) {
                            out.extend(o.keys().cloned());
                        }
                    }
                }
            }
            "requirements.txt" => {
                for l in src.lines() {
                    let n: String = l
                        .trim()
                        .chars()
                        .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
                        .collect();
                    if !n.is_empty() {
                        out.insert(n.to_ascii_lowercase());
                    }
                }
            }
            "go.mod" => {
                for l in src.lines() {
                    let l = l
                        .trim()
                        .trim_start_matches("require")
                        .trim()
                        .trim_start_matches('(');
                    if let Some(m) = l.split_whitespace().next().filter(|m| m.contains('.')) {
                        out.insert(m.to_string());
                    }
                }
            }
            "Gemfile" => {
                for l in src.lines() {
                    if let Some(rest) = l.trim().strip_prefix("gem ") {
                        out.insert(
                            rest.trim_matches(|c| c == '\'' || c == '"' || c == ' ')
                                .split(['\'', '"'])
                                .next()
                                .unwrap_or("")
                                .to_string(),
                        );
                    }
                }
            }
            _ => {
                if let Ok(t) = src.parse::<toml::Table>() {
                    for k in ["dependencies", "dev-dependencies"] {
                        if let Some(d) = t.get(k).and_then(|x| x.as_table()) {
                            out.extend(d.keys().cloned());
                        }
                    }
                    if let Some(list) = t
                        .get("project")
                        .and_then(|p| p.get("dependencies"))
                        .and_then(|x| x.as_array())
                    {
                        for d in list.iter().filter_map(|x| x.as_str()) {
                            let n: String = d
                                .chars()
                                .take_while(|c| {
                                    c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')
                                })
                                .collect();
                            out.insert(n.to_ascii_lowercase());
                        }
                    }
                }
            }
        }
    }
    out
}

/// Mine a repo's words. `issues` are issue titles from elsewhere (the CLI
/// reads them from a file), recorded as their own source.
pub fn scan(cx: &Context, issues: &[String]) -> Vocab {
    let mut names = Vec::new();
    code(cx, &mut names);
    docs(cx, &mut names);
    commits(&cx.root, &mut names);
    overlay(cx, &mut names);
    for (i, t) in issues.iter().enumerate() {
        names.push(TextName {
            text: t.clone(),
            kind: "issue",
            evidence: ev("issues", i + 1, Some(t)),
            definition: None,
        });
    }
    let registry = crate::registry::Registry::get();
    let general: BTreeSet<String> = registry
        .services
        .iter()
        .flat_map(|s| {
            [s.id.clone(), s.name.to_ascii_lowercase()]
                .into_iter()
                .chain(s.id.split('-').map(str::to_string))
                .chain(s.name.split_whitespace().map(str::to_ascii_lowercase))
        })
        .collect();
    Vocab {
        names,
        deps: deps(cx),
        general,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mines_code_docs_and_definitions() {
        let tmp = tempfile::tempdir().unwrap();
        let d = tmp.path();
        std::fs::create_dir_all(d.join("src")).unwrap();
        std::fs::write(
            d.join("src/ledger.ts"),
            "export class LedgerEntry {}\nexport function settleBatch() {}\n",
        )
        .unwrap();
        std::fs::write(
            d.join("README.md"),
            "# Ledgerly\n\nA **settlement batch** is a group of payouts sent together.\n\n```\n# not a heading\n```\n\n- **Float**: money we hold before payout.\n",
        )
        .unwrap();
        std::fs::write(
            d.join("package.json"),
            r#"{"dependencies":{"next":"15"},"devDependencies":{"vitest":"1"}}"#,
        )
        .unwrap();
        std::fs::write(d.join(".env"), "SECRET_WORD=hunter2\n").unwrap();
        let cx = Context::scan(d, None, &[]).unwrap();
        let v = scan(&cx, &["Settlement batch fails on holidays".into()]);
        let has = |t: &str, k: &str| v.names.iter().any(|n| n.text == t && n.kind == k);
        assert!(has("LedgerEntry", "identifier"));
        assert!(has("settleBatch", "identifier"));
        assert!(has("Ledgerly", "heading"));
        assert!(!v.names.iter().any(|n| n.text.contains("not a heading")));
        assert!(has("settlement batch", "emphasis"));
        let def = v
            .names
            .iter()
            .find(|n| n.kind == "definition" && n.text == "settlement batch")
            .unwrap();
        assert!(
            def.definition
                .as_deref()
                .unwrap()
                .contains("group of payouts")
        );
        assert!(has("Float", "definition"));
        assert!(has("Settlement batch fails on holidays", "issue"));
        assert!(v.deps.contains("next") && v.deps.contains("vitest"));
        assert!(!format!("{v:?}").contains("hunter2"));
    }
}
