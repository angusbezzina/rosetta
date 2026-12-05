//! Writing the overlay (E3.3) without disturbing it.
//!
//! [`OverlayEdit`] opens `.rosetta/` files as `toml_edit` documents, so
//! comments, key order, quoting and array layout survive. Every change is
//! the smallest one TOML allows: adding a member to `members = ["a", "b"]`
//! changes that one line; adding one to a multi-line array adds one line in
//! the array's own indentation; renaming an ID rewrites only the strings
//! that hold it. [`OverlayEdit::save`] writes only the files that changed.
//!
//! Every write is followed by a reload through [`crate::load`] in the
//! callers that matter (`rosetta triage`, `rosetta overlay relink`), so an
//! edit can never leave an overlay that does not validate.

use crate::schema::Answer;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use toml_edit::{Array, ArrayOfTables, DocumentMut, Item, Table, Value};

/// The overlay directory, opened for editing.
pub struct OverlayEdit {
    dir: PathBuf,
    /// Relative path -> (text on disk, or `None` for a new file; document).
    files: BTreeMap<String, (Option<String>, DocumentMut)>,
}

#[derive(Debug, thiserror::Error)]
pub enum EditError {
    #[error("{0}: {1}")]
    Io(PathBuf, std::io::Error),
    #[error("{0}: not valid TOML: {1}")]
    Parse(PathBuf, toml_edit::TomlError),
    #[error("{0}")]
    Invalid(String),
}

