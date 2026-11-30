# Development API

The Axum backend and Vite frontend run separately. Browser sessions use a server-managed HttpOnly cookie. Mutations require the session’s CSRF token in `X-CSRF-Token`. When an Origin header is present it must match the configured frontend origin. All application responses are private and uncached.

| Method | Route | Request or response |
| --- | --- | --- |
| GET | `/healthz` | Returns `{"status":"ok"}`. |
| GET | `/auth/login` | Starts the provisioned ZITADEL authorization-code flow with PKCE. Pass `select_account=true` to choose an account at the issuer. The callback rotates the existing local session. |
| GET | `/auth/callback` | Checks the callback attempt, signed ID token, nonce, issuer, audience, authorized party and organization. Sets a new server session and redirects to the frontend. |
| GET | `/api/session` | Returns `user` (name, friend code, `pin_configured` and `locked`) and `csrf_token`. Both are null when signed out. |
| POST | `/auth/logout` | Expires the server session. Returns 204. |
| GET | `/api/party` | Returns `now` (Unix seconds), `members`, `online` and `mean_rate` (XP/min or null). Only owned and currently granted characters are included. |
| GET | `/api/characters/{id}` | Returns `character` with measurements and `access` (`owner`, `play` or `read`). Unknown and inaccessible characters return 404. |
| WebSocket | `/api/live` | Connect with the session cookie and configured Origin. Each text message includes `type: "roster"`, `data` with the HTTP roster body, and a boolean `access_changed`. The flag is true on the initial snapshot and when the viewer’s accessible characters, their current account associations or their effective roles change. Changes for characters outside the 24-hour roster also produce a frame. On this signal, clear cached character-scoped results and reload open views. The server sends changes, rechecks grants and expiry, and closes on invalid sessions. Reconnects begin with a fresh snapshot. |

Direct integration tests open an HTTP listener and WebSocket connection, then revoke a grant and invalidate the session while that socket remains open. The browser uses the same contract. The phBot protocol is authenticated separately with a per-installation bearer credential.

## Account nickname

`GET /api/account/profile` returns the player's `nickname` (empty when unset) and effective `display_name`. `PUT /api/account/profile` requires an unlocked session, CSRF and `{"nickname":"Kılıç_02","expected":""}`, where `expected` is the nickname last read. A nickname accepts 2–24 letters, digits, spaces, dots, underscores or hyphens. Leading and trailing spaces are trimmed. A repeat of the current value succeeds, conflicting edits return 409, and an empty nickname restores the provisioned ZITADEL display name. The session and a sharing owner's grant list use the effective display name.

## Personal data download

`GET /api/account/export` streams a versioned JSON attachment named `sroster-account.json` from one SQLite read transaction. It requires a signed-in, unlocked browser session. A locked session gets 423. The response is never cached. The service bounds concurrent downloads and releases the read transaction if the client disconnects or stops reading.

The file includes the player’s profile, admission and display settings, personal notes, scripts, schedules, sharing relationships, public-link metadata, and the gameplay records of owned characters. A friend grant allows viewing the shared character through the regular character API. The character and its telemetry belong in the owner’s archive. Login sessions contribute coarse device and time information only. The export omits passwords, PIN material, invitation codes, session handles, bearer links and installation credentials. Times in numerical fields are Unix seconds, SQLite boolean fields use 0 and 1, and generated pictures use base64 PNG.

## Quiet hours

`GET /api/alerts/quiet-hours` returns `settings`, `available_exceptions` and the current `quiet_now` flag. `PUT` takes the settings with their last-read revision, an unlocked session and CSRF. The fields are `revision`, `enabled`, IANA `timezone`, local minute-of-day `starts` and `ends`, and an array of `exceptions`. A stale revision returns 409. The daily start is inclusive and the end exclusive. An earlier end wraps into the following morning. Events on the exception list are eligible for delivery during the quiet period.

## Discord alerts

`GET /api/alerts/discord` returns `available`, `revision`, `configured`, `enabled`, `last_delivery` and `last_test` for the signed-in player. Receipts show the state and creation time. `PUT` takes `{revision,enabled,webhook?}` to replace the HTTPS Discord endpoint or toggle delivery. `DELETE /api/alerts/discord?revision=N` removes the saved webhook. Both mutations require an unlocked session and CSRF. Edits cancel pending deliveries for the prior configuration. Stale revisions return 409. The server stores encrypted credentials and backups clear the endpoint and queue.

