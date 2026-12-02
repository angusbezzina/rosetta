# Terraform and OpenTofu (E2.4).

<!-- Generated from crates/extract/src/extractors/terraform.rs; edit the module docs there. -->

A **root module** is a directory of `.tf` files that no other module
calls. Each live root is an environment: `env:<provider>-<stage>`, where
the stage is the root's directory name and the region comes from the
provider block (resolving `var.region` from `*.tfvars` or the variable's
default; no other variable value is ever read).

Parts come from resources, through the registry's resource kinds:
- A local module call becomes one part named after the call
  (`module "events_queue"` is `store:events-queue`). Its kind is the
  module's runtime if it has one (an ECS service with its load balancer is
  one `service`), else its store kind. Plumbing (IAM, security groups,
  certificates, log groups...) folds in and is listed in `members`.
  A module whose own resources are all plumbing contributes nothing
  itself; its nested module calls are visited the same way.
- A resource in a root becomes a part named by the cloud name its `name`
  (or `bucket`, `function_name`...) argument declares, with `${...}`
  placeholders removed, else by its Terraform label.
- A runtime's code path comes from a string argument that names a
  directory holding a code unit (`source_dir = "${path.root}/../fn"`).

Not drawn, with an `inactive` warning:
- `count = 0` module calls and resources;
- roots that CI never applies (when CI applies any root), roots whose
  comments say they are not live, and roots with no backend and no CI.

Delivery layer: `ext:terraform`, which deploys every part; its state
backend (`store:tf-state`), which it reads and writes; and vendors whose
provider is in the registry (`datadog`), which it calls.

**Plan JSON (E2.15).** When a root holds `terraform show -json` output
(`tfplan.json`, `plan.json` or `*.tfplan.json`), it settles what the HCL
cannot: a module call or resource missing from the plan (its `count` or
`for_each` came to nothing) is not drawn, with an `inactive` warning, and
one with several instances becomes one part per instance
(`module.worker["eu"]` is `svc:worker-eu`). Only addresses are read: the
plan's values, which hold secrets, are discarded as it is parsed.

Resource types the registry does not know are `first_seen` warnings.
Attribute values are never copied into output, apart from the region.
