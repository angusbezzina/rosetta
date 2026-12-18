# Layers, environments and tours (E9)

Layers, environments and tours all change what the map *says*, never
where anything *is*. A test toggles every layer and environment and
checks that no card moves.

## Layers (E9.1, E9.2)

**Layers** in the header lists two kinds.

### Graph layers: show or hide parts

Extractors put some parts on a named layer. Today that's `delivery`:
GitHub Actions, Terraform and the state they keep. A graph layer is off
unless `atlas.toml` turns it on (`[view] layers = { delivery = true }`)
or the reader does. Hidden parts keep their lots, so nothing moves.
Regions left empty by a hidden layer are hidden too.

### Information layers: paint the parts

Each information layer paints through one **channel**, and a channel has
one owner at a time. Turning on Ownership turns off Hosting, since both
tint. Every layer has a legend in the menu and a column in the Outline,
and paints the Map and the World alike.

| Layer | Channel | Shows | Outline column |
|---|---|---|---|
| Hosting (zoning) | tint | the provider each part runs on | provider, stage, region |
| Ownership | tint | owners (`owned_by` edges, else the domain's code owners) | owners |
| Why coverage | badge | ✓ accepted reason · ? proposed · ! may be stale · ∅ none | coverage |
| Failing checks | outline | parts named by a `rosetta check` error (red) or warning (amber) | rule and severity |
| Glossary terms | label | project terms that name or live in a part | terms |
| Data flow | lines | every read, write, publish and consume, whatever the edge mode | flows in and out |

Tints are Okabe-Ito colours blended into the card, so text keeps its
contrast. Badges and labels are text, readable without colour. In the
World, a tint colours the building, a failing check reddens it, and
badges and terms follow the building's name.

Layers live in the URL (`#layers=why,hosting,delivery`), so a layered
view can be linked. The failing-checks layer reads the bundle's
`findings`: the same rules as `rosetta check`, without the base revision
or generated files.

## Environments (E9.3)

When the parts run on more than one stage, **Environment** chooses one.
It defaults to production (`prod`, `production` or `live`). Other stages
are shown as differences from production:

| A part… | Map | World | Outline |
|---|---|---|---|
| runs in the stage | as usual | as usual | runs in *stage* |
| runs elsewhere but not here | faded, dashed | faded | not in *stage* |
| runs here but not in production | accent outline | as usual | only in *stage* |
| has no stage | as usual | as usual | – |

Stages come from Terraform root names, CI deploy jobs and platform
config. The `environments` fixture differs on purpose: production adds a
read replica and a cache, and staging has a debug console.

## Tours (E9.4)

A tour is a narrated path through the map. It lives in
`.rosetta/tours/<id>.toml`:

```toml
id = "checkout"
title = "Checkout: from plan to paying subscriber"

[[step]]
target = "svc:mealplot"
title = "The app opens a checkout"
text = "A server action creates a Stripe Checkout session."
```

**Tours** in the header plays one. Each step selects its part, so the
Map brings it into view and the World glides to it, and the caption bar
shows the step's title and text. Back and Next move through the steps,
or ← and → with the bar focused; Escape ends the tour. The position is
in the URL (`#tour=checkout&step=3`).

Under `rosetta atlas serve`, **Record a tour…** turns selections into
steps: select a part, describe it, add it, and save. The tour is written
to `.rosetta/tours/<id>.toml` for review like any other proposal.

The small-product fixture has a checkout tour.

## Tour documents (E9.5)

With `[outputs] tours = "docs/tours"`, `rosetta atlas build` writes one
Markdown file per tour: its steps as a numbered list, then a Mermaid
`sequenceDiagram`. Each hop is labelled with the connections between the
two parts (`calls`, `reads, writes`), marked as a reply when it runs
against the edge, or `then` when there is none. The documents are
generated output: `atlas build --check` and `rosetta check` fail when
they are stale, and every build produces the same bytes. ATLAS.md (E11)
includes the same steps.
