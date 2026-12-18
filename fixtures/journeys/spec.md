# Fieldbook interface contracts

This fictional product specification describes possible behavior. No runtime events were observed.

## Entry points and roles

- The desktop window and quick capture HUD share the notebook. The conversation editor uses local IPC.
- The compact conversation editor uses a native phone bridge. It can synchronize without the desktop.
- Chrome, Firefox and Safari extension builds extract selected text or page contents locally.
- CLI and MCP share scoped search over a local connection.
- The guest reads a single channel in a browser. The composer is a placeholder.
- The hosted portal manages invitations, calendar connections and push preferences.
- The local browser console manages device preferences.
- The desktop daemon pairs extensions and queues edits on this device.
- The phone sync engine runs in the app process.
- The local search engine builds a derived index, computes optional embeddings locally and resolves citations.
- The group authority checks policy and owns transactions.
- A background worker retries event publication and handles calendar sync.
- The gateway forwards live updates to subscribers.
- An independent delivery worker checks eligibility before sending a notification.
- Local edits remain in the desktop replica until retried or resolved.
- The phone keeps its own durable pending edits.
- Shared message metadata and meeting projections share a database.
- Object storage holds attachment bytes separately.
- Outbox entries commit with the message in the same database.
- Provider grants and installation preferences are isolated from group data.
- Saved local notes own the original versions and fragments.
- The device can rebuild its lexical and vector indexes from saved versions.
- Apple accepts eligible push requests for iPhones.
- The calendar provider offers OAuth and a separate CalDAV endpoint.
- The account portal uses a hosted identity provider.
- Only the billing integration receives payment callbacks.
- The account portal sends guest invitations by email.
- The phone and desktop import the same editor package.
- A release job packages the browser extensions.

## Handoffs and alternate results

- svc:desktop calls svc:daemon over Local socket. Submit a message.
- svc:phone calls svc:mobile over Native bridge. Submit a message.
- svc:daemon writes store:desk over SQLite. Queue the draft. Offline edits stay pending.
- svc:daemon calls svc:api over HTTPS. Retry queued edits. Online and signed in.
- svc:api calls svc:daemon over HTTPS response. Return the decision. On refusal return the reason without committing.
- svc:mobile writes store:phone over SQLite. Queue the draft. Offline edits stay pending.
- svc:mobile calls svc:api over HTTPS. Retry queued edits. Online and signed in.
- svc:api calls svc:mobile over HTTPS response. Return the decision. On refusal return the reason without committing.
- svc:api writes store:records over SQL. Commit message metadata. Policy allows the operation.
- svc:api writes store:files over Object API. Upload attachment bytes. Only when attached.
- svc:api publishes store:outbox over SQL. Enqueue the same event atomically. In the message transaction.
- svc:api publishes svc:relay over HTTPS. Attempt immediate publication. After commit.
- svc:worker consumes store:outbox over SQL. Claim durable events for retry.
- svc:worker publishes svc:relay over HTTPS. Retry publication. If still pending.
- svc:relay publishes svc:phone over WebSocket. Attempt device delivery. Subscribed and connected.
- svc:clip calls svc:daemon over Loopback HTTP. Submit local selection. Requires pairing and a running daemon.
- svc:daemon writes store:notes over SQLite. Save resource, version and fragments.
- svc:daemon calls svc:indexer over Local IPC. Schedule indexing or search within scope.
- svc:indexer reads store:notes over SQLite. Resolve an authorized version. Skip inaccessible resources.
- svc:indexer writes store:index over Local files. Index fragments asynchronously.
- svc:cli calls svc:daemon over Local socket. Request a scoped search.
- svc:indexer reads store:index over Local files. Look up matching fragments. A newly saved version can be absent.
- svc:guest calls svc:portal over HTTPS. Redeem invitation. Deny expired invitations.
- svc:guest calls svc:api over HTTPS. Read permitted messages. Deny another channel.
- svc:guest calls svc:relay over WebSocket. Subscribe to the permitted channel.
- svc:delivery reads store:account over SQL. Check preferences and binding. Skip revoked or opted-out devices.
- svc:delivery calls ext:push over HTTP/2. Submit a notification. Acceptance proves submission only.
- svc:portal writes store:account over SQL. Save provider authorization. OAuth grant or configured CalDAV connection.
- svc:portal calls svc:api over HTTPS. Request a sync.
- svc:api publishes svc:worker over Queue. Wake the background worker.
- svc:worker reads store:account over SQL. Check the grant. Stop on revocation.
- svc:worker calls ext:calendar over HTTPS. Fetch changes. Provider unavailable leaves existing records stale.
- svc:worker writes store:records over SQL. Update meeting projections. After successful fetch.
- svc:portal calls ext:identity over HTTPS. Verify identity.
- ext:billing calls svc:portal over Webhook. Handle payment callback.
- svc:portal calls ext:email over HTTPS. Send invitation.

## Release declarations

- Deploy production to managed compute.
- svc:api runs_on env:production over Manifest. Configure a service. Deployment declaration only.
- svc:worker runs_on env:production over Manifest. Configure a service. Deployment declaration only.
- svc:relay runs_on env:production over Manifest. Configure a service. Deployment declaration only.
- svc:portal runs_on env:production over Manifest. Configure a service. Deployment declaration only.
- svc:delivery runs_on env:production over Manifest. Configure a service. Deployment declaration only.
- Deploy staging to managed compute.
- svc:api runs_on env:staging over Manifest. Configure a service. Deployment declaration only.
- svc:worker runs_on env:staging over Manifest. Configure a service. Deployment declaration only.
- svc:relay runs_on env:staging over Manifest. Configure a service. Deployment declaration only.
- svc:portal runs_on env:staging over Manifest. Configure a service. Deployment declaration only.
- The extension targets browser stores.
- svc:clip ships_to channel:browser over Build script. Package extensions.
- svc:build deploys_to svc:clip over CI. Build client.