`POST /api/alerts/discord/test` requires an unlocked CSRF-protected session and enabled Discord delivery. It returns 202 with the new queued test receipt and is limited to one request per 30 seconds per account. A test uses a generic text message and bypasses quiet hours. The worker checks shared-character access, the current event rules, and quiet hours at the event and send times. A muted event gets a receipt and ends there. Gameplay notices contain an event label, character name, server and a Sroster link. Reminder notices contain a link to Notifications. The worker retries explicit rate-limit rejections and records ambiguous responses as unconfirmed. [Discord webhook execution](https://docs.discord.com/developers/resources/webhook#execute-webhook) · [Discord rate limits](https://docs.discord.com/developers/topics/rate-limits)

## Device push alerts

`GET /api/alerts/push` gives the signed-in player's device list and the VAPID `public_key` when configured. Enroll with `POST /api/alerts/push` using `{name,public_key,subscription}`. Send the browser-generated subscription's `endpoint`, nullable `expirationTime` in milliseconds, and `keys` object with unpadded base64url `p256dh` and `auth`. An unlocked session and CSRF are required. The returned list identifies this browser through a separate HttpOnly cookie. A subscription belongs to one account and re-enrolling it for that account updates the same device. Endpoints and encryption keys remain encrypted at rest and absent from reads, account exports and backups. Enrollment accepts HTTPS endpoints for supported browser push providers and rejects redirects.

`POST /api/alerts/push/{id}/test` queues a generic notification for the owned device. A test can run once per device per 30 seconds and bypasses quiet hours. `DELETE /api/alerts/push/{id}` removes that device and its pending queue. Both mutations require the unlocked session and CSRF. Explicit browser sign-out or account switching invalidates the associated device on the server. Session expiry allows enrolled devices to keep receiving alerts while the browser is closed. Key rotation requires re-enrollment.

The queue checks the current event rules, shared-character scope, reminder ownership and quiet hours before dispatch. The service worker displays a short notification and opens the authorized Sroster page on click. Provider acceptance is recorded separately from OS display. Expired provider subscriptions are removed, rate-limit responses retry within the delivery window, and ambiguous responses are recorded as unconfirmed. [Web Push encryption](https://www.rfc-editor.org/rfc/rfc8291) · [VAPID](https://www.rfc-editor.org/rfc/rfc8292) · [Apple Web Push requirements](https://developer.apple.com/documentation/usernotifications/sending-web-push-notifications-in-web-apps-and-browsers)

## Delete a Sroster account

`POST /api/account/delete/verify` starts a ZITADEL reauthentication from an unlocked, CSRF-protected browser session. It returns `authorization_url`. Navigate the same browser to that URL. The callback accepts the verified issuer and subject of the initiating session and a fresh signed authentication time. A successful callback returns to Account with an HttpOnly proof cookie that expires in five minutes. `GET /api/account/delete/verify` returns `{"verified_until":null}` or the expiry in Unix seconds for the current browser's proof. [ZITADEL OIDC endpoints](https://zitadel.com/docs/apis/openidoauth/endpoints) · [ZITADEL claims](https://zitadel.com/docs/apis/openidoauth/claims)

`POST /api/account/delete` takes `{"confirmation":"DELETE"}` with CSRF, the unlocked session and its browser proof. An unverified or expired proof returns 428. A successful request returns 204, removes the active Sroster profile and owned data in one transaction, and invalidates all its browser sessions, installation credentials and access links. Other players keep their own authored data. The operator continues to manage the provisioned ZITADEL identity. Signing in again creates a fresh Sroster profile. Earlier recovery backups can hold older copies until retention expires.

## Browser sessions

`GET /api/account/sessions` lists the signed-in player's active Sroster sessions, with the current browser first. Each entry contains an opaque management `id`, a coarse browser and platform label in `device`, Unix sign-in, last-used and expiry times (`started`, `last_used`, `expires`), and `current`. Existing sessions keep working across the upgrade. Their original sign-in time is unknown. Last use advances at most once per minute after a device is recognized. The server stores the device family without its IP address or complete user-agent string.

`DELETE /api/account/sessions/{id}` signs out one other browser. `DELETE /api/account/sessions/others` signs out all other browsers for that player. Both require an unlocked session and CSRF and return `{"signed_out":count}`. An unrelated or expired handle returns 404. Targeting the current session returns 409. Use `POST /auth/logout` to sign out the current browser. Revocation invalidates the local session and wakes the live-connection authorization check. Backups omit browser-session records and their management handles. [OWASP session guidance](https://cheatsheetseries.owasp.org/cheatsheets/Session_Management_Cheat_Sheet.html#simultaneous-session-logons)

## Dashboard PIN

All four routes require an existing ZITADEL-backed session and its CSRF token. `POST /api/session/lock/setup` takes `{"pin":"<4–8 digits>"}`, configures the optional account PIN and locks the calling session. Other existing sessions keep their access. Subsequent sign-ins start locked. `POST /api/session/lock` locks just the current session. A locked session can read, receive live updates, sign out or post its PIN to `/api/session/unlock`. Other browser writes return 423, including commands, settings, sharing and installation credentials.

`POST /api/session/lock/remove` requires an unlocked session and the correct PIN. Removing the PIN signs out other locked sessions. These operations succeed with 204. An incorrect PIN returns 403. The fifth unsuccessful attempt starts a 30-second delay across all of the player's sessions. Subsequent failures double the delay up to 16 minutes. Requests during a delay return 429. The server stores a salted Argon2id verifier. The lock controls new browser requests. Previously authorized schedules and native publishers continue running. [OWASP password storage guidance](https://cheatsheetseries.owasp.org/cheatsheets/Password_Storage_Cheat_Sheet.html)

## Plugin installations and reports

| Method | Route | Contract |
| --- | --- | --- |
| GET | `/api/installations` | Owner’s installation IDs, PC names, creation times and revocation times. |
| POST | `/api/installations` | Send `{"name":"PC name"}`. Returns 201 with ID, name and a one-time bearer credential. |
| POST | `/api/installations/{id}/revoke` | Owner only. Returns 204. Every subsequent report using that credential is rejected. |
| POST | `/v1/report` | Installation bearer credential and an `application/json` version-1 report, at most 64 KiB. Required fields are `version`, `at` (Unix seconds), `server`, `name` and `level`. The optional numeric `game_account_id` is used internally for whole-account grants. Returns 204 for accepted or duplicate reports, 409 for an older report, 400 for invalid data or clock skew over 75 seconds, and 401 for a revoked or invalid credential. |

### Admission of new characters

`GET /api/admissions` returns the signed-in owner's `ask_first` flag and their pending, approved and ignored names. Each entry includes its decision ID, game server, character name, installation label and active state, first-seen time and decision state. The default is automatic admission.

`PUT /api/admissions` takes `{"ask_first":true}` or `{"ask_first":false}`. Choosing automatic admission lets waiting names join on their next valid report. Ignored names retain their decision. A character already on the owner's roster continues reporting under either policy.

`PUT /api/admissions/{id}` takes `action` (`approve`, `ignore` or `reconsider`) and `expected` (the state the owner saw). Both writes require an unlocked owner session and CSRF. A stale state returns 409. A missing or foreign decision ID returns 404. Approval covers the requesting installation and game account. A change of source under manual admission generates a new decision ID. Reconsidering an ignored name makes its next report follow the current policy.

A valid installation reporting an unapproved or ignored new character receives 403 on `POST /v1/report`. The receiver keeps the identity needed for the owner's decision and discards measurements. Auxiliary telemetry needs a matching admitted report. The first admitted report creates the roster entry and applies any existing account-wide grants. For a reviewed character, buffered events dated before this first admitted sample are discarded even if the publisher sends them later.

## Sharing

`POST /api/account/friend-code` takes `expected`, the current signed-in player's invitation code. An unlocked, CSRF-protected request replaces it and returns 204. Read the new value from `/api/session`. A stale code returns 409 so a retry cannot rotate a second time. The retired code no longer resolves a recipient on new grants. Existing grants identify the provisioned recipient independently.

`GET /api/grants/received` lists the signed-in recipient’s active grants. Each entry includes its ID, the sharer's display name, access level, scope, server, optional expiry and currently covered characters (`id` and `name`). A whole-account grant includes later characters and can have an empty character list. An `all_accounts` grant has a null top-level server and returns each covered character’s server. Overlapping grants appear separately at their respective access levels. Expired and revoked grants disappear. Owners manage outgoing grants through `/api/grants`.

| Method | Route | Contract |
| --- | --- | --- |
| GET | `/api/grants` | Lists the owner’s possible character/account targets and existing grants. Account targets include current character names. All-accounts grants have `target: null`. Grants include nullable Unix `expires_at` and the server-evaluated `expired` flag. |
| POST | `/api/grants/recipient` | Send a provisioned friend’s `friend_code` with an unlocked session and CSRF. Returns `recipient` for the confirmation screen. |
| POST | `/api/grants` | Send the `friend_code`, `scope` and `access` (`read` or `play`). For `character` or `account`, send numeric target IDs in `targets`. For `all_accounts`, send `targets: []` and `confirm_all_accounts: true`. An optional `duration_seconds` between 1 and 2,592,000 sets a lifetime measured from the server clock. Explicit null removes the expiry. Omitting the field preserves an existing expiry and creates a permanent grant for new targets. The server validates and updates all targets atomically. Returns 204. |
| POST | `/api/grants/{id}/revoke` | Owner only. The next HTTP read and open roster socket recheck access. |
| GET | `/api/characters/{id}/links` | Owner only. Lists links and available sections. Previously issued tokens are never returned. |
| POST | `/api/characters/{id}/links` | Send a `label` and optional `sections` array. Returns 201 with ID and the one-time share URL. |
| POST | `/api/links/{id}/revoke` | Owner only. Revocation invalidates the next anonymous read. |
| PUT | `/api/links/{id}/sections/{section}` | The owner of an active link sends `{"included":true}` or `{"included":false}` with CSRF. Returns 204. Each update affects one of equipment, location, inventory or activity. The same URL reflects the change at its next read. Concurrent edits to different sections are retained. A revoked link returns 404. |
| GET | `/api/public/profile` | Anonymous request with the share fragment as a bearer token. Returns a basic `character` and only the issued `sections`. Equipment, location, inventory and activity are independent choices. Invalid and revoked links return 404. |

The server binds an all-accounts grant to the signed-in owner. It covers characters attached to their owned Silkroad accounts, including accounts enrolled later. A character without a linked game account remains eligible for a direct character grant. Gameplay access authorizes supported commands and settings within the grant. Sharing and installation controls remain owner-only.

An expiring grant stops authorizing reads and commands at the exact second shown. Overlapping grants continue at their own access levels. Each private roster member includes effective `access` (`owner`, `play` or `read`), allowing a live connection to report a downgrade even when the character remains visible. The socket rechecks at least every five seconds. Dispatch, scheduled gameplay, reminders and shared alerts check active grants at execution or delivery.

## Gameplay commands

An owner or full-gameplay grantee posts `{"action":"start_bot","request_id":"<UUID>"}` to `/api/characters/{id}/commands`. Start and stop take no parameters. The typed `set_training_radius` action takes a positive native float `parameters.radius` and a `parameters.expected` object containing the last observed `profile` (the empty string denotes the default phBot profile), `camp` (nullable), `camp_region`, `camp_x`, `camp_y` and `radius`. Read these from the private character response. The installation must also advertise `radius_controls: true`. A stale camp, offline character or missing opt-in returns 409. Queued changes recheck the camp at claim and again on phBot's event thread. Receipts include the requested parameters. A queued operation returns 202 with its ID. Retry with the same request ID to get the same operation. A read-only viewer can GET that route for the latest 20 results. Offline targets reject new commands.

The parameterless actions `return_to_town` and `disconnect` require the installation to advertise `return_controls` and `disconnect_controls` respectively, in addition to `bot_controls`. Existing plugins omit these capabilities. A matching `command_characters` entry can explicitly list either action under `actions`. A return receipt reports whether phBot accepted using one scroll. Disconnect reaches done only after the native disconnect callback matches the polled character, game session, installation credential and command deadline. Without confirmation it expires as unconfirmed. Native relog settings continue to control reconnection. [phBot inventory](https://plugins.phbot.org/phbot-api/inventory) · [phBot disconnect](https://plugins.phbot.org/phbot-api/misc) · [phBot events](https://plugins.phbot.org/phbot-api/events)

The single-character action `sort_inventory` accepts an empty parameters object. It requires `bot_controls` and `sort_controls` on the latest report and an explicit `actions` opt-in for that character in the plugin. An owner or gameplay grantee can submit it with an unlocked session. The publisher calls the native sort on the same game login that claimed the command. A `done` receipt means phBot accepted the request. Subsequent private inventory reports show the actual slots and quantities. The operation only applies to the carried bag. [phBot inventory API](https://plugins.phbot.org/phbot-api/inventory#sort_inventory)

`set_profile` takes `{expected_profile,profile}` in `parameters`. The empty string denotes phBot’s default profile. The selected profile must differ from the expected profile and appear in the character’s private `available_profiles` list. The list requires the publisher’s profile opt-in. The receiver rechecks the observed profile at claim. The publisher checks the same game login, active profile and current file names at dispatch. Read the next character report for confirmation of the new active profile. [phBot profile API](https://plugins.phbot.org/phbot-api/misc#set_profile)

`set_training_area` takes `{expected_profile,expected_camp,revision,area}`. Use `profile`, `camp` (null if no active camp), `training_area_revision` and a distinct name from `training_area_options` in the private character response. The optional fields require the publisher’s per-character `training_area` opt-in. Receivers compare the profile, camp, revision and advertised name before queueing and at claim. On the event thread, the publisher rechecks the same game login and recomputes the revision from the live area and saved area definitions. The discovery step exposes names and the opaque revision. A done receipt records native acceptance. Read the next character report for the actual area and its separate training and pickup radii. [phBot training-area API](https://plugins.phbot.org/phbot-api/training-area#set_training_area)

`start_trace` takes `{player}`. The exact case-sensitive name must appear in the private character’s current `trace_targets` list. `trace_targets_source` is `nearby` when the native reader supplies eligible names and `party` when the publisher can only list spawned party members in range. The publisher rechecks the game login, alive state and target visibility immediately before the native call. `stop_trace` takes an empty object and requires `stop_trace_controls: true`. Both commands require their own per-character opt-in under `actions`. The optional `tracing` boolean comes from native character data when available. Command receipts record acceptance separately. [phBot trace API](https://plugins.phbot.org/phbot-api/botting) · [phBot nearby players](https://plugins.phbot.org/phbot-api/players)

For an exact server/name pair listed in the installation’s `command_characters` setting, the plugin posts its server and character name to `/v1/commands/next`. The server rechecks the actor’s current grant and installation before releasing one matching command. The plugin checks the live character, configuration, expiry and action before dispatching on the game thread. It posts the target and boolean `success` to `/v1/commands/{id}/ack`. Commands expire after 60 seconds. A dispatched command with a missing acknowledgement is shown as unconfirmed and does not execute a second time.

### Selected-character commands

`POST /api/commands/batch` requires an unlocked session and CSRF. Submit `{"action":"start_bot","targets":[{"character":1,"request_id":"<UUID>"},{"character":2,"request_id":"<another UUID>"}]}`. The supported actions are `start_bot`, `stop_bot`, `return_to_town` and `disconnect`. Include 1–100 distinct characters and distinct per-character request IDs. The server checks current gameplay access, publisher state, report freshness and control availability under the same write transaction as single-character commands. A failed check rolls back every newly queued command. The 202 response lists each `character` and its command `id` in request order. Retrying the same per-character request IDs returns the existing receipts. Each publisher claims and acknowledges its own commands independently.

The batch endpoint also accepts `set_profile`, `set_training_area`, `start_trace` and `stop_trace`. Include the appropriate `parameters` object on each target using its own observed profile, camp, revision or visible player where applicable. Each publisher rechecks its target independently before calling phBot. For profile and camp switching, the roster submits only members whose current selection differs from the requested choice.

`GET /api/commands/receipts?ids=<UUID>,<UUID>` accepts up to 100 command IDs. The authenticated response lists visible `id`, `character`, `action` and effective `status` under `commands`. Unknown and inaccessible receipts are omitted. A grantee needs current read access and a matching captured game account. The owner can inspect older receipts. The roster polls while a receipt is queued or dispatched and clears scoped data when access changes.

## Private inventory containers

Carried inventory and the six private container frames accept an optional `model` on each item. It is phBot’s nonzero unsigned 32-bit item model ID. Older reports retain an unknown model. Private item search and per-character reads return it when present. The item card displays the attributes its source supplied. Existing public inventory links keep their field allowlist. [Native inventory fields](https://plugins.phbot.org/phbot-api/inventory)

`GET /api/characters/{id}/cards/{source}/{item}` returns a current source-backed `item`, the character display name, an owner-only `can_share` flag and an opaque `fingerprint`. Use a native slot for carried inventory, a private container or an open stall. For `drop`, use the history event ID. A current read grant permits picture downloads. Drop history and container access use their original account and installation constraints. Fields absent from a source are null.

`GET /api/characters/{id}/cards/{source}/{item}/picture?theme=dark&show_name=false&expected=…` downloads a 720-pixel-wide PNG with the selected theme (`dark` or `light`) and optional character name. Pass the fingerprint from the card read. A changed item returns 409, a missing or inaccessible item returns 404. The browser offers a preview, PNG download and image clipboard copy. The Rust renderer embeds the licensed Roboto face and uses system fonts for fallback glyphs. [Bundled font license](../backend/assets/fonts/Roboto-LICENSE.txt)

`POST /api/characters/{id}/cards/{source}/{item}/links` freezes the owned item or drop for seven days. Send the current `expected` fingerprint, a new UUID `request_id`, `theme` and explicit `show_name`. The owner's unlocked session and CSRF are required. The service returns 201 with the link ID, revision, Unix expiry and one-time PNG URL. A duplicate request ID returns 409 and the owner can find the original entry under Shared item pictures. Each player can have up to 100 active pictures. Changes to ordinary inventory slots leave issued pictures intact.

`GET /api/characters/{id}/picture-links` lists active entries for the owner, including item name, theme, name visibility, expiry and revision. `PUT /api/picture-links/{id}` sends `{revision,theme,show_name}` to redraw the frozen item at the existing address and expiry. A stale revision returns 409. `DELETE /api/picture-links/{id}` withdraws the image. Friends with gameplay access can download their private preview, and the character owner controls publication.

`GET /api/public/item-pictures/{token}.png` serves the approved image with `Cache-Control: no-store`. The token is a public-image capability in the URL path so image viewers can fetch it. Only its digest is stored. Expired and revoked requests return 404. The origin checks expiry on each request and prunes expired records every five minutes. Reassigning the character's owner, installation or account withdraws its pictures. Restoring a backup removes these links. Redact this path from gateway request logs at cutover.

A publisher sends `POST /v1/containers` after an accepted character report with the same `server`, `name` and `at`. It uses the installation bearer credential. The `containers` object can contain `equipment`, `job_pouch`, `pickup_pet`, `transport`, `storage` and `guild`. Each entry is either null (currently unavailable) or an object with `size` and `items`. Items carry their native zero-based slot, name and optional quantity, enhancement and durability. An available empty container has an empty items array. Changing or replaying a snapshot with the same timestamp cannot replace an accepted container. A mismatched character report returns 409.

The plugin sends changed containers and refreshes the full snapshot every five minutes. The in-app Refresh control reads this endpoint again for the selected container. The carried bag reads the private character endpoint, and guild storage also reads the scoped guild observation. Refresh preserves the selection and displays the publisher’s observation time. `GET /api/characters/{id}/containers` returns `{"containers":{"storage":{"at":<Unix seconds>,"changed_at":<Unix seconds>,"contents":<container or null>}}}` to the owner and current grantees. Each kind carries its own latest report time in `at`. The `changed_at` field records when the same reporter first supplied the current contents or availability. Identical periodic snapshots and reordered input slots keep that value. Account and installation changes start a new observation. For rows created before tracking began, the last stored report supplies the earliest known baseline. Older publishers can omit all containers. Extra bags and guild contents are excluded from anonymous profiles and live roster broadcasts. [Native inventory API](https://plugins.phbot.org/phbot-api/inventory) · [Native pet API](https://plugins.phbot.org/phbot-api/pets)

## Search across characters

`GET /api/items` searches the current user's owned and shared character inventories. Optional parameters are `q` (case-insensitive words, each of which must occur in the item name), `source` (`all`, `carried` for the bag, `on_character` for the bag, equipment, pouch and pets/transport, `stall`, or a private container kind) and `offset` (starting at zero). Each result identifies the character, game server, container, slot, item and source report timestamp. Pages contain up to 50 results with a nullable `next_offset`. Each request rechecks current grants. Private stall stock is searchable regardless of public market consent. Search excludes unavailable containers and preserves the reporting character for guild observations. The result also includes the full number of matching slots in `places`, the sum of reported quantities as a decimal string in `quantity_total`, and the number of slots with an unknown quantity in `unknown_quantity_places`. These totals cover all pages. A missing quantity stays unknown.

## Personal notes

Personal notes belong to the signed-in player. Linking a character adds context to that player’s note. Friends cannot read another player’s notes. A character that is no longer visible to the author disappears from the note’s linked characters and character filter results.

| Method | Route | Contract |
| --- | --- | --- |
| GET | `/api/notes` | Optional `q` searches title, body and task text. Optional `done`, `character` and `offset` filter results. Returns up to 50 notes, newest change first, with `next_offset`. |
| GET | `/api/notes/characters` | Lists currently accessible character IDs, names and servers, including characters whose last report is older than 24 hours. Use this list for note links and character filters. |
| GET | `/api/notes/{uuid}` | Read the author's note including revision, title, body, done, tasks and currently visible character links. |
| PUT | `/api/notes/{uuid}` | Send `revision`, `title`, `body`, `done`, `todos` (UUID, text and done) and `characters` (character IDs). Revision 0 creates the client-generated UUID. Each successful edit increments the revision. An obsolete revision returns 409. An inaccessible character rejects the whole edit. |
| DELETE | `/api/notes/{uuid}?revision=N` | Author and CSRF required. Deletes the matching revision and character links. |

### Note reminders and notifications

A note can include up to 50 `reminders`. Each has a UUID `id`, a `kind`, nullable numeric `character` and nullable numeric `threshold`. Omit the reminders field when editing to preserve existing definitions. Supplying the array replaces the definitions. Removing a linked character removes its reminders. The response includes a Unix `fired` timestamp once the reminder has delivered.

| Kind | Condition |
| --- | --- |
| `time` | UTC Unix timestamp reached. A character link is optional. |
| `level` | The next accepted report from the linked character has level greater than or equal to the threshold. |
| `gold` | The next accepted report from the linked character has carried gold strictly greater than the threshold. |
| `death` | The linked character transitions from reported alive to reported dead. |
| `offline` | A character seen online since arming exceeds 90 seconds since its last accepted report. |
| `bot_stop` | The target acknowledges a Sroster stop command or reports a running-to-stopped transition. |

The server checks time and offline conditions every five seconds, including after restart. Delivery and notification reads recheck access to the linked character. An unchanged reminder fires once. Editing unrelated note text preserves its delivery and read state. The active plugin confirms Sroster-issued stops. Native stops from other controls need independent telemetry verification.

`GET /api/notifications` returns the unread count and the latest 100 visible reminders. An entry contains the note ID and title, reminder ID and kind, threshold, character and server (when linked), firing time and read flag. `POST /api/notifications/read` takes the note and reminder UUIDs in `{"note":"…","id":"…"}`. Marking a visible entry read more than once is idempotent.

## Character history

`GET /api/history` returns up to 50 private character events sorted by event time and ID, newest first. Supply `range` (`24h`, `7d`, `30d`, `all`), an optional numeric `character`, and optional case-insensitive `q` for character, kind or label. `kind` may be `all`, `drops`, `connection` or a specific event kind. Pass the returned `next` value as `before` to read the next page. Every request rechecks current grants. For a friend, a historical event must belong to the character’s current account as well. Owners retain their own character history when installations change.

The API derives first reports, reconnects after a gap, level increases and carried-gold changes from accepted reports. A successful Start or Stop acknowledgement produces one command event. Gold rows record both the new balance and the preceding observed balance when known.

The plugin posts up to 128 game events to `/v1/events` with its installation bearer. The envelope contains the matching report’s `server`, `name` and `at`. Each event has a UUID `id`, Unix `at`, typed `kind`, optional `label` and optional numeric `amount`. The API accepts `death`, `transport_death`, `attack`, `gm`, `unique`, `drop`, `rare_drop`, `alchemy`, `hunter`, `thief`, `game_disconnect` and `back_in_game`. Drop amounts are item model IDs. Hunter sightings include traders. Pending events use a bounded in-memory queue and keep their IDs across retries. Restarting phBot clears that queue. [phBot event callbacks](https://plugins.phbot.org/phbot-api/events)

A native disconnect uses the last observed character. Repeated native callbacks yield one event per disconnect. A disconnect-only batch may reference the exact latest report up to 24 hours later, allowing delivery while the game is offline. It leaves the roster’s receipt time untouched. A successful character selection followed by a matching server, character, account, endpoint and installation produces `back_in_game`. A game connection event contains only its ID, time and kind. The `connection` history filter includes these events, publisher offline and reconnect transitions, and bot starts and stops.

### Personal history marks

An unlocked player can save a private time boundary for currently accessible characters. `POST /api/history/marks` takes a client-generated UUID in `id`, a name of 1–80 characters and 1–100 character IDs in `characters`. The transaction binds every target to its current game account. Creation returns 201 with `id`, `name` and the server time `at`. Repeating the same request returns 200 with the original timestamp. Reusing the ID for different settings returns 409. Browsing or marking another player's shared character requires current read access. A personal mark makes no change to the character or its reports.

`GET /api/history/marks` returns the caller's marks with their currently accessible member IDs, servers and names. A mark with no remaining visible members is omitted. `GET /api/history?mark=<uuid>` uses the mark's time in place of the ordinary range and restricts results to its accessible members and captured accounts. Search, event kind (including `drops`), character and pagination filters still apply. The API excludes events that were already present when marked, including future-dated native events, and late arrivals dated before the boundary. Newly received events in the marker's second qualify. Private or unavailable marks return 404. `DELETE /api/history/marks/{id}` requires the author's session and CSRF and preserves all character history.

### Character statistics history

`GET /api/characters/{id}/statistics?range=24h` uses the current session and character read grant. Supported ranges are `6h`, `24h`, `7d` and `30d`, with 5-minute, 15-minute, two-hour and six-hour buckets respectively. A `mark` UUID overrides the period. The mark must belong to the caller and include the currently accessible character and game account. Since-mark buckets are at least one minute wide and cover the entire marked period in at most 120 points.

Each response has inclusive `start` and `end` timestamps, `bucket_seconds` and an array of `buckets`. Each bucket includes its start `at`, the number of progress `samples`, the latest observed `level`, `xp_percent_per_hour`, `sp_per_hour`, the latest retained carried `gold` sample, observed `kills` and recorded `drops`, `rare_drops` and `deaths`. Rare drops form a subset of drops. Rates use complete observed intervals beginning within the requested period and ending in that bucket. Each rate needs at least 60 seconds of its own measured duration. EXP measures fractional levels gained per hour, expressed as a percentage. A reporting gap supplies no gain interval. Event counts can be zero in a sampled bucket. An empty bucket has null measurements and zero reports. A marked chart excludes reports already present when the mark was made. Older marks use their stored timestamp when a last-report boundary is unavailable. Client-side charts leave gaps for missing measurements and include a table of values.

## Private 2D map

The roster, individual character response and roster WebSocket carry the character's game coordinates `x`, `y`, and optional numeric `region`. When the native training area is known, the report includes `camp_x`, `camp_y`, `camp_region` and `radius` in game units. The independent optional `pick_radius` reports the active pickup radius. Region IDs use unsigned 16-bit values. The map groups by server and region. Older publishers can omit the new fields. [Native training area](https://plugins.phbot.org/phbot-api/training-area)

`POST /v1/map` uses the same authenticated `server`, `name` and `at` as an accepted report. The `layers` object contains `monsters`, `npcs` and `drops`. Each value is null when unavailable or an array of up to 128 markers with `name`, `region`, `x` and `y`. An empty array means the native reader saw no markers. Drops reflect the bot's pick filter. The publisher keeps the closest observations when a layer exceeds the limit. The server replaces the last observation and ignores a duplicate of the same report. [Monsters](https://plugins.phbot.org/phbot-api/monsters) · [NPCs](https://plugins.phbot.org/phbot-api/npc) · [Drops](https://plugins.phbot.org/phbot-api/drops)

`GET /api/characters/{id}/nearby` returns `at` and `layers` to an owner or current friend grantee. Both are null when no frame matches the character’s latest report. These sightings are excluded from anonymous profiles and the fleet WebSocket.

`POST /api/characters/{id}/routes/preview` takes `{"script":"walk,0,0,0\nwait,5000\nwalk,30,40,0"}` with session and CSRF. Owners and current read or play grantees can preview, including on a locked dashboard. The server parses the submitted text in memory. It returns ordered `legs` of `{line,x,y,z}` waypoints, planar `distance`, `wait_ms`, `teleports`, `estimated_seconds` and one-based `skipped_lines`. A teleport starts a new leg. The estimate uses five units per second, the supplied wait milliseconds, and fifteen seconds per teleport. The example covers 50 units in an estimated 15 seconds. Copy and download use the exact text submitted.

Walk lines accept world `x,y,z` or section `rx,ry,local_x,local_y,z`. Section bytes and local tenths map into world coordinates with 192-unit sections and origin (135,92). Unknown directives are identified by line number. Malformed walk, wait or teleport lines, scripts with no waypoint, and inputs exceeding 64 KiB or 1,024 lines return 400. The map displays the supplied steps and breaks the path at each teleport. Preview leaves character position, settings, command queues and native phBot files untouched.

`GET /api/characters/{id}/routes` returns `server` and the signed-in player’s `scripts` for that server. Each entry contains `id`, `name` and Unix `created_at`. Characters on the same server open the same personal library. Everyone with read access to the selected character can maintain their own library. The server derives the server name from that character and rechecks the viewer’s grant on each request.

`POST /api/characters/{id}/routes` takes `{name,script}`. It validates the preview, saves the exact submitted text and returns the entry. Retrying the same case-sensitive name and text returns the original entry. A different script under that name returns 409. Each library holds up to 100 scripts with names of up to 80 characters. `GET /api/characters/{id}/routes/{script_id}` returns `{entry,script}`. `DELETE` on that path removes that entry and returns 204. All writes require an unlocked session and CSRF. Deleting and saving the same name again creates a fresh ID. Saved script text is private to its author.

`GET /api/map/preferences` returns the current player's supported `layers` and their `hidden` subset. All layers initially show. Use `PUT /api/map/preferences/{layer}` with CSRF and `{"visible":false}` or `{"visible":true}` to change one layer. The response gives the updated preferences. Independent layer edits can run concurrently and duplicate requests are idempotent. Layer IDs are `characters`, `names`, `training_radius`, `monsters`, `npcs` and `drops`. The world map, character map and embedded live panel share these presentation settings. Server-side character access still determines which sightings can be read.

### Calculate a route from the live position

`POST /api/characters/{id}/routes/calculate` accepts `{request_id,mode,destination:{region,x,y,z}}` with a browser session and CSRF. The owner or a friend with current read or gameplay access may queue a preview. Reusing the same UUID and input returns the original receipt. An opted-in, fresh reporter advertises `route_walk` and `route_teleports` independently. Mode `walking` uses the current region and sets the selected script height on each XY waypoint. Mode `allow_teleports` uses phBot's script generator with the requested region and height. Each reporter handles one pending calculation and gives native pathfinding at least five seconds between calls.

`GET /api/characters/{id}/routes/calculations/{uuid}` returns `{status,script,preview}` to the requesting player with current access and the original publisher and account scope. Outcomes include `queued`, `running`, `ready`, `no_path`, `unavailable`, `cancelled` and `expired`. The request expires after 45 seconds. A ready result remains available for 15 minutes after the request expires. Its script supports the same preview, copy, download, and private library as a pasted route.

An opted-in publisher authenticates to `POST /v1/routes/next` with `{server,name}`, receives `{route: null}` or the request, and returns `{server,name,status,script}` to `POST /v1/routes/{uuid}/result`. The publisher rechecks the exact character, credential and game login on phBot's event thread. The server checks the actor's access again at claim and completion. The result accepts only valid walk, wait, and allowed teleport lines. [phBot Paths API](https://plugins.phbot.org/phbot-api/paths)


## Recurring gameplay schedules

Each occurrence checks current gameplay access, report freshness and the capability for its exact action. An all-owned schedule skips individually ineligible reporters. The schedule’s last count records how many commands it queued.

`GET /api/schedules` lists the signed-in player's schedules and the individual characters they can control. Each entry has an ID, revision, target, action, local time, selected days, IANA timezone, enabled state, next occurrence and the last occurrence’s queued target count. A revoked character is marked unavailable and its name and ID are withheld.

`GET /api/schedules/{uuid}/receipts` returns the schedule author's most recent occurrence as `at` (Unix seconds, null until its first run) and a `commands` array. Each result identifies the command, character, server, action, current delivery status and optional completion time. A queue entry can expire before claim; a dispatched command without a timely acknowledgement is shown as unconfirmed. Only commands for which the author still has gameplay access to the same character and game account appear. An occurrence that skipped every reporter returns an empty array. Other players' schedules return 404.

`PUT /api/schedules/{uuid}` takes `revision` (0 for a new UUID), `scope` (`character` or `all_owned`), `character` (ID or null, respectively), `action` (`start_bot`, `stop_bot`, `return_to_town` or `disconnect`), `time` (24-hour HH:MM), `days` (unique integers from Monday 1 to Sunday 7), `timezone` and `enabled`. Updates require the current revision. `DELETE /api/schedules/{uuid}?revision=N` removes the creator’s schedule. Both operations require CSRF. Editing, pausing or deleting cancels its still-queued commands.

Each occurrence targets online characters with enabled plugin controls. A single character needs a current gameplay grant or ownership. The all-owned scope includes future owned characters and excludes friends' characters. The scheduler rechecks grants and installation state when queuing. The regular command claim verifies scope again before execution. A missed minute does not replay after downtime. A skipped local time during a forward clock change waits until the next selected day. A repeated local time runs on its first occurrence. Restoring a database snapshot pauses enabled schedules for operator review.

## Stream overlays

`GET /api/overlay` returns the signed-in owner’s selectable characters, settings, revision, session start and link status. `PUT /api/overlay` saves a revision and a `settings` object with ordered owned character IDs in `characters`, `corner` (top_left, top_right, bottom_left or bottom_right) and boolean flags `hide_names`, `panels`, `level_xp`, `hp_mp`, `job`, `session_totals`, `drops` and `split`. Set `theme` to `dark` or `light` and `scale` to 75, 100, 125 or 150 percent. Set `keep_drops` to retain the latest eight drops in the current session, or set `drop_seconds` to 5, 8, 12, 15 or 20 for timed cards. New configurations start at eight seconds. Older configurations retain their previous 15-second window. Revision 0 creates the configuration. The initial selection is empty. Friends cannot publish characters shared with them.

`POST /api/overlay/links` takes the current revision and issues one-time source URLs, rotating any previously issued ones. In split mode the panel and drop-card sources have independent bearer credentials. Changing split mode or clearing the character selection invalidates existing addresses. `POST /api/overlay/revoke` revokes both. `POST /api/overlay/session` resets counters and clears older drop cards, including events recorded earlier in the same second. All writes require CSRF and return 409 on a revision conflict.

The public `GET /api/public/stream` uses the source URL fragment as a bearer credential. It returns the corner, theme, size, projected character panels and up to eight cards in the selected drop window. Timed sources return the next Unix `drop_expires_at` so an open view can refresh at expiry. Names can be replaced with per-source ordinals. Panels can include selected level/EXP or HP/MP fields and observed session deaths, gear drops and carried-gold changes. Funds transferred to storage can affect carried gold. A split drop source exposes no panel fields. The authenticated `GET /api/overlay/preview` combines the owner's saved selections for preview, including before issuing public links. Its most recent matching drop stays visible until a newer drop or session reset.

The owner can post `{"kind":"characters"}`, `{"kind":"rare_drop"}` or `{"kind":"blue_drop"}` to `/api/overlay/preview/samples` using CSRF. The reply supplies the Unix `expires_at`. Each kind appears for 20 seconds, and repeating it restarts its timer. The preview marks synthetic panels and cards with `sample: true`, includes example blue attributes on the blue card, and reports the earliest `sample_expires_at`. These examples are private to the signed-in owner. Public OBS responses, character history and session totals use live data only.

### Rotate a plugin installation credential

An authenticated owner posts to `/api/installations/{id}/rotation` to generate a one-time replacement credential valid for activation for 15 minutes. Install it in the PC’s private credential file. The old credential continues to work until the receiver accepts a new, correctly ordered report with the replacement. That report atomically promotes the new credential and invalidates the old one while preserving the installation ID, character associations and command targets. Duplicate or rejected reports do not activate a pending credential. The pending credential cannot claim commands before activation.

The installation list includes nullable Unix timestamps `rotation_expires` and `rotated_at`. A second pending rotation returns 409. An owner can cancel an unused replacement with `DELETE /api/installations/{id}/rotation`. All changes require CSRF. Expiration and cancellation leave the current credential active. Revoking the installation blocks both credentials. Other installations are independent.

### Character and job progress

Private reports can include the numeric fields `job_level`, `job_xp`, `job_max_xp`, `kill_count`, and the native job type and nickname in `job_type` and `job_name`. A missing job level is unknown. History accepts `kind=levels` for character and job increases together and `level_up` or `job_level_up` for each separately. Level losses and job resets have distinct event kinds. A level event’s nullable `elapsed_seconds` measures the time between consecutive observed entries into adjacent levels in the same progression. A reporting gap, level loss, missing baseline or changed job breaks the measurement. The event reader never substitutes the original enrollment time for an unknown level start.

In stream overlay settings, the optional `job` flag defaults to false, including for existing overlays. When enabled it includes available job level and EXP measurements. The job nickname is supplied only when the owner also allows character names. [Native character data](https://plugins.phbot.org/phbot-api/character)

### Daily summary

`GET /api/history/summary?date=YYYY-MM-DD&timezone=Europe%2FIstanbul` returns the local day's UTC start and exclusive end, visible per-character rows and fleet totals. Future dates and unknown zones are rejected. Actual local midnights determine the range, including 23-hour and 25-hour days. The owner sees their characters. A grantee sees only records for a currently permitted character and account.

Rows include the first and last sampled levels, native EXP and SP changes, fractional levels gained, observed kills, deaths, rare equipment drops, carried-gold change and seconds botting. Counts derived from native cumulative counters skip a reset. EXP handles a single level rollover using the prior level maximum. A gap over 90 seconds starts a new baseline. The report timestamp places discrete changes within a day. Botting time uses the previous report's running state and clips an interval crossing midnight. Each row includes its progress sample count and time coverage. Older event-only days can supply deaths, drops or gold while unsampled measures remain null. Fleet totals are null when a contributing character has no known value for that measure. Storage-transfer corrections are still pending for gold.

The OBS session projection also returns `xp_change` and `kills` from observed intervals beginning at or after the most recent session reset.

## Personal roster organization

`GET /api/roster/organization` returns the signed-in player’s `revision`, ordered character IDs in `order`, and an ordered array of `groups`. Each group has a UUID `id`, `name`, `members` (character IDs) and `collapsed`. A new user starts at revision 0 with empty arrays. Characters outside the saved order follow the roster's normal sort. A character may belong to one group. Empty groups are valid.

`PUT /api/roster/organization` takes the same document and requires CSRF. The response contains the next revision. Move a character by removing its old membership and adding its new membership in the same request. Removing a group preserves all characters. Concurrent edits return 409. The API checks all referenced character IDs against the current grants and removes revoked IDs from reads. A read-only friend may organize their own roster.

### Roster columns and progress estimates

`GET /api/roster/columns` returns the player’s ordered `visible` columns, a `revision`, the `available` catalog, `required` identifiers and `defaults`. `PUT /api/roster/columns` accepts `revision` and `visible` with CSRF. Keep `character` and `status`. Unknowns and duplicates return 400, and a stale revision returns 409. All groups use these preferences. Sending the default array restores the original table.

The private roster, character detail and WebSocket include `xp_percent`, `xp_per_hour` and an online `level_eta_seconds` when the underlying EXP and positive rate support them. `gold_per_hour`, `sp_per_hour` and `kills_per_hour` project observed deltas over the most recent 330 seconds. Each rate needs at least 60 measured seconds in the current continuous reporting run. Gold measures carried balance, SP measures net skill points, and a kill-counter reset contributes no kills. `botting_seconds` is the observed uninterrupted duration as of the current report. A stop, account change or reporting gap starts a new baseline.

Roster selections are local to the open view. Use visible character IDs from `GET /api/party`. To create a group from a selection, pass those IDs in the group's `members`. To share selected characters with a provisioned friend, send their IDs as `targets` with `scope: "character"` to `POST /api/grants`. The server checks ownership of every target in the transaction. An unavailable or foreign target returns 404 and rolls back the whole selection. Each successfully created grant remains individually revocable.

### Dashboard layouts

`GET /api/roster/layouts` returns the signed-in player's `settings` and the built-in `preset`. Initial settings are `{"revision":0,"selected":null,"layouts":[]}`. A null selection displays **As it comes**. Each named layout has a UUID `id`, a trimmed `name` (1–80 characters), and `devices.computer` and `devices.phone`. Each device lists `today`, `characters`, `live` and `console` exactly once in display order. Each block has a `kind`, a `width` of one or two columns, and a Boolean `visible`.

`PUT /api/roster/layouts` requires the player's session and CSRF token. Submit the complete settings document at its current revision. The response includes the canonical preset and updated settings with the next revision. To duplicate, assign a fresh UUID and copy the source device settings. To delete the selected layout, also select another valid ID or null. Invalid widths, duplicate IDs or blocks, missing blocks and dangling selections return 400. Concurrent writes with an old revision return 409. The player's layouts remain private to that player.

Each preset and named layout also returns `grid.computer` and `grid.phone`. Each board has a `mode` (`simple` or `advanced`) and four `blocks`. Grid blocks use zero-based `x` and `y`, positive `width` and `height`, `kind` and `visible`. Rectangles must fit inside 12 columns and 512 rows. A hidden block keeps its rectangle. Omitting `grid` on a write preserves an existing layout's geometry, including when an older client renames it. New layouts use the preset geometry. Copy both device boards when duplicating a layout.

To move, resize or show an advanced block, submit its new rectangle or visibility with a top-level `placement` object containing the layout UUID in `layout`, the `device`, and the block `kind`. Axum holds that visible block in place and moves intersecting blocks down in their previous row and column order. The response contains their final positions. Without a placement, the submitted visible rectangles must already be disjoint. Invalid geometry or a collision that would exceed the board returns 400 and preserves the prior revision. Clearing a board sets all four visibility flags to false. Restoring copies that device's preset geometry. The placement instruction applies to the current write only.

## In-app gameplay alerts

`GET /api/alerts/settings` returns the account’s `settings` and supported event codes in `available`. `PUT /api/alerts/settings` requires CSRF and the current `revision`. Submit `in_app`, `shared` and the complete set of enabled `kinds`. Settings apply to future events. New users also have `offline`, `game_disconnect` and `observed_bot_stop` enabled. Back-in-game, hunter and thief alerts are opt-in. Saved selections stay under the player's control when new rule types arrive. By default an owner receives level-up, death, repeated death, transport death, attack, GM, unique and rare equipment drop alerts. Alchemy, ordinary equipment drops and alerts for shared characters start disabled.

`GET /api/alerts` returns the unread count and the latest 100 visible receipts. A source event can produce one receipt per recipient and rule. Three deaths within 30 minutes can add a repeated-death alert, at most once per character and recipient in that window. Retried publisher batches retain their original event IDs. A shared alert requires an opted-in recipient with a current grant, and previous alerts disappear from their list when the grant is revoked. `POST /api/alerts/{id}/read` marks one visible receipt read. `POST /api/alerts/test` delivers a test to the caller’s own enabled in-app inbox. Both require CSRF. Note reminders continue to use `/api/notifications`.

Enable `no_progress` in `kinds` to receive stuck alerts. Settings responses include `no_progress_options` with 10, 15, 20, 30 and 60 minutes. Set `no_progress_minutes` to one of these values. The default wait is 15 minutes and older writes that omit the field preserve the saved wait. Each opted-in player can receive one alert per continuous stall, including for a character shared with them when shared alerts are enabled. The receipt’s `amount` contains that player’s threshold. Delivery obeys the current rule, grant and quiet-hour checks. Recovery stops pending outbound delivery and preserves past inbox receipts.

The no-progress window requires consecutive fresh reports from the same account, installation and game session with `botting: true`, `tracing: false`, `dead: false` and all four counters. Increasing EXP, SP, carried gold or kills starts a new window. Level changes and counter resets also restart the observation. The publisher’s opaque `game_session` value stays server-internal. Missing evidence, a freshness gap of more than 90 seconds or a restored database clears the active window.

A fresh report arms one offline alert after more than 90 seconds without another accepted report. A subsequent report re-arms it. Revoked publishers do not generate overdue alerts, and restoring a database clears outstanding offline timers until reporting resumes. A continuously reporting, unchanged installation can produce an `observed_bot_stop` on a running-to-stopped transition. Successful or still-unconfirmed Sroster stop commands overlapping the observation window suppress that alert. Both kinds are available in private history filters. A bot-stop note reminder can also fire on the same transition.

## Saved protection settings

The plugin sends a separate `POST /v1/protection` for the report’s exact server, name and timestamp. The envelope adds the matching `profile` and `values`. Read the saved protection settings at `GET /api/characters/{id}/protection` with a session and current character access. The response includes the active profile, sample time, field catalog, and a map of observed values. A null map means the saved profile was unavailable. An absent key means that particular value was unavailable. Each field has a section, key, display label and unit. The 92 fields cover 32 potion, 13 socket-stone, 38 return-condition, six pet-return and three stat allocation controls. Potion and socket keys retain their original names. Return-condition and pet-return keys use the `return.` prefix, and stat allocation uses `stat.`. Older publishers omit the fields they do not collect.

The adapter reads only the active character/profile file in the phBot configuration directory. The adapter reads named fields from `AutoPotions`, `Town.Return` and `Stat Points`. The receiver validates each key’s type and range. Percentages use 0–100, integer delays use 0–600,000 ms, and count, minute and integer-percentage fields publish their inclusive upper bound as `max`. Clock strings and day masks are outside this catalog. Changes and unavailable snapshots are sent on the next report, with a full refresh on the first successful reporting cycle after five minutes. The API hides a snapshot when the active profile, account or installation no longer matches. These saved values can lag a change in phBot’s own window until it saves the file. The private endpoint is the only reader for the settings.

## Gold history

`GET /api/history/gold?timezone=Europe%2FIstanbul&days=30&start=00%3A00` returns one row per accessible character, daily fleet totals and a period summary. Supply an IANA time zone. The period accepts 7, 14 or 30 days (default 30). The optional day start is a local `HH:MM` (default midnight). An optional `group` UUID restricts results to the caller’s own roster group and current grants. Only samples for the character’s current game account contribute. Anonymous requests require sign-in.

The receiver takes the first accepted nonnegative carried balance in each five-minute UTC interval for each character and account. It retains these samples for 30 days. At upgrade it reconstructs earlier observations only where the existing measurements establish a balance. Daily totals use each day’s last observed balance less the previous day’s closing observation. When the preceding day has no observation, two samples inside the current day can establish a partial change. A missing change is `null`. A measured zero is `0`. Days follow local calendar boundaries, including clock changes.

Each character has an aligned `days` array with `samples`, `change` and `partial_baseline`. Fleet days report the number of contributing characters and partial baselines. Period totals sum measured days, and averages use measured completed days only. Today stays out of that average. This series measures carried gold, including movements into or out of personal or guild storage. Set `basis=adjusted` to add back confirmed personal-storage deposits between a measured opening and closing sample. The default `basis=carried` retains the wallet series. The response identifies its basis, and each character day gives the amount of `confirmed_deposits` in that interval. Withdrawals, guild transfers and unconfirmed deposits still affect both series.

The native adapter recognizes complete, newly appended phBot personal deposit lines for the active server and character. It starts at the end of the file after installation, reconnect, credential change, log replacement or a reporting gap. It sends a candidate `storage_deposit` containing only `from_at` and a positive amount in the authenticated report. Axum checks the preceding report belongs to the same character, account and installation, the personal bank increased by exactly that amount, and the carried balance fell. Each matching report creates one private `storage_deposit` history receipt, retrievable by event kind. A deposit at the closing sample is included. A later receipt affects the next measured interval. The public profile and publisher response omit the native log and candidate fields. [phBot log directory](https://plugins.phbot.org/phbot-api/config)

## Roster dashboard and console

Today uses `GET /api/history/summary` for the viewer’s local day. The embedded live panel uses the same private roster and per-character nearby endpoint as the full map. The Console reads `GET /api/console` with optional `source=all|events|commands`, `character` and an exclusive `after=timestamp.sequence` cursor. It returns up to 50 entries from the last 24 hours in descending timestamp and sequence order. Each entry has a unique numeric `id` for the cursor, a source, character, time and event kind or command action. Command entries include the current receipt status. Clearing the display passes the latest shown cursor to the next read. Removing the cursor shows earlier entries again.

New commands capture the game-account association at queue time. Friend reads of command receipts require current character access and a matching captured account. A receipt predating account capture remains available to the owner. Dispatch requires a matching captured account, including after an account reassignment. The console shows a command once across the combined event and receipt sources.

## Stalls and the public market

An installation sends `POST /v1/stall` after its accepted character report, using the same bearer credential, server, name and Unix-second timestamp. An open stall sends a complete stock snapshot. Closing it sends `"open": false` with an empty array. A retry at the same timestamp preserves the first accepted snapshot. A different installation, character or timestamp cannot replace it.

```json
{
  "server": "Example",
  "name": "Example seller",
  "at": 1800000000,
  "open": true,
  "items": [
    { "slot": 0, "name": "Oak Bow", "category": "weapons", "quantity": 1, "unit_gold": 120 }
  ]
}
```

Use up to 256 distinct unsigned 16-bit slot numbers, item names of 1–120 characters, positive quantities up to 4,294,967,295, and integer unit prices from zero through 9,007,199,254,740,991 gold. Categories are `weapons`, `armor`, `shields`, `accessories` and `other`. The installed phBot adapter still needs a verified native source for these frames.

`GET /api/characters/{id}/stall` requires current character access. The response contains `latest` (null or an object with `at`, `open` and `fresh`), the last reported `items` in slot order, and the owner's `publication` setting. A friend's `publication` is null. The owner can use `PUT` on the same endpoint with CSRF and `{"revision":0,"enabled":true}` to start publishing. A new character starts private at revision zero. A successful update returns 204 and advances the revision. A stale edit returns 409. Account, installation or owner reassignment clears the snapshot and disables publication. A database restore disables previously enabled stall publications.

`GET /api/public/market` works anonymously. Optional parameters are `server`, `q` (literal case-insensitive substring), `category` (defaults to `all`), `sort` (`cheapest`, `dearest`, or `name`), and `offset`. The response returns discoverable `servers`, the selected `server` (defaults to the first discoverable server), up to 50 `listings`, and a `next` offset or null. Each listing contains the seller's in-game name, item name, category, quantity and unit price. The market requires owner consent, an open stall, an active installation, and both a stall snapshot and a character report within 90 seconds. The browser polls every five seconds while the market is open.

## Equipment drop journal

Native phBot drop callbacks 5 and 6 can send `drop_item` alongside their existing `kind`, `label` and model ID in `amount` on `POST /v1/events`. The object has `source: "equipment"` and optional unsigned-byte `tid1` and `tid2` from the native item database. Metadata requires a drop or rare-drop event and a model ID between one and 4,294,967,295. The callback still records its model when the lookup fails. Historical events without metadata remain readable. [phBot events](https://plugins.phbot.org/phbot-api/events) · [phBot game data](https://plugins.phbot.org/phbot-api/game-data)

`GET /api/history?kind=drops` includes both standard and rare events. Use `rare_drop` for rare events, or `equipment_drops` for confirmed equipment callbacks. Each event includes a nullable `drop_item` with its source and nullable category. `item` searches the item label case-insensitively or matches an exact decimal model ID. `item_type` accepts `weapons`, `armor`, `shields`, `accessories`, and `other`. Both filters are available on drop queries. Unknown classifications stay in the unfiltered journal. Character, period, mark and pagination restrictions still apply. Equipment grouping uses the recorded phBot type IDs. [Classification in a phBot plugin](https://github.com/fascinate78/phbot-plugins/blob/main/plugins/FWheelManager/FWheelManager.py)

## Guild storage observations

`GET /api/history/guild-storage` returns guild storage snapshots from the current player's accessible characters. Supply `?character=<id>` to restrict the view to one reporter. Each guild includes `server`, `guild` and its `observers` in descending report time. Observations from separate owners remain separate even when their server and guild names coincide. Reads recheck current grants and current guild membership.

Each observer includes `character_id`, `character`, the last confirmed report time in `at`, the first observation of its current contents in `changed_at`, `available`, and `contents` with capacity, slot items and optional gold. A missing balance means unknown. A temporary loss of access to native storage retains the last confirmed stock for that reporter. Changing owner, game account, installation or guild clears that character's guild evidence.

The private character report may include the guild name from phBot. The guild container in `POST /v1/containers` may include integer `gold` from zero to 9,007,199,254,740,991 and `observed: true` for a confirmed observation. Nonempty stock or a positive balance also establishes a first observation. A sized set of empty slots before a first visit can look like an empty guild store. The adapter only confirms an empty read after seeing evidence for the same character, guild and game session. It omits a balance the runtime did not report. [phBot character API](https://plugins.phbot.org/phbot-api/character) · [phBot inventory API](https://plugins.phbot.org/phbot-api/inventory)
