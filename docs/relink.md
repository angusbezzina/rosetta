# Orphans and relinking (E3.4): keeping curated notes on the right part

<!-- Generated from crates/overlay/src/relink.rs; edit the module docs there. -->

The overlay names parts by ID. When a part is renamed, its ID changes
and every why, decision, tour step and glossary ref on it would be
stranded. `relink` finds each ID the overlay mentions that the graph
no longer has, and:

1. **Alias.** If the linker joined it into another part (it is in that
   part's `aliases`), the overlay is rewritten to the kept ID.
2. **Fingerprint.** `.rosetta/parts.lock.toml` keeps the fingerprint of
   every part the overlay mentions. A vanished ID whose fingerprint
   matches exactly one new part of the same family (identical content,
   else the single nearest SimHash within
   `rosetta_ir::id::RENAME_MAX_DISTANCE` bits) is renamed to it.
3. Anything else is an **orphan**: reported with the line that names
   it, and, when several parts fit equally well, the candidates, so
   `rosetta triage` can ask.

Rewrites go through `crate::edit::OverlayEdit`, so each one changes
only the strings that held the old ID. The lock file is refreshed on
every run; nobody edits it by hand.
