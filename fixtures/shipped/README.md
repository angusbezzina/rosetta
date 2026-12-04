# shipped: a product nothing hosts (E14)

**Burnish** lints changelogs. No part of it runs on a server:

| Part | Ships as | Evidence |
|---|---|---|
| `burnish` | CLI and GitHub Action; GitHub Releases, crates.io | `src/main.rs`, `clap`, `action.yml`, `release.yml` |
| `web/` | web app built into the CLI, which serves it | `vite.config.ts` (`outDir`) |
| `sdk/` | library on npm | `npm publish` in `release.yml` |
| `warehouse/` | dbt pipeline | `dbt_project.yml` |
| `mobile/` | Expo app; app stores | `eas submit` in `release.yml` |

`truth.toml` is the answer key. Before E14 this repo produced an empty map.
