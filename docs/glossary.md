# The glossary: words that mean something particular here (E10)

A glossary is worth reading only if every word in it is the product's
own. Rosetta's holds the words a newcomer has to learn, such as *larder*,
*digest* or *shipment*, and leaves out what any engineer already knows
(*service*, *queue*), what a framework means (a Next.js *page*), and
vendor names (*Stripe*).

```sh
rosetta glossary candidates [ROOT] [--limit 50] [--issues titles.txt] [--json]
rosetta triage list --topic glossary      # the shared queue: accept with a definition
rosetta atlas build                       # writes GLOSSARY.md when [outputs] glossary is set
rosetta check                             # enforces it
```

## Finding candidates (E10.1)

`rosetta glossary candidates` lists terms, most project-specific first.
Each comes with its sources (up to five files) and, when the docs define
it, the defining sentence. It mines:

| Source | What |
|---|---|
| parts, data, routes, events, systems, decisions | the names the graph gives things (E3.5) |
| identifiers | declared classes, types, interfaces, structs and functions in code (tests left out) |
| headings, emphasis | Markdown headings and **bold** terms in the docs (generated docs and `.rosetta/` left out) |
| definitions | "A **ledger** is …", "- **Float**: …" |
| commits | commit subjects, when ROOT is the top of its own git repository |
| issues | issue titles from a file (`--issues`), one per line |
| overlay | domain names, decision and tour titles |

## Specificity (E10.2)

Some words are never candidates on their own:
- general software and business vocabulary;
- the vocabulary of frameworks the product declares (`crates/link/data/packs.toml`:
  Next.js, React, Django, Rails, Stripe, Supabase and more, keyed by
  dependency name);
- every vendor name in the services registry.

A two-word term is dropped only when both its words are general, or it
is a framework phrase ("server action").

The rest are scored by the **log-odds** of how often the product uses a
term against how often it appears in general use. General use comes from
an embedded background vocabulary ranked by frequency
(`crates/link/data/background.txt`), with simple stemming ("placed" is
"place"). Coined words that the background doesn't know score highest.
**Spread** (how many files) and **kinds of source** raise a term's rank;
so does naming a part or system, or being defined in the docs. These
signals rank and never gate. From prose (headings, commit subjects,
titles), a known English word is not a term on its own.

A test runs every fixture and checks that no generic software, business
or vendor word reaches the top fifty.

## Triage and publishing (E10.3)

Candidates join the shared triage queue (`rosetta triage`, topic
`glossary`). Accepting one takes its definition and writes the term to
`.rosetta/glossary.toml`. Agents may only propose (D7).

`GLOSSARY.md` publishes a term only when all three hold:

1. a person has accepted it (`status = "accepted"`);
2. it has a definition;
3. it is **anchored**: `refs` names at least one part that exists.

Anything else stays in the overlay. The `unanchored` check warns about
an accepted term with no anchor.

## Two-way anchors (E10.4)

In the viewer, **Glossary** lists the published terms, and each term's
parts are links that select the part and fly to it. Each part's panel
lists its **Vocabulary**: the terms that name it, proposed ones marked,
with the words to avoid. The **Glossary terms** layer (E9) labels every
part with its terms on the Map and in the World.

## GLOSSARY.md and enforcement (E10.5)

With `[outputs] glossary = "GLOSSARY.md"` in `atlas.toml`,
`rosetta atlas build` generates it, and `atlas build --check` and
`rosetta check` fail when it is stale. `rosetta check` also enforces the
glossary:

| Rule | Default | Fails when |
|---|---|---|
| `glossary` | error | a part's name or curated copy (whys, decisions, hosting reasons, tour steps, other terms' definitions) uses a word a term says to `avoid`; agent-written copy is called out as such |
| `dangling` | error | a term's `refs` name a part that does not exist |
| `unanchored` | warn | an accepted term names no part |

`fixtures/glossary/repos/pass` passes, with one `unanchored` warning.
`fixtures/glossary/repos/fail` fails on a why that says "journal", an
agent's proposed why that says "counter", and an anchor to a part that
does not exist.
