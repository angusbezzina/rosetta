# glossary

**Tally** is a small bookkeeping product. Its words are its own: a
*tally* is a running count of what a customer owes, and the *ledger*
keeps every entry behind it. The glossary says to avoid "counter" and
"journal", which mean other things here.

- `repos/pass/` follows the glossary: `rosetta check` passes (one
  `unanchored` warning: an accepted term with no part, left out of
  GLOSSARY.md).
- `repos/fail/` breaks it: a why says "journal", an agent's proposed why
  says "counter", and a term points at a part that does not exist. `rosetta
  check` fails with `glossary` and `dangling` errors.
