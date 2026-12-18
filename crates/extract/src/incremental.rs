//! Incremental extraction for `rosetta atlas serve` (E8.2): only the
//! extractors whose inputs changed run again; the others' fragments are
//! reused, and linking runs over the lot, so links touched by a change
//! are resolved again.
//!
//! An extractor's inputs are the files it read through
//! [`RepoFiles`](crate::files::RepoFiles) on its last run. A change to the
//! repo's file list (a file added, removed or renamed) runs everything.

use crate::files::Reads;
use crate::{
    Context, ExtractError, Extraction, Extractor, Fragment, extractors, finish, run_parallel,
};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

struct Cached {
    fragment: Fragment,
    reads: BTreeSet<String>,
}

/// Extraction state kept between passes.
pub struct Incremental {
    root: PathBuf,
    repo: Option<String>,
    ignore: Vec<String>,
    extractors: Vec<Box<dyn Extractor>>,
    listing: Vec<String>,
    cache: Vec<Option<Cached>>,
}

/// One pass: the extraction and what it took.
pub struct Pass {
    pub extraction: Extraction,
    /// Extractors that ran.
    pub rerun: Vec<&'static str>,
    /// Extractors whose last result was reused.
    pub reused: usize,
}

impl Incremental {
    pub fn new(root: &Path, repo: Option<String>, ignore: &[String]) -> Incremental {
        let extractors = extractors::for_profiles(&extractors::profiles_of(root));
        let n = extractors.len();
        Incremental {
            root: root.to_path_buf(),
            repo,
            ignore: ignore.to_vec(),
            extractors,
            listing: Vec::new(),
            cache: (0..n).map(|_| None).collect(),
        }
    }

    /// Extract again. `changed` lists repo-relative paths that changed since
    /// the last pass; `None` means unknown, and everything runs.
    pub fn pass(&mut self, changed: Option<&[String]>) -> Result<Pass, ExtractError> {
        self.pass_with_progress(changed, |_, _, _| {})
    }

    /// Report the file count, total jobs and remaining extractor names as
    /// workers finish. Fragment merging still follows registration order.
    pub fn pass_with_progress(
        &mut self,
        changed: Option<&[String]>,
        report: impl Fn(usize, usize, &[&'static str]) + Sync,
    ) -> Result<Pass, ExtractError> {
        let cx = Context::scan(&self.root, self.repo.clone(), &self.ignore)?;
        let listing_changed = cx.files.all() != self.listing.as_slice();
        let changed: Option<BTreeSet<&str>> =
            changed.map(|c| c.iter().map(String::as_str).collect());
        let stale: Vec<usize> = (0..self.extractors.len())
            .filter(|&i| match (&self.cache[i], &changed) {
                (None, _) | (_, None) => true,
                _ if listing_changed => true,
                (Some(c), Some(ch)) => c.reads.iter().any(|r| ch.contains(r.as_str())),
            })
            .collect();
        // Each extractor that runs gets its own recording view of the files.
        let mut contexts: Vec<(Context, Reads)> = Vec::new();
        for _ in &stale {
            let (files, reads) = cx.files.recording();
            contexts.push((
                Context {
                    root: cx.root.clone(),
                    repo: cx.repo.clone(),
                    files,
                },
                reads,
            ));
        }
        let jobs: Vec<(&dyn Extractor, &Context)> = stale
            .iter()
            .zip(&contexts)
            .map(|(&i, (c, _))| (self.extractors[i].as_ref(), c))
            .collect();
        let pending = std::sync::Mutex::new(jobs.iter().map(|(e, _)| e.name()).collect::<Vec<_>>());
        let count = cx.files.all().len();
        report(count, jobs.len(), &pending.lock().expect("pending jobs"));
        let fresh = run_parallel(&jobs, &|name| {
            let mut left = pending.lock().expect("pending jobs");
            left.retain(|&job| job != name);
            report(count, jobs.len(), &left);
        })?;
        let mut rerun = Vec::new();
        for ((&i, (_, reads)), fragment) in stale.iter().zip(&contexts).zip(fresh) {
            let reads = reads.lock().map(|r| r.clone()).unwrap_or_default();
            self.cache[i] = Some(Cached { fragment, reads });
            rerun.push(self.extractors[i].name());
        }
        self.listing = cx.files.all().to_vec();
        let fragments = self
            .extractors
            .iter()
            .zip(&self.cache)
            .map(|(e, c)| {
                (
                    e.name().to_string(),
                    c.as_ref()
                        .expect("every extractor has run")
                        .fragment
                        .clone(),
                )
            })
            .collect();
        let extraction = finish(&cx, fragments)?;
        Ok(Pass {
            extraction,
            reused: self.extractors.len() - rerun.len(),
            rerun,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_counts_completed_workers_before_linking() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("package.json"), r#"{"name":"demo"}"#).unwrap();
        let mut inc = Incremental::new(tmp.path(), None, &[]);
        let remaining = std::sync::Mutex::new(Vec::new());
        let pass = inc
            .pass_with_progress(None, |files, total, pending| {
                assert_eq!(files, 1);
                let mut events = remaining.lock().unwrap();
                assert_eq!(total - pending.len(), events.len());
                events.push(pending.to_vec());
            })
            .unwrap();
        let stages = remaining.into_inner().unwrap();
        assert_eq!(stages[0], pass.rerun);
        assert!(stages.last().unwrap().is_empty());
        assert_eq!(stages.len(), pass.rerun.len() + 1);
    }

    #[test]
    fn only_affected_extractors_run_and_the_result_matches_a_full_run() {
        let tmp = tempfile::tempdir().unwrap();
        let d = tmp.path();
        std::fs::write(
            d.join("docker-compose.yml"),
            "services:\n  api:\n    image: shop/api:1\n  db:\n    image: postgres:16\n",
        )
        .unwrap();
        std::fs::create_dir(d.join("api")).unwrap();
        std::fs::write(
            d.join("api/package.json"),
            r#"{"name":"api","dependencies":{"stripe":"1"}}"#,
        )
        .unwrap();
        let mut inc = Incremental::new(d, None, &[]);
        let first = inc.pass(None).unwrap();
        assert_eq!(first.reused, 0);
        // Change the compose file only.
        std::fs::write(
            d.join("docker-compose.yml"),
            "services:\n  api:\n    image: shop/api:2\n  db:\n    image: postgres:16\n  cache:\n    image: redis:7\n",
        )
        .unwrap();
        let second = inc.pass(Some(&["docker-compose.yml".to_string()])).unwrap();
        assert!(second.rerun.contains(&"compose"), "{:?}", second.rerun);
        assert!(second.reused > 0, "{:?}", second.rerun);
        assert!(!second.rerun.contains(&"terraform"));
        let full = crate::extract_repo(d, None, &[]).unwrap();
        assert_eq!(second.extraction.to_json(), full.to_json());
        // A new file runs everything.
        std::fs::write(d.join("fly.toml"), "app = \"api\"\n").unwrap();
        let third = inc.pass(Some(&["fly.toml".to_string()])).unwrap();
        assert_eq!(third.reused, 0);
    }
}
