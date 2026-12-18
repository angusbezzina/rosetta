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
| `desktop` | Electron or a Tauri desktop target | frontend |
| `mobile` | Expo, React Native or a Tauri mobile target | frontend |
| `extension` | a browser manifest (version 2 or 3) or a WXT project | frontend |
| `library` | a library a CI workflow publishes to its registry | package |
| `pipeline` | a dbt project; a Python unit depending on Airflow, Dagster, Prefect, Luigi or Kedro | worker |
| `notebooks` | Jupyter notebooks and no other entry point | function |

The part's `ships_as` attribute lists what was found. A unit with no entry
point is a library other parts use: it stays a record on those parts, not a
part. The exception is a repo where that would leave no part at all: there
the libraries are the product, and each becomes a package.

A UI component library (React as a dependency, but no page to serve) is not
an app.

## Clients and launch roles

One package can have several targets. The comma-separated `platforms`
attribute records them on the part. For example, a Tauri app with
`tauri build` and `tauri ios build` has `platforms = desktop,ios`
and `ships_as = desktop,mobile`. The nested Rust host is linked through
`native_host` and its distinct ID survives as an alias. Rosetta reads
bundle settings, package commands and directly referenced shell scripts
as text. With no target hints it assumes desktop for Tauri.

A WXT dependency needs a config and an entry point, or one of those
alongside a `wxt build` or `wxt zip` command. Recognised browser flags
provide targets. A build with no flag defaults to Chrome. A Rust CLI's
`Mcp` dispatch arm adds `mcp` to that CLI's targets.

One Rust executable can run several services. Rosetta checks a Dockerfile's
JSON `ENTRYPOINT` and default `CMD` against the Cargo package name and Rust
subcommand dispatch. A Pulumi TypeScript container argument can select an
alternate role by literal or finite string union. The default role keeps
the package ID. Each inferred worker carries the same `executable`, its
own `runtime_role` and `scope = proposed`. A matching `src/<role>/mod.rs`
lets the linker attribute operations in that module to the worker. Shared
code alone cannot establish which process executed it. Partial and
multiple matches go to triage. Arbitrary computed arguments may be missed.

## Scope and evidence

The linker uses `scope = release` for a matching non-container release
channel, `local` for unhosted installable clients and tools, and `unknown`
for other unhosted products without a stronger signal. Directories such
as `labs/` and `tests/` suggest `lab` and `test`. A container build alone
can suggest `build-only`. These last three classifications invite review
with a [scope question](../triage.md). Accepting it sets `scope = product`.
Release and deploy configuration cannot show whether a job succeeded.

Run `rosetta extract fixtures/multiplatform/repo` to inspect a sample,
or `cargo test --locked -p rosetta-extract --test discovery` to check
evidence, negative cases and identity stability.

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
