# How does sending a message work?

This local prototype follows one Virgil channel message from the Send button to the database and the optional live update. It uses the same proposed capability, five owning parts and snapshot as the [pilot Atlas viewer](../../docs/viewer.md). The last step asks the reader to check whether saving the message guarantees that everyone saw it.

**Review requested for rosetta-1kj.10.** The visual direction and interaction flow still need product-owner approval. No production schema, renderer, first-run default or onboarding behavior changes here.

## Replay from a local checkout

Use the pilot branch with its pinned Rust toolchain, Bun and a local Virgil Git repository containing the revision below. From the Rosetta root, run

```sh
cargo build --locked -p rosetta-repo-cli
cd examples/virgil-message
bun install --frozen-lockfile
bun prepare.ts /path/to/local/virgil /tmp/virgil-message-review
bun serve.ts /tmp/virgil-message-review
```

Choose a **new** destination outside either repository. Preparation makes a detached clone borrowing Git objects from the source and only writes in the clone. Keep the source repository available. The two final commands work offline. Set `ROSETTA_BIN` to an absolute path to use another pilot binary.

Open the printed **Message journey** URL. **Open Atlas** takes you to the unmodified viewer running on the same disposable checkout. Keep the server running during the review. Ctrl+C stops both listeners.

1. Select **Send a message** or jump straight to a numbered object. Identify the part responsible for the send. Open **Glossary** and **Inspect evidence**. The highlighted line comes from the checkout.
2. Advance to **Check permission**. Switch between **2D map** and **3D cutaway**. Drag to orbit, peel the layers, and reset the camera. Check that the selected object, explanation and source stay together. The URL retains the view, step and layer separation.
3. Select **Postgres**. Compare **Code** with **Infrastructure**. Follow the dashed branch from **Door** to **Realtime edge**. Can this checkout establish that a particular person read the message?
4. Under **Review proposed claim**, preview the narrower wording, check the affected files, apply it, then undo. Only this example's capability purpose is edited. The CLI checks the model revision and refreshes the local Atlas projection. The current server session owns one undo.
5. In the original Atlas, choose **Send a message** from the view menu for the numbered flow. Separately use **Explore a capability** to open that same task, choose **Implementation**, then **Details & evidence** and the desktop source link.

## What the snapshot supports

| Stop | What to check | Limits |
| --- | --- | --- |
| 1 · Desktop | The composer calls `repository.send` with the selected conversation. | A call is an attempt. |
| 2 · Daemon | The device can queue a pending write for retry. | A local queue entry cannot establish a cloud commit. |
| 3 · Door | The cloud handler checks membership and write permissions. | A read-only member can be refused. |
| 4 · Postgres | The database implementation commits accepted changes in a batch. The infrastructure declaration shows a Cloud SQL instance. | The declaration cannot prove what was deployed or that a specific write succeeded. |
| 5 · Realtime edge | Door can publish after commit when configured. The gateway can attempt a send to an eligible connection. | No connected-device list, delivery acknowledgement or read receipt was observed. |

The route is a proposed explanation. Atlas stores its directed relationships as declared intent. The numbered flow returns to Door after the commit, so neither map draws a direct database-to-edge link. The [reading order and anchors](journey.ts) name the source files, symbols and lines. Preparation checks all seven anchors within the CLI's 128 KiB preview limit. At inspection time the CLI checks the snapshot again. Large intervening handlers remain outside that excerpt, so these are local checks of individual claims and leave the full runtime sequence unverified.

| Recorded baseline | Value |
| --- | --- |
| Virgil HEAD | `aece0f5ee1f1f1367b6805a2d45457868533b0d5` |
| Pilot viewer and CLI | `fd26dc1a9472b41538f5333229a677c2d42d1a8d` |
| Capability / flow | `send-message` (proposed) / `message-route` |
| Git worktree fingerprint | `08672d11d449628c389a818445cde70a540a8435842c710c655afb4dedee406c` |
| Model revision | `1703adab3e8dc603aacacc250ca9ce58c72b03e801886e134f08f947372e9425` |

The detached checkout is dirty by design. It contains the local `.rosetta` model, `ATLAS.md` and regenerated `GLOSSARY.md`. A fresh preparation reproduced the fingerprint. Both viewers used the same checkout during the comparison.

## Technical rehearsal and design review

At 1440 × 900 the original numbered flow fit four of the five parts fully in frame. At 390 × 844 it fit one. The capability focused on Desktop app in both cases. Its implementation diagram had 24 nodes, 28 edges and all five implementation links. The narrow capability used its readable list and needed the detail panel opened. The source preview started at the top of the file, requiring a search or scroll to line 1124.

The prototype fits all five numbered stops in both views and opens evidence at the named call. A separate agent reading the captures found the desktop entry point and the limit of the delivery claim. It flagged “Reach connected readers” as implying success. The last stop now says “Offer live updates” and the legend makes the after-commit condition explicit. Visual checks also caught reversed arrowheads and overlapping labels in the compact cutaway. Both were revised.

The proposed first screen keeps the pilot's capability choice and the route back to the full Atlas. It pairs a 2D preview with the five plain-language actions. Three.js r180 tests the HAND // LIVE design cues with distinctive silhouettes, material contrast, anchored labels and a continuous peel. The models are original illustrations. No private interface capture or generated asset is distributed. Keep the shared focus and direct jump to evidence under review. Decide whether the cutaway clarifies the branch and whether the narrow screen needs the explanation above the map.

These observations come from technical rehearsals. An unfamiliar human reader and the product owner have yet to evaluate the journey. Record approval, date and revisions in `rosetta-1kj.10` before starting `rosetta-1kj.1`. Installation, guided setup and unfamiliar-user acceptance stay with `rosetta-xw0.6` through `.8` and `rosetta-qjl.14`.

## Recreate the private review

Use Chrome or set `CHROME_PATH` to a Chromium executable. In a second terminal in this directory, substitute the two URLs printed by the same fresh server. Keep the capture folder private and outside Git. It includes local source excerpts.

```sh
bun run check
bun test
captures=$(mktemp -d)
bun baseline.ts http://127.0.0.1:50001/ "$captures"
bun walkthrough.ts http://127.0.0.1:50002/ "$captures"
echo "$captures/review.html"
```

Open `review.html` locally and use the arrow keys to step through the captures. `baseline.json` records the original viewer measurements. The walkthrough uses real model preview, apply and undo on the prepared clone. It checks source selection, the stale-tab refusal, keyboard controls, reduced motion, narrow layout and WebGL fallback while refusing requests outside the local prototype origin.
