# Products nothing hosts (E14)

Hosting is one reason a piece of code is a part of the map. Being the thing
people install or run is another. The `products` extractor finds those
parts, so a CLI, a library or an app maps as well as a hosted service does.

## What makes a code unit a part

A code unit is a directory with a manifest (`Cargo.toml`, `package.json`,
`pyproject.toml`, `go.mod`) or a Dockerfile. When infrastructure, a
platform config or a Dockerfile hosts it, it is a part already. Otherwise
it is a part when it has an entry point:

| Ships as | Evidence | Kind |
|---|---|---|
| `cli` | a Rust or Go binary with an argument parser; npm `bin`; Python `[project.scripts]` | entry |
| `action` | `action.yml` beside the manifest | entry |
| `binary` | a Rust or Go binary with no argument parser | service |
| `app` | a UI framework with a page to serve (`index.html`, Next, Vite, Astro…) | frontend |
| `desktop` | Electron or Tauri | frontend |
| `mobile` | Expo or React Native | frontend |
| `extension` | a browser `manifest.json` | frontend |
| `library` | a library a CI workflow publishes to its registry | package |
| `pipeline` | a dbt project; a Python unit depending on Airflow, Dagster, Prefect, Luigi or Kedro | worker |
| `notebooks` | Jupyter notebooks and no other entry point | function |

The part's `ships_as` attribute lists what was found. A unit with no entry
point is a library other parts use: it stays a record on those parts, not a
part. The exception is a repo where that would leave no part at all: there
the libraries are the product, and each becomes a package.

A UI component library (React as a dependency, but no page to serve) is not
an app.

## Release channels

A workflow step that publishes says where a part is released. Channels are
variants on the `channel` axis (`channel:npm`), reached by `ships_to`; the viewer shows them as **Released
on**, apart from **Runs on**.

| Channel | Steps recognised | Parts it takes |
|---|---|---|
| GitHub Releases | `softprops/action-gh-release`, `gh release create`, GoReleaser, cargo-dist, release-please | CLIs, binaries, desktop apps |
| Homebrew | `bump-homebrew-formula`, `brew bump-formula-pr` | CLIs, binaries, desktop apps |
| crates.io | `cargo publish` | Rust units |
| npm | `npm publish`, `pnpm publish`, `yarn publish` | npm CLIs and libraries |
| PyPI | `twine upload`, `pypi-publish`, `uv publish`, `poetry publish` | Python units |
| Container registry | `docker/build-push-action`, `docker push` | units with a Dockerfile that nothing hosts |
| App stores | fastlane, `eas submit`, TestFlight and Google Play uploads | mobile apps |
| VS Code Marketplace | `vsce publish` | npm units |
| Browser extension stores | `chrome-webstore-upload`, `web-ext sign` | extensions |

A hosted container also passes through a registry, but that is delivery,
not a release, so it gets no channel.

## Apps built into another part

A Vite app whose `build.outDir` lands inside another unit's directory is
served by that unit: the map draws `calls` from the app to it, labelled
`served by`.

## Limits

- Steps are matched by text, per repo: a step is not tied to the directory
  it runs in. A repo with two Rust CLIs and one `cargo publish` shows both
  on crates.io.
- Native mobile and desktop projects with no manifest above (Xcode,
  Gradle, .NET) are not found yet.
- Scheduled workflows are not parts: a nightly sync and a nightly test run
  look the same.
- Only GitHub Actions workflows are read.

`rosetta check` warns (`empty`) when the map has no parts of the product on
it, and `rosetta init` says so at once.

The `shipped` fixture covers these shapes.
