# environments

**Ledgerly** runs the same API and database in production and staging,
but the two differ: production adds a read replica and a cache, and
staging has a debug console that production does not. Each stage is its
own Terraform root, in its own AWS account and region.

- `repo/` is the input repository.

## What it tests

- Stages from Terraform root names (`infra/prod`, `infra/staging`), each
  with its own provider region and account (`allowed_account_ids`).
- Parts shared by both stages run on two environments; the rest on one.
- The viewer's environment switcher (E9.3): production by default, and
  staging shown as differences: the replica and cache absent, the debug
  console present only there.
