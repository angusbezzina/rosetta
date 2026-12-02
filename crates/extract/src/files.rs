//! The repo's files, listed once in a fixed order, and the only way
//! extractors may read them.
//!
//! [`RepoFiles::read`] refuses files that hold secret values: `.env` and its
//! variants (but not `.env.example` and friends), Terraform state, private
//! keys and credential stores. Extractors that need variable *names* from a
//! file that also holds values must parse names and drop values themselves,
//! and must never put a value in evidence.

use std::path::{Path, PathBuf};

/// Directories never walked.
const SKIP_DIRS: &[&str] = &[
    ".git",
    "node_modules",
    "target",
    "vendor",
    "dist",
    "build",
    ".next",
    ".terraform",
    ".venv",
    "venv",
    "__pycache__",
    ".turbo",
    ".cache",
    // Test data: sample repos and golden files, not the product.
    "fixtures",
    "testdata",
    "__fixtures__",
];

/// Files larger than this are listed but not read.
pub const MAX_READ_BYTES: u64 = 1024 * 1024;

/// Why a read was refused.
#[derive(Debug, thiserror::Error)]
pub enum ReadError {
    #[error("{0}: holds secret values; extractors may not read it")]
    Secret(String),
    #[error("{0}: excluded by the ignore list")]
    Ignored(String),
    #[error("{0}: larger than {MAX_READ_BYTES} bytes")]
    TooLarge(String),
    #[error("{path}: {source}")]
    Io {
        path: String,
        source: std::io::Error,
    },
}

/// Whether a repo-relative path names a file that holds secret values.
pub fn is_secret_path(rel: &str) -> bool {
    let name = rel.rsplit('/').next().unwrap_or(rel).to_ascii_lowercase();
    let env_template = [".example", ".sample", ".template", ".dist", ".defaults"]
        .iter()
        .any(|s| name.ends_with(s));
    if (name == ".env" || name.starts_with(".env.") || name.ends_with(".env")) && !env_template {
        return true;
    }
    if name.ends_with(".tfstate")
        || name.ends_with(".tfstate.backup")
        || name.ends_with(".tfvars.json") && name.contains("secret")
    {
        return true;
    }
    if name.ends_with(".pem")
        || name.ends_with(".key")
        || name.ends_with(".p12")
        || name.ends_with(".pfx")
        || name.ends_with(".jks")
        || name.starts_with("id_rsa")
        || name.starts_with("id_ed25519")
        || name.starts_with("id_ecdsa")
    {
        return true;
    }
    matches!(
        name.as_str(),
        ".npmrc"
            | ".pypirc"
            | ".netrc"
            | ".git-credentials"
            | "credentials.json"
            | "service-account.json"
    ) || name.ends_with(".auto.tfvars") && name.contains("secret")
        || rel.contains("/.aws/")
        || name.starts_with("secrets.")
            && (name.ends_with(".enc.yaml") || name.ends_with(".dec.yaml"))
        || name.ends_with(".secrets.yaml")
        || name.ends_with(".secrets.yml")
}

/// Files an extractor read, recorded for incremental extraction.
pub type Reads = std::sync::Arc<std::sync::Mutex<std::collections::BTreeSet<String>>>;

/// The files of one repo, sorted, `/`-separated and relative to the root.
#[derive(Debug, Clone, Default)]
pub struct RepoFiles {
    root: PathBuf,
    paths: std::sync::Arc<Vec<String>>,
    ignore: Vec<String>,
    /// When set, every path asked for is recorded here.
    reads: Option<Reads>,
}

impl RepoFiles {
    /// Walk `root`, honouring `.gitignore`, skipping vendored and build
    /// directories and anything under an `ignore` prefix.
    pub fn scan(root: &Path, ignore: &[String]) -> std::io::Result<RepoFiles> {
        let mut paths = Vec::new();
        let walker = ignore::WalkBuilder::new(root)
            .hidden(false)
            .git_ignore(true)
            .git_global(false)
            .git_exclude(false)
            .require_git(false)
            .parents(false)
            .filter_entry(|e| {
                let name = e.file_name().to_string_lossy();
                !(e.file_type().is_some_and(|t| t.is_dir()) && SKIP_DIRS.contains(&name.as_ref()))
            })
            .build();
        for entry in walker {
            let entry = entry.map_err(std::io::Error::other)?;
            if !entry.file_type().is_some_and(|t| t.is_file()) {
                continue;
            }
            let rel = entry
                .path()
                .strip_prefix(root)
                .expect("walked under root")
                .components()
                .map(|c| c.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/");
            if !ignore.iter().any(|i| under(&rel, i)) {
                paths.push(rel);
            }
        }
        paths.sort();
        Ok(RepoFiles {
            root: root.to_path_buf(),
            paths: std::sync::Arc::new(paths),
            ignore: ignore.to_vec(),
            reads: None,
        })
    }

    /// A copy that records every file read through it.
    pub fn recording(&self) -> (RepoFiles, Reads) {
        let reads = Reads::default();
        let mut f = self.clone();
        f.reads = Some(reads.clone());
        (f, reads)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Every listed file, sorted.
    pub fn all(&self) -> &[String] {
        &self.paths
    }

    /// Files whose name (last segment) is exactly `name`.
    pub fn named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a str> + 'a {
        self.paths
            .iter()
            .map(String::as_str)
            .filter(move |p| p.rsplit('/').next() == Some(name))
    }

    /// Files whose path ends with `suffix` (such as `.tf`).
    pub fn ending<'a>(&'a self, suffix: &'a str) -> impl Iterator<Item = &'a str> + 'a {
        self.paths
            .iter()
            .map(String::as_str)
            .filter(move |p| p.ends_with(suffix))
    }

