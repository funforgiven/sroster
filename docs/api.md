# Development API

The Axum backend and Vite frontend run separately. Browser sessions use a server-managed HttpOnly cookie. Mutations require the session’s CSRF token in `X-CSRF-Token`. When an Origin header is present it must match the configured frontend origin. All application responses are private and uncached.

| Method | Route | Request or response |
| --- | --- | --- |
| GET | `/healthz` | Returns `{"status":"ok"}`. |
| GET | `/auth/login` | Starts the provisioned ZITADEL authorization-code flow with PKCE. |
| GET | `/auth/callback` | Checks the callback attempt, signed ID token, nonce, issuer, audience and organization. Sets a new server session and redirects to the frontend. |
| GET | `/api/session` | Returns `user` (name and friend code) and `csrf_token`. Both are null when signed out. |
| POST | `/auth/logout` | Expires the server session. Returns 204. |
| GET | `/api/party` | Returns `now` (Unix seconds), `members`, `online` and `mean_rate` (XP/min or null). Only owned and currently granted characters are included. |
| GET | `/api/characters/{id}` | Returns `character` with measurements and `access` (`owner`, `play` or `read`). Unknown and inaccessible characters return 404. |
| WebSocket | `/api/live` | Connect with the session cookie and configured Origin. Each text message is `{"type":"roster","data":...}` with the same body as the HTTP roster. The server sends changes, rechecks grants and expiry, and closes on invalid sessions. Reconnects begin with a fresh snapshot. |

Direct integration tests open an HTTP listener and WebSocket connection, then revoke a grant and invalidate the session while that socket remains open. The browser uses the same contract. The phBot protocol is authenticated separately with a per-installation bearer credential.
