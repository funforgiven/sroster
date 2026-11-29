# Sroster

Sroster is a local-first development project for a free Silkroad Online dashboard. The product rules are in [AGENTS.md](AGENTS.md), and the live reference audit and release criteria are in [PLAN.md](PLAN.md).

## Run locally

Use Python 3.12 or newer and `uv`. The default development origin is `http://localhost:8000`. The Django session key belongs in the process environment. Keep the same private value between runs for persistent sessions.

```sh
uv sync --locked
export SROSTER_SECRET_KEY="$(python3 -c 'import secrets; print(secrets.token_urlsafe(48))')"
uv run python manage.py migrate
uv run python manage.py runserver localhost:8000
```

Register a confidential web client with the existing ZITADEL organization. Enable authorization code flow and include the requested user organization claim in the ID token. Register the exact callback `http://localhost:8000/auth/callback` for development. Supply `SROSTER_OIDC_CLIENT_ID`, `SROSTER_OIDC_CLIENT_SECRET`, and `SROSTER_OIDC_ORG_ID` in the process environment. Only a verified login from the provisioned organization creates a profile.

For tests, run `uv run python manage.py test` with `SROSTER_SECRET_KEY` set. The identity tests sign local fixture ID tokens and exercise the callback without accessing ZITADEL.

## Plugin reports

An owner creates a per-PC credential after signing in. The plugin posts JSON version 1 to `/v1/report` using `Authorization: Bearer <installation credential>`. Each report includes the Unix timestamp in `at`, server name, character name and level. Optional measurements use the [existing monitor's field names](../infra/deployments/homelab/cluster/apps/legion-party/README.md). Send every 20 seconds. A successful or duplicate report returns HTTP 204. An older report returns 409.

The owner's authenticated `GET /api/party` returns the recent roster and server time. Reports become stale after 90 seconds. The current roster includes characters seen during the last 24 hours. Revoking a credential stops further reports from that installation.