    /// Files under a directory prefix (such as `.github/workflows`).
    pub fn under<'a>(&'a self, dir: &'a str) -> impl Iterator<Item = &'a str> + 'a {
        self.paths
            .iter()
            .map(String::as_str)
            .filter(move |p| under(p, dir))
    }

    pub fn contains(&self, rel: &str) -> bool {
        self.paths.binary_search_by(|p| p.as_str().cmp(rel)).is_ok()
    }

    /// Read a file, unless it holds secrets, is ignored or is too large.
    pub fn read(&self, rel: &str) -> Result<String, ReadError> {
        if let Some(r) = &self.reads
            && let Ok(mut set) = r.lock()
        {
            set.insert(rel.to_string());
        }
        if is_secret_path(rel) {
            return Err(ReadError::Secret(rel.to_string()));
        }
        if self.ignore.iter().any(|i| under(rel, i)) {
            return Err(ReadError::Ignored(rel.to_string()));
        }
        let path = self.root.join(rel);
        let io = |source| ReadError::Io {
            path: rel.to_string(),
            source,
        };
        let len = std::fs::metadata(&path).map_err(io)?.len();
        if len > MAX_READ_BYTES {
            return Err(ReadError::TooLarge(rel.to_string()));
        }
        std::fs::read_to_string(&path).map_err(io)
    }
}

/// Whether `rel` is `prefix` or inside it.
pub fn under(rel: &str, prefix: &str) -> bool {
    let prefix = prefix.trim_end_matches('/');
    rel == prefix || rel.starts_with(prefix) && rel.as_bytes().get(prefix.len()) == Some(&b'/')
}

/// The parent directory of a repo-relative path (`""` for the root).
pub fn parent(rel: &str) -> &str {
    rel.rsplit_once('/').map(|(d, _)| d).unwrap_or("")
}

/// Join a repo-relative directory and a relative path, resolving `.` and `..`.
/// Returns `None` if the result escapes the repo.
pub fn join(dir: &str, rel: &str) -> Option<String> {
    let mut parts: Vec<&str> = dir.split('/').filter(|s| !s.is_empty()).collect();
    for seg in rel.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            s => parts.push(s),
        }
    }
    Some(parts.join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_paths() {
        for p in [
            ".env",
            "apps/web/.env.local",
            ".env.production",
            "prod.env",
            "infra/terraform.tfstate",
            "infra/terraform.tfstate.backup",
            "certs/server.key",
            "tls.pem",
            ".npmrc",
            "home/.aws/credentials",
            "deploy/values.secrets.yaml",
        ] {
            assert!(is_secret_path(p), "{p}");
        }
        for p in [
            ".env.example",
            "apps/web/.env.sample",
            ".env.template",
            "src/env.ts",
            "k8s/secrets.yaml",
            "terraform.tfvars",
            "keyboard.ts",
        ] {
            assert!(!is_secret_path(p), "{p}");
        }
    }

    #[test]
    fn path_helpers() {
        assert!(under("a/b/c", "a/b"));
        assert!(!under("a/bc", "a/b"));
        assert_eq!(parent("a/b/c.txt"), "a/b");
        assert_eq!(parent("c.txt"), "");
        assert_eq!(join("a/b", "../c").as_deref(), Some("a/c"));
        assert_eq!(join("", "./x/y").as_deref(), Some("x/y"));
        assert_eq!(join("a", "../.."), None);
    }

    #[test]
    fn scan_skips_and_refuses() {
        let tmp = tempfile::tempdir().unwrap();
        let w = |p: &str, s: &str| {
            let f = tmp.path().join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, s).unwrap();
        };
        w("b.txt", "b");
        w("a/x.txt", "x");
        w("node_modules/m/index.js", "m");
        w(".env", "SECRET=1");
        w("old/x", "o");
        let files = RepoFiles::scan(tmp.path(), &["old".into()]).unwrap();
        assert_eq!(files.all(), [".env", "a/x.txt", "b.txt"]);
        assert!(matches!(files.read(".env"), Err(ReadError::Secret(_))));
        assert_eq!(files.read("a/x.txt").unwrap(), "x");
    }
}
