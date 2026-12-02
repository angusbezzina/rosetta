# The semantic map diff (E4.3)

<!-- Generated from crates/check/src/diff.rs; edit the module docs there. -->

`diff` compares two built atlases (each a `Shape` plus the curated
`Notes` from its overlay) and reports, in a stable order:

| Section | Reports |
|---|---|
| Parts | added, removed, renamed (the old ID is now an alias; or one part of the same kind and name, or of the same kind and mostly the same connections, replaced it), changed kind, name, domain or layer |
| Hosting | a part that moved to other environments, or started or stopped running on one |
| Edges | added, removed; an inferred edge whose confidence changed, or that became declared (or the reverse) |
| Environments | added, removed, changed provider, region or stage |
| Notes | whys, decisions, hosting reasons and glossary terms added, removed, changed or accepted |

Renames are followed before anything else is compared, so renaming a
part shows as one rename, not a removal, an addition and a dozen edges.
