# Evaluation protocol (E12.1, D9)

**Status:** draft for the owner's approval under D9.

## Why

The study decides how much more to invest in the 3D World. D9 set the bar
before any results exist. The World stays a **default exploration mode**
only if it **matches the Map on accuracy** (within five points) **and is
faster on at least three of the five tasks**. Otherwise it stays one
click away, and the Map remains the default (D5).

## The five questions

The questions are fixed. Each fixture instantiates them with its own
parts (`docs/evaluation/study.toml`):

| # | Question | Small-product instance |
|---|---|---|
| 1 | Where is X hosted, and why? | the Mealplot web app |
| 2 | What happens at checkout? | subscribing: the checkout tour |
| 3 | What breaks if the cache (or the main store) fails? | Supabase Postgres |
| 4 | Which externals receive customer data? | — |
| 5 | What does team Y own? | `@mealplot/growth` |

Each task's **answer key is the map's own answer**: the `rosetta atlas
query` the task names. `rosetta study keys docs/evaluation/study.toml`
prints the keys. A test checks that every word a correct answer must
name appears in its key, so the keys and the scoring cannot drift apart.

## Participants and fixtures

- **6–8 participants**: engineers who don't know the products. Record
  role and years of experience only; no names in the results.
- **Fixtures**: one public product per session (small-product, or
  microservices for a second round), plus the private real-product
  fixture (E1.7). Its study file stays outside this repo.

## Design

Each participant answers the five questions for one fixture, each in an
**assigned view**: Map, World or Outline. Task order rotates with the
participant number and the view goes by position, so over three
participants every task meets every view (a Latin square). `rosetta
study plan --participant N` shows a participant's plan.

## Session (about 30 minutes)

1. **Briefing (3 min).** The product in two sentences. "Answer as you
   would at work; there is no trick." Show the three views for one minute
   each on a different fixture.
2. **Tasks (about 20 min).** The facilitator runs
   ```sh
   rosetta study run docs/evaluation/study.toml --fixture small-product --participant N --open
   ```
   The study panel shows one question at a time and opens its assigned
   view. The participant reads the question, presses **Start**, explores,
   types the answer, rates their confidence (optional) and presses
   **Submit**. Time runs from Start to Submit. Switching to another view
   is allowed and noted (`strayed`). Answers are saved as JSON lines under
   `study-results/`. The facilitator stays silent during tasks.
3. **Debrief (5 min).** "Which view would you open first next time, and
   why?" Notes go in the session log, not the results.

## Measures and scoring

- **Time**: seconds from Start to Submit.
- **Accuracy**: an answer naming every expected word is correct (1),
  some is partial (0.5), none is wrong (0). The facilitator may override
  a score with a reason (recorded alongside) when an answer is right in
  other words.
- **Confidence**: 1–5, self-reported.

```sh
rosetta study score docs/evaluation/study.toml study-results/*.jsonl > results.md
```

This prints accuracy and median time per task and view, overall
accuracy per view, and **D9's verdict**.

## Decision (E12.3, G5)

The decision memo reports the verdict, the per-task table, the debrief
themes and anything that undermined a task, such as a question
misread or a fixture gap. It recommends **go** (the World stays a default
exploration mode and gets deeper investment), **adjust** (keep it one
click away and fix what the study found) or **stop** (freeze the World).
The owner approves it at G5.

## Running it on the private fixture

Copy `study.toml` outside the repo, point `path` at the private checkout,
and instantiate the five questions with its parts. Keep its results
outside the repo too.
