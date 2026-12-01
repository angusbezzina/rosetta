# Kubernetes manifests, Kustomize and Helm charts (E2.3)

<!-- Generated from crates/extract/src/extractors/kubernetes.rs; edit the module docs there. -->

Every `.yaml`/`.yml` file that holds `apiVersion` and `kind` is read as a
(multi-document) manifest. What is drawn:
- **Workloads** (Deployment, StatefulSet, DaemonSet, Job, CronJob) become
  parts named by `metadata.name`. A workload whose first container runs a
  well-known image (`postgres`, `redis`, `nats`…) is that store; a CronJob
  or Job is a `function`; a DaemonSet, or a Deployment/StatefulSet that no
  Service selects, is a `worker`; one an Ingress routes `/` to is a
  `frontend`; anything else is a `service`.
- **Namespaces** become environments `env:kubernetes-<namespace>`
  (`default` when none is set); every workload `runs_on` its namespace.
- **Services and Ingresses** fold into the workloads they select. Each
  Ingress path is an `entry_point` record on its target. A path like
  `/webhooks/stripe` naming a known vendor is that vendor calling in.
- **ConfigMaps** are read for service addresses only (`catalog:9090`,
  `nats://nats:4222`): a workload whose env points at another workload's
  Service gets an inferred `calls` edge (stores are left to E3, but kept
  as an `addresses` attr). Values are never copied into output; keys that
  look secret, and values holding credentials (`user:pw@`), are skipped.
- **Secrets** contribute key *names* only (`secret_keys` attr on the
  workloads that mount them). Values are never read into output.
- Env var names a known vendor owns (`STRIPE_SECRET_KEY`) give an
  inferred `calls` edge to that vendor.

What is not drawn, with an `inactive` warning: manifests in a directory
governed by a `kustomization.yaml` that does not list them, and
workloads with `replicas: 0`. Kustomize `namespace:` (including an
overlay's) overrides `metadata.namespace`.

Helm: a directory with `Chart.yaml` is rendered with `helm template` when
`helm` is on `PATH`. Otherwise its plain-YAML templates are read as
manifests and templated ones get an `unparsed` warning.

Source: [`crates/extract/src/extractors/kubernetes.rs`](../../crates/extract/src/extractors/kubernetes.rs)
