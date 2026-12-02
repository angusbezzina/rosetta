# governed

A one-service shop with an atlas under change control (E4): `.rosetta/`
with a domain, whys, a boundary and a committed `atlas.lock`. CI rebuilds
the lock and compares digests (E4.1), runs `rosetta check`, and on pull
requests runs the Rosetta action against it, so the sticky comment can be
seen on this repo's own PRs.

To refresh after changing the fixture: `rosetta atlas build fixtures/governed/repo`.
