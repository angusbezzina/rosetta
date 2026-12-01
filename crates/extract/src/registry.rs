//! The known-services registry: plain data files under `registry/`,
//! embedded at build time. See `docs/registry.md` for the format.
//!
//! - `registry/services/<id>.toml`: a vendor or technology, with the
//!   packages, env-var prefixes and hostnames that reveal it.
//! - `registry/resources/<provider>.toml`: cloud resource types and the
//!   part kind each becomes (or `plumbing`, which folds into what uses it).

use rosetta_ir::Kind;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::sync::OnceLock;

mod embedded {
    include!(concat!(env!("OUT_DIR"), "/registry_files.rs"));
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// A third party: becomes an `ext:` part.
    #[default]
    Vendor,
    /// A technology (Postgres, Redis): annotates parts, never a part itself.
    Technology,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Service {
    pub id: String,
    pub name: String,
    pub category: String,
    #[serde(default)]
    pub role: Role,
    /// Kind of part this service is when it is a part. Defaults to `external`.
    #[serde(default)]
    pub kind: Option<Kind>,
    #[serde(default)]
    pub docs: Option<String>,
    #[serde(default)]
    pub npm: Vec<String>,
    #[serde(default)]
    pub pypi: Vec<String>,
    #[serde(default)]
    pub crates: Vec<String>,
    /// Go module paths; a module matches if it equals or is under one.
    #[serde(default)]
    pub go: Vec<String>,
    /// Env var names or prefixes (`STRIPE_`).
    #[serde(default)]
    pub env: Vec<String>,
    /// Hostnames; `*.example.com` matches any subdomain.
    #[serde(default)]
    pub hosts: Vec<String>,
    /// Terraform provider names (`stripe` for `stripe/stripe`); resources of
    /// these providers that the resource files don't list belong to this service.
    #[serde(default)]
    pub terraform: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum ResourceKind {
    Part(Kind),
    Other(Plumbing),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Plumbing {
    /// Folds into the part it serves (IAM, security groups, certificates…).
    Plumbing,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Resource {
    #[serde(rename = "type")]
    pub type_: String,
    pub kind: ResourceKind,
    /// Human name for the resource type.
    #[serde(default)]
    pub name: Option<String>,
    /// For resources that are a vendor's hosted product: the service `id`.
    #[serde(default)]
    pub service: Option<String>,
}

impl Resource {
    pub fn part_kind(&self) -> Option<Kind> {
        match self.kind {
            ResourceKind::Part(k) => Some(k),
            ResourceKind::Other(_) => None,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct ResourceFile {
    provider: String,
    #[serde(rename = "resource")]
    resources: Vec<Resource>,
}

/// Package ecosystems the registry knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ecosystem {
    Npm,
    Pypi,
    Crates,
    Go,
}

#[derive(Debug, Default)]
pub struct Registry {
    pub services: Vec<Service>,
    /// Resource type -> (provider, resource).
    pub resources: BTreeMap<String, (String, Resource)>,
}

impl Registry {
    /// The embedded registry, parsed once.
    pub fn get() -> &'static Registry {
        static R: OnceLock<Registry> = OnceLock::new();
        R.get_or_init(|| {
            Registry::parse(embedded::FILES).unwrap_or_else(|e| panic!("registry: {e}"))
        })
    }

    /// Parse registry files given as `(path, content)`.
    pub fn parse(files: &[(&str, &str)]) -> Result<Registry, String> {
        let mut r = Registry::default();
        for (path, src) in files {
            if path.starts_with("services/") {
                let s: Service = toml::from_str(src).map_err(|e| format!("{path}: {e}"))?;
                let stem = path
                    .trim_start_matches("services/")
                    .trim_end_matches(".toml");
                if s.id != stem {
                    return Err(format!("{path}: id `{}` must match the file name", s.id));
                }
                r.services.push(s);
            } else if path.starts_with("resources/") {
                let f: ResourceFile = toml::from_str(src).map_err(|e| format!("{path}: {e}"))?;
                for res in f.resources {
                    let t = res.type_.clone();
                    if r.resources
                        .insert(t.clone(), (f.provider.clone(), res))
                        .is_some()
                    {
                        return Err(format!("{path}: resource type `{t}` is listed twice"));
                    }
                }
            }
        }
        r.services.sort_by(|a, b| a.id.cmp(&b.id));
        for w in r.services.windows(2) {
            if w[0].id == w[1].id {
                return Err(format!("service `{}` is defined twice", w[0].id));
            }
        }
        for res in r.resources.values() {
            if let Some(s) = &res.1.service
                && !r.services.iter().any(|x| &x.id == s)
            {
                return Err(format!(
                    "resource `{}` names unknown service `{s}`",
                    res.1.type_
                ));
            }
        }
        Ok(r)
    }

    pub fn service(&self, id: &str) -> Option<&Service> {
        self.services.iter().find(|s| s.id == id)
    }

    /// The service a package reveals. Package names may end in `*`
    /// (`@aws-sdk/*`); an exact match beats a wildcard, and a longer
    /// wildcard beats a shorter one.
    pub fn for_package(&self, eco: Ecosystem, name: &str) -> Option<&Service> {
        let norm = |p: &str| match eco {
            Ecosystem::Pypi => normalize_pypi(p),
            Ecosystem::Crates => p.replace('_', "-"),
            Ecosystem::Npm | Ecosystem::Go => p.to_string(),
        };
        let name = norm(name);
        let mut best: Option<(usize, &Service)> = None;
        for s in &self.services {
            let list = match eco {
                Ecosystem::Npm => &s.npm,
                Ecosystem::Pypi => &s.pypi,
                Ecosystem::Crates => &s.crates,
                Ecosystem::Go => &s.go,
            };
            for p in list {
                let p = norm(p);
                let score = if let Some(prefix) = p.strip_suffix('*') {
                    name.starts_with(prefix).then_some(prefix.len())
                } else if p == name {
                    Some(usize::MAX)
                } else if eco == Ecosystem::Go && name.starts_with(&format!("{p}/")) {
                    // A Go module under a listed path: as strong as the path.
                    Some(p.len())
                } else {
                    None
                };
                if let Some(score) = score
                    && best.is_none_or(|(b, _)| score > b)
                {
                    best = Some((score, s));
                }
            }
        }
        best.map(|(_, s)| s)
    }

    /// The service a Terraform provider (`stripe`, or `hashicorp/aws`) belongs to.
    pub fn for_terraform_provider(&self, provider: &str) -> Option<&Service> {
        let short = provider.rsplit('/').next().unwrap_or(provider);
        self.services
            .iter()
            .find(|s| s.terraform.iter().any(|t| t == short || t == provider))
    }

    /// The service an env var name reveals: the longest matching prefix wins.
    pub fn for_env(&self, var: &str) -> Option<&Service> {
        self.services
            .iter()
            .flat_map(|s| s.env.iter().map(move |p| (p, s)))
            .filter(|(p, _)| var.starts_with(p.as_str()))
            .max_by_key(|(p, _)| p.len())
            .map(|(_, s)| s)
    }

    /// The service a hostname reveals.
    pub fn for_host(&self, host: &str) -> Option<&Service> {
        let host = host.to_ascii_lowercase();
        self.services.iter().find(|s| {
            s.hosts.iter().any(|h| match h.strip_prefix("*.") {
                Some(base) => host.ends_with(&format!(".{base}")) || host == base,
                None => host == *h,
            })
        })
    }

    /// A cloud resource type.
    pub fn resource(&self, type_: &str) -> Option<&Resource> {
        self.resources.get(type_).map(|(_, r)| r)
    }
}

fn normalize_pypi(name: &str) -> String {
    name.to_ascii_lowercase().replace(['_', '.'], "-")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_registry_parses() {
        let r = Registry::get();
        assert!(r.service("stripe").is_some());
        assert_eq!(
            r.for_package(Ecosystem::Npm, "stripe").unwrap().id,
            "stripe"
        );
        assert_eq!(
            r.for_package(Ecosystem::Pypi, "Stripe").unwrap().id,
            "stripe"
        );
        assert_eq!(
            r.for_package(Ecosystem::Go, "github.com/stripe/stripe-go/v76")
                .unwrap()
                .id,
            "stripe"
        );
        assert_eq!(r.for_env("STRIPE_SECRET_KEY").unwrap().id, "stripe");
        assert_eq!(r.for_host("files.stripe.com").unwrap().id, "stripe");
        assert_eq!(r.service("postgres").unwrap().role, Role::Technology);
        assert_eq!(
            r.resource("aws_db_instance").unwrap().part_kind(),
            Some(Kind::Datastore)
        );
        assert_eq!(r.resource("aws_iam_role").unwrap().part_kind(), None);
        assert_eq!(r.for_terraform_provider("stripe").unwrap().id, "stripe");
    }

    #[test]
    fn wildcards_lose_to_exact_and_longer_matches() {
        let r = Registry::parse(&[
            (
                "services/aws.toml",
                "id = \"aws\"\nname = \"AWS\"\ncategory = \"cloud\"\nnpm = [\"@aws-sdk/*\"]\n",
            ),
            (
                "services/s3.toml",
                "id = \"s3\"\nname = \"S3\"\ncategory = \"storage\"\nnpm = [\"@aws-sdk/client-s3\"]\n",
            ),
            (
                "services/ses.toml",
                "id = \"ses\"\nname = \"SES\"\ncategory = \"email\"\nnpm = [\"@aws-sdk/client-ses*\"]\n",
            ),
        ])
        .unwrap();
        let id = |n| r.for_package(Ecosystem::Npm, n).map(|s| s.id.as_str());
        assert_eq!(id("@aws-sdk/client-s3"), Some("s3"));
        assert_eq!(id("@aws-sdk/client-sesv2"), Some("ses"));
        assert_eq!(id("@aws-sdk/client-sqs"), Some("aws"));
        assert_eq!(id("aws-sdk"), None);
    }

    #[test]
    fn bad_files_are_rejected() {
        assert!(
            Registry::parse(&[(
                "services/x.toml",
                "id = \"y\"\nname = \"Y\"\ncategory = \"c\"\n"
            )])
            .is_err()
        );
        assert!(
            Registry::parse(&[(
                "resources/a.toml",
                "provider = \"aws\"\n[[resource]]\ntype = \"t\"\nkind = \"spaceship\"\n"
            )])
            .is_err()
        );
    }
}
