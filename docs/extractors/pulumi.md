# Pulumi (E2.14): infrastructure declared as a program.

<!-- Generated from crates/extract/src/extractors/pulumi.rs; edit the module docs there. -->

A **project** is a directory with `Pulumi.yaml`. Its program is the
TypeScript or JavaScript (`runtime: nodejs`), Python (`runtime: python`)
or YAML (`resources:` in `Pulumi.yaml`) beside it, or under `main`.

- **Resources** come from constructor calls (`new gcp.cloudrunv2.Service("api", {...})`,
  `aws.s3.BucketV2("uploads", ...)`) and YAML `type` tokens
  (`gcp:cloudrunv2:Service`). Each type is mapped onto the Terraform
  resource type the registry knows (`google_cloud_run_v2_service`), by
  rule (`gcp` is `google`; module and class in snake case) or by an
  alias table for the irregular ones (`aws.rds.Instance` is
  `aws_db_instance`). The registry decides the kind, exactly as for
  Terraform; unknown types are `first_seen` warnings.
- A part is named by the cloud name its `name` argument declares (a
  string literal), else by its logical name. Plumbing (IAM, service
  accounts, secrets…) is not a part: it folds into `members` of the part
  its arguments reference.
- **Code**: a runtime that uses an image built in the program
  (`new docker.Image("api", { build: { context: "../api" } })`) runs the
  code in that directory; the build is also recorded for the linker.
- **Wiring**: a part whose arguments reference another part's variable
  (`db.connectionName`) lists it in `attrs.wired`, which the linker uses
  to resolve code access.
- **Stacks**: each `Pulumi.<stack>.yaml` is an environment,
  `env:<provider>-<stack>`, with the stack as its stage and the region
  and project from its config (`gcp:region`, `aws:region`,
  `gcp:project`). No other config value is ever read: stack config holds
  secrets. Every part runs on every stack.

Delivery layer: `ext:pulumi`, which deploys every part.

Names come from the program text, so a resource whose name the program
computes at run time (inside a helper, from config) is named after its
file when that file is its own (`src/compute/portal.ts`), and otherwise
left out rather than guessed.

**Resolved resources.** When the project holds the output of `pulumi
preview --json` (`*.preview.json`) or `pulumi stack export`
(`*.stack.json`, `stack-export*.json`), its resource URNs name every
resource the program really makes, computed names included
(`urn:pulumi:prod::shop::gcp:cloudrunv2/service:Service::relay`), and
they are read too: one part per URN the program text did not name. Only
URNs and types are parsed; inputs, outputs and state, which hold
secrets, are discarded as the file is read.

Cloud SQL instances and logical databases have separate store IDs. A
unique instance variable referenced by a database supplies `backing`
and an inferred `backing_basis`. When names are computed, file-derived
IDs can distinguish the instance and database in a dedicated module.
With several logical stores, an instance alone cannot identify which
one a runtime reads. Computed Google forwarding rules with no literal
name remain unresolved config so they cannot claim a co-located app.

A `runs_on` edge from a preview has `status = proposed`. Other Pulumi
declarations use `configured`. Project-wide stack membership is a static
approximation and does not evaluate conditional code.
