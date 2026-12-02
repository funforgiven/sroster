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
2. Rehearse roll-forward and backout with the pinned images and pre-upgrade state. If a migrated database is incompatible with the previous binary, stop the isolated API and restore a compatible pre-upgrade snapshot before starting it. Verify integrity and counts. Use `snapshot.py check-access` for a read-only comparison with a newer authoritative database when available. Review any changed access, re-enroll delivery endpoints as needed, and reconcile previously dispatched commands before resuming schedules. [Restore access comparison](../README.md#back-up-and-restore-the-local-database)
3. Reconcile Sroster through the infra Flux dependency graph. Verify TLS and provisioned ZITADEL login from outside the LAN. Test owner access, read-only and gameplay friend access, unrelated provisioned access, anonymous links and revocation on already-open views. Verify publisher credential rotation and reconnects on the private path. [Flux stages](../../infra/deployments/homelab/cluster/waves/stages.yaml)
4. Keep both monitors running through side-by-side acceptance. If a cutover check fails, remove the Sroster public route and point any switched Sroster publishers back to the verified receiver. Retire `phbot.fahrican.com` through infra after all six Sroster production reporters and public views pass.
