# Sroster deployment handoff

Build and deploy the Vite frontend and Axum API independently from the same verified Sroster revision. The sibling infra repository owns the workloads, network, identity configuration, credentials and Flux rollout. The public deployment runs alongside PartyStats. Use the [infra app runbook](../../infra/deployments/homelab/cluster/apps/sroster/README.md), [release gates](../FEATURES.md#recovery-production-acceptance-and-cutover), and [dated production verification](../PLAN.md#public-homelab-deployment--2026-12-01) for rollout and replacement checks.

## Build the images

From the repository root, build each image for the target cluster architecture. Tag each with the source revision and pin the resulting registry digests in infra after publication.

```sh
revision=$(git rev-parse --short=12 HEAD)
podman build -t "sroster-api:$revision" backend
podman build -t "sroster-web:$revision" frontend
```

| Component | Listener and probe | Runtime |
| --- | --- | --- |
| Frontend | HTTP 8080, `GET /healthz` | Non-root Nginx, read-only root filesystem and writable `/tmp`. Vite output is served as static files. Nginx handles deep links and sets cache headers for bundled assets, HTML and the push service worker. |
| API | HTTP 8001, `GET /healthz` | UID and GID 65532. Mount persistent storage at `/var/lib/sroster` with permission to write the SQLite database and its WAL files. The health endpoint becomes reachable after database initialization. |

Run one API replica with a `Recreate` update strategy and a `ReadWriteOnce` volume. The API runs scheduled jobs alongside the HTTP service and applies schema upgrades on startup. Choose the volume class and capacity in infra. Give the frontend and API separate Services and drop Linux capabilities from both workloads.

## Wire HTTPS, identity and publishing

1. In infra, configure external DNS and a certificate for `sroster.fahrican.com` on a gateway reachable from outside the LAN. Confirm WAN reachability and HTTP-to-HTTPS redirect. The current PartyStats gateway paths serve LAN and NetBird clients. [Gateway configuration](../../infra/deployments/homelab/cluster/infrastructure/gateway/gateway.yaml) · [Existing monitor network](../../infra/deployments/homelab/cluster/apps/legion-party/README.md#homelab-deployment)
2. On public HTTPS, send `/api` and `/auth` to Axum and `/` to the frontend. Match both API and auth as path prefixes. Preserve the WebSocket upgrade for `/api/live`. The public route must exclude `/v1`, which contains the publisher protocol. Probes can reach each Service directly.
3. Place `/v1` behind separately scoped private HTTPS ingress reachable from Gorgonzola. Restrict that route to the authorized workstation network identity and preserve the publisher’s Sroster bearer credential through the proxy. Use a production installation credential distinct from development, verify the TLS chain from Gorgonzola, and verify that no publisher path reaches the API through the public hostname. For an API-managed publisher listener, follow the documented TLS and peer requirements. [Publisher TLS setup](../README.md#connect-the-local-receiver-over-the-lan)
4. Use the dedicated confidential production ZITADEL client in a project separate from development. Its exact callback is `https://sroster.fahrican.com/auth/callback`. Set `SROSTER_ORIGIN=https://sroster.fahrican.com` and configure `SROSTER_OIDC_CLIENT_ID`, `SROSTER_OIDC_CLIENT_SECRET`, `SROSTER_OIDC_PROJECT_ID` and `SROSTER_OIDC_ORG_ID`. Store secret values using infra’s SOPS workflow. [ZITADEL clients](../../infra/components/homelab/providers/identity/sroster.tf) · [Credential procedure](../../infra/deployments/homelab/credentials/README.md)
5. Configure the production alert encryption and Web Push keys, reviewer subjects and feedback integration as needed by the enabled delivery paths. Mount authorized, server-matched terrain, monster, route and item-art data read-only if those catalogs are enabled. Keep private catalogs and credentials outside image layers. [Asset configuration](../README.md#configure-private-2d-terrain) · [Alert and push configuration](../README.md#configure-discord-alert-delivery)

## Rehearse recovery and cutover

1. Verify parity and the exact publisher revision on Rooftrollen before updating the other five instances. Compare six live reports with PartyStats. Take an application-consistent snapshot with `python3 /opt/sroster/tools/snapshot.py backup` and follow infra’s encrypted backup procedure. Retrieve a copy from the recovery target and restore it to an isolated PVC with no publisher or public route. [Snapshot and restore behavior](../README.md#back-up-and-restore-the-local-database) · [Infra backup runbook](../../infra/deployments/homelab/cluster/infrastructure/backups/README.md)
2. Rehearse roll-forward and backout with the pinned images and pre-upgrade state. If a migrated database is incompatible with the previous binary, stop the isolated API and restore a compatible pre-upgrade snapshot before starting it. Verify integrity and counts. Use `snapshot.py check-access` for a read-only comparison with a newer authoritative database when available. Review changed access and character admission safeguards before reconnecting publishers. Re-enroll delivery endpoints as needed, confirm unpermitted claims were cancelled, and reconcile unconfirmed dispatches before resuming schedules. [Restore access comparison](../README.md#back-up-and-restore-the-local-database)
3. Reconcile Sroster through the infra Flux dependency graph. Verify TLS and provisioned ZITADEL login from outside the LAN. Test owner access, read-only and gameplay friend access, unrelated provisioned access, anonymous links and revocation on already-open views. Verify publisher credential rotation and reconnects on the private path. [Flux stages](../../infra/deployments/homelab/cluster/waves/stages.yaml)
4. Keep both monitors running through side-by-side acceptance. If a cutover check fails, remove the Sroster public route and point any switched Sroster publishers back to the verified receiver. Retire `phbot.fahrican.com` through infra after all six Sroster production reporters and public views pass.

### Review non-3D verification coverage

During final verification, use `check_non3d.py` to compare a result register with the catalog in the exact committed candidate. Include every applicable non-3D catalog ID, including individual native configuration fields, the Conditions builder, access checks, and legacy PartyStats regressions. For catalog rows that cover both the 2D map and the 3D viewer, record the applicable non-3D checks here. Record the 3D checks after the gate passes.

Prepare a register from the candidate commit. Each generated entry starts pending and points to the section and line in that commit’s `FEATURES.md`.

```sh
sroster_candidate=$(git rev-parse HEAD)
python3 -B backend/tools/check_non3d.py --prepare --revision "$sroster_candidate" > /path/to/verification.json
```

To fill in missing IDs in a partial register, pass that file along with `--prepare` and write the result to a separate path. The tool validates the pinned revision and preserves existing entries, including grouped checks. A prepared register still needs recorded outcomes and the normal coverage check.

Use an array named `checks`. Each entry lists one or more exact `ids`, a `result`, and a short `detail` describing the exercised scope or remaining work. An outcome can cover several IDs when its evidence covers every listed acceptance case. Use `passed`, `failed`, `pending`, or `excluded`. For a pass, `evidence` points to the dated result with roles, fixture or live state, and outcome. The pinned catalog must explicitly mark an excluded row with `Excluded from Sroster.` in its own table cell, and `evidence` points to the recorded scope decision. The prepared register marks those rows with `catalog.exclusion_allowed`. Use `pending` for a blocked native fixture or other unresolved verification. Product requirements that verify an omission, such as no billing dependency, still require a pass. When several checks apply to one ID, record their combined outcome and link the individual results from its evidence. Keep raw credentials and private captures out of the register.

```json
{
  "revision": "<full commit hash>",
  "checks": [
    {
      "ids": ["LEGACY-PARTYSTATS-20-SECOND-REPORTS"],
      "result": "pending",
      "detail": "Awaiting the simultaneous six-reporter canary."
    }
  ]
}
```

```sh
python3 -B backend/tools/check_non3d.py /path/to/verification.json --revision "$sroster_candidate"
```

Exit code `0` means every required ID has a passed or catalog-approved excluded entry. Exit code `1` lists failed, pending and missing IDs. Exit code `2` indicates invalid input, including duplicate IDs, a mismatched register revision or an exclusion that the candidate catalog does not allow. Review the linked evidence against the actual acceptance cases and candidate revision, then record the dated gate decision and candidate revision in `PLAN.md`. [Non-3D release gate](../PLAN.md#non-3d-gate-and-3d-visual-reference--2026-12-02)

### Capture unknown native profile values

Use a disposable phBot profile and synthetic settings for these comparisons. Save a baseline in the phBot UI, change one control or move one row, then save again. Compare the two saved JSON copies locally on the authorized host, leaving the raw profiles there. Supply the installed phBot version and the native game locale for those saves.

```sh
python3 -B backend/tools/phbot_profile_evidence.py training-conditions before.json after.json \
  --phbot-version 35.1.3.0 --game-locale 22 --example 'Sroster test camp' --example '04:17'
```

The report shows only the selected setting, its numeric and Boolean values, list order, and bounded object shape. Text values and the keys of per-item price maps appear by length or by the one-based position of a matching synthetic `--example`. The report flags changes elsewhere in the profile without showing those fields. A successful command means it read both saves. Compare the intended UI operation with `changed`, `other_fields_changed` and the before and after values. Repeat any ambiguous comparison. Record the native UI choice and phBot build with each clean result. Keep the evidence attached to the corresponding catalog entry.

| Compared field | Disposable saves to collect |
| --- | --- |
| `monster-preferences` | Empty baseline, one by type, one by exact native monster ID, the two in reverse order, and removal. Record the name, ID and preference chosen in the native UI. |
| `training-conditions` | Empty baseline, then independent Level, Time, Not Attacked and Script Finished rows pointing to a synthetic named area. Change each input independently. |
| `standalone-conditions` | Disabled disposable rule with an item-count predicate. Save the same threshold and item with each comparison, then change the count and item independently. Record the known input strings with `--example` when needed. |
| `styria-weekdays` | No weekdays, each day by itself, a combination and no weekdays again. Keep the UTC clock fixed. |
| `union-distribution` | Each of the six native distribution choices, leaving invitation switches and lists fixed. Use the exact label shown in phBot when recording the result. |
| `training-polygon` | Use `--area 'Sroster test camp'` on a disposable saved area. Capture radius mode, draw three distinguishable points and select polygon mode, then move one point and switch back to radius mode. The report isolates `Type` and `Polygon` for that area. Keep its position and script fixed. Compare point order and values against the native map and Copy Polygon. [phBot Training Area guide](https://guide.phbot.org/phbot/training-area#trainingarea) |
| `trade-loop` | Save one disposable run. Change towns, transport, purchase mode and script separately, add a second run and reorder the two. Record the corresponding native town and transport values shown by phBot. Use `--example` to compare known text fields without exporting the values or script paths. [phBot Trade Loop guide](https://guide.phbot.org/phbot/trade#tradeloop) |
| `stall-item-settings` and `consignment-item-settings` | On the respective native tab, save one item with two distinct prices in succession, change the assignment independently, then remove the row. Compare with a second item of the same model where possible. Supply known synthetic map-key candidates through `--example` to see which matches. The report preserves zero and other numbers while masking the map keys. [phBot Stall guide](https://guide.phbot.org/phbot/stall) |

### Qualify the native DPS source

During final verification, use a disposable vSRO reporter with phBot's DPS meter available. Temporarily set `combat_evidence_characters` in `Config/Sroster.json` to an array of exact `{"server":"…","name":"…"}` entries for the selected reporter. It must also be selected for normal reports. The adapter samples the first 60 seconds after it can match the reporter's native player UID to its reporting context. It writes one local phBot log line with a `totals` object for instant and delayed damage blocks, positive direct hits, summed hit amounts, unsupported packets and truncation. The `monsters` rows record a native model, hit count, direct damage, the reason each period ended, and its first hit, last hit and observed end offsets in milliseconds. `unmatched_hits` counts hits without a current monster match. `omitted_hits` counts matched hits beyond the 64-row encounter limit. Both counts remain included in the overall hit and damage totals. The sample stays within one login, clears pending casts on teleport and omits native instance IDs, names, positions, packet bytes and credentials. Remove the temporary list after the comparison.

Compare the sample with a fixed native encounter, including a plain swing, a delayed cast and a multiple-target skill. Fight two monsters of the same model, observe a fatal hit and a despawn, then return or teleport and strike a new spawn. Use deliberate pauses between hits to distinguish time since first hit, the interval ending at last hit and the full encounter time in the native rate. Check a block, a protection wall, repeats, a pet attack, a status tick and hits from another party member separately. Compare any unmatched hits with the current `get_monsters()` list and the meter. Use SROverseer with a compatible reference plugin to verify populated and idle states, monster names, retention across a game relog and reset at phBot exit. [phBot monster reader](https://plugins.phbot.org/phbot-api/monsters) · [phBot packet callbacks](https://plugins.phbot.org/phbot-api/events) · [Retail hit layout disclosures](https://github.com/TheOpenSRO/OpenSRO/blob/3b2bd7207a4b0c00cae328dde9fea5a01c65c5de/docs/protocol/skill_hit_block.md)

To compare the dashboard with the same encounter, set `combat_damage_characters` to the same exact server and character entries and keep live measurements enabled for them. Compare Statistics → DPS with the private GET and socket response before the first hit, during an encounter, after a teleport and after the character rejoins. Check a viewer with and without a current grant. Remove the temporary publishing list and confirm that the last usable observation becomes unavailable. [Private combat API](api.md#private-combat-observations)

### Compare the two rosters

During the final pass, save the `GET /api/party` JSON response body from each dashboard in the same observation window. Use the Sroster owner's signed-in browser and a private local directory for the captures. Save only the response bodies. Use the current server and character names from the owned fleet. For the six Legion reporters, run the comparison from the repository root.

```sh
python3 -B backend/tools/compare_party.py /path/to/partystats.json /path/to/sroster.json \
  --expect Legion Rooftrollen --expect Legion RooftrollenW --expect Legion RooftrollenM \
  --expect Legion RooftrollenC --expect Legion RooftrollenB --expect Legion RooftrollenL
```

The tool reads the two files locally. Its JSON records membership, publisher ages and report times, Sroster's botting state, field disagreements and unread fields. It compares vitals, XP and pace, position and training, equipment, masteries, buffs, storage and carried supplies. The fleet comparison includes online count, the mean across online XP rates and PartyStats' ordered training area and monster summaries. The default observation limits are five seconds between receiver snapshots and 20 seconds between native report timestamps for each character. See `--max-capture-skew` and `--max-report-skew` for a different capture configuration.

To check routine report cadence, capture both rosters at least once every five seconds for two minutes of steady play. Restart the window after a login, teleport or other operation that intentionally requests a fresh report. Save ordered JSON arrays and run the same command with `--cadence`. This mode uses consecutive distinct native timestamps for each exact server/character pair. It requires at least three intervals per character. PartyStats intervals must be between 18 and 22 seconds. Sroster targets one complete report every 30 seconds. The check accepts intervals of 28–35 seconds. Shorter intervals can expose a publisher still doing excess work, and longer ones warrant checking publisher and receiver load. A gap in capture coverage, a missing or unexpected character, an inconsistent or offline row, or a Sroster row received without owner access keeps the check open. Measure native event and live browser update timing separately.

The cadence result reports both input capture windows and their common interval, using the receivers’ `now` timestamps. Only captures within the common interval count toward the per-character minimum. Check that both receiver clocks agree before starting. Gaps at either edge can fail the coverage check, and disjoint or insufficient overlap keeps the check open.

Exit code `0` indicates agreement for the selected comparison. Exit code `1` leaves a difference, observation-window review or fleet check open. Exit code `2` indicates invalid arguments or captures. Compare a new window when independent report timing or live sightings explain a difference. Confirm unavailable fields on populated native cases. Verify stale and level-rollover transitions, SROverseer views and native command receipts separately before recording the canary decision. [Legacy baseline](../PLAN.md#existing-monitor-baseline)
