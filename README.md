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
