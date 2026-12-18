# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Users

Anyone who comes into or works with a project: engineers new to the repo,
the team that owns it, non-engineers who need the shape of the system, and
the coding agents that work beside them. No reader is assumed to know the
codebase. (Confirmed by the owner, 2026-12-05.)

## Product Purpose

Rosetta is a living map of how a product works: its parts, how they
connect, and why they are the way they are. It is derived from the repo,
curated in `.rosetta/` through reviewed PRs, and checked in CI so it cannot
drift from the code. Success is a reader finding what exists, what it
touches and why, without reading the code first.

## Positioning

The map is derived from the code and fails CI when it stops matching it.
A hand-drawn diagram cannot make that claim.

## Operating Context

- Read in the viewer (`rosetta atlas serve`), as one offline HTML file
  (`rosetta atlas export`), and as pictures in ATLAS.md, READMEs and PRs.
- People and agents share the same map and the same glossary.
- Views: the 2D Map, the Outline, and 3D views (World, and the 3D Model for
  products with a body).

## Capabilities and Constraints

- The kinds of part and connection come from a profile (software, robot).
- The exported HTML is a single file and fetches nothing at run time.
- Rosetta reads models; it does not author geometry, simulate, or plot.
- The viewer's initial load stays under about 250 KB gzipped.
- Owner's stated direction (2026-12-05): get the 2D Map right first; 3D
  is the long-term goal, not the present one. Each kind of part is shown
  by an icon from one icon system (Lucide).

## Brand Commitments

- Name: Rosetta.
- Look, made binding by the owner on 2026-12-05: the map reads as a
  hand-inked map on parchment. It replaces the earlier light and dark
  themes. The reference is a mood only; no artwork, names or lettering are
  taken from any existing map.

## Evidence on Hand

- Fixtures with ground truths in `fixtures/`; bundles for the viewer's
  tests in `viewer/test/*.bundle.json`.
- A real repo's atlas (whetstone) and a real robot (UR5, downloaded at a
  pinned commit).
- No user testimonials, customers or benchmarks exist; do not invent any.

## Product Principles

1. The map tells the truth: nothing is drawn that the code does not back.
2. One vocabulary for people and agents.
3. A part looks the same everywhere it appears.
4. Legibility comes before ornament; ornament must do a job.

## Accessibility & Inclusion

WCAG AA contrast, full keyboard use, `prefers-reduced-motion` honoured,
and colour is never the only cue. These are tested (`viewer/test`).
