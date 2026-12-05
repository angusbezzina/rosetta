//! What an extractor returns: a graph fragment plus warnings, built through
//! helpers that always attach evidence and provenance.

use rosetta_ir::{Edge, EdgeKind, Evidence, Graph, Id, Kind, Node, Provenance, Source, Variant};
use serde::Serialize;

/// Something an extractor noticed but did not draw.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Warning {
    pub code: WarningCode,
    pub file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WarningCode {
    /// A package, resource type, env prefix or host the registry does not know.
    FirstSeen,
    /// A file that could not be parsed.
    Unparsed,
    /// Something that looks dead, disabled or lab-only: drawn as nothing.
    Inactive,
    /// A file the extractor would have read but may not (secrets).
    Refused,
}

/// A located claim: where in which file something was found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct At {
    pub file: String,
    pub line: Option<u32>,
    /// The position in the source's own terms, when it has one.
    pub anchor: Option<rosetta_ir::Anchor>,
}

impl At {
    pub fn new(file: impl Into<String>, line: Option<u32>) -> At {
        At {
            file: file.into(),
            line,
            anchor: None,
        }
    }

    /// The same place, also named by a path in a structured file.
    pub fn path(mut self, path: impl Into<String>) -> At {
        self.anchor = Some(rosetta_ir::Anchor::path(path));
        self
    }

    /// The first line of `content` containing `needle`.
    pub fn find(file: &str, content: &str, needle: &str) -> At {
        At::new(file, line_of(content, needle))
    }
}

/// 1-based line of the first occurrence of `needle`.
pub fn line_of(content: &str, needle: &str) -> Option<u32> {
    let at = content.find(needle)?;
    Some(content[..at].matches('\n').count() as u32 + 1)
}

/// 1-based line of a byte offset.
pub fn line_at(content: &str, offset: usize) -> u32 {
    content[..offset.min(content.len())].matches('\n').count() as u32 + 1
}

/// One extractor's output.
#[derive(Debug, Clone)]
pub struct Fragment {
    by: &'static str,
    repo: Option<String>,
    pub graph: Graph,
    pub records: Vec<crate::record::Record>,
    pub warnings: Vec<Warning>,
}

impl Fragment {
    pub fn new(by: &'static str, repo: Option<String>) -> Fragment {
        Fragment {
            by,
            repo,
            graph: Graph::default(),
            records: Vec::new(),
            warnings: Vec::new(),
        }
    }

    fn prov(&self, source: Source, at: &At) -> Provenance {
        Provenance {
            source,
            by: Some(self.by.to_string()),
            evidence: vec![Evidence {
                file: at.file.clone(),
                repo: self.repo.clone(),
                line: at.line,
                end_line: None,
                excerpt: None,
                anchor: at.anchor.clone(),
            }],
            confidence: None,
        }
    }

    /// Add a part, or add evidence to it if this fragment already has it.
    /// Returns the node so callers can set `path`, `attrs` and so on.
    pub fn node(&mut self, id: Id, kind: Kind, name: &str, source: Source, at: &At) -> &mut Node {
        let prov = self.prov(source, at);
        let idx = match self.graph.nodes.iter().position(|n| n.id == id) {
            Some(i) => i,
            None => {
                let mut n = Node::new(id, kind, name);
                n.repo = self.repo.clone();
                self.graph.nodes.push(n);
                self.graph.nodes.len() - 1
            }
        };
        let n = &mut self.graph.nodes[idx];
        if !n.provenance.contains(&prov) {
            n.provenance.push(prov);
        }
        n
    }

    /// Whether the fragment already has a part.
    pub fn has(&self, id: &Id) -> bool {
        self.graph.nodes.iter().any(|n| &n.id == id)
    }