impl OverlayEdit {
    /// Open `dir` (usually `.rosetta`). Files are read when first touched.
    pub fn open(dir: impl Into<PathBuf>) -> OverlayEdit {
        OverlayEdit {
            dir: dir.into(),
            files: BTreeMap::new(),
        }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The document at `rel`, read from disk or new.
    fn doc(&mut self, rel: &str) -> Result<&mut DocumentMut, EditError> {
        if !self.files.contains_key(rel) {
            let path = self.dir.join(rel);
            let (orig, doc) = match std::fs::read_to_string(&path) {
                Ok(s) => {
                    let d = s
                        .parse::<DocumentMut>()
                        .map_err(|e| EditError::Parse(path.clone(), e))?;
                    (Some(s), d)
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => (None, DocumentMut::new()),
                Err(e) => return Err(EditError::Io(path, e)),
            };
            self.files.insert(rel.to_string(), (orig, doc));
        }
        Ok(&mut self.files.get_mut(rel).expect("inserted").1)
    }

    /// Every `.toml` file in the overlay, relative to its directory.
    fn all_files(&self) -> Vec<String> {
        let mut out = Vec::new();
        for sub in ["", "domains", "tours"] {
            let Ok(rd) = std::fs::read_dir(self.dir.join(sub)) else {
                continue;
            };
            for e in rd.flatten() {
                let p = e.path();
                if p.is_file() && p.extension().is_some_and(|x| x == "toml") {
                    let name = p
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_string();
                    out.push(if sub.is_empty() {
                        name
                    } else {
                        format!("{sub}/{name}")
                    });
                }
            }
        }
        for k in self.files.keys() {
            out.push(k.clone());
        }
        out.sort();
        out.dedup();
        out
    }

    /// Add `part` to domain `domain`, creating `domains/<domain>.toml` if
    /// needed. Returns false if it is already a member.
    pub fn add_member(&mut self, domain: &str, part: &str) -> Result<bool, EditError> {
        if rosetta_ir::slugify(domain) != domain {
            return Err(EditError::Invalid(format!(
                "domain id `{domain}` must be a slug"
            )));
        }
        let rel = format!("domains/{domain}.toml");
        let doc = self.doc(&rel)?;
        if doc.get("id").is_none() {
            doc["id"] = toml_edit::value(domain);
            doc["name"] = toml_edit::value(title_case(domain));
        }
        if doc.get("members").is_none() {
            doc["members"] = toml_edit::value(Array::new());
        }
        let arr = doc["members"]
            .as_array_mut()
            .ok_or_else(|| EditError::Invalid(format!("{rel}: `members` is not an array")))?;
        if arr.iter().any(|v| v.as_str() == Some(part)) {
            return Ok(false);
        }
        push(arr, part);
        Ok(true)
    }

    /// Replace every string value exactly equal to `from` with `to`, in
    /// every overlay file. Returns how many were replaced.
    pub fn rename_id(&mut self, from: &str, to: &str) -> Result<usize, EditError> {
        let mut n = 0;
        for rel in self.all_files() {
            if rel == crate::relink::LOCK_FILE {
                continue;
            }
            let doc = self.doc(&rel)?;
            n += rename_in_table(doc.as_table_mut(), from, to);
        }
        Ok(n)
    }

    /// Append a term to `glossary.toml`.
    pub fn add_term(
        &mut self,
        term: &str,
        definition: &str,
        refs: &[String],
        proposed_by_agent: bool,
    ) -> Result<(), EditError> {
        let doc = self.doc("glossary.toml")?;
        let mut t = Table::new();
        t["term"] = toml_edit::value(term);
        t["definition"] = toml_edit::value(definition);
        if !refs.is_empty() {
            let mut a = Array::new();
            for r in refs {
                push(&mut a, r);
            }
            t["refs"] = toml_edit::value(a);
        }
        if proposed_by_agent {
            t["status"] = toml_edit::value("proposed");
            t["author"] = toml_edit::value("agent");
        }
        array_of_tables(doc, "term")?.push(t);
        Ok(())
    }

    /// Add `alias` to the glossary term spelled `term` (case-insensitive).
    pub fn add_term_alias(&mut self, term: &str, alias: &str) -> Result<bool, EditError> {
        let doc = self.doc("glossary.toml")?;
        let terms = array_of_tables(doc, "term")?;
        let Some(t) = terms.iter_mut().find(|t| {
            t.get("term")
                .and_then(Item::as_str)
                .is_some_and(|s| s.eq_ignore_ascii_case(term))
        }) else {
            return Err(EditError::Invalid(format!(
                "glossary.toml has no term `{term}`"
            )));
        };
        if t.get("aliases").is_none() {
            t["aliases"] = toml_edit::value(Array::new());
        }
        let arr = t["aliases"]
            .as_array_mut()
            .ok_or_else(|| EditError::Invalid("`aliases` is not an array".into()))?;
        if arr
            .iter()
            .any(|v| v.as_str().is_some_and(|s| s.eq_ignore_ascii_case(alias)))
        {
            return Ok(false);
        }
        push(arr, alias);
        Ok(true)
    }

    /// Record a triage answer in `triage.toml`, replacing an earlier answer
    /// to the same question.
    pub fn answer(
        &mut self,
        key: &str,
        answer: Answer,
        value: Option<&str>,
        by: &str,
        date: &str,
    ) -> Result<(), EditError> {
        let date: toml_edit::Datetime = date
            .parse()
            .map_err(|e| EditError::Invalid(format!("date `{date}`: {e}")))?;
        let doc = self.doc("triage.toml")?;
        let tables = array_of_tables(doc, "decision")?;
        let existing = tables
            .iter_mut()
            .find(|t| t.get("key").and_then(Item::as_str) == Some(key));
        let t = match existing {
            Some(t) => t,
            None => {
                let mut t = Table::new();
                t["key"] = toml_edit::value(key);
                tables.push(t);
                tables.iter_mut().last().expect("pushed")
            }
        };
        t["answer"] = toml_edit::value(answer.as_str());
        match value {
            Some(v) => t["value"] = toml_edit::value(v),
            None => {
                t.remove("value");
            }
        }
        t["by"] = toml_edit::value(by);
        t["date"] = toml_edit::value(date);
        Ok(())
    }

    /// The domain file that lists `part` as a member, if any.
    pub fn domain_of(&mut self, part: &str) -> Result<Option<String>, EditError> {
        for rel in self.all_files() {
            let Some(id) = rel
                .strip_prefix("domains/")
                .and_then(|r| r.strip_suffix(".toml"))
            else {
                continue;
            };
            let id = id.to_string();
            let doc = self.doc(&rel)?;
            let member = doc
                .get("members")
                .and_then(Item::as_array)
                .is_some_and(|a| a.iter().any(|v| v.as_str() == Some(part)));
            if member {
                return Ok(Some(id));
            }
        }
        Ok(None)
    }

    /// Append a why for `target` to `domain` (adding it as a member if
    /// needed). Agent-written whys are `proposed` (D7).
    pub fn add_why(
        &mut self,
        domain: &str,
        target: &str,
        text: &str,
        by: &str,
        date: &str,
        agent: bool,
    ) -> Result<(), EditError> {
        let date: toml_edit::Datetime = date
            .parse()
            .map_err(|e| EditError::Invalid(format!("date `{date}`: {e}")))?;
        if text.trim().is_empty() {
            return Err(EditError::Invalid("a why needs some text".into()));
        }
        self.add_member(domain, target)?;
        let doc = self.doc(&format!("domains/{domain}.toml"))?;
        let mut t = Table::new();
        t["target"] = toml_edit::value(target);
        t["text"] = toml_edit::value(text.trim());
        t["by"] = toml_edit::value(by);
        t["date"] = toml_edit::value(date);
        if agent {
            t["status"] = toml_edit::value("proposed");
            t["author"] = toml_edit::value("agent");
        }
        array_of_tables(doc, "why")?.push(t);
        Ok(())
    }

    /// Append a why written by a person in the viewer: `proposed` until a
    /// reviewed PR accepts it (E8.4).
    pub fn propose_why(
        &mut self,
        domain: &str,
        target: &str,
        text: &str,
        by: &str,
        date: &str,
    ) -> Result<(), EditError> {
        self.add_why(domain, target, text, by, date, false)?;
        let doc = self.doc(&format!("domains/{domain}.toml"))?;
        if let Some(last) = array_of_tables(doc, "why")?.iter_mut().last() {
            last["status"] = toml_edit::value("proposed");
        }
        Ok(())
    }

    /// Append a proposed decision about `targets` to `domain`.
    pub fn propose_decision(
        &mut self,
        domain: &str,
        targets: &[String],
        title: &str,
        text: &str,
        by: &str,
        date: &str,
    ) -> Result<String, EditError> {
        let parsed: toml_edit::Datetime = date
            .parse()
            .map_err(|e| EditError::Invalid(format!("date `{date}`: {e}")))?;
        if title.trim().is_empty() || text.trim().is_empty() {
            return Err(EditError::Invalid(
                "a decision needs a title and some text".into(),
            ));
        }
        for t in targets {
            self.add_member(domain, t)?;
        }
        let doc = self.doc(&format!("domains/{domain}.toml"))?;
        let base = rosetta_ir::slugify(title);
        let base = if base.is_empty() {
            "decision".to_string()
        } else {
            base
        };
        let taken: Vec<String> = doc
            .get("decision")
            .and_then(Item::as_array_of_tables)
            .map(|a| {
                a.iter()
                    .filter_map(|t| t.get("id").and_then(Item::as_str).map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        let mut id = base.clone();
        let mut n = 1;
        while taken.contains(&id) {
            n += 1;
            id = format!("{base}-{n}");
        }
        let mut t = Table::new();
        t["id"] = toml_edit::value(id.as_str());
        t["title"] = toml_edit::value(title.trim());
        t["text"] = toml_edit::value(text.trim());
        t["date"] = toml_edit::value(parsed);
        t["by"] = toml_edit::value(by);
        let mut arr = Array::new();
        for x in targets {
            arr.push(x.as_str());
        }
        t["targets"] = toml_edit::value(arr);
        t["status"] = toml_edit::value("proposed");
        array_of_tables(doc, "decision")?.push(t);
        Ok(id)
    }

    /// Move `part` into `domain`: drop it from any other domain's members,
    /// then add it. Returns the domain it left, if any.
    pub fn move_to_domain(
        &mut self,
        part: &str,
        domain: &str,
    ) -> Result<Option<String>, EditError> {
        let mut left = None;
        // Reasons about the part go with it: whys, hosting reasons and
        // decisions about it alone.
        let mut carried: Vec<(&'static str, Table)> = Vec::new();
        for rel in self.all_files() {
            let Some(id) = rel
                .strip_prefix("domains/")
                .and_then(|r| r.strip_suffix(".toml"))
                .map(str::to_string)
            else {
                continue;
            };
            if id == domain {
                continue;
            }
            let doc = self.doc(&rel)?;
            if let Some(arr) = doc.get_mut("members").and_then(Item::as_array_mut) {
                let before = arr.len();
                arr.retain(|v| v.as_str() != Some(part));
                if arr.len() != before {
                    left = Some(id);
                }
            }
            for key in ["why", "hosting", "decision"] {
                let Some(aot) = doc.get_mut(key).and_then(Item::as_array_of_tables_mut) else {
                    continue;
                };
                let mut i = 0;
                while i < aot.len() {
                    let t = aot.get(i).expect("in range");
                    if about(key, t) == [part.to_string()] {
                        carried.push((key, t.clone()));
                        aot.remove(i);
                    } else {
                        i += 1;
                    }
                }
                if aot.is_empty() {
                    doc.remove(key);
                }
            }
        }
        self.add_member(domain, part)?;
        let doc = self.doc(&format!("domains/{domain}.toml"))?;
        for (key, t) in carried {
            array_of_tables(doc, key)?.push(t);
        }
        Ok(left)
    }

    /// Set a domain's display name (its label on the map).
    pub fn set_domain_name(&mut self, domain: &str, name: &str) -> Result<(), EditError> {
        if name.trim().is_empty() {
            return Err(EditError::Invalid("a domain needs a name".into()));
        }
        let rel = format!("domains/{domain}.toml");
        if !self.dir.join(&rel).is_file() && !self.files.contains_key(&rel) {
            return Err(EditError::Invalid(format!("no domain `{domain}`")));
        }
        let doc = self.doc(&rel)?;
        doc["name"] = toml_edit::value(name.trim());
        Ok(())
    }

    /// Write a new tour, `tours/<id>.toml` (E9.4: recorded in the viewer).
    pub fn write_tour(
        &mut self,
        id: &str,
        title: &str,
        description: Option<&str>,
        steps: &[(String, Option<String>, String)],
    ) -> Result<(), EditError> {
        if rosetta_ir::slugify(id) != id || id.is_empty() {
            return Err(EditError::Invalid(format!("tour id `{id}` must be a slug")));
        }
        if steps.is_empty() {
            return Err(EditError::Invalid("a tour needs at least one step".into()));
        }
        let rel = format!("tours/{id}.toml");
        if self.dir.join(&rel).is_file() {
            return Err(EditError::Invalid(format!("tour `{id}` already exists")));
        }
        let doc = self.doc(&rel)?;
        doc["id"] = toml_edit::value(id);
        doc["title"] = toml_edit::value(title.trim());
        if let Some(d) = description.filter(|d| !d.trim().is_empty()) {
            doc["description"] = toml_edit::value(d.trim());
        }
        let aot = array_of_tables(doc, "step")?;
        for (target, title, text) in steps {
            let mut t = Table::new();
            t["target"] = toml_edit::value(target.as_str());
            if let Some(x) = title.as_deref().filter(|x| !x.trim().is_empty()) {
                t["title"] = toml_edit::value(x.trim());
            }
            t["text"] = toml_edit::value(text.trim());
            aot.push(t);
        }
        Ok(())
    }

    /// Append a `[[boundary]]` to `atlas.toml`.
    pub fn add_boundary(
        &mut self,
        id: &str,
        text: &str,
        from: &str,
        to: &str,
        except: &[String],
    ) -> Result<(), EditError> {
        if rosetta_ir::slugify(id) != id {
            return Err(EditError::Invalid(format!(
                "boundary id `{id}` must be a slug"
            )));
        }
        let doc = self.doc("atlas.toml")?;
        if doc
            .get("boundary")
            .and_then(Item::as_array_of_tables)
            .is_some_and(|a| {
                a.iter()
                    .any(|t| t.get("id").and_then(Item::as_str) == Some(id))
            })
        {
            return Err(EditError::Invalid(format!(
                "boundary `{id}` already exists"
            )));
        }
        let mut t = Table::new();
        t["id"] = toml_edit::value(id);
        t["text"] = toml_edit::value(text.trim());
        t["from"] = toml_edit::value(from);
        t["to"] = toml_edit::value(to);
        if !except.is_empty() {
            let mut arr = Array::new();
            for x in except {
                arr.push(x.as_str());
            }
            t["except"] = toml_edit::value(arr);
        }
        array_of_tables(doc, "boundary")?.push(t);
        Ok(())
    }

    /// Every curated table (why, decision, hosting, term) for which `f`
    /// returns true gets `edit` applied. Returns how many matched.
    fn each_note(
        &mut self,
        f: &dyn Fn(&str, &Table) -> bool,
        edit: &dyn Fn(&mut Table),
    ) -> Result<usize, EditError> {
        let mut n = 0;
        for rel in self.all_files() {
            let keys: &[&str] = if rel.starts_with("domains/") {
                &["why", "decision", "hosting"]
            } else if rel == "glossary.toml" {
                &["term"]
            } else {
                continue;
            };
            let doc = self.doc(&rel)?;
            for key in keys {
                let Some(arr) = doc.get_mut(key).and_then(Item::as_array_of_tables_mut) else {
                    continue;
                };
                for t in arr.iter_mut() {
                    if f(key, t) {
                        edit(t);
                        n += 1;
                    }
                }
            }
        }
        Ok(n)
    }

    /// Accept proposed content about any of `targets` (every proposed item
    /// when empty), recording the person who approved it. Returns how many.
    pub fn accept(&mut self, targets: &[String], approved_by: &str) -> Result<usize, EditError> {
        let approved_by = approved_by.to_string();
        self.each_note(
            &|key, t| {
                t.get("status").and_then(Item::as_str) == Some("proposed")
                    && (targets.is_empty() || about(key, t).iter().any(|a| targets.contains(a)))
            },
            &|t| {
                t["status"] = toml_edit::value("accepted");
                t["approved_by"] = toml_edit::value(approved_by.as_str());
            },
        )
    }

    /// Mark every why, decision and hosting reason about `target` as
    /// reviewed on `date`. Returns how many.
    pub fn mark_reviewed(&mut self, target: &str, date: &str) -> Result<usize, EditError> {
        let date: toml_edit::Datetime = date
            .parse()
            .map_err(|e| EditError::Invalid(format!("date `{date}`: {e}")))?;
        self.each_note(
            &|key, t| key != "term" && about(key, t).iter().any(|a| a == target),
            &|t| t["reviewed"] = toml_edit::value(date),
        )
    }

    /// Replace a whole file's text (the lock file, which nobody edits).
    pub(crate) fn set_raw(&mut self, rel: &str, doc: DocumentMut) -> Result<(), EditError> {
        self.doc(rel)?;
        self.files.get_mut(rel).expect("loaded").1 = doc;
        Ok(())
    }

    /// The new text of every file that would change.
    pub fn changes(&self) -> Vec<(PathBuf, String)> {
        self.files
            .iter()
            .filter_map(|(rel, (orig, doc))| {
                let text = doc.to_string();
                (orig.as_deref() != Some(text.as_str())).then(|| (self.dir.join(rel), text))
            })
            .collect()
    }

    /// Create `atlas.toml` naming the product, if the overlay has none.
    pub fn ensure_atlas(&mut self, product: &str) -> Result<bool, EditError> {
        let doc = self.doc("atlas.toml")?;
        if doc.get("product").is_some() {
            return Ok(false);
        }
        let mut t = Table::new();
        t["name"] = toml_edit::value(product);
        doc.insert("product", Item::Table(t));
        Ok(true)
    }

    /// Select the product's profiles, unless the file already names some.
    pub fn ensure_profiles(&mut self, profiles: &[&str]) -> Result<bool, EditError> {
        let doc = self.doc("atlas.toml")?;
        let Some(product) = doc.get_mut("product").and_then(Item::as_table_mut) else {
            return Ok(false);
        };
        if product.contains_key("profiles") {
            return Ok(false);
        }
        let mut list = toml_edit::Array::new();
        for p in profiles {
            list.push(*p);
        }
        product["profiles"] = toml_edit::value(list);
        Ok(true)
    }

    /// [`OverlayEdit::save`], then load the overlay; if it no longer
    /// validates, put every file back as it was and fail.
    pub fn save_checked(&mut self) -> Result<Vec<PathBuf>, EditError> {
        let before: Vec<(PathBuf, Option<String>)> = self
            .files
            .iter()
            .map(|(rel, (orig, _))| (self.dir.join(rel), orig.clone()))
            .collect();
        let written = self.save()?;
        if let Err(diags) = crate::load(&self.dir) {
            for (path, orig) in before {
                if !written.contains(&path) {
                    continue;
                }
                let _ = match orig {
                    Some(text) => std::fs::write(&path, text),
                    None => std::fs::remove_file(&path),
                };
            }
            let msgs: Vec<String> = diags.iter().map(ToString::to_string).collect();
            return Err(EditError::Invalid(format!(
                "the edit would leave an invalid overlay, so nothing was written:\n  {}",
                msgs.join("\n  ")
            )));
        }
        Ok(written)
    }

    /// Write the files that changed. Returns their paths.
    pub fn save(&mut self) -> Result<Vec<PathBuf>, EditError> {
        let changes = self.changes();
        for (path, text) in &changes {
            if let Some(d) = path.parent() {
                std::fs::create_dir_all(d).map_err(|e| EditError::Io(d.to_path_buf(), e))?;
            }
            std::fs::write(path, text).map_err(|e| EditError::Io(path.clone(), e))?;
        }
        for (orig, doc) in self.files.values_mut() {
            *orig = Some(doc.to_string());
        }
        Ok(changes.into_iter().map(|(p, _)| p).collect())
    }
}

fn title_case(slug: &str) -> String {
    slug.split('-')
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            match c.next() {
                Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn array_of_tables<'d>(
    doc: &'d mut DocumentMut,
    key: &str,
) -> Result<&'d mut ArrayOfTables, EditError> {
    if doc.get(key).is_none() {
        doc[key] = Item::ArrayOfTables(ArrayOfTables::new());
    }
    doc[key]
        .as_array_of_tables_mut()
        .ok_or_else(|| EditError::Invalid(format!("`{key}` is not an array of tables")))
}

/// The part IDs (or for a term, the spelling) a curated table is about.
fn about(key: &str, t: &Table) -> Vec<String> {
    let s = |k: &str| t.get(k).and_then(Item::as_str).map(str::to_string);
    match key {
        "decision" => t
            .get("targets")
            .and_then(Item::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default(),
        "term" => s("term").into_iter().collect(),
        _ => s("target").into_iter().collect(),
    }
}

/// Push a string onto an array in the layout its elements already use.
fn push(arr: &mut Array, s: &str) {
    let mut v = Value::from(s);
    match arr.iter().last() {
        Some(last) => {
            let prefix = last
                .decor()
                .prefix()
                .and_then(|p| p.as_str())
                .unwrap_or(" ")
                .to_string();
            // The first element of an inline array has no leading space.
            let prefix = if prefix.is_empty() {
                " ".into()
            } else {
                prefix
            };
            v.decor_mut().set_prefix(prefix);
            v.decor_mut().set_suffix("");
            // Move the last element's suffix (the space before `]`) to the new one.
            let suffix = last
                .decor()
                .suffix()
                .and_then(|p| p.as_str())
                .unwrap_or("")
                .to_string();
            if let Some(last) = arr.iter_mut().last() {
                last.decor_mut().set_suffix("");
            }
            v.decor_mut().set_suffix(suffix);
        }
        None => {
            v.decor_mut().set_prefix("");
        }
    }
    arr.push_formatted(v);
}

fn rename_in_value(v: &mut Value, from: &str, to: &str) -> usize {
    match v {
        Value::String(s) if s.value() == from => {
            let decor = s.decor().clone();
            let mut new = toml_edit::Formatted::new(to.to_string());
            *new.decor_mut() = decor;
            *s = new;
            1
        }
        Value::Array(a) => a.iter_mut().map(|x| rename_in_value(x, from, to)).sum(),
        Value::InlineTable(t) => t
            .iter_mut()
            .map(|(_, x)| rename_in_value(x, from, to))
            .sum(),
        _ => 0,
    }
}

fn rename_in_table(t: &mut Table, from: &str, to: &str) -> usize {
    let mut n = 0;
    for (_, item) in t.iter_mut() {
        n += match item {
            Item::Value(v) => rename_in_value(v, from, to),
            Item::Table(t) => rename_in_table(t, from, to),
            Item::ArrayOfTables(a) => a.iter_mut().map(|t| rename_in_table(t, from, to)).sum(),
            Item::None => 0,
        };
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOMAIN: &str = r#"# Billing owns money.
id = "billing"
name = "Billing"
members = ["svc:portal", "ext:stripe"]   # keep sorted-ish

[[why]]
target = "ext:stripe"  # the vendor
text = "Industry standard."
by = "owner"
date = 2026-12-01
"#;

    const MULTI: &str =
        "id = \"ops\"\nname = \"Ops\"\nmembers = [\n  \"svc:a\",\n  \"svc:b\",\n]\n";

    fn setup(files: &[(&str, &str)]) -> tempfile::TempDir {
        let tmp = tempfile::tempdir().unwrap();
        for (p, s) in files {
            let f = tmp.path().join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, s).unwrap();
        }
        tmp
    }

    /// Lines removed and added between two texts, in order.
    fn diff(a: &str, b: &str) -> (Vec<String>, Vec<String>) {
        let (al, bl): (Vec<&str>, Vec<&str>) = (a.lines().collect(), b.lines().collect());
        let pre = al.iter().zip(&bl).take_while(|(x, y)| x == y).count();
        let suf = al[pre..]
            .iter()
            .rev()
            .zip(bl[pre..].iter().rev())
            .take_while(|(x, y)| x == y)
            .count();
        (
            al[pre..al.len() - suf]
                .iter()
                .map(|s| s.to_string())
                .collect(),
            bl[pre..bl.len() - suf]
                .iter()
                .map(|s| s.to_string())
                .collect(),
        )
    }

    #[test]
    fn adding_a_member_changes_one_line() {
        let tmp = setup(&[
            ("domains/billing.toml", DOMAIN),
            ("domains/ops.toml", MULTI),
        ]);
        let mut e = OverlayEdit::open(tmp.path());
        assert!(e.add_member("billing", "store:ledger").unwrap());
        assert!(!e.add_member("billing", "svc:portal").unwrap());
        assert!(e.add_member("ops", "svc:c").unwrap());
        e.save().unwrap();
        let billing = std::fs::read_to_string(tmp.path().join("domains/billing.toml")).unwrap();
        assert_eq!(
            diff(DOMAIN, &billing),
            (
                vec![r#"members = ["svc:portal", "ext:stripe"]   # keep sorted-ish"#.into()],
                vec![
                    r#"members = ["svc:portal", "ext:stripe", "store:ledger"]   # keep sorted-ish"#
                        .into()
                ]
            )
        );
        let ops = std::fs::read_to_string(tmp.path().join("domains/ops.toml")).unwrap();
        assert_eq!(diff(MULTI, &ops), (vec![], vec!["  \"svc:c\",".into()]));
        crate::load(tmp.path()).map(|_| ()).unwrap_or_else(|d| {
            // Only the missing atlas.toml may be reported.
            assert!(
                d.iter().all(|d| d.to_string().contains("atlas.toml")),
                "{d:?}"
            )
        });
    }

    #[test]
    fn a_new_domain_file_is_valid() {
        let tmp = setup(&[("atlas.toml", "[product]\nname = \"Acme\"\n")]);
        let mut e = OverlayEdit::open(tmp.path());
        e.add_member("checkout-flow", "svc:cart").unwrap();
        e.save().unwrap();
        let o = crate::load(tmp.path()).unwrap();
        assert_eq!(o.domains[0].value.name, "Checkout Flow");
        assert_eq!(o.domain_of()["svc:cart"], "checkout-flow");
    }

    #[test]
    fn renaming_an_id_rewrites_only_its_strings() {
        let tmp = setup(&[("domains/billing.toml", DOMAIN)]);
        let mut e = OverlayEdit::open(tmp.path());
        assert_eq!(e.rename_id("ext:stripe", "ext:stripe-payments").unwrap(), 2);
        e.save().unwrap();
        let after = std::fs::read_to_string(tmp.path().join("domains/billing.toml")).unwrap();
        assert_eq!(after.lines().count(), DOMAIN.lines().count());
        let changed: Vec<&str> = DOMAIN
            .lines()
            .zip(after.lines())
            .filter(|(a, b)| a != b)
            .map(|(_, b)| b)
            .collect();
        assert_eq!(
            changed,
            [
                r#"members = ["svc:portal", "ext:stripe-payments"]   # keep sorted-ish"#,
                r#"target = "ext:stripe-payments"  # the vendor"#,
            ]
        );
        assert!(after.starts_with("# Billing owns money."));
    }

    #[test]
    fn triage_answers_replace_earlier_ones_and_terms_append() {
        let tmp = setup(&[
            ("atlas.toml", "[product]\nname = \"Acme\"\n"),
            (
                "glossary.toml",
                "# Terms\n[[term]]\nterm = \"Cell\"\ndefinition = \"A slice.\"\n",
            ),
        ]);
        let mut e = OverlayEdit::open(tmp.path());
        e.answer(
            "link:svc:a:svc:b",
            Answer::Ignore,
            None,
            "angus",
            "2026-12-01",
        )
        .unwrap();
        e.answer(
            "link:svc:a:svc:b",
            Answer::Accept,
            Some("svc:b"),
            "angus",
            "2026-12-02",
        )
        .unwrap();
        e.add_term(
            "Larder",
            "The pantry service.",
            &["svc:larder".into()],
            false,
        )
        .unwrap();
        assert!(e.add_term_alias("cell", "tenant cell").unwrap());
        e.save().unwrap();
        let o = crate::load(tmp.path()).unwrap_or_else(|d| panic!("{d:?}"));
        let d = o.decisions();
        assert_eq!(d.len(), 1);
        assert_eq!(
            d["link:svc:a:svc:b"],
            (Answer::Accept, Some("svc:b".to_string()))
        );
        let terms = &o.glossary.unwrap().value.terms;
        assert_eq!(terms.len(), 2);
        assert_eq!(terms[0].aliases, ["tenant cell"]);
        let g = std::fs::read_to_string(tmp.path().join("glossary.toml")).unwrap();
        assert!(g.starts_with("# Terms\n[[term]]\nterm = \"Cell\""));
    }

    #[test]
    fn whys_are_proposed_by_agents_and_accepted_by_people() {
        let tmp = setup(&[
            ("atlas.toml", "[product]\nname = \"Acme\"\n"),
            ("domains/billing.toml", DOMAIN),
        ]);
        let mut e = OverlayEdit::open(tmp.path());
        assert_eq!(
            e.domain_of("ext:stripe").unwrap().as_deref(),
            Some("billing")
        );
        e.add_why(
            "billing",
            "svc:portal",
            "Members pay here.",
            "agent",
            "2026-12-01",
            true,
        )
        .unwrap();
        e.add_why(
            "billing",
            "svc:ledger",
            "The books.",
            "angus",
            "2026-12-01",
            false,
        )
        .unwrap();
        e.save_checked().unwrap();
        let o = crate::load(tmp.path()).unwrap();
        let whys = &o.domains[0].value.whys;
        assert_eq!(whys.len(), 3);
        assert_eq!(whys[1].status, crate::schema::Status::Proposed);
        assert_eq!(whys[1].author, crate::schema::Author::Agent);
        assert_eq!(whys[2].status, crate::schema::Status::Accepted);
        assert_eq!(o.domain_of()["svc:ledger"], "billing");

        // Accepting names the person; only proposed items change.
        let mut e = OverlayEdit::open(tmp.path());
        assert_eq!(e.accept(&["svc:other".into()], "angus").unwrap(), 0);
        assert_eq!(e.accept(&[], "angus").unwrap(), 1);
        assert_eq!(e.mark_reviewed("ext:stripe", "2027-01-02").unwrap(), 1);
        e.save_checked().unwrap();
        let o = crate::load(tmp.path()).unwrap();
        let whys = &o.domains[0].value.whys;
        assert_eq!(whys[1].status, crate::schema::Status::Accepted);
        assert_eq!(whys[1].approved_by.as_deref(), Some("angus"));
        assert_eq!(whys[0].reviewed.unwrap().to_string(), "2027-01-02");
        let text = std::fs::read_to_string(tmp.path().join("domains/billing.toml")).unwrap();
        assert!(text.starts_with("# Billing owns money."), "{text}");
    }
}
