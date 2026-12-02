# Glossary candidates (E3.5): words this product uses that general

<!-- Generated from crates/link/src/glossary.rs; edit the module docs there. -->

software and business vocabulary does not explain.

The glossary holds only project-specific terms (`docs/overlay-schema.md`).
Candidates come from the names the product gives things:

| Source | Example |
|---|---|
| `part` | part names and IDs: `mealplot`, `parcelbeam-api` |
| `data` | grouped members: tables, buckets, queues (`meal_plans`, `digests`) |
| `route` | entry-point paths, without methods, versions and parameters (`/v1/shipments/{id}/label`) |
| `event` | message subjects (`orders.placed`) |
| `system` | Backstage systems and other domain records |
| `decision` | ADR titles |

Names are split into words (`camelCase`, `snake_case`, `kebab-case`,
paths), lowercased and made singular. A word is dropped if it is general
vocabulary: an embedded list of software and business words (`api`,
`user`, `order`, `payment`, `status`...), plus the registry's service
names the caller passes in (`stripe`, `postgres`). What is left is a
candidate when it shows up in two kinds of source or three names, or when
it names a part or system outright (coined names such as `mealplot` or `inkwell`
are the most project-specific words there are). Two-word names whose
words both survive (`meal_plans` -> "meal plan") are candidates too.

Candidates are ranked by how many kinds of source use them, then how
often, and capped; terms already in the glossary (or its aliases) are
never suggested.