    /// Add an edge, or add evidence to it.
    pub fn edge(
        &mut self,
        from: &Id,
        kind: EdgeKind,
        to: &Id,
        source: Source,
        at: &At,
    ) -> &mut Edge {
        let prov = self.prov(source, at);
        let idx = match self
            .graph
            .edges
            .iter()
            .position(|e| &e.from == from && e.kind == kind && &e.to == to)
        {
            Some(i) => i,
            None => {
                self.graph
                    .edges
                    .push(Edge::new(from.clone(), kind, to.clone()));
                self.graph.edges.len() - 1
            }
        };
        let e = &mut self.graph.edges[idx];
        if !e.provenance.contains(&prov) {
            e.provenance.push(prov);
        }
        e
    }

    /// Add an environment, or add evidence to it.
    pub fn environment(&mut self, id: Id, name: &str, source: Source, at: &At) -> &mut Variant {
        let prov = self.prov(source, at);
        let idx = match self.graph.variants.iter().position(|e| e.id == id) {
            Some(i) => i,
            None => {
                // The ID's family says which axis the variant is on.
                self.graph.variants.push(Variant::new(id, name));
                self.graph.variants.len() - 1
            }
        };
        let e = &mut self.graph.variants[idx];
        if !e.provenance.contains(&prov) {
            e.provenance.push(prov);
        }
        e
    }

    /// Add a record: an entry point, module, owner, domain or decision.
    #[allow(clippy::too_many_arguments)]
    pub fn record(
        &mut self,
        kind: crate::record::RecordKind,
        part: Option<&Id>,
        name: impl Into<String>,
        detail: Option<String>,
        targets: Vec<Id>,
        source: Source,
        at: &At,
    ) {
        self.records.push(crate::record::Record {
            kind,
            part: part.cloned(),
            name: name.into(),
            detail,
            targets,
            via: None,
            source,
            by: self.by.to_string(),
            evidence: Evidence {
                file: at.file.clone(),
                repo: self.repo.clone(),
                line: at.line,
                end_line: None,
                excerpt: None,
                anchor: None,
            },
        });
    }

    pub fn warn(&mut self, code: WarningCode, at: &At, message: impl Into<String>) {
        self.warnings.push(Warning {
            code,
            file: at.file.clone(),
            line: at.line,
            message: message.into(),
        });
    }
}

/// `env:<provider>` or `env:<provider>-<stage>`.
pub fn env_id(provider: &str, stage: Option<&str>) -> Id {
    let name = match stage {
        Some(s) => format!("{provider}-{s}"),
        None => provider.to_string(),
    };
    Id::from_name(rosetta_ir::Family::Env, &name).expect("provider is non-empty")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nodes_and_edges_accumulate_evidence() {
        let mut f = Fragment::new("test", None);
        let a = Id::parse("svc:a").unwrap();
        let b = Id::parse("store:b").unwrap();
        f.node(
            a.clone(),
            Kind::Service,
            "a",
            Source::Declared,
            &At::new("x.yml", Some(1)),
        );
        f.node(
            a.clone(),
            Kind::Service,
            "a",
            Source::Declared,
            &At::new("x.yml", Some(9)),
        );
        f.node(
            a.clone(),
            Kind::Service,
            "a",
            Source::Declared,
            &At::new("x.yml", Some(9)),
        );
        f.node(
            b.clone(),
            Kind::Datastore,
            "b",
            Source::Declared,
            &At::new("x.yml", None),
        );
        f.edge(
            &a,
            EdgeKind::Writes,
            &b,
            Source::Inferred,
            &At::new("y.py", Some(3)),
        );
        assert_eq!(f.graph.nodes.len(), 2);
        assert_eq!(f.graph.nodes[0].provenance.len(), 2);
        assert_eq!(f.graph.edges[0].provenance[0].by.as_deref(), Some("test"));
        assert_eq!(env_id("gcp", Some("staging")).as_str(), "env:gcp-staging");
        assert_eq!(line_of("a\nb\nc", "c"), Some(3));
    }
}
