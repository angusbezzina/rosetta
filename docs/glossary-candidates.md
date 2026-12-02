# Glossary candidates (E3.5, E10): words this product uses that general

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

E10 adds the product's text ([`TextName`], mined by
`rosetta_extract::vocab`): declarations in code, doc headings, bold terms
and definitions ("A *ledger* is…"), commit subjects, issue titles and
overlay names. And it scores specificity ([`rank`]):

- **Excluded outright** (single words): general software and business
  vocabulary, the words of frameworks the product declares (`data/packs.toml`:
  a Next.js app's "page" and "middleware" are Next's words, not its own),
  and the registry's vendor names. A two-word term goes only when both
  words do, or it is a framework phrase ("server action").
- **Log-odds** of the term's share of the product's text against its
  share of an embedded background vocabulary (`data/background.txt`,
  common English and general software words by rank): a word used far
  more here than in general use scores high; a coined word scores
  highest. Only terms used more here than in general are offered.
- **Spread** (how many files) and **kinds of source** raise the rank; a
  term that names a part, or is defined in the docs, more so. They rank;
  they never gate.

Terms already in the glossary (or its aliases) are never suggested.
