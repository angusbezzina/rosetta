# Ask Rosetta

Open **Ask Rosetta** at the lower right of the explorer. **On this map** answers a few questions directly from the current map, even without an agent. **Find on map** in the header locates parts independently of the conversation.

## Connect a local agent

Start with the public Shop example. From the Rosetta checkout, choose one of the following commands after installing and signing in to the corresponding CLI.

```sh
ROSETTA_CODEX="$(command -v codex)" python3 scripts/serve.py --direct fixtures/governed/repo --port 4319 --open
```

```sh
ROSETTA_OPENCODE="$(command -v opencode)" python3 scripts/serve.py --direct fixtures/governed/repo --port 4319 --open
```

Set both variables on the same invocation to offer both agents. These are paths to trusted executables outside the scanned repository. Rosetta launches a provider only after you select it and press **Connect**. Use the regular loopback server. The bridge rejects non-loopback bindings and cross-origin connections.

| Setting | Protocol and restrictions |
|---|---|
| `ROSETTA_CODEX` | Runs [Codex App Server](https://developers.openai.com/codex/app-server/) over stdio. Requires support for an ephemeral, read-only thread with isolated dynamic tools and an empty tool list. Tested with Codex CLI 0.179.0. |
| `ROSETTA_OPENCODE` | Runs [OpenCode ACP](https://opencode.ai/docs/acp/) with a temporary [agent profile](https://opencode.ai/docs/agents/) that denies all tool permissions. Requires the session to report the `rosetta` mode. Tested with OpenCode 2.4.1. |
| `ROSETTA_ACP` | Runs a trusted [ACP v1](https://agentclientprotocol.com/protocol/v1/overview) stdio executable without arguments. Configure it independently with tools disabled. It must start a new session in mode `read-only`, `readonly` or `rosetta`. If necessary, use a locally owned wrapper that starts the agent in that mode. |

Ask “Which service is in this repository?” and follow up with “Which store is present?” Look for the Shop API and the database. Follow a cited part with **Show on map**. The answer remains in the minimized panel. For a guided example, restart with `fixtures/small-product/repo`, ask about the checkout journey and use **Walk through flow** when the agent cites it. Actions appear only for recognized references. A valid reference identifies a map item. Check its evidence before relying on an explanation.

## What leaves the viewer

A local executable may send requests to a remote model, use a paid account, or keep its own session history. Choose a trusted executable and check its model, policies and settings before sending questions about private repositories. The bridge relies on the agent to honor its declared restrictions. It supplies no filesystem, terminal, MCP or edit capabilities and refuses permission requests. An agent runs as your local user in a temporary directory, so its executable, global configuration and plugins must be trusted.

Review **Share** before sending. The question itself always goes to the agent. Avoid sensitive text.

- **Repository graph** includes a bounded summary of eligible parts, relationships and journeys from the active snapshot, including parts outside temporary map filters. Turn this off for a narrow question. Deselecting a separate focus chip removes its emphasis and can still leave that item in a shared graph or journey.
- **Part** shares the selected ID, name and kind. **Journey** includes its title, ordered targets, their relationships and gaps. **Step** marks a position. Layer and stage provide additional context.
- The bridge filters hidden and restricted items and applies export redaction to graph fields. It omits source text, local paths, notes and raw attributes. Offline exports contain no conversation and never connect to an agent. Redacted exports disable chat.

A WebSocket belongs to one provider and one map revision. Follow-ups reuse the session while the selected context stays the same. Changing context, cancelling or retrying after an error starts a fresh agent session on the next question. Minimizing keeps the conversation. Clearing, disconnecting or reloading discards the viewer thread. A changed map requires a fresh connection. Rosetta does not put conversation text in share links or persist it to disk. A provider's own retention policy still applies.

## Troubleshooting

- **No agent configured** — restart the server with the environment variable set in that terminal. Verify that `command -v` returns an absolute executable path. The default server offers local lookups only.
- **Cannot confirm a restricted session** — update the CLI and check its mode. Rosetta refuses agents that cannot confirm the expected restrictions.
- **Disconnected or unable to answer** — test the CLI and sign in using its own configuration outside the project. The bridge passes through standard home and configuration directories but excludes arbitrary environment variables, including API keys. Use provider-managed credentials. Check local connectivity and reconnect.
- **Missing context** — remove unavailable items and try again. For a large repository, deselect the graph and choose a specific journey or part.
- **Timeout** — connection setup has a 30-second limit and a reply has two minutes. Reconnect after 15 minutes of inactivity. Use **Stop** to cancel a long answer.

## Test without an account

The public stdio fixture simulates responses for all three adapter paths. It requires Python 3 on macOS or Linux.

```sh
cargo test --locked -p rosetta-serve --lib server::assistant
ROSETTA_ACP="$PWD/crates/serve/tests/agent.py" python3 scripts/serve.py --direct fixtures/governed/repo --port 4319 --open
```

Connect to ACP. Ask twice and check that the turn number increments. Only the real part gets a navigation button. Send `wait` and press **Stop**. Send `failure`, `permission` or `malformed` to exercise recovery. Disconnect and reconnect for an empty thread. This fixture makes no model requests.
