# Sroster feature catalog

This catalog specifies Sroster’s target feature set and the checks that close each feature. It consolidates the signed-in SROverseer audit, the existing PartyStats contract, and the operator’s additions. Use it to implement and review changes. Use [PLAN.md](PLAN.md) for dated observations, release sequencing, and results, [AGENTS.md](AGENTS.md) for operating rules, and [the API contract](docs/api.md) for actual routes and payloads.

## How to use the catalog

- Start with the catalog ID and the nearest relevant written evidence. An entry names the reference surface or behavior, the expected workflow, an acceptance check, and Sroster’s development state. Treat a control name as evidence that the control exists. Validate unknown defaults, native mapping, and behavior in a fixture or one focused reference check when the answer changes implementation.
- **Verified** means that a prior Sroster revision exercised the stated behavior in the scope noted. Fixture, browser, live, and direct API evidence answer different questions. **Written** means source and acceptance work are present with execution deferred. **Partial** means an implemented path covers part of the requirement. **Open** means a required implementation or contract is still missing. **Blocked** names a missing prerequisite. **Excluded** marks commercial features and intentionally unsupported reference behavior. Reference-only observations remain identified as such.
- IDs are stable across edits. Add a new ID for a newly discovered behavior and link it to the observation. Check the code and documented API before altering an ID’s status. Add evidence with the test surface, role, target state and result. Preserve old findings in the plan when they describe an earlier revision.
- During the code-first pass, add direct API and regression tests with the feature. Defer running suites, builds, live rehearsals and deployment to the final verification pass. A feature with a previously verified slice may still need a final test against the current branch.
- The final 3D implementation follows verification of the rest of the application. The 3D catalog is available now for dependency planning.

## Contents

- [Product, architecture and authorization](#product-architecture-and-authorization)
- [Implementation dependencies and current gaps](#implementation-dependencies-and-current-gaps)
- [Installations and publisher lifecycle](#installations-and-publisher-lifecycle)
- [Identity, account and sharing](#identity-account-and-sharing)
- [Roster, layouts and preferences](#roster-layouts-and-preferences)
- [Commands and recurring schedules](#commands-and-recurring-schedules)
- [Legacy monitor and telemetry](#legacy-monitor-and-telemetry)
- [Inventory, item search and item cards](#inventory-item-search-and-item-cards)
- [Map and route planner](#map-and-route-planner)
- [History and statistics](#history-and-statistics)
- [Notes and notifications](#notes-and-notifications)
- [Alerts and chat](#alerts-and-chat)
- [Stalls, market, trade and overlays](#stalls-market-trade-and-overlays)
- [Character configuration and native settings](#character-configuration-and-native-settings)
  - [Editable settings contract](#editable-settings-contract)
  - [Native setting acceptance fixtures](#native-setting-acceptance-fixtures)
  - [Observed controls by phBot panel](#all-455-observed-native-controls)
    - [Protection](#protection-settings), [Attack](#attack-settings), [Town](#town-settings), [Bot](#bot-settings), [Pick filter](#pick-filter-settings), [Conditions](#conditions-settings)
    - [Quest](#quest-settings), [Pet](#pet-settings), [Trade](#trade-settings), [Alchemy](#alchemy-settings), [Social](#social-settings), [Academy](#academy-settings), [Economy](#economy-settings)
  - [Saved protection field read contract](#verified-saved-protection-read-catalog)
- [3D viewer](#3d-viewer)
- [Recovery, production acceptance and cutover](#recovery-production-acceptance-and-cutover)

## Product, architecture and authorization

| ID | Requirement | Acceptance |
| --- | --- | --- |
| PRODUCT-FREE | Expose every noncommercial gameplay feature to provisioned players subject to authorization, native capability and context. This includes item-picture sharing and native in-game Premium, VIP and consumable subscription-card information. | A new provisioned player can use all supported gameplay features with no commercial enrollment. In-game Premium and VIP fall under game telemetry and rules. |
| PRODUCT-EXCLUSIONS | Paid plans, subscription management, character quotas attached to payment, promo redemption, checkout, renewal and billing are excluded. | Navigation, API, preferences and recovery flows have no billing dependency. |
| ARCH-COMPONENTS | Independently build and run a Vite/React/TypeScript frontend, Rust/Axum backend and Python phBot adapter. Use TanStack Router and Query and shadcn/ui on Base UI. SQLite carries local receiver state. | Start frontend and backend independently. The frontend handles rendering and navigation. The backend owns transport, authorization, persistence, gameplay and publisher protocol. Verify same-origin routing at the gateway without coupling deployment units. |
| ARCH-CONTRACTS | Every supported browser read, action, setting and live observation has the same authorized HTTP or WebSocket contract. Keep rules in the backend. Apply SOLID, KISS and YAGNI to boundaries and reuse. | Exercise the action directly and through the frontend. Confirm failed and concurrent writes preserve state and older reports remain usable. Document inputs, permissions, outcomes and protocol versioning. |
| AUTH-MATRIX | Owner, read friend, gameplay friend, unrelated provisioned player, anonymous viewer and installation are distinct principals. A dashboard PIN can restrict an authenticated session in addition to those roles. | Run the matrix below through HTTP, active sockets and each public projection. Queue a command, change the grant or publisher before claim, and verify denial at dispatch as well as eventual UI removal. |
| AUTH-IDENTITY | Verify signed OIDC claims from the existing dedicated ZITADEL client. Register separate exact local and production callbacks. Provision users through the operator. | Successful authorization code and PKCE sign-in creates one profile for the issuer and subject. Reject wrong issuer, audience, nonce, state or organization and reject a replayed callback. Confirm session cookie protection, CSRF, expiry and logout. |
| AUTH-INVALIDATION | Server-side checks apply to each HTTP operation and to active sockets. Roster snapshots and equivalent updates carry effective per-character access. | Losing a grant, seeing its scope change, or signing out an active browser invalidates already-open data. A revoked `meta.characterAccess` query clears even for a character outside the recent roster. Preserve the author's unsaved personal note or route text. |
| PRIVACY-PROJECTIONS | Private characters by default. Every anonymous surface has its own explicitly approved field projection. | Basic profile exposes name, server, level and role. Test each additional section independently. Public stall, overlay and image sources omit account IDs, credentials, unapproved inventory, private messages, write capabilities and other unrelated data. |
| OPS-BOUNDARIES | Use the sibling infra repository for host, TLS, identity and deployment and the Legion repository for party operations. During development Gorgonzola reports over a LAN-reachable TLS endpoint under a revocable independent credential. Keep the existing production monitor publishing. | Verify the exact PiKVM Blade target before input in the final pass. Keep credentials and private native configuration out of Git, screenshots and diagnostics. Exercise only reversible live commands on the Blade and restore its previous state. |

| Principal | Read scope | Write scope |
| --- | --- | --- |
| Owner | Owned characters and any independently granted characters. Personal account settings, notes, route library and history marks. | Owner-only grants, public links, account admission, installation and market publishing. Gameplay operations on owned eligible targets. |
| Read friend | Current explicit grant and account-bound historical data. Personal notes and preferences belong to the reader. | Personal features within their own scope and passive route previews where supported. |
| Gameplay friend | Same scoped observations as a read friend. | Supported commands and settings for currently granted eligible targets, with exact publisher, account and optional profile context. |
| Unrelated provisioned player | Their own roster, personal data and any public data available to visitors. | Their own scope. Direct requests for someone else’s IDs return no private data. |
| Anonymous visitor | A valid basic or opt-in character link, scoped stream source, seven-day item picture or published market data. | Read-only public access. |
| phBot installation | One installation’s authorized command or route calculation claims for its exact live character. | Versioned authenticated reports, scoped layers, events, containers, settings and acknowledgements. Rotation binds to the existing installation. |

**Shared acceptance convention.** Use two owners with identical names on different servers, an owner and friends with overlapping scopes, a new character that joins under an active account, an unassigned character, a stale live connection, and a revoked publisher. For native settings and commands include old report payloads, invalid values, wrong target, stale profile, a second writer, application restart and restore. Use synthetic chat, one-purpose test recipients and disposable identities, profiles and inventory before live checks.

## Implementation dependencies and current gaps

| Build slice | Ready to build on | Work that still closes parity |
| --- | --- | --- |
| Identity and publisher | Standalone applications, provisioned local OIDC, roster, independent credentials, rotation, manual admission, sharing and live invalidation. | First-run guidance, code-first account-deletion verification, combined real issuer and cross-browser checks, current canary revision and production identity registration. |
| Roster and private inventory | Roster, grouping, selection, column/layout APIs, equipment and basic containers, cross-character item search and item cards. | Pointer/touch layout, remaining telemetry columns, Avatar and Job equipment, native refresh/sort/pet/storage/guild and item-attribute/art verification. |
| Native controls and configuration | Start, Stop, return, disconnect, bag sort, training radius, recurrence and saved protection reads. | Transport/party/trace/reverse/profile/area/job controls, bulk settings and per-recipient receipts, general allowlisted editable settings and all native subpanels. |
| Map and history | Scoped map telemetry, route script preview and personal library, native route calculation and destination selection code, history, marks, daily statistics and partial gold attribution. | Terrain, nearby events and players, editable stops, teleport costs and job-safe pathing, time zones, natural distribution and complete transfer reconciliation. |
| Notes, alerts and chat | Private notes and reminders, in-app inbox, quiet hours, Discord and device push backend/UI code and regressions. | Additional alert triggers and filtering, encrypted channels and allowed sending, multi-channel suppression and real delivery evidence. |
| Economy and broadcast | Opt-in stalls/market, scoped item pictures, overlay preview and fragment links. | Native stock and sales, consignment and trade loops, alchemy and quest gameplay, native image metadata, real OBS/browser and external image contexts. |
| 3D and cutover | Reference evidence for one explicitly approved live scene, an established access model and the party baseline. | Complete and verify all non-3D behavior and recovery first. Build and verify the 3D scene pipeline and controls, then deploy and run side-by-side production acceptance. |

## Installations and publisher lifecycle

**Prerequisite.** Provisioned account, authorized PC and compatible phBot. The reference audit used the embedded SROverseer plugin on phBot Testing with six live reporters. Sroster distributes its own adapter. Follow the Blade-first rehearsal in the final pass. Verify the exact window before input and preserve the existing monitor. [Setup record](PLAN.md#setup-record--2026-11-30) · [Publisher contract](docs/api.md#plugin-installations-and-reports)


| ID | Entry point and prerequisite | Reference outcome | Sroster acceptance | Sroster state |
| --- | --- | --- | --- | --- |
| INSTALL-CHARACTERS-FIRST-RUN-ONBOARDING | Characters → first-run onboarding · Signed-in account with no linked character | Shows install, create token, paste in phBot, enter game | Walk a newly provisioned user through connection and replace onboarding with fresh character data | Partial · installations and first-report transition exist. Verify guided first-run instructions. |
| INSTALL-PLUGIN-LIBRARY-AND-EMBEDDED-ENABLE | Install → plugin library and embedded enable · Marketplace account and compatible phBot | Installed 1.1.9 via library, reloaded the Blade, and enabled its embedded tab | Install the Sroster plugin on the Blade while the existing monitor stays current | Verified · prior Blade-first reload and six-reporter baseline. Current revision and PiKVM target verification remain. |
| INSTALL-PLUGIN-SAVE-AGENT-TOKEN | Plugin → Save agent token · An enabled plugin and one PC token | Blade showed Live; Blade and Bard appeared on the dashboard | Save once and verify a second character reports under the same installation | Verified · one installation accepted multiple distinct characters. Repeat on current native revision. |
| INSTALL-CONNECT-PHBOT-INSTALLATION-TOKENS | Connect phBot → installation tokens · Authenticated owner | Token creation per PC and revocation described | Enroll two installations, revoke one, and verify the other can still report | Verified · independent installation fixture and prior live credential rotation. |
| INSTALL-CONNECT-PHBOT-CHAT-KEY | Connect phBot → chat key · Connected plugin and browser | UI describes an end-to-end chat key shared between plugin and browsers | Verify encryption, key setup and behavior of a browser without the key using test content | Written · local generation, pairing, import, rotation and removal. Final verification pending. |
| INSTALL-CHARACTERS-LIVE-ROSTER | Characters → live roster · Six live reporters | Six distinct names in SROverseer and PartyStats after enrollment; SROverseer reported 6/6 online and botting | Match identity and up-to-date state for every owned character on both dashboards | Verified · six independent live publishers on prior revision. Repeat current side-by-side acceptance. |


| ID | Requirement | Acceptance |
| --- | --- | --- |
| INSTALL-TLS | Distinct browser and publisher boundaries. Local publisher listener uses TLS, configured LAN peer and optional private CA. Credentials are revocable per installation and stored as digests. | Reject wrong peer, CA and token, an unauthorized viewer request and a browser attempt at publisher writes. Confirm standalone host and publisher listener paths. |
| INSTALL-ROTATION | 15-minute pending credential. First valid ordered report activates it atomically. Installation, characters and command scopes survive. | Test failed/duplicate activation, expiry, cancellation, second pending rotation, revocation of current and pending tokens, and continued reporting under the second installation. |
| INSTALL-FIRST-REPORT | Admit automatically by default or review exact owner/install/account and server/name. Ignored and pending names contribute no report, event, inventory or inherited grant until admitted. | Change account or installation before approval and reject the previous decision. Reconsider an ignored name, approve or admit the next valid report, and verify only intended readers inherit it. |
| INSTALL-RECONNECT | Distinguish game-server disconnect, restored login, publisher gap, roster expiry and service restart. Key auxiliary observations by report and exact current context. | Recover from missing/duplicate base report, delayed event, invalid native values, revoked credential, incompatible version and re-report with an authorized replacement. |


## Identity, account and sharing

**Entry.** Sign in, Account, Sharing, and the owned character’s public link controls. ZITADEL provisions people and verifies identity. Sroster owns role checks, sessions, lock state, nickname, admission, friend codes and consent. [Account and sharing audit](PLAN.md#roster-and-account-workflows) · [Sharing API](docs/api.md#sharing) · [Identity configuration](../infra/components/homelab/providers/identity/main.tf)


| ID | Entry point | Reference behavior and required outcome | Sroster acceptance | Sroster state |
| --- | --- | --- | --- | --- |
| ACCOUNT-CHARACTER-SHARE | Character / Share | Dialog offers view, operator, settings, full and custom permissions. Invitations take an e-mail or share code and may expire. | Test each supported grant and expiry with two provisioned users. Add account-wide and selected-character grants from the project rules. | Partial · read/gameplay and owner roles available. Reference operator/settings/custom presets need a focused scope comparison. |
| ACCOUNT-PUBLIC-CHARACTER-EDIT-AN-ISSUED-LINK | Public character / edit an issued link | Sroster owners choose sections independently on each anonymous link. A new link starts with the basic profile. | Keep an anonymous profile open while the owner adds location, enables activity, withdraws location and revokes the link. | Verified · isolated owner and anonymous browsers changed sections at one link and revoked it. Direct API covered concurrent edits and gameplay-friend denial. |
| ACCOUNT-CHARACTER-FRIEND-ACCESS-DURATION | Character / friend access duration | The reference offers access until ended, or 1 hour, 1 day, 7 days or 30 days. | Expire a whole-account grant while the friend has its roster and a future character detail open. Preserve any narrower grant and cancel queued gameplay without current access. | Verified · browser and API covered grant expiry and preserved a narrower grant. |
| ACCOUNT-CHARACTER-ADMISSION | Account / character admission | Account → New characters offered Join at once (selected) and Ask me first. Its help uses a storage character on the same bot as an example. | Turn on manual review and report two new names from an account already shared with a friend. The friend’s open roster showed neither until approval. A subsequent report from the approved name appeared on that roster. Existing characters continued reporting. | Verified · two isolated browsers covered the pending and approved paths. Recheck with the current publisher. |
| ACCOUNT-IGNORED-CHARACTERS | Account / ignored characters | The reference explains that ignored characters never sync. Its ignored list was empty. | Ignored a synthetic character, restored automatic admission and confirmed the friend still could not see it. Reconsidering admitted its next report. The API test also rejected a stale approval after a different game account reported the same name. | Verified · historical Sroster coverage for the stated slice. Use the dated audit result for environment and scope. |
| ACCOUNT-DATA-AND-IDENTITY | Account / data and identity | Nickname, data and deletion sections coexist with native e-mail/password settings. | Use ZITADEL for sign-in and credential lifecycle; verify local profile, export and deletion boundaries. | Partial · OIDC, nickname, export and deletion code. Combined identity checks remain. |
| ACCOUNT-DELETE-ACCOUNT | Account / Delete account | The reference provides a separate destructive account action. The signed-in reference account was kept intact during the audit. | Use a disposable provisioned identity. Try stale authentication, a different identity, a different browser session and a missing CSRF token. Confirm correctly and check that owned records, public links, both sessions and the publisher credential disappear while the friend keeps their own notes and character. Sign in again and verify a fresh empty profile. | Written · fresh identity proof, transactional deletion, browser confirmation and tests. |
| ACCOUNT-DOWNLOAD-MY-DATA | Account / Download my data | The signed-in reference offers one JSON download under Your data. | Download the archive as an owner and as a gameplay or read-only friend. Check private notes, settings, credentials and the owner boundary. | Verified · two browser roles and direct API isolation. |
| ACCOUNT-NICKNAME | Account / nickname | The reference describes a 2–24 character nickname shown to sharing partners. Empty restores its account identity. | Saved a Unicode nickname on a synthetic friend. After reload the friend saw it in Account and the owner saw it in Granted access. An invalid character produced a validation error. Clearing restored the provisioned display name. The API also retained the nickname across a refreshed issuer display name and rejected a conflicting edit. | Verified · historical Sroster coverage for the stated slice. Use the dated audit result for environment and scope. |
| ACCOUNT-BROWSER-SESSIONS | Account / browser sessions | The reference showed two browser and platform labels, marked This browser, displayed sign-in and latest use, and offered individual and collective sign-out of other sessions. | In an isolated three-session account, removed one by its device label. The second open browser stayed signed in until Sign out all other browsers, then lost its roster and showed ZITADEL sign-in. The initiating browser stayed active. Axum rejected a foreign handle and closed a revoked live socket. The upgrade preserved an older session and backups stripped the management records. | Verified · isolated browser device removal and bulk sign-out, HTTP and WebSocket revocation, old session migration and recovery. |
| ACCOUNT-INCOMING-SHARES | Account / incoming shares | The reference Sharing section describes characters shared by the player and characters shared with them. | In a synthetic friend's open Shared with you list, one whole-account grant grew from one to three characters and picked up the owner's changed nickname. The friend opened a later character, returned and lost all three links on revocation. An unrelated character and owner-only controls were absent throughout. The API also covered an empty shared account and expiry of a broader grant while a narrower grant stayed active. | Verified · historical Sroster coverage for the stated slice. Use the dated audit result for environment and scope. |
| ACCOUNT-INVITATION-CODE | Account / invitation code | The reference offers Copy and New code. Its existing code was left in place. | A synthetic friend generated a replacement. The owner kept their original account grant, failed to grant a different character with the retired code and succeeded with the replacement. Copy and paste into the other browser's invitation field matched the issued value. | Verified · historical Sroster coverage for the stated slice. Use the dated audit result for environment and scope. |
| ACCOUNT-SHARE-EVERY-CHARACTER | Account / Share every character | The reference dialog includes future accounts and characters. It offers a recipient, permissions and duration. Closed before sending an invitation. | On 2026-11-30 the operator approved an explicit grant to all current and future Silkroad accounts. Verify recipient review, read and gameplay access, a newly enrolled account, expiry, overlapping narrow grants and revocation on an open connection. Keep unrelated and unassigned reporters outside the grant. | Verified · historical Sroster coverage for the stated slice. Use the dated audit result for environment and scope. |


| ID | Contract | Acceptance |
| --- | --- | --- |
| SHARE-TARGETS | Select individual owned characters, one Silkroad account with future members, or every current and future Silkroad account explicitly. Whole account and all-account access cannot absorb a separately shared character or an unassigned reporter. Review the exact recipient and grant scope. | Keep a friend roster open through continued publishing, new account enrollment, expiry and revocation. Confirm overlapping narrower or longer-lived grants keep their independent rights. |
| SHARE-PUBLIC-LINK | Owner labels and issues a basic anonymous profile, chooses equipment, location, bag inventory and activity independently, and can update sections without changing the URL. | Test two guests on links with different opt-ins. Revoke one link and confirm open and new requests both lose access. Check private fields via JSON inspection as well as UI. |
| SHARE-PIN | Optional 4–8 digit PIN restricts session writes while leaving permitted reads available. Lock and unlock respect server authorization and attempt throttling. | Try wrong PIN, simultaneous sessions including a new one, locked write and passive reads, removal and direct sign-out. |
| ACCOUNT-LIFECYCLE | Fresh same-identity ZITADEL proof and typed confirmation gate irreversible application account deletion. Sroster can recreate an empty app profile on a later permitted issuer login. | Check proof expiry, other browser/subject, CSRF, active sessions/credentials/public shares, cross-user owned notes and uncommitted rollback. Review prior backup retention separately. |


## Roster, layouts and preferences

**Entry.** Roster, Dashboard, Console and settings. Per-player order, group membership, column preferences, and phone/computer layouts use revisioned APIs. Recent roster and private per-character capability derive from validated telemetry. [Roster evidence](PLAN.md#roster-and-account-workflows) · [Organization and layouts](docs/api.md#personal-roster-organization)


| ID | Entry point | Reference behavior and required outcome | Sroster acceptance | Sroster state |
| --- | --- | --- | --- | --- |
| ROSTER-CHARACTERS-ROSTER | Characters / roster | Counts live and botting characters; select one or all rows, reorder characters, create groups, choose columns or show a live panel. A separate PIN locks changes on the open dashboard. | Show all six, move one row and verify layout after reload. | Partial · current selection, groups, columns and live panel have coverage. Whole parity depends on column data and layout gaps. |
| ROSTER-CREATE-GROUP | Roster / create group | Created Sroster audit with only the Blade. Selection is organized by server. The form says a character selected from another group moves here. | Save a group with one character, reload, then transfer that character to a second group. | Verified · exercised in reference and Sroster. |
| ROSTER-GROUP-SUMMARY | Roster / group summary | The temporary group showed 1 of 1 online, with independent collapsible sidebar and roster sections. | Show current scoped member/online counts. Collapse the group without losing its membership. | Verified · exercised in Sroster. |
| ROSTER-GROUP-SELECTION | Roster / group selection | The group checkbox selects its characters. Picking every character showed a toolbar for all six. | In an isolated three-character roster, selected all, excluded one, created a group with the other two, cleared selection and picked that group. The fleet checkbox showed mixed state. | Verified · exercised in Sroster. |
| ROSTER-EDIT-GROUP | Roster / edit group | The actions menu offers Edit group. | Rename a group, add and remove a member, and retain the changes after reload. | Verified · exercised in Sroster. |
| ROSTER-DELETE-GROUP | Roster / delete group | Deleting the audit group requested confirmation and returned the Blade to the six-character roster. | Delete a group and preserve every member's identity, reports and grants. | Verified · exercised in reference and Sroster. |
| ROSTER-MOVEMENT | Roster / movement | Each character has up and down actions. The first row disables up and the last disables down. | Move a character, reload, restore its position and confirm boundary buttons. | Verified · exercised in Sroster. |
| ROSTER-PIN-LOCK | Roster / PIN lock | The Lock dialog asks for a 4–8 digit PIN entered twice. It describes read-only display until unlock for commands, phBot settings and account changes. Closed without configuring the reference account. | Test server-enforced write refusal for a locked session, throttled PIN verification and independent sessions in an isolated account. | Verified · historical Sroster coverage for the stated slice. Use the dated audit result for environment and scope. |
| ROSTER-LAYOUT-DEFAULT-AND-EDITING | Layout / default and editing | As it comes was the only default. Edit layout created an editable account layout named Layout 1. | Keep the initial preset available, edit and switch between named layouts. | Verified · exercised in reference and Sroster. |
| ROSTER-LAYOUT-SIMPLE | Layout / Simple | The reference editor resized Today to half width and hid it. Its four blocks have two possible widths. | In Sroster, hid Today, narrowed Characters to 568 px in a 1,152 px dashboard, moved Console up, reloaded and restored the device defaults. | Partial · reordering, widths and visibility verified with controls. Pointer and touch checks remain. |
| ROSTER-LAYOUT-ADVANCED-GRID | Layout / Advanced grid | The reference computer preset uses 12 columns, 24 px rows and 16 px gaps. Today starts at column 1, row 1 (12×4), Characters at 1,5 (8×16), Live at 9,5 (4×18) and Console at 1,23 (12×12). | The local browser matched all four positions and sizes. | Verified · exercised in Sroster. |
| ROSTER-LAYOUT-COLLISIONS-AND-RESIZE | Layout / collisions and resize | The reference editor says dragging or resizing a block makes other blocks move aside. | Placed and resized Today and then Live into occupied cells. Axum displaced the other three blocks, returned disjoint rectangles, and retained them across reload. | Partial · Axum resolves coordinate placements. Pointer gestures and native-reference collisions remain. |
| ROSTER-LAYOUT-CLEAR-AND-RESTORE-DEFAULT | Layout / Clear and Restore default | Clearing the temporary reference board exposed Show Today. Restore default brought its blocks back. | Cleared the phone board, re-added only Today and reloaded. The computer kept all four custom rectangles. Restored both devices and deleted the temporary layout. | Verified · exercised in reference and Sroster. |
| ROSTER-LAYOUT-DEVICE-PREVIEW | Layout / device preview | Computer and Phone have separate editor previews. | A local release build switched to Phone at 390 and 760 px and back to Computer at 761 and 1,040 px. At 390 px the editor opened on Phone. A one-block advanced phone grid and a three-block simple computer layout survived switching widths. | Partial · switch at browser breakpoints verified. Physical device gestures remain. |
| ROSTER-LAYOUT-DUPLICATE | Layout / duplicate | The editor offers Duplicate alongside name and Delete controls. | Renamed the original, duplicated it, restored the copy and reopened the original with its custom widths and order intact. | Verified · exercised in Sroster. |
| ROSTER-LAYOUT-DELETE | Layout / delete | Removed the automatically created Layout 1. As it comes was the sole active preset again. | Remove a custom layout and return to a valid preset. | Verified · historical Sroster coverage for the stated slice. Use the dated audit result for environment and scope. |
| ROSTER-ZONE-COLUMN | Roster / Zone column | Present as an individual column toggle. | Toggle this column, reload, verify its value against scoped telemetry, and restore the preference. | Verified · reference control observed and Sroster path previously exercised. |
| ROSTER-STATUS-COLUMN | Roster / Status column | Status was checked and could not be disabled. | Keep status visible across layouts. | Verified · reference control observed and Sroster path previously exercised. |
| ROSTER-HP-MP-AND-EXP-COLUMN | Roster / HP, MP and EXP column | Present as an individual column toggle. | Toggle this column, reload, verify its value against scoped telemetry, and restore the preference. | Verified · reference control observed and Sroster path previously exercised. |
| ROSTER-EXP-PER-HOUR-COLUMN | Roster / EXP per hour column | Present as an individual column toggle. | Toggle this column, reload, verify its value against scoped telemetry, and restore the preference. | Verified · reference control observed and Sroster path previously exercised. |
| ROSTER-EXP-PERCENT-COLUMN | Roster / EXP % column | Present as an individual column toggle. | Toggle this column, reload, verify its value against scoped telemetry, and restore the preference. | Verified · exercised in reference and Sroster. |
| ROSTER-LEVEL-UP-IN-COLUMN | Roster / Level up in column | Present as an individual column toggle. | Toggle this column, reload, verify its value against scoped telemetry, and restore the preference. | Verified · reference control observed and Sroster path previously exercised. |
| ROSTER-GOLD-COLUMN | Roster / Gold column | Present as an individual column toggle. | Toggle this column, reload, verify its value against scoped telemetry, and restore the preference. | Verified · reference control observed and Sroster path previously exercised. |
| ROSTER-GOLD-H-COLUMN | Roster / Gold / h column | Present as an individual column toggle. | Toggle this column, reload, verify its value against scoped telemetry, and restore the preference. | Verified · reference control observed and Sroster path previously exercised. |
| ROSTER-PREMIUM-COLUMN | Roster / Premium column | Present as an individual column toggle. | Toggle this column, reload, verify its value against scoped telemetry, and restore the preference. | Open · reference control observed. Sroster implementation or verification remains. |
| ROSTER-SP-PER-HOUR-COLUMN | Roster / SP per hour column | Present as an individual column toggle. | Toggle this column, reload, verify its value against scoped telemetry, and restore the preference. | Verified · reference control observed and Sroster path previously exercised. |
| ROSTER-KILLS-COLUMN | Roster / Kills column | Present as an individual column toggle. | Toggle this column, reload, verify its value against scoped telemetry, and restore the preference. | Verified · reference control observed and Sroster path previously exercised. |
| ROSTER-KILLS-H-COLUMN | Roster / Kills / h column | Present as an individual column toggle. | Toggle this column, reload, verify its value against scoped telemetry, and restore the preference. | Verified · reference control observed and Sroster path previously exercised. |
| ROSTER-DEATHS-COLUMN | Roster / Deaths column | Enabled the column, found 0 on the Blade's row and restored the prior hidden state. The header did not specify a counting period. | Establish the counter's reset behavior against an observed death, then compare it with scoped telemetry. | Open · reference toggle exercised. Establish the reset window and implement the roster counter. |
| ROSTER-PING-COLUMN | Roster / Ping column | Present as an individual column toggle. | Toggle this column, reload, verify its value against scoped telemetry, and restore the preference. | Open · reference control observed. Sroster implementation or verification remains. |
| ROSTER-BOTTING-FOR-COLUMN | Roster / Botting for column | Present as an individual column toggle. | Toggle this column, reload, verify its value against scoped telemetry, and restore the preference. | Verified · reference control observed and Sroster path previously exercised. |
| ROSTER-VIP-COLUMN | Roster / VIP column | Present as an individual column toggle. | Toggle this column, reload, verify its value against scoped telemetry, and restore the preference. | Open · reference control observed. Sroster implementation or verification remains. |
| ROSTER-JOB-COLUMN | Roster / Job column | Present as an individual column toggle. | Toggle this column, reload, verify its value against scoped telemetry, and restore the preference. | Verified · reference control observed and Sroster path previously exercised. |
| ROSTER-JOB-GOODS-COLUMN | Roster / Job goods column | Present as an individual column toggle. | Toggle this column, reload, verify its value against scoped telemetry, and restore the preference. | Open · reference control observed. Sroster implementation or verification remains. |
| ROSTER-INVENTORY-COLUMN | Roster / Inventory column | Present as an individual column toggle. | Toggle this column, reload, verify its value against scoped telemetry, and restore the preference. | Verified · reference control observed and Sroster path previously exercised. |
| ROSTER-CHARACTER-OVERVIEW | Character / Overview | Shows the live map, recent drops and deaths, profile, trace and reverse controls. | Compare the Blade's selected profile, position and latest events with its bot. | Partial · current telemetry and basic overview exist. Native trace/reverse and custom overview remain. |
| ROSTER-GLOBAL-CONSOLE | Global / console | The reference has Log and Chat, character filters, folding, clearing, SROverseer events, commands and optional native log categories. | Filter to one character, clear visible entries, restore the earlier entries and return to the fleet view. | Partial · logs, events and command receipts verified. Encrypted incoming chat pane written. Native log categories and final chat checks remain. |
| ROSTER-DASHBOARD-TODAY | Dashboard / Today | The reference summarizes botting time, gold, EXP, deaths and rare drops. | Show the authenticated daily API totals on the roster for the same local date. | Partial · daily observations and carried gold available. Native full-duration comparison and adjusted gold remain. |
| ROSTER-DASHBOARD-LIVE-PANEL | Dashboard / live panel | The selected running reference character showed Stop, To town and Open alongside the map controls. | Focus the Wizard and zoom to 2×. The local live Blade offered Stop and a link to the Blade. On an isolated reporter the panel sent Start, confirmed Return and Stop. All three acknowledgements appeared on the character reached through Open. | Partial · selection, Open and supported commands verified. Terrain remains. |
| ROSTER-DASHBOARD-LIVE-PANEL-ACCESS-CHANGES | Dashboard / live panel access changes | The panel acts on its selected character. Sroster applies the character's current grant and the publisher's action capability. | Switching targets discarded an unconfirmed return. The read-only friend saw the map and Open link, gained command controls under a gameplay grant, then immediately lost the controls and an open confirmation on downgrade. | Verified · historical Sroster coverage for the stated slice. Use the dated audit result for environment and scope. |
| ROSTER-PREFERENCES-APPEARANCE | Preferences / appearance | Icon styles, full/simple views, computer and phone layouts, custom overview and resettable tours. | Save a local layout and verify it at both breakpoints. | Partial · layouts exist. Icon styles, separate full/simple views, custom overview and tour reset remain. |
| ROSTER-PREFERENCES-FEATURES | Preferences / features | Gold component switches, aggregation and exclusion, and Premium/VIP presentation and warning interval were visible at desktop and phone widths. See `UI-PREFERENCES-FEATURES` through `UI-PREFERENCES-EXPIRY-STYLE` for exact options and observed selections. | Compare API and browser totals with a saved set of switches across two sessions. Verify Premium/VIP style and threshold in both affected views. | Open · settings inventory captured. Reference persistence and product defaults need separate evidence. |
| ROSTER-CHANGELOG-HISTORICAL-BEHAVIOR | Changelog / historical behavior | Releases describe delta uploads with periodic full snapshots, background-tab throttling, guild storage provenance, item-card links, and mobile layouts. | Verify these behaviors independently with a reconnect, hidden tab, mobile viewport and synthetic public link. | Partial · five-minute snapshots, picture links, provenance, and responsive UI. Hidden-tab throttling and reconnect checks remain. |


| ID | Contract | Acceptance |
| --- | --- | --- |
| ROSTER-DEFAULTS | Initial eight columns are Character, Server, Status, Level, HP, XP/min, Camp and Last report. Character and Status are required. Remaining current projections use native counters, measured intervals and optional values. | Exercise all columns and the reset action, across layouts and shared groups. Verify unavailable telemetry remains unknown. Reject stale revisions and unknown/duplicate identifiers. |
| LAYOUT-PRESETS | As it comes is immutable. Named layouts store separate ordered Phone and Computer boards with Today, Characters, Live and Console. Advanced boards use 12 columns and hidden blocks retain geometry. | Verify default rectangles, independent device restore, duplicate, clear, capacity and collision checks, pointer/touch editing, and 760/761 px breakpoint. |
| CONSOLE-LOG | Private per-character or fleet logs combine scoped typed events and command receipts. Cursor-based clear preserves the ability to restore earlier displayed history. Chat and optional native categories are separate requirements. | Source filter, stable same-second ordering, duplicate native event retries, old command captured account and access loss. Confirm unavailable source stays distinguishable from empty. |


## Commands and recurring schedules

**Prerequisite.** Current unlocked owner or gameplay friend, recent telemetry, exact publisher/game login and action capability. Verify CSRF, idempotent receipts and deadline on the API and phBot thread. Restrict reversible live tests to the Blade. Use disposable fixtures for resulting item use, game disconnects and combined actions. [Actions audit](PLAN.md#roster-and-account-workflows) · [Command API](docs/api.md#gameplay-commands) · [Schedule API](docs/api.md#recurring-gameplay-schedules)


| ID | Entry point | Reference behavior and required outcome | Sroster acceptance | Sroster state |
| --- | --- | --- | --- | --- |
| COMMAND-GROUP-ACTIONS-RETURN-ALL-TO-TOWN | Group actions / Return all to town | A reference group offers Return all to town. | The local toolbar required every selected reporter to advertise return control. Confirming one scroll per character yielded two separate simulated receipts. The native adapter fixture covered phBot accepting and rejecting the scroll. | Partial · synthetic dispatch and native API acceptance fixture. Real scroll consumption/arrival remains. |
| COMMAND-GROUP-ACTIONS-CHANGE-PROFILE | Group actions / Change profile | Available on the temporary one-character group. | Verify common choices, per-character access, atomic rejection, and no command for members already using the requested profile. | Written · API, roster selection and regressions. Final verification pending. |
| COMMAND-GROUP-ACTIONS-CHANGE-TRAINING-AREA | Group actions / Change training area | Available on the temporary one-character group. | Select a common camp across mixed profiles. Verify individual stale revision handling, current gameplay grants, atomic queue validation and independent receipts. | Written · publisher, roster, API and regressions. Final verification pending. |
| COMMAND-GROUP-ACTIONS-PICK-THEM-FOR-MORE-ACTIONS | Group actions / Pick them for more actions | Available on the temporary one-character group. | Verify the pick them for more actions behavior against an isolated group and current per-character access. | Verified · historical Sroster coverage for the stated slice. Use the dated audit result for environment and scope. |
| COMMAND-GROUP-ACTIONS-DISCONNECT-ALL | Group actions / Disconnect all | A reference group offers Disconnect all. | The synthetic browser confirmed disconnect for two selected reporters. The plugin fixture acknowledged only the matching native disconnect callback, once, and ignored a callback after a new connection. | Partial · synthetic dispatch and callback acknowledgement. Actual native disconnect remains. |
| COMMAND-GROUP-ACTIONS-MARK-ALL-NOW | Group actions / Mark all now | Available on the reference group and selection toolbars. | Marked two of three fixture reporters together. A subsequent drop from the third reporter stayed outside their marked history. | Verified · exercised in Sroster. |
| COMMAND-GROUP-ACTIONS-SHARE-GROUP | Group actions / Share group | Share opened a dialog for all six picked reference characters with common access and duration. Closed it without sending an invitation. | In two isolated browser sessions, an owner shared a picked two-character group for one hour. The friend saw those two, could not reshare them and lost each selected row on revocation without a reload. | Verified · exercised in Sroster. |
| COMMAND-ROSTER-BULK-ACTIONS | Roster / bulk actions | The selection toolbar offers Start, Stop, Return to town, Trace, Stop trace, Reverse, Profile, Training area, Job suit on, Job suit off, Leave party, Mark now, Share and Clear. | Verify exact target scope, per-character gameplay rights and receipt handling for each action. For party and suit actions, exercise mixed selections that include known already-satisfied characters and watch independent results after one selected publisher updates. | Written · all audited toolbar actions have implementations, with selected native actions gated by publisher capability. Final coverage for native actions and server-specific behavior remains. |
| COMMAND-ROSTER-START-AND-STOP-SELECTED | Roster / Start and Stop selected | The reference toolbar offers Start and Stop for the current selection. | In an isolated roster, selected two of three synthetic reporters. Each acknowledged Start and Stop independently. The API also verified atomic rollback on a mixed-access or disabled target and stable receipts on retry. Then picked only the live Blade. Its durable Stop and Start receipts both reached done, five seconds apart. SROverseer again reported all six botting. | Verified · historical Sroster browser or API coverage. |
| COMMAND-GROUP-ACTIONS-ALERTS | Group actions / Alerts | Available on the temporary one-character group. | Verify the alerts behavior against an isolated group and current per-character access. | Open · reference control observed. Sroster implementation or verification remains. |
| COMMAND-BLADE-STOP-BOT | Blade / Stop bot | The server marked the command done and the character became Stopped. | Send a character-scoped stop and observe the game-side acknowledgement. | Verified · reversible Blade canary and independent receipt. |
| COMMAND-BLADE-START-BOT | Blade / Start bot | Start completed, the game log confirmed botting, and the Stop control returned. | Resume the same character and verify the previous running state. | Verified · reversible Blade canary and independent receipt. |


| ID | Action and scope | Acceptance and state |
| --- | --- | --- |
| COMMAND-DISPATCH | Pin exact actor, character, account, installation and write capability at queue, claim and native dispatch. Reuse request IDs. Claim one command at a time within a 60-second deadline. Show expiration and unconfirmed acknowledgement separately. | Reject stale, mixed-access, wrong-target and revoked rows. Validate 1–100 distinct batch targets atomically, then show independent results. Implemented for supported actions. |
| COMMAND-TRACE | Trace a selected visible player and Stop trace from character, Players or bulk. Keep tracing state distinct from botting. | Verify a spawned in-range party member, a disappearing target, the game login guard, and independent start/stop settings. Feed authoritative tracing observations into the no-progress alert. Partial · commands, scoped display, fallback, alert integration and regressions written. Nonparty native support and final verification remain. |
| COMMAND-REVERSE | Character Overview → Controls → Reverse and roster selection. The reference exposes Last return point, Last death point, A player and A place. The documented phBot player mode targets a party member. The form states a one-scroll cost. Named places use the selected publisher's configured native names. See `UI-CHARACTER-REVERSE` and `UI-CHARACTER-REVERSE-PLACES`. | Verify each supported destination with a scoped receipt and disposable inventory. Cover absent scrolls, unsupported modes, unknown targets, stale telemetry, cancelled selection and lost write permission. Written · single and batch API, native dispatch and browser confirmation and receipts. Final verification remains for classifying server-specific scrolls, broader player targeting, the destination list and actual arrival. [phBot inventory API](https://plugins.phbot.org/phbot-api/inventory#reverse_return-type-name) |
| COMMAND-PROFILE | Change native profile for selected character or group, including native default if supported. | Confirm next report changes profile, obsolete saved-setting frames disappear, and mixed-capability batch does not mutate unexpected targets. Written. Final verification pending. |
| COMMAND-AREA | Select a profile-specific training area and retain expected profile/camp identity through dispatch. | Use matching and stale profile/area fixtures. Separate the selected active area, pick radius and editable radius. Written · named selection and fixtures. Prior live check exists for active radius. Final selection verification pending. |
| COMMAND-RADIUS | Set positive training radius on explicit per-character capability. Compare expected profile, region, camp and center and old radius on claim and dispatch. | Reproduce 35 to 36, verify pickup radius stays 30, then restore 35. Prior live comparison exists. |
| COMMAND-JOB-SUIT | Overview → Controls and roster selection. Job suit on and off are distinct actions. The vSRO publisher checks its job slot, item type and available bag slots. | Test both transitions, full bag, stale or unknown suit, non-job item, changed inventory, already-set and unsupported states. Confirm the exact model moved and exercise independent results from a mixed selection. Written · publisher, scoped API and controls. Live vSRO classification, slot and server confirmation checks remain. [phBot item metadata](https://plugins.phbot.org/phbot-api/game-data) · [xControl inventory implementation](https://github.com/Vette1123/phbot-plugins/blob/main/xControl.py) |
| COMMAND-LEAVE-PARTY | Character Party panel and roster selection. Owner or gameplay friend acts through the selected vSRO character. The publisher tracks party membership in the current game login and rereads after leaving. | Verify replacement membership discards stale intent, leaving selected members can complete in sequence, and an unavailable roster, disconnected reporter or wrong access never yields false confirmation. Verify remaining party operations and union-party workflows separately. Written · publisher, scoped API, controls and regressions. Live roster and protocol confirmation remain. [phBot party API](https://plugins.phbot.org/phbot-api/party) · [xControl party implementation](https://github.com/Vette1123/phbot-plugins/blob/main/xControl.py) |
| COMMAND-DISCONNECT-CALLBACK | Require exact native disconnect confirmation. A result distinguishes success and unconfirmed with timeout. | Duplicate callback, reconnect with another session, credential rotation and timeout. Synthetic native coverage exists. |


| ID | Entry point | Reference behavior and required outcome | Sroster acceptance | Sroster state |
| --- | --- | --- | --- | --- |
| SCHEDULE-SCHEDULES-TARGET | Schedules / target | The reference form defaults to Every character. On the repeat check this was the sole option, despite six reporting characters. | The isolated Sroster browser saved a paused schedule for every owned character, changed it to one named character and retained that target after reload. The API dispatch test excludes characters controlled through a friend's grant. | Verified · historical Sroster coverage for the stated slice. Use the dated audit result for environment and scope. |
| SCHEDULE-SCHEDULES-ACTIONS | Schedules / actions | The reference offers return to town, stop bot, start bot and disconnect. | In the isolated browser, saved a paused return schedule, switched it to disconnect, reloaded and deleted it. The scheduler fixture dispatched only reporters with the matching action enabled and stopped dispatch after grant revocation. | Partial · four actions and fixture dispatch verified. Native town and disconnect remain. |
| SCHEDULE-SCHEDULES-LOCAL-TIME | Schedules / local time | The reference defaults to Return to town at 00:00 every day and shows a running clock in the browser's timezone. | The Sroster release form opened with those defaults and displayed Europe/Istanbul local time. The scheduler tests cover skipped and repeated wall-clock times. | Verified · historical Sroster coverage for the stated slice. Use the dated audit result for environment and scope. |
| SCHEDULE-SCHEDULES-DAYS | Schedules / days | Weekdays selected Monday–Friday and Weekends selected Saturday–Sunday. An individual click after a reference preset cleared all seven indicators and disabled Add. Restoring Every day reselected all seven. | Saved and reopened Every day, Weekdays and Weekends in a paused fixture. Added Monday to the weekend, switched to a named character and retained Mon, Sat, Sun after reload. Removed the fixture schedule. | Verified · historical Sroster coverage for the stated slice. Use the dated audit result for environment and scope. |
| SCHEDULE-SCHEDULES-LIST-AND-REMOVAL | Schedules / list and removal | The reference shows an empty schedule list on this account. | Create, edit, pause, resume and delete a future Blade schedule without residual commands. | Verified · reference control observed and Sroster path previously exercised. |
| SCHEDULE-SCHEDULES-PER-CHARACTER-DISPATCH-RESULTS | Schedules / per-character dispatch results | The reference list was empty. Sroster needs a receipt for every dispatched action. | A release-browser fixture scheduled all four actions for 09:40 Europe/Istanbul, then enrolled a third publisher before that minute. Start and Stop returned three completed results each. Return to town and Disconnect returned two each, excluding the publisher with travel disabled. Each completed run showed the next day’s occurrence. The API withheld results after an account change or grant downgrade. | Verified · ten synthetic acknowledgements across four actions, with scope filtering. |


| ID | Schedule contract | Acceptance |
| --- | --- | --- |
| SCHEDULE-DST | Start/Stop/Return/Disconnect with selected character or every owned character, weekday mask, local HH:MM, IANA timezone and enabled/paused state. Defaults are Return at midnight every day. | Test skipped spring hour, first autumn overlap occurrence, missed minute after downtime, three calendar presets and custom days. Verify next time and per-character receipt. |
| SCHEDULE-DISPATCH-SCOPE | All-owned includes future owned characters only and skips ineligible ones. Single-character may be granted gameplay. Editing, pausing, deleting and restore cancel or pause pending work. | Revoke after enqueue, add a future eligible reporter, change account scope, and inspect exact last occurrence results plus next one. |


## Legacy monitor and telemetry

**Baseline.** Keep every readout and timing behavior from the current PartyStats monitor. Sroster additionally partitions by owner and retains private scoped history. [Legacy comparison](PLAN.md#existing-monitor-baseline) · [Monitor contract](../infra/deployments/homelab/cluster/apps/legion-party/README.md) · [Existing regression suite](../infra/deployments/homelab/cluster/apps/legion-party/tests/test_reports.py)


| ID | Entry and prerequisite | Legacy evidence | Acceptance |
| --- | --- | --- | --- |
| LEGACY-PARTYSTATS-20-SECOND-REPORTS | PartyStats → 20-second reports · Running phBot instances | Six distinct live reporters on the legacy API | Observe every owned character updating independently |
| LEGACY-ROSTER-STALE-AND-LAST-SEEN | Roster → stale and last seen · Reports stop | Regression test marked the character offline after 90 seconds; duplicate reports did not extend freshness | Repeat the interruption and duplicate cases |
| LEGACY-ROSTER-EXPERIENCE-RATE | Roster → experience rate · At least one minute of usable XP samples | Regression covered level rollover and clearing the rate after a reporting gap | Repeat with the same XP thresholds and reporting window |
| LEGACY-RECEIVER-IDENTITY-AND-ORDERING | Receiver → identity and ordering · Two servers with identical names | Tests kept them distinct, ignored duplicate timestamps and rejected older reports | Repeat within an owner and test owner isolation |
| LEGACY-RECEIVER-RETENTION | Receiver → retention · Last report more than 24 hours old | Regression excluded the expired member from the current roster | Verify current roster expiration independently of persistent history |
| LEGACY-RECEIVER-FIELD-FILTERING | Receiver → field filtering · Report includes unrecognized private values | Regression excluded those values from the roster | Assert the response field list for each viewer role |
| LEGACY-HTTP-SEPARATE-VIEWER-AND-PUBLISHER | HTTP → separate viewer and publisher · Start both listeners | Regression accepted a viewer read, rejected a viewer write and required a publisher credential | Exercise equivalent boundaries with revocable installation credentials |
| LEGACY-ROSTER-STATISTICS-AND-NEARBY-MONSTERS | Roster → statistics and nearby monsters · Fresh reports | UI source displays HP, MP, XP, equipment, profile, camp, radius, position, party size, common nearby monsters and fleet mean XP rate | Compare each field on the same six live characters |
| LEGACY-SKILLS-BUFFS | Skills & buffs · Character has skills or buffs | UI renders mastery levels, SP, and active buffs | Compare populated and empty states on live data |
| LEGACY-SUPPLIES | Supplies · Inventory and storage data | UI renders potion counts, free slots, lowest durability, carried gold and storage gold | Compare against the Blade's current supplies |


| ID | Report contract | Acceptance |
| --- | --- | --- |
| TEL-REPORT | Version-1 20-second report requires valid installation bearer, Unix time, server, name and level. Duplicate is idempotent, older report rejected and >75 seconds skew invalid. Roster marks stale after 90 seconds and omits entries after 24 hours. | Compare all six publishers, an unchanged retry, same names on two servers, exactly at freshness threshold and a full publish gap. Verify that old auxiliary reports cannot change a newer base frame. |
| TEL-PROGRESS | XP rate requires at least 60 measured seconds. Use up to 330 seconds. Carry one level rollover using prior native max XP, skip resets, and reset at a long reporting gap/account change. Keep SP, gold, kills, class and job progress independently nullable. | Fixture below/at/above threshold, level decreases, gap, reset, native job change and unknown values. Check fleet average only on eligible known online rates. |
| TEL-MEASUREMENTS | Publish role, vitals/maxima, HP/MP/EXP, SP, equipment/durability, position/region, camp/radius, pickup radius, profile, nearby monsters, party size, masteries, active buffs, supplies, free slots, carried and storage gold as available. | Compare all populated and empty fields for the same six native/legacy reports. Exercise legacy publisher optional fields and owner/friend/public disclosure. |


## Inventory, item search and item cards

**Entry.** Character detail → Inventory, Items, Market source data and drop history. Preserve native slot IDs, current source fingerprint, scoped observation provenance and nullable fields. [Native inventory audit](PLAN.md#character-subpanels) · [Inventory API](docs/api.md#private-inventory-containers) · [Search API](docs/api.md#search-across-characters)


| ID | Entry point | Reference behavior and required outcome | Sroster acceptance | Sroster state |
| --- | --- | --- | --- | --- |
| INVENTORY-CARRIED-BAG | Inventory / carried bag | Rows show slot, item and quantity. | Compare the Blade’s carried slots with the native inventory and with the private character API. | Verified · prior live private read. Final same-report slot reconciliation remains. |
| INVENTORY-SORT | Inventory / Sort | The reference carried bag has a Sort action. | On an opted-in disposable character, record slots and quantities, request sorting, wait for the receipt and compare the next changed inventory. Repeat the visibility check on a read-only grant, equipment and an unopted character. | Partial · native action and synthetic receipts. Real Blade sort needs authorized opt-in and disposable inventory. |
| INVENTORY-REFRESH | Inventory / Refresh | Used Refresh on the live Blade’s carried bag and empty job pouch. Each returned to the same selected tab. The reference did not show whether phBot sampled again. | Change a fixture item and fetch the latest publisher report without switching containers. Exercise the same read as a friend. | Verified · selected container reload preserves scope. Reference publisher resampling remains unknown. |
| INVENTORY-AVATAR | Inventory / Avatar | Dedicated grid has slot, item and quantity columns. | Verify an equipped avatar item against its native slot and show an empty grid for an empty container. | Open · reference control observed. Sroster implementation or verification remains. |
| INVENTORY-JOB | Inventory / Job | Dedicated grid has the same three columns. | Verify job equipment is distinct from the job pouch and carried inventory. | Open · reference control observed. Sroster implementation or verification remains. |
| INVENTORY-JOB-POUCH | Inventory / Job Pouch | Refreshed the live Blade’s empty pouch and remained on the Job Pouch tab. | Insert one fixture pouch item, check its slot and quantity, then remove it and refresh. | Verified · nonempty then empty scoped fixture after refresh. |
| INVENTORY-PET | Inventory / Pet | Pickup pet items appear in their own tab. | Compare the summoned pickup pet’s bag with the plugin and exercise the unsummoned state. | Partial · pickup pet container implemented. Populated and unsummoned native comparison remain. |
| INVENTORY-TRANSPORT | Inventory / Transport | Has a separate refreshable container. | Check transport cargo independently of pickup-pet items using a transport fixture. | Verified · browser distinguishes cargo from pickup pet, then unavailable cargo. |
| INVENTORY-STORAGE-OBSERVATION-TIME | Inventory / storage observation time | The November 25 changelog distinguishes a content change from a periodic full report for personal and guild storage. | Keep the observation time fixed across an unchanged report and input reordering. Advance it when an item quantity, slot, availability, account or installation changes. | Verified · historical Sroster coverage for the stated slice. Use the dated audit result for environment and scope. |
| INVENTORY-STORAGE | Inventory / Storage | Personal storage has its own slot grid. | Check never-opened storage, an empty opened store and one populated slot. | Partial · scoped storage snapshot and observation times. First visit, empty and populated native verification remain. |
| INVENTORY-GUILD | Inventory / Guild | Guild storage is separate from personal storage. | Compare the reporting character and last-known guild contents, checking the time and identity of the observation. | Partial · per-reporter provenance and retention in fixtures. Native populated evidence remains. |
| INVENTORY-EXCHANGE | Inventory / Exchange | Shows a toggle to reject all incoming requests. | Send a synthetic incoming request on both sides of the toggle and check the saved policy. | Open · reference control observed. Sroster implementation or verification remains. |


| ID | Entry point | Reference behavior and required outcome | Sroster acceptance | Sroster state |
| --- | --- | --- | --- | --- |
| ITEMS-CROSS-CHARACTER-SEARCH | Items / cross-character search | Everywhere, Carried, Storage, Guild and Stall filter the same search. Carried results included bag and pet slots. | Search across characters and check each source, including unpublished private stall stock. | Verified · historical Sroster coverage for the stated slice. Use the dated audit result for environment and scope. |
| ITEMS-MULTIWORD-MATCHING | Items / multiword matching | Typing two characters starts the search. Words match within the item name in any order. | Type reversed, mixed-case words and reconcile returned item names and slots. | Verified · both live dashboards returned 13 matching bag and pickup-pet slots for the same two-word query. |
| ITEMS-QUANTITY-AND-PLACES | Items / quantity and places | The reference summary summed stack quantities and counted matching slots. | Reconcile totals across pages, unknown quantities and grant revocation. | Verified · historical Sroster coverage for the stated slice. Use the dated audit result for environment and scope. |
| ITEMS-ANCHORED-DETAIL-CARD | Items / anchored detail card | November 28 describes hovering on a computer and tapping on a phone across inventory, storage, stalls and drop lists. The Blade's reference inventory showed a +10 Dragon Blade in worn slot 6. | Open that weapon in Sroster, then open a synthetic card at phone width and dismiss it by keyboard. | Partial · keyboard, phone and source fixture verified. Current native model and art remain. |
| ITEMS-ITEM-PICTURES-THEMES-AND-DOWNLOAD | Item pictures / themes and download | November 25 describes light and dark pictures of inventory items and drops, optional character name, image download and clipboard copy. | Compare item identity, enhancement and source stats in both themes with the character name visible and hidden. Open the downloaded picture and check clipboard image support. | Partial · PNG and theme fixtures verified. Real OS clipboard/download and native item art remain. |
| ITEMS-ITEM-PICTURES-SEVEN-DAY-SHARE | Item pictures / seven-day share | The reference can give an owned item or drop a seven-day picture link. Updating the card keeps its address. The reference associates some sharing actions with a paid plan. | Issue a free link, change appearance and name visibility, then check expiry, revocation, anonymous card projection and Discord preview. | Partial · scoped issue/update/revoke verified. Actual external image context remains. |


| ID | Contract | Acceptance |
| --- | --- | --- |
| INVENTORY-FRAMES | Separate carried, equipment, job pouch, pickup pet, transport, personal and guild slots. Available-empty differs from unavailable. Publish deltas and a full refresh every five minutes. Never infer an Avatar or Job equipment snapshot from similarly named cargo. | Change one quantity, reorder identical slots, repeat timestamp and reassign publisher or account. Verify reported-at and content-change times independently. |
| ITEMS-SEARCH-PAGING | Case-insensitive all-word matching irrespective of order. Scope to accessible bag/equipment/cargo/storage/guild/stall, including unpublished private stalls. Aggregate counts across pages separately from unknown quantities. | Same query across different owners and sources, mixed-case reverse order, 50-row boundary, ambiguous quantity and access revocation. |
| ITEMS-IMAGE-CAPABILITY | Private item and drop preview and PNG download use current source fingerprint, light/dark theme and optional name. Owner may freeze a public image for seven days, restyle at the same address, and revoke. | Validate 720px output; keyboard, touch, good/bad slot/read scopes; viewport layout; old fingerprint, expiry and restore; external Discord image rendering. Redact capability URL paths in gateway logs. |


## Map and route planner

**Entry.** World map, dashboard Live, character map. Restrict public disclosure separately. Coordinate/region data and active training radius originate from validated phBot observations. [Map API](docs/api.md#private-2d-map) · [Route calculation](docs/api.md#calculate-a-route-from-the-live-position)


| ID | Entry point | Reference behavior and required outcome | Sroster acceptance | Sroster state |
| --- | --- | --- | --- | --- |
| MAP-WORLD-MAP-CHARACTER-FOCUS | World map / character focus | Select a reporting character in the reference sidebar to focus its position. | Open a character from the roster and verify that the map follows the correct reporter and server. | Verified · exercised in Sroster. |
| MAP-WORLD-MAP-CHARACTER-VISIBILITY | World map / character visibility | Each reporter has a visibility control. Show all restores the group view. | Hide the Bard while leaving the Blade visible, then restore all. | Verified · reference control observed and Sroster path previously exercised. |
| MAP-WORLD-MAP-TRAINING-RADIUS | World map / training radius | The reference overlays the active training area. | Draw from the native training center with a game-unit radius and compare with the Blade’s moving position. | Verified · reference control observed and Sroster path previously exercised. |
| MAP-REMEMBERED-LAYERS | Map / remembered layers | The November 4 release describes saving each legend layer’s visibility. | Hide positions, reload, edit labels from a second tab, and restore both over live markers. | Verified · layer state persisted after reload. API covered isolated preferences, lock and concurrent edits. |
| MAP-PAN-ZOOM-AND-RECENTER | Map / pan, zoom and recenter | Recenter and zoom are available for a selected character. | Zoom to 2×, pan west, recenter and restore the original scale. | Verified · reference control observed and Sroster path previously exercised. |
| MAP-MONSTER-SIGHTINGS | Map / monster sightings | World and character maps offer a monster layer. | Display the Blade’s fresh named sightings and coordinates, then hide the layer. | Verified · reference control observed and Sroster path previously exercised. |
| MAP-CHARACTER-MAP-NPCS | Character map / NPCs | Character map offers an NPC layer. | Compare a populated NPC or teleporter sighting with the bot and verify unavailable and empty states. | Partial · API layer exists. Populated native comparison remains. |
| MAP-CHARACTER-MAP-GROUND-DROPS | Character map / ground drops | Character map offers a drops layer. | Display a known pickable ground item at its reported coordinates and handle an empty area. | Partial · API layer exists and follows the pick filter. Populated native comparison remains. |
| MAP-NEARBY-PLAYERS | Map / nearby players | Both reference maps offer player sightings. | Verify a nonparty player in the correct instance, respecting private visibility. | Blocked · native player reader was disabled. Requires a supported native source. |
| MAP-WORLD-MAP-EVENTS | World map / events | Reference offers an Events layer. | Show and expire a fixture event at its own position. | Open · event layer and marker expiry still required. |
| MAP-WORLD-MAP-TERRAIN | World map / terrain | Reference shows a terrain map around the selected coordinates. | Match world and instance tiles, coordinate orientation and transitions on a locally authorized asset source. | Open · scoped positions available. Terrain and transition pipeline awaits authorized tiles and metadata. |


| ID | Entry point | Reference behavior and required outcome | Sroster acceptance | Sroster state |
| --- | --- | --- | --- | --- |
| MAP-CHARACTER-MAP-2D | Character map / 2D | Recenter, plan route, zoom and toggle players, party, monsters, NPCs and drops. | Zoom and filter the same reported position, then restore the starting view. | Partial · scoped plot and controls available. Terrain, players and world events remain. |


| ID | Entry point | Reference behavior and required outcome | Sroster acceptance | Sroster state |
| --- | --- | --- | --- | --- |
| ROUTE-PLANNER-CHOOSE-REPORTER | Route planner / choose reporter | Plan route opens a character menu. Selecting the Blade opens the planner at its current position. | Select two characters in different regions and check each start. | Partial · focus selects the reporter. Verify start and instance when native pathfinding is exercised. |
| ROUTE-PLANNER-DESTINATION | Route planner / destination | With the Blade and no teleports, clicking the map produced a read-only 30-unit, six-second preview with zero teleports and zero gold. | Compare native-path waypoints, length, estimated time, teleports and cost against a known route. | Written · destination placement and native calculation paths. Compare distance, time and actual cost. |
| ROUTE-PLANNER-MAP-DESTINATION-PLACEMENT | Route planner / map destination placement | The reference accepts a click in the map and opens a preview at the selected destination. | On an opted-in synthetic reporter, pick a fixed point after zooming, panning and resizing. Compare the marked location with the X and Y submitted to the API, edit those fields using the keyboard, and switch characters. Check that the marker belongs to the displayed region and choosing a point queues no calculation until submitted. | Written · coordinate placement and browser acceptance queued for final pass. |
| ROUTE-PLANNER-NATIVE-PATH-FROM-THE-LIVE-POSITION | Route planner / native path from the live position | phBot provides an XY pathfinder and a separate itinerary generator that includes teleports. | Try both modes with a permitted fresh reporter. Verify one calculation per request, unsupported mode, cancellation on grant change, the five-second native cadence, and a cross-region route with wait and teleport legs. Import the resulting script into the map and exercise the library, clipboard and download. | Written · walking and teleport-capable itinerary, scoped queue and regressions. |
| ROUTE-PLANNER-STOPS-AND-EDITING | Route planner / stops and editing | The planner offers destination, stop and start placement, drag, context controls and fit route. | Insert, reposition and remove an intermediate stop and fit the resulting bounds. | Open · reference control observed. Sroster implementation or verification remains. |
| ROUTE-PLANNER-TELEPORT-RULES | Route planner / teleport rules | Any, no teleports and job-safe ferries appear as distinct choices. | Compare a route requiring a gate with the same route under each restriction. | Partial · walking and teleport-capable code exists. Job-safe ferries, routing constraints and gate costs remain. |
| ROUTE-PLANNER-SCRIPTS | Route planner / scripts | Just walk produced a walk-script preview. Train here enabled a training-radius control. | Compare walk and training script output, including terminal position and radius. | Partial · walk script preview and generation available. Train-here output and terminal radius remain. |
| ROUTE-PLANNER-REVERSE-UNDO-AND-CLEAR | Route planner / reverse, undo and clear | Reversed the preview, undid the edit, cleared it and closed the planner. | Verify ordered stops and start and end values after each operation. | Partial · clear exists in script view. Waypoint reversal and undo remain. |
| ROUTE-PLANNER-EXPORT-AND-REUSE | Route planner / export and reuse | Calculated routes enable Copy, Save script and Download. Load and Paste a script are separate actions. | Round-trip a fixture script through each entry, including invalid input. | Partial · copy, download, paste, save and load code available. Verify exact output for each type. |
| ROUTE-PLANNER-PASTED-WALK-SCRIPTS | Route planner / pasted walk scripts | SROverseer displays the original text in a read-only map preview. It accepts world and section coordinates, breaks the path at teleports and adds wait time. | Paste the same mixed script into both maps, then compare a 50-unit walk with and without a 5-second wait. | Verified · historical Sroster coverage for the stated slice. Use the dated audit result for environment and scope. |
| ROUTE-PLANNER-SCRIPT-LIBRARY-SCOPE | Route planner / script library scope | Load opens an account library for the selected server. The Legion library was empty. | Save a synthetic route, load it from another character on the same server and verify another user and server cannot see it. | Verified · isolated browsers preserved source text and preview, scoped it by owner and server, and deleted the entry. |
| ROUTE-PLANNER-GRANT-CHANGES-DURING-EDITING | Route planner / grant changes during editing | Each library belongs to its player. Character visibility selects the server context. | Revoke a friend's only character while their map and unsaved script are open. | Verified · scope cleared and authored text retained in the open editor. |


| ID | Contract | Acceptance |
| --- | --- | --- |
| MAP-OBSERVATIONS | Group by server and native unsigned 16-bit region. Latest scoped layers have absent versus empty states. Private monster/NPC/drop samples align to the exact report, max 128 nearest markers per kind. | Compare same-named characters in different regions and a region boundary, validate layers and privacy bounds. Confirm player/event/terrain projections only after establishing authorized source. |
| ROUTE-CALCULATION | Read-scoped preview request with CSRF, exact character and region plus destination XYZ/mode. Native walking and teleport itinerary use per-action opt-in. One pending request per reporter, at least five seconds between native calls, 45 seconds deadline and result lifetime 15 minutes after expiry. | Exercise no path, unavailable, cancellation, stale account/install and access expiry, plus same-UUID retry. Keep route calculation separate from movement execution. |
| ROUTE-TEXT | Parse world or section-coordinate walk, wait and teleport lines, preserve exact input on copy/save/download, record unknown directives and break legs at teleports. Unsupported input above 64 KiB or 1,024 lines fails. Estimate uses 5 units/s plus native waits and 15 seconds per teleport. | Walk 50 units with and without a 5-second wait, render transition and compare parsed waypoints. Check invalid scripts, private library and unsaved text survival on scope changes. Train-here, arbitrary stops, real gate costs and job-safe behavior remain. |


## History and statistics

**Entry.** History, character statistics, personal marks, Today and overlay session stats. Per-event scope, report order and account/installation ownership apply to all projections. [History API](docs/api.md#character-history) · [Statistics API](docs/api.md#character-statistics-history) · [Gold history](docs/api.md#gold-history)


| ID | Entry point | Reference behavior and required outcome | Sroster acceptance | Sroster state |
| --- | --- | --- | --- | --- |
| HISTORY-EVENT-TYPE | History / event type | The filter offers deaths, levels, attacks, GMs, uniques, drops, messages, bot/connection and alchemy. | Replay a labeled event of each supported type and isolate it using the API and browser; private chat requires its own encrypted path. | Partial · filters exist for supported source types. Private messages and unimplemented native events remain. |
| HISTORY-DATE-RANGES | History / date ranges | The event list has 24-hour, seven-day, 30-day and all-time options. | Check inclusion at the lower bound and paginate multiple equal-time events without repeats. | Partial · API supports all four ranges and stable cursor. Boundary/browser comparison remains. |
| HISTORY-ITEM-DROPS | History / item drops | Drops has All, Rare, Equipment and Party distribution views, an item search and five type filters. | Filter known drops by type, item name and model; preserve unclassified historical events. | Partial · synthetic equipment, rarity/category filters and native model payload verified previously. Natural and party loot remain. |
| HISTORY-PARTY-DISTRIBUTED-LOOT | History / party-distributed loot | Reference release notes describe showing the receiving member when a party assigns an item picked up by another character. | Reconcile a genuine distribution across two reporters and show the recipient only within the authorized scope. | Blocked · confirmed native source and cross-reporter attribution remain. |
| HISTORY-LEVEL-UPS | History / level ups | The table shows when each character attained a level and how long it took, with a missing duration on the first observation. | Level up twice and reconcile level and elapsed time. | Verified · fixture character and job increases in browser. Seven common live character increases matched within 90 seconds. Check any remaining differences during the same time window. |
| HISTORY-CHARACTER-AND-JOB-LEVELS | History / character and job levels | Level ups, Character and Job have 24-hour, seven-day, 30-day and all-time ranges. The initial level period was 30 days. | Isolate each progression and filter to a character without increases. | Partial · fixture level/job chronology available. Natural job level change remains. |
| HISTORY-GUILD-STORAGE | History / guild storage | The live reference asks a guild member to open storage in game. Its release notes describe items, gold and the observing character in History and the character’s Guild tab. | Distinguish never observed, unavailable, confirmed empty and populated stock. Compare visible reporters without combining independent owners. | Partial · scoped fixture storage, provenance and stale retention verified. Native populated comparison remains. |
| HISTORY-CARRIED-GOLD-CHANGES | History / carried gold changes | The reference has a Gold tab. Sroster stores character-scoped balance changes with their prior known balances. | Reconcile the Blade’s latest before/after amounts and filter out other characters. | Verified · own before/after observed balance collection and UI. |
| HISTORY-GOLD-TOTALS | History / gold totals | The Gold tab compares daily closing balances, displays today, yesterday, average and the selected period, and describes 30 days of five-minute observations. | Compare fixed positive, negative, zero and missing days. Verify one partial day and exclude today from the completed-day average. | Partial · carried series and personal deposit adjustment exist. Withdrawals and guild moves remain. |
| HISTORY-PERIOD-AND-DAY-START | History / period and day start | The reference offers 7, 14 and 30 days with a local start time to the minute. | Change all three periods and apply a 04:15 boundary. Check spring and autumn clock changes. | Verified · historical Sroster coverage for the stated slice. Use the dated audit result for environment and scope. |
| HISTORY-GROUP-GOLD | History / group gold | The Gold tab describes per-group totals. | Filter to a one-character personal group and restore Every character. Revoke a grant while the character still belongs to the group. | Verified · historical Sroster coverage for the stated slice. Use the dated audit result for environment and scope. |
| HISTORY-GOLD-TRANSFERS | History / gold transfers | The reference excludes personal and guild storage movements using phBot log evidence. | Record a deposit, withdrawal and purchase separately. Only the purchase should reduce net gold. | Partial · fixture-confirmed personal deposits. Natural deposits, withdrawals and guild attribution remain. |
| HISTORY-DAILY-SUMMARY | History / daily summary | Browsed yesterday’s empty state and today’s populated summary. The day controls disallow future days. | Navigate between two local dates and verify per-character gold, kills, deaths, botting duration and EXP. | Partial · measured totals and history UI available. Native same-window and adjusted gold verification remain. |


| ID | Entry point | Reference behavior and required outcome | Sroster acceptance | Sroster state |
| --- | --- | --- | --- | --- |
| STATS-STATISTICS-LIVE-HISTORY-EVENTS-DROPS | Statistics / Live, History, Events, Drops | Current details, graph ranges, marks, event search and item-type filters. | Reconcile values and filtered history with known telemetry. | Partial · stats, charts and filters implemented. Ping and source coverage remain. |
| STATS-STATISTICS-HISTORY-MARKS-MARK-NOW | Statistics / History → Marks → Mark now | The signed-in reference dialog accepts a name and describes a starting point for charts, events and drops. The Mark save button would persist a reference-account entry. | Save the same name for two selected Sroster characters, reopen its history link and check another player cannot use the link. | Verified · Sroster fixture creation, reload and authorization. Reference dialog observed only. |
| STATS-STATISTICS-EVENTS-AND-DROPS-SINCE-A-MARK | Statistics / events and drops since a mark | The reference dialog describes filtering both views. | Created a two-character mark in a three-character fixture. Earlier drops disappeared, two new in-scope drops appeared and an out-of-scope one stayed out. Deletion restored all five underlying drops. | Verified · exercised in Sroster. |
| STATS-STATISTICS-HISTORY-RANGES | Statistics / History ranges | The reference offers 6 h, 24 h, 7 days and 30 days. | Switched the live Blade between all four periods. The local API returned 72, 96, 84 and 120 windows, and the table distinguished missing periods from measured zeroes. | Verified · exercised in Sroster. |
| STATS-STATISTICS-EXP-PERCENT-AND-SP-PER-HOUR | Statistics / EXP % and SP per hour | Both rate charts are labeled in the reference. | Compute interval-weighted rates over measured seconds, skipping disconnected gaps and intervals crossing the period start. The API fixture gained 0.05 levels and 10 SP in 60 seconds, yielding 300% and 600 SP per hour. | Verified · Sroster aggregation and chart rendering. Reference sampling formula remains unknown. |
| STATS-STATISTICS-LEVEL-GOLD-AND-KILLS | Statistics / Level, Gold and Kills | The reference includes all three charts. | Plot latest measured level, retained carried gold and observed kill-counter gains with their time coverage. | Verified · exercised in Sroster. |
| STATS-STATISTICS-DROPS-RARE-DROPS-AND-DEATHS | Statistics / Drops, Rare drops and Deaths | Three event-count charts are labeled. | Compare a chart since a group mark to known event counts. Switching to the other synthetic reporter showed its one later drop. The live Blade rendered all eight supported series. | Verified · exercised in Sroster. |
| STATS-STATISTICS-PING | Statistics / Ping | A ninth chart is labeled Ping. | Verify the source and unit against phBot, then compare sampled latency and a reporting gap. | Open · reference control observed. Sroster implementation or verification remains. |


| ID | Measured output | Acceptance |
| --- | --- | --- |
| HISTORY-CURSOR | Newest event time and stable ID, optional character, range, kind/text filters and pagination. Use active account scopes on friend reads and retain owned history over installation changes. Native event IDs survive request retry. | Same-second duplicate/ordering and late callback cases, first report, reconnect, level and command state. Reference message types remain separate encrypted path. |
| HISTORY-MARKS | Private target/account/time boundary for a currently accessible character set. Exclude events already present when marked, late pre-boundary events and old report measurements. Deleting the mark preserves underlying history. | Use two marked reporters and an unrelated third. Verify same-second new event, future-dated prior event, wrong author, scope change, and statistical filtering. |
| STATS-BUCKETS | 6h/24h/7d/30d use 5 min/15 min/2 h/6 h buckets. EXP and SP rates need 60 measured seconds. Preserve unknown gaps, zero observed counts and marks. Eight supported series and remaining native Ping. | Reconcile fixture measured intervals, native XP%, SP, gold, kills, level, ordinary and rare drops, deaths and once Ping source is known, latency. |
| HISTORY-GOLD-AGGREGATION | First nonnegative balance per 5-minute UTC bucket, 30-day retention, 7/14/30 day views, IANA zone and adjustable local start time. Use observed closing balances, measured zeros and partial baselines. Today is outside completed-day averages. | Compare positive/negative/spend/zero/missing cases and a 04:15 day start across daylight-saving transitions, group row visibility and grant revocation. |
| HISTORY-GOLD-TRANSFER-RECONCILIATION | The adjusted series adds confirmed personal deposits with exact bank and wallet movement. Today and Daily summary use that series. Native withdrawal, guild movements, and storage-adjusted overlay accounting remain. | Validate exact same-account continuity, new log append and no historical replay across startup, rotation and reconnect. Reconcile all transfers against native observed balances before reporting net income. |


## Notes and notifications

**Entry.** Personal Notes and notification bell. Author owns text and reminders. A character link is scoped context. Use revisions and explicit reminder IDs. [Notes API](docs/api.md#personal-notes) · [Reminder contract](docs/api.md#note-reminders-and-notifications)


| ID | Entry point | Reference behavior and required outcome | Sroster acceptance | Sroster state |
| --- | --- | --- | --- | --- |
| NOTES-CREATE | Notes / create | Adding a title opens the editor. | Create a private note and read its initial revision. | Partial · frontend and API available. Reference exercised. Repeat the exact case in Sroster during final verification. |
| NOTES-EDIT-TEXT | Notes / edit text | Saving retained the title and body. | Reopen the note, edit its text, and reject a stale concurrent edit. | Partial · frontend and API available. Reference exercised. Repeat the exact case in Sroster during final verification. |
| NOTES-ADD-TASK | Notes / add task | Added a to-do to the note. | Save a named task and read it back with its identifier. | Partial · frontend and API available. Reference exercised. Repeat the exact case in Sroster during final verification. |
| NOTES-COMPLETE-TASK | Notes / complete task | A task has a completion control. | Mark the task complete, reopen and verify its saved state. | Verified · reference control observed and Sroster path previously exercised. |
| NOTES-LINK-CHARACTER | Notes / link character | The note editor retained the Blade selection. | Link the Blade, then verify a revoked character grant removes that link from subsequent reads. | Partial · frontend and API available. Reference exercised. Repeat the exact case in Sroster during final verification. |
| NOTES-PRIVACY | Notes / privacy | On 2026-11-30 the reference editor offered title, text, tasks, character links, reminders and completion. No recipient or note-sharing action appeared in the editor or list. The audit note was deleted. | Verify the author retains a personal note when the character grant changes and a friend cannot open it by ID. | Verified · two-browser author privacy, live removal of a revoked link and unsaved text preservation. |
| NOTES-MARK-DONE | Notes / mark done | The completed note appeared in Done. | Mark done and filter the list by completion status. | Partial · frontend and API available. Reference exercised. Repeat the exact case in Sroster during final verification. |
| NOTES-REOPEN | Notes / reopen | Switching the note back to open restored it to the open list. | Reopen a completed note, repeat both filters and verify task state survives. | Partial · frontend and API available. Reference exercised. Repeat the exact case in Sroster during final verification. |
| NOTES-SEARCH | Notes / search | The notes page offers text search. | Search title, body and task text and verify private notes from other users stay hidden. | Written · frontend and API support title, body and task matching. Final authorization and pagination check pending. |
| NOTES-CHARACTER-FILTER | Notes / character filter | The notes page offers a per-character filter. | Select one character, then revoke the underlying grant and repeat the same filter. | Partial · source checks available. Verify the current browser filter after revocation. |
| NOTES-DELETE | Notes / delete | Confirmed deletion removes the note from the list. | Verify obsolete revisions are rejected and deletion removes the note and its links. | Partial · frontend and API available. Reference exercised. Repeat the exact case in Sroster during final verification. |
| NOTES-CLOCK-REMINDER | Notes / clock reminder | The time trigger offers a local date and time. Reference help describes one bell notification. | Schedule one reminder across a local timezone boundary, restart and confirm it fires just once. | Written · once-only scheduler and notification route. Final time and restart check pending. |
| NOTES-LEVEL-REMINDER | Notes / level reminder | Reaches level requires a linked character. An already-reached threshold fires on its next update. | Report just below, at and above the target level, including duplicate reports. | Written · accepted report threshold check. Final boundary check pending. |
| NOTES-GOLD-REMINDER | Notes / gold reminder | Gold above requires a linked character. Reference help describes evaluation on the next update. | Report equal to and above the threshold and verify the exact crossing semantics. | Written · strict greater-than threshold. Final boundary check pending. |
| NOTES-DEATH-REMINDER | Notes / death reminder | Dies is offered as a distinct trigger. | Record a live-to-dead transition followed by a second dead report and expect one notification. | Written · transition source. Final repeat and scope check pending. |
| NOTES-DISCONNECT-REMINDER | Notes / disconnect reminder | Goes offline is offered as a distinct trigger. | Disconnect the fixture, verify the offline threshold and confirm reconnect does not repeat the reminder. | Partial · offline timer and armed state exist. Distinguish live game disconnect from reporter failure. |
| NOTES-BOT-STOP-REMINDER | Notes / bot-stop reminder | Bot stops is offered separately from disconnection. | Stop a running test bot while telemetry continues and deliver the reminder exactly once. | Verified · observed report and native command route covered. |


| ID | Delivery contract | Acceptance |
| --- | --- | --- |
| NOTES-LINK-AUTH | Link includes visible characters beyond the 24-hour roster. Link or filter disappears when grant ends while author’s draft and tasks remain private. | Try other author direct UUID, grant expiry while an editor and note are open, and stale concurrent edit/delete. |
| NOTES-BELL | Latest 100 visible reminder instances, unread count and idempotent mark-as-read. Time and offline scheduler checks independent of reports. Level ≥ threshold, gold strictly above, death transition, armed offline >90 seconds and bot-stop acknowledgement/transition. | Retest each exact threshold and dedupe, preserve fired/read state on unrelated edit, restore/restart once-only behavior and outbound mute/privacy. |


## Alerts and chat

**Entry.** Alerts, Console → Chat and the authenticated notifications bell. Subscribe per channel and event. Outbound delivery checks shared-character consent and access at dispatch. Chat content stays private to separately authorized channels and devices. [In-app alert API](docs/api.md#in-app-gameplay-alerts) · [Quiet hours](docs/api.md#quiet-hours) · [Discord delivery](docs/api.md#discord-alerts) · [Device push](docs/api.md#device-push-alerts)


| ID | Entry point | Reference behavior and required outcome | Sroster acceptance | Sroster state |
| --- | --- | --- | --- | --- |
| ALERT-ALERTS-DELIVERY | Alerts / delivery | In-app, per-device push and Discord webhook channels, each with delivery controls. | Verify a local test recipient for each transport and disable/revoke it. | Partial · in-app verified earlier. Discord and device push written with delivery checks deferred. |
| ALERT-ALERTS-RULES | Alerts / rules | Events include bot state, disconnection, death, nearby players and GMs, job enemies, level-ups, uniques, alchemy, stall sales and item watch words. | Replay labeled events and check routing, filtering and duplicate suppression. | Partial · typed rules feed all three delivery paths. Event source and matching gaps are listed individually. |
| ALERT-ALERTS-IN-THE-APP | Alerts / In the app | Enabled in the reference. Offers Send test alert. | Send a private in-app test, mark it read, disable the channel and check delivery refusal. | Verified · exercised in Sroster. |
| ALERT-ALERTS-PUSH | Alerts / Push | Turn on here enrolls a device. Test is disabled until enrollment. | Enroll two devices, test each with its browser backgrounded, confirm OS display and tap-through, remove one, then confirm the remaining device still receives an opted-in alert. Verify quiet hours, Safari Home Screen enrollment, expired providers, explicit sign-out and backup restore. | Written · encrypted device subscriptions, worker, service worker and browser controls with regressions. Provider and browser/OS acceptance deferred. |
| ALERT-ALERTS-DISCORD | Alerts / Discord | Add webhook is available. Delivery is disabled without a webhook. | With an isolated test channel, save a webhook and confirm it sends only after opt-in. Check test receipt, rate limits, quiet hours, revoked sharing, rotation, removal and recovery without replay. | Written · encrypted webhook, queue, UI, test receipts, scope and quiet hours. |
| ALERT-ALERTS-OFFLINE | Alerts / Offline | The bot stopped reporting. Help distinguishes this from a game disconnect. | After 90 seconds without a publisher report, send one alert and re-arm on reconnect. | Verified · historical Sroster coverage for the stated slice. Use the dated audit result for environment and scope. |
| ALERT-ALERTS-GAME-DISCONNECT | Alerts / Game disconnect | phBot lost the game-server connection. | Keep the publisher running, simulate a game disconnect, and deduplicate callbacks. | Verified · historical Sroster coverage for the stated slice. Use the dated audit result for environment and scope. |
| ALERT-ALERTS-BACK-IN-GAME | Alerts / Back in game | The game connection recovered. | Distinguish successful game login from the publisher reconnecting. | Verified · historical Sroster coverage for the stated slice. Use the dated audit result for environment and scope. |
| ALERT-ALERTS-UNCOMMANDED-STOP | Alerts / Uncommanded stop | Stops from SROverseer are excluded. | Compare a native stop with an acknowledged Sroster stop. | Verified · historical Sroster coverage for the stated slice. Use the dated audit result for environment and scope. |
| ALERT-ALERTS-NO-PROGRESS | Alerts / No progress | While botting, no EXP, SP, gold or kills for 10, 15, 20, 30 or 60 minutes. Tracing and dead characters are excluded. The reference selected 15. | Exercise every threshold on the same stream across owner and shared recipients. Check rearming on progress, game session change, stale reports and missing counters, and release of queued deliveries only while current. | Written · settings, detection, scoped routing and regressions. Final verification includes native tracing and kill counters. |
| ALERT-ALERTS-DEATH | Alerts / Death | Died is enabled. | Deduplicate a native death event in the private inbox. | Partial · typed callback and private receipt logic. Natural comparison remains. |
| ALERT-ALERTS-REPEATED-DEATHS | Alerts / Repeated deaths | Three deaths within 30 minutes. Enabled. | Receive a separate repeated-death receipt on the third qualifying event. | Partial · three-death rule and fixture deduplication. Native comparison remains. |
| ALERT-ALERTS-TRANSPORT-DEATH | Alerts / Transport death | Pet or transport died is enabled. | Compare the native transport death event with the character’s private receipt. | Partial · typed callback and rule. Native fixture comparison remains. |
| ALERT-ALERTS-LOGIN-QUEUE | Alerts / Login queue | Completion after at least one minute in the login queue. | Exercise below and above one minute. | Open · reference control observed. Sroster implementation or verification remains. |
| ALERT-ALERTS-NEARBY-GM | Alerts / Nearby GM | GM nearby is enabled. | Receive a scoped native GM sighting. | Partial · native event type and rule. Populated comparison remains. |
| ALERT-ALERTS-GM-MESSAGE | Alerts / GM message | GM message is enabled. | Verify the arrival indicator with test message metadata and the account privacy settings. | Open · reference control observed. Sroster implementation or verification remains. |
| ALERT-ALERTS-PRIVATE-MESSAGE | Alerts / Private message | Private message is enabled. | Notify the intended owner without disclosing private chat to public shares. | Open · reference control observed. Sroster implementation or verification remains. |
| ALERT-ALERTS-PLAYER-ATTACK | Alerts / Player attack | Attacked by a player is enabled. | Receive the character-scoped native event. | Partial · native event type and rule. Natural comparison remains. |
| ALERT-ALERTS-NEARBY-HUNTER | Alerts / Nearby hunter | Hunter nearby is disabled by default. | Enable it and check a native hunter sighting. | Verified · synthetic native event and persisted browser preference. Natural sighting pending. |
| ALERT-ALERTS-NEARBY-THIEF | Alerts / Nearby thief | Thief nearby is disabled by default. | Enable it and check a native thief sighting. | Verified · synthetic native event. Natural sighting pending. |
| ALERT-ALERTS-LEVEL-UP | Alerts / Level up | Level up is enabled. | Deliver one receipt for an accepted level increase on the correct character. | Partial · accepted progress increase and typed receipt. Natural alert verification remains. |
| ALERT-ALERTS-UNIQUE | Alerts / Unique | Unique spawned is enabled. | Receive the named unique from a fixture event. | Partial · native event type and rule. Matching named event remains. |
| ALERT-ALERTS-ALCHEMY | Alerts / Alchemy | Alchemy finished is disabled by default. | Turn it on, publish a completed alchemy event and check its recipient. | Partial · typed event and optional rule exist. Natural completion remains. |
| ALERT-ALERTS-STALL-SALE | Alerts / Stall sale | Item, buyer and price come from the bot log. | Verify a synthetic sale at the correct quantity and price. | Open · reference control observed. Sroster implementation or verification remains. |
| ALERT-ALERTS-EXPIRING-PREMIUM-OR-VIP | Alerts / Expiring Premium or VIP | Reference describes alerts at under three days and under one day of the in-game entitlement. | Capture both thresholds once each. These are gameplay timers. | Open · reference control observed. Sroster implementation or verification remains. |
| ALERT-ALERTS-RARE-DROPS | Alerts / Rare drops | Equipment drops can be limited to rare seal grades. | Match a native rare equipment drop and its name. | Partial · typed rare event and rule exist. Native item rarity comparison remains. |
| ALERT-ALERTS-WATCH-WORDS | Alerts / Watch words | The watch list accepts matching names from loot, purchases or trades. | With a fixture inventory, match an added word once and remove it. | Open · reference control observed. Sroster implementation or verification remains. |
| ALERT-ALERTS-SHARED-CHARACTERS | Alerts / Shared characters | Their alerts too is disabled by default. | Enable for a friend, check delivery, revoke access and verify the open inbox loses the entry. | Partial · written dispatch-time authorization for both outbound queues. Verify access loss before dispatch and no delivery without shared-character opt-in. |
| ALERT-ALERTS-QUIET-HOURS | Alerts / Quiet hours | From and to use the user's timezone. In-app history remains visible while phone and Discord delivery pause. | Exercise a window spanning midnight and a daylight-saving transition. | Written · timezone policy applied to Discord and device push. Final transport and DST checks remain. |
| ALERT-ALERTS-WEAPONS-DROPS | Alerts / Weapons drops | Equipment category switch is disabled by default. | Enable and match a fixture item in this category without matching the others. | Open · reference control observed. Sroster implementation or verification remains. |
| ALERT-ALERTS-ARMOR-DROPS | Alerts / Armor drops | Equipment category switch is disabled by default. | Enable and match a fixture item in this category without matching the others. | Open · reference control observed. Sroster implementation or verification remains. |
| ALERT-ALERTS-SHIELDS-DROPS | Alerts / Shields drops | Equipment category switch is disabled by default. | Enable and match a fixture item in this category without matching the others. | Open · reference control observed. Sroster implementation or verification remains. |
| ALERT-ALERTS-ACCESSORIES-DROPS | Alerts / Accessories drops | Equipment category switch is disabled by default. | Enable and match a fixture item in this category without matching the others. | Open · reference control observed. Sroster implementation or verification remains. |
| ALERT-QUIET-HOURS-DIED-EXCEPTION | Quiet hours / Died exception | Separate exception switch is disabled while quiet hours are off. | Send this isolated event during quiet hours with the exception off and on. | Written · exception feeds Discord and device push. Verify both outbound transports in final pass. |
| ALERT-QUIET-HOURS-DISCONNECTED-FROM-THE-GAME-EXCEPTION | Quiet hours / Disconnected from the game exception | Separate exception switch is disabled while quiet hours are off. | Send this isolated event during quiet hours with the exception off and on. | Written · exception feeds Discord and device push. Verify both outbound transports in final pass. |
| ALERT-QUIET-HOURS-GM-NEARBY-EXCEPTION | Quiet hours / GM nearby exception | Separate exception switch is disabled while quiet hours are off. | Send this isolated event during quiet hours with the exception off and on. | Written · exception feeds Discord and device push. Verify both outbound transports in final pass. |
| ALERT-QUIET-HOURS-GM-MESSAGE-EXCEPTION | Quiet hours / GM message exception | Separate exception switch is disabled while quiet hours are off. | Send this isolated event during quiet hours with the exception off and on. | Partial · settings and outbound policy written. Native GM-message source remains. |
| ALERT-QUIET-HOURS-ATTACKED-BY-A-PLAYER-EXCEPTION | Quiet hours / Attacked by a player exception | Separate exception switch is disabled while quiet hours are off. | Send this isolated event during quiet hours with the exception off and on. | Written · exception feeds Discord and device push. Verify both outbound transports in final pass. |
| ALERT-QUIET-HOURS-UNIQUE-SPAWNED-EXCEPTION | Quiet hours / Unique spawned exception | Separate exception switch is disabled while quiet hours are off. | Send this isolated event during quiet hours with the exception off and on. | Written · exception feeds Discord and device push. Verify both outbound transports in final pass. |
| ALERT-QUIET-HOURS-REMINDERS-EXCEPTION | Quiet hours / Reminders exception | Separate exception switch is disabled while quiet hours are off. | Send this isolated event during quiet hours with the exception off and on. | Written · exception feeds Discord and device push. Verify both outbound transports in final pass. |
| ALERT-ALERTS-QUIET-HOURS-POLICY | Alerts / quiet hours | Quiet hours, per-event exceptions, shared-character alerts and recent alerts are exposed. | Test local time rollover, a daylight-saving repeat, an allowed exception and a revoked share. Confirm muted events do not reappear after the window. | Written · timezone policy, editor, API and both outbound integrations. Final trigger, browser and recovery checks remain. |


| ID | Entry point | Reference behavior and required outcome | Sroster acceptance | Sroster state |
| --- | --- | --- | --- | --- |
| CHAT-CHANNELS | Chat / channels | The signed-in Console → Chat → Tabs menu exposed 14 category choices in the unpaired account. Reporter tabs are separate. See `UI-CONSOLE-CHAT-FILTERS` for the exact labels. The earlier audit counted 15 tabs and mentioned block. Block remains a historical observation outside the recorded menu. | Match each native type to its observed category. Use synthetic encrypted chat to verify private views and confirm public links and unauthorized readers cannot retrieve it. | Partial · owner playback, native-type filters and scoped sending written. Mapping native types to the reference categories, paired UI behavior and final checks remain. |


| ID | Product contract | Acceptance and state |
| --- | --- | --- |
| ALERT-QUIET-CROSS-TRANSPORT | Daily time zone window wraps midnight, start inclusive and end exclusive. In-app receipts remain readable. External channels apply supported opt-outs and seven defined exceptions. Suppressed events do not replay after quiet hours. | Test positive, negative, both DST transitions and grant loss. Policy and both outbound transports written. |
| ALERT-DEVICE-PUSH | Enroll after explicit browser permission. Show per-device labels, this-browser state, remove and generic test. Re-enrollment under the same account updates the existing device. Explicit browser logout or switching invalidates this device; natural session expiry allows background delivery. Expired provider endpoints are removed and VAPID rotation requires enrollment again. | Two independent browsers, denied permission, closed tab/background event, expired subscription, quiet window, explicit logout, natural session expiry, rotation and removal. Verify enrolled secrets are absent from reads, exports and backups. Browser/UI/API written. |
| ALERT-DEVICE-PUSH-QUEUE | Check each recipient’s current event rule, shared access, reminder ownership and quiet hours at dispatch. A device test is generic, bypasses quiet hours and is limited to one per 30 seconds. Store provider acceptance separately from device display. Retry explicit rate limits within the delivery window and record ambiguous outcomes as unconfirmed. | In a fixture, remove a device while queued and revoke shared access before claim. Exercise a muted event, an allowed exception, the second device, rate limits and an ambiguous provider response. Then use a real device to verify background display and authorized tap-through. Written. |
| ALERT-DISCORD-SCOPE | Save encrypted official HTTPS webhook, enable, send explicit test, view delivery state and rotate or remove. Only event label, character name, server and allowed app link reach a gameplay notice. Reminders carry a generic link. | Use disposable consenting channel. Verify quiet windows, grant expiry, invalid/rotated endpoint, deferred rate limit, unconfirmed ambiguous outcome and backup withholding webhook/queue. Written. |
| CHAT-KEY | Reference Connect phBot exposes an end-to-end key paired between adapter and authorized browser. Plan keys, ciphertext, trust, re-pairing, rotation and missing-key behavior while keeping plaintext off unrelated server surfaces. | Use known synthetic content and two devices. Check removed/unpaired recipient, invalid ciphertext, wrong key, scoped ciphertext and post-rotation behavior. Written · receiver, native sealing, browser key storage, WebSocket refresh, local decryption and regressions. Final browser and embedded Python qualification pending. |
| CHAT-CHANNEL-ACCESS | `UI-CONSOLE-CHAT-FILTERS` records the observed category menu. The unpaired Console also showed Unique announcements separately from encrypted chat. Native type mapping, enabled sending channels, paired controls and any Block action require their own evidence. | Replay one fixture per supported channel and destination. Verify sender/recipient, locked view, per-character filter, blocked inputs, cross-owner isolation and read-only/public exclusions. Partial. |
| CHAT-SEND | Use explicit channel, target and live exact character with native send capability. Preserve tracked send result through retry and revocation. | Use synthetic or consenting test recipients. Test empty/oversized content, unsupported channel, withheld native send, retry exactly once and no leaked plaintext in receipts. Written · scoped queue, native dispatch, browser composition, receipts and regressions. Final browser and live phBot checks remain. |


## Stalls, market, trade and overlays

**Entry.** Character Economy/Stall/Trade, anonymous Market and Stream overlay owner editor. Active stall consent is independent of private stock. Broadcast has explicit owner selections and separate capabilities. [Market and stall contract](docs/api.md#stalls-and-the-public-market) · [Overlay API](docs/api.md#stream-overlays)


| ID | Entry point | Reference behavior and required outcome | Sroster acceptance | Sroster state |
| --- | --- | --- | --- | --- |
| MARKET-SERVER-AND-AVAILABILITY | Market / server and availability | Server selector showed Legion. The market reported that there was no open listed stall on this server. | Switch between servers with different published stalls, including an empty server. | Partial · public multi-server synthetic stock and withdrawal verified. Native and populated reference evidence remain. |
| MARKET-ITEM-AND-CATEGORY | Market / item and category | Search, All, Weapons, Armor, Shields, Accessories and Other. | Search a known item and verify each category over owner-published stock. | Partial · filters verified against synthetic stock. Populated reference match remains. |
| MARKET-ORDERING | Market / ordering | The sort menu offered Cheapest, Dearest and By name. | Publish three priced test items and verify all three orders. | Partial · synthetic ordering and pagination verified. Populated reference order remains. |


| ID | Entry point | Reference behavior and required outcome | Sroster acceptance | Sroster state |
| --- | --- | --- | --- | --- |
| ECONOMY-STALL | Economy / Stall | Listings with slot, quantity, price and opt-in market publication. | Publish and retract a fixture stall; verify public fields. | Partial · synthetic public/private publication verified. Native stall-stock source remains. |
| ECONOMY-STALL-INVENTORY-FILTER-AND-CONSIGNMENT | Stall / Inventory, Filter and Consignment | Stock selection, item search, consignment price and state. | Reconcile fixture inventory and listing state. | Open · reference control observed. Sroster implementation or verification remains. |
| ECONOMY-STALL-SALES-AND-OPTIONS | Stall / Sales and Options | Sales view and automation for opening, restocking and greeting. | Exercise a test sale and match its history. | Open · reference control observed. Sroster implementation or verification remains. |
| ECONOMY-TRADE-LOOP-ITEMS-AND-OPTIONS | Trade / Loop, Items and Options | Ordered runs with towns, transport, purchase mode and script, plus a purchase table and loop options. See `UI-TRADE-LOOP` through `UI-TRADE-OPTIONS` for observed choices. | Verify route order, native script selection and item quantities on an isolated profile, including save, backup, reread and reverting to the previous revision. | Open · reference editor inspected. Native storage and write mapping remain. |
| ECONOMY-TRADE-RUN-CONTROL | Trade / Loop / Start and Stop | Start and Stop apply to the configured auto-trade loop. Use the native phBot API and retain the last observed trading indicator independently from botting. | Change profile between preview and claim and between claim and native call. Compare both directions, a rejected command and an older phBot build without a trading state. | Written · private Trade panel, scoped start/stop commands, publisher and regressions. Live qualification remains. [phBot auto trade API](https://plugins.phbot.org/phbot-api/botting) |
| ECONOMY-TRADE-CARGO | Trade / Cargo | Sroster brings the existing private Job pouch and Transport snapshots into the context of a trade loop, with job level and EXP when reported. | Compare both container timestamps and slot tables to Inventory, including empty and unavailable observations, refresh, read-only friend and access revoked while open. | Written · uses the existing private container contract. Final browser and populated native comparison remain. |


| ID | Entry point | Reference behavior and required outcome | Sroster acceptance | Sroster state |
| --- | --- | --- | --- | --- |
| OVERLAY-PRIVATE-SELECTION | Overlay / private selection | The reference offers a checkbox for each of the six characters. | A newly provisioned owner publishes nothing until selecting their own character and issuing a link. | Verified · reference control observed and Sroster path previously exercised. |
| OVERLAY-OBS-SOURCE | Overlay / OBS source | The reference describes a transparent 460×900 browser source with additional height for multiple characters. | Open the anonymous source and verify transparent document and body backgrounds. | Partial · transparent browser source exercised. Real OBS verification remains. |
| OVERLAY-SEPARATE-DROPS-SOURCE | Overlay / separate drops source | A switch separates the drop alert from the character panel. | Open both addresses and verify the drops credential cannot expose panel stats. | Verified · reference control observed and Sroster path previously exercised. |
| OVERLAY-PLACEMENT | Overlay / placement | The four corner choices are top left, top right, bottom left and bottom right. | Save bottom right and check the public source's alignment. | Verified · reference control observed and Sroster path previously exercised. |
| OVERLAY-HIDDEN-NAMES | Overlay / hidden names | The character-name toggle is independent of the stats. | Verify the server response and rendered source contain only per-overlay aliases. | Verified · reference control observed and Sroster path previously exercised. |
| OVERLAY-LEVEL-AND-EXP | Overlay / level and EXP | The reference offers level and EXP on each panel. | Turn the pair on and off and compare against private telemetry. | Verified · reference control observed and Sroster path previously exercised. |
| OVERLAY-HP-AND-MP | Overlay / HP and MP | Health and mana are controlled together. | Compare both meters and their maximums with a selected reporter. | Verified · reference control observed and Sroster path previously exercised. |
| OVERLAY-JOB | Overlay / job | Job level, EXP and nickname are a separate option. | Enable job fields with a consenting character and verify they are withheld when disabled. | Verified · scoped field/name projection tested. Natural job sample comparison remains. |
| OVERLAY-SESSION | Overlay / session | The reference offers session EXP, gold, kills, deaths and drops with a reset action. | Reset while an event is in flight and verify each total independently. | Partial · counters and reset implemented. Storage-adjusted gold remains. |
| OVERLAY-DROP-CARDS | Overlay / drop cards | Cards can be shown independently of character panels. There are rare-drop and blue-item test actions. | Verify real and sample card display, attributes, disappearance and source isolation. | Partial · synthetic projection and preview samples passed. Native attributes and art remain. |
| OVERLAY-SAMPLE-CHARACTERS | Overlay / sample characters | The preview offers 20-second sample characters. | Verify samples expire automatically without changing live character data. | Verified · historical Sroster coverage for the stated slice. Use the dated audit result for environment and scope. |
| OVERLAY-RARITY-FILTER | Overlay / rarity filter | Rares only, rares and blues, or every drop. | Verify each filter with separately identified ordinary, rare and blue items. | Open · independent ordinary, rare and blue selection needs source metadata and settings. |
| OVERLAY-LIFETIME | Overlay / lifetime | A card can pop up temporarily or remain among the latest drops. Temporary choices are 5, 8, 12 and 20 seconds. | Check each expiration boundary, persistent stacking and a session reset. | Verified · both Sroster lifetime modes and time windows exercised in fixtures. Repeat in a real OBS source. |
| OVERLAY-LOOK | Overlay / look | The panel offers dark and light looks. | Compare the saved choice in the preview and the OBS source. | Verified · historical Sroster coverage for the stated slice. Use the dated audit result for environment and scope. |
| OVERLAY-SCALE | Overlay / scale | The panel offers 75%, 100%, 125% and 150%. | Measure each size and check all four corner placements. | Verified · historical Sroster coverage for the stated slice. Use the dated audit result for environment and scope. |
| OVERLAY-LINK-ROTATION-AND-REVOCATION | Overlay / link rotation and revocation | The reference offers a new address that invalidates the old one. | Rotate or revoke while the old sources stay open and confirm their data disappears. | Verified · rotation in the API and revocation in an open Sroster source. |
| OVERLAY-DROPS-AND-LINKS | Overlay / drops and links | Test-drop and sample-character controls, drop rarity, duration, panel theme/scale, new session and link rotation. | Use synthetic drops; verify stacking, expiry, reset and revocation of the previous URL. | Partial · duration, samples, reset and scoped sources. Native cards, rarity and OBS remain. |


| ID | Projection and lifecycle | Acceptance |
| --- | --- | --- |
| MARKET-STOCK | Full valid open stall replaces prior snapshot. Closed or stale market removes listings. Public endpoint uses no more than 256 unique native slots, integer quantity and currency, current base and stall timestamps within 90 seconds, positive consent and active publisher. | Anonymous cross-server browse, five categories plus All, orders, filter pagination, stock disappearance, disabled plugin and restore. Reconcile native populated stock and independent private search. |
| OVERLAY-SCOPE | Initial selection empty. Owner selects ordered owned characters, aliases or names, independent visible measurements and four corners. Read-only audience uses public fragment capability with optional split drops URL. | Measure actual OBS transparency at 460×900 and with multiple panels. Validate scale/theme, hidden names/job nickname and cross-source field restrictions. |
| OVERLAY-SESSION-CARD-TIMING | Session reset covers timing and earlier same-second events. Timed cards 5/8/12/20 s plus old 15-second config. Persistent keeps eight latest qualifying cards. Sample characters and cards disappear at 20 seconds and exist only on private preview. | Boundary clocks, natural and fixture rare/blue items, samples excluded from counts/history, independent drop/panel source, latest retained card and session reset while event is in flight. |
| OVERLAY-LINKS | Issue or rotate one-time source URLs, revoke both, invalidate on split-mode change or empty selection. Recovered database does not reactivate stale sources. | Keep all old sources open while rotating/revoking. Verify next read and on-screen removal, no credentials in path or logs, and restore follow-up. |


## Character configuration and native settings

**Entry.** Character sidebar in the live reference. The opened subpanels use the selected character, active profile and synchronized native configuration. Treat the native tab/group and field label as observed facts. Derive validation, allowed writes and dependencies from supported native evidence, using disposable profiles for complete read/edit/reload/restoration behavior. [Reference subpanels](PLAN.md#character-subpanels) · [Individual native control evidence](PLAN.md#individual-phbot-settings-observed-on-the-blade) · [Saved protection API](docs/api.md#saved-protection-settings)


| ID | Entry point | Reference behavior and required outcome | Sroster acceptance | Sroster state |
| --- | --- | --- | --- | --- |
| CONFIG-TRAINING-AREA-TRAINING | Training area / Training | Area creation, current position, radius and pick radius controls. | Round-trip a temporary area on an isolated profile. | Open · reference control observed. Sroster implementation or verification remains. |
| CONFIG-TRAINING-AREA-RADIUS | Training area / Radius | The Blade’s active Overnight camp showed a 35-unit radius and a separate 30-unit pickup radius. | Require explicit radius permission for this character. Change 35 to 36, observe a fresh native report, then restore 35. Keep the pickup radius and party controls intact. | Verified · historical Sroster coverage for the stated slice. Use the dated audit result for environment and scope. |
| CONFIG-TRAINING-AREA-CONDITIONS | Training area / Conditions | Add-condition control for an area. | Check a matching and nonmatching area condition. | Open · reference control observed. Sroster implementation or verification remains. |
| CONFIG-TRAINING-AREA-COLLISION | Training area / Collision | Collision detection, obstacle and drop navigation, and location exclusions. | Compare configuration round-trip with the native profile. | Open · reference control observed. Sroster implementation or verification remains. |
| CONFIG-TRAINING-AREA-OPTIONS | Training area / Options | Movement, event objects, equipment and repair options. | Read and round-trip one reversible option per group. | Open · reference control observed. Sroster implementation or verification remains. |
| CONFIG-TRAINING-AREA-SCRIPT | Training area / Script | Town script continuation, failure behavior, avoidance and walk delay. | Verify a harmless script setting using an isolated profile. | Open · reference control observed. Sroster implementation or verification remains. |
| CONFIG-TRAINING-AREA-FLOWERS | Training area / Flowers | Summon setting and editor. | Save, read and restore a sample configuration. | Open · reference control observed. Sroster implementation or verification remains. |
| CONFIG-ATTACK-ATTACK | Attack / Attack | Ordered attack list, filters, skill priority and target preferences. | Reorder fixture skills and verify the persisted order. | Open · reference control observed. Sroster implementation or verification remains. |
| CONFIG-ATTACK-BUFFS | Attack / Buffs | Ordered buffs, attack-time buffing and spirit choices. | Verify a test buff configuration and its ordering. | Open · reference control observed. Sroster implementation or verification remains. |
| CONFIG-ATTACK-PARTY-AND-PARTY-OPTIONS | Attack / Party and Party Options | Targeted party buffs and nearby-player rules. | Compare per-player rules and fallback behavior. | Open · reference control observed. Sroster implementation or verification remains. |
| CONFIG-ATTACK-RESURRECT | Attack / Resurrect | Ordered skills, party selection, retry limits and name-pattern list. | Verify a saved test rule and retry bound. | Open · reference control observed. Sroster implementation or verification remains. |
| CONFIG-ATTACK-HEALING | Attack / Healing | Party, group and self HP/MP thresholds with ordered healing skills. | Validate threshold boundaries and skill ordering against fixture data. | Open · reference control observed. Sroster implementation or verification remains. |
| CONFIG-ATTACK-LURE | Attack / Lure | Walk/cast steps and stop conditions. | Read and save a harmless test sequence. | Open · reference control observed. Sroster implementation or verification remains. |
| CONFIG-PROTECTION-POTIONS-AND-SOCKETS | Protection / Potions and Sockets | HP/MP items, grains, pills, pet healing and socket stone options. | Round-trip distinct HP and MP thresholds and slot choices. | Open · reference control observed. Sroster implementation or verification remains. |
| CONFIG-PROTECTION-RETURN-AND-PET-RETURN | Protection / Return and Pet Return | Character and pet supply, status and threshold return conditions. | Test boundary values with simulated events. | Open · reference control observed. Sroster implementation or verification remains. |
| CONFIG-PROTECTION-BERSERK-AND-DEVIL-S-SPIRIT | Protection / Berserk and Devil’s Spirit | Trigger conditions include readiness, monster counts and types. | Check independent trigger configuration without consuming live items. | Open · reference control observed. Sroster implementation or verification remains. |
| CONFIG-PROTECTION-MONSTER-PREFERENCES | Protection / Monster Preferences | Ordered monster ID, name and preference records. | Change a test ordering and inspect the resulting list. | Open · reference control observed. Sroster implementation or verification remains. |
| CONFIG-PROTECTION-SCROLLS-STAT-POINTS-AND-MISC | Protection / Scrolls, Stat Points and Misc. | Consumable mappings, point allocation, death and transport settings. | Verify distinct saved values and never consume live resources in a settings test. | Open · reference control observed. Sroster implementation or verification remains. |
| CONFIG-TOWN-BUY | Town / Buy | Item search, quantity, item level, activation level, once and buy flags. | Create and reload a test shopping rule. | Open · reference control observed. Sroster implementation or verification remains. |
| CONFIG-TOWN-OPTIONS | Town / Options | Guild storage, full bags, script and excess-supply behavior. | Verify saved options against a test profile. | Open · reference control observed. Sroster implementation or verification remains. |
| CONFIG-PICK-FILTER-MAIN-AND-EZ | Pick filter / main and EZ | Name or ID search, categories, multi-select, context actions and pick/pet/sell/store flags. | Apply an action to two fixture item IDs and verify untouched rows. | Open · reference control observed. Sroster implementation or verification remains. |
| CONFIG-PICK-FILTER-OPTIONS-STORE-GOLD-DISMANTLE | Pick filter / Options, Store Gold, Dismantle | Pet pickup, ownership filters, gold balances and item classes. | Test independent configuration storage and threshold boundaries. | Open · reference control observed. Sroster implementation or verification remains. |
| CONFIG-CONDITIONS-LIST-BUILDER-AND-OPTIONS | Conditions / list, builder and options | All-of predicates, ordered actions and execution during scripts. | Construct a fixture condition and evaluate both outcomes. | Open · reference control observed. Sroster implementation or verification remains. |
| CONFIG-AUTO-CONFIGURE | Auto configure | Profile selection, restore, per-town-loop configuration and shared locale filter. | Restore a disposable profile and verify other profiles are unaffected. | Open · reference control observed. Sroster implementation or verification remains. |
| CONFIG-BOT-NOTIFICATIONS | Bot notifications | Per-event notifications, log categories and chat/log preferences. | Replay each fixture type and confirm its selected output. | Open · reference control observed. Sroster implementation or verification remains. |
| CONFIG-SOCIAL-PARTY | Social / Party | Roster with player, guild, level, HP/MP, location and per-member actions. | Compare all six members and their state against the game party, including unspawned member positions. Check stale observation and current grant revocation. | Partial · scoped party read and Overview roster written. Per-member actions and live comparison remain. |
| CONFIG-SOCIAL-PARTY-OPTIONS-AND-MATCHING | Social / Party options and Matching | Invite/accept lists, matching title and name filters, and block-list controls. | Use fixture invite/matching events to verify list rules. | Open · reference control observed. Sroster implementation or verification remains. |
| CONFIG-SOCIAL-TAXI-TAXI-OPTIONS-AND-FORGOTTEN-WORLD | Social / Taxi, Taxi Options and Forgotten World | Taxi panel, expiry behavior, messages and summon acceptance. | Exercise the taxi lifecycle and summon preference with a test party. | Open · reference control observed. Sroster implementation or verification remains. |
| CONFIG-SOCIAL-UNION-PARTY | Social / Union party | Union invites, roster rules and party mode. | Round-trip the invite list and distribution setting. | Open · reference control observed. Sroster implementation or verification remains. |
| CONFIG-SOCIAL-PLAYERS | Social / Players | Nearby player gear, trace target, combat, buff and pickup behavior. | Verify visibility and selection of a fixture player. | Partial · scoped Nearby players selector and trace written. Gear and other settings remain open. |
| CONFIG-SOCIAL-GUILD | Social / Guild | Member level, type, online status and location, donation and invitation controls. | Validate the member and guild-union roster against a fixture, compare authority flags, and exercise simulator-only write permissions. | Partial · scoped members and allied guilds read written. Authority labels, invitations, donation and live validation remain. |
| CONFIG-SOCIAL-ACADEMY | Social / Academy | Academy, invite rules and matching settings for apprentices and assistants. | Test empty and unavailable observations, compare an enrolled fixture, and confirm native type labels and invite rules. | Partial · scoped academy member read written. Named roles, matching and invite writes remain. |
| CONFIG-ALCHEMY-GEAR-AND-PLUS | Alchemy / Gear and Plus | Item selection, stop level, delay, powder and stone thresholds, fail/stop behavior and native queue actions. No eligible unequipped gear was shown on the Blade. | Use eligible disposable gear and verify exact slots, disabled and enabled thresholds, stale and moved gear, native rejection, request retry, queue scope and destructive confirmation. | Partial · Plus form, documented native commands, scoped receipts and queue written. Native threshold encodings, unlimited attempts, the show-every-item option and live checks remain. [phBot Alchemy API](https://plugins.phbot.org/phbot-api/alchemy) |
| CONFIG-ALCHEMY-ATTRIBUTE-ALCHEMIC-DISMANTLE-DISJOINT-UPGRADE-AND-JOB-BLUES | Alchemy / Attribute, Alchemic, Dismantle, Disjoint, Upgrade and Job Blues | Opened six distinct modes. Execution needs mode-specific items. | Reproduce each mode with suitable fixture items; verify failure and history paths. | Open · reference control observed. Sroster implementation or verification remains. |
| CONFIG-ALCHEMY-HISTORY | Alchemy / Gear summary and History | Gear shows a 24-hour summary. History offers 24 hours, 7 days and 30 days and describes each elixir or stone used. | Compare successful and failed fixture attempts, same-timestamp ordering, deduplication, scope and period limits. Preserve completion alerts separately. | Partial · native elixir attempts, exact paginated results and 24-hour summary written. Stone results and live qualification remain. [phBot Alchemy API](https://plugins.phbot.org/phbot-api/alchemy) |
| CONFIG-MASTERIES | Masteries | Native levels, learned skills, skill series and saved automation for the active profile. Gap offers 0–9. Masteries and skills have separate ordered auto-level lists. | Test order, add/remove, clearing each queue independently and gap with a disposable profile. Compare saved and in-game values, unlearned books, exact names, stale revision, concurrent phBot save and interrupted restoration. | Partial · levels, learned skills, configured game catalog and scoped automation editor written. Tree context menus, bulk series selection and live phBot write qualification remain. [phBot Mastery guide](https://guide.phbot.org/phbot/mastery) |
| CONFIG-QUEST-ACTIVE-ALL-AND-OPTIONS | Quest / Active, All and Options | Active displays quest state, name, NPC, monster and ID. The full catalog has distinct search and automation controls, and phBot documents active quests separately. | Match quest IDs between the catalog and active list and test completion policy. Check incomplete, objectives complete, complete, unknown and empty through the direct API and browser. | Partial · active quest report and scoped browser table written. NPC names currently require a matching nearby model. Full catalog and automation settings remain. [phBot active quests API](https://plugins.phbot.org/phbot-api/quests) |
| CONFIG-PET-ATTACK-PET | Pet / Attack Pet | Summoned state, HP and summon, revival and fallback behavior. | Use an attack pet fixture to verify health, death, disappearance and settings. | Partial · active attack or wolf observations and Overview state written. Summon, revival and protection configuration remain. [phBot Pets API](https://plugins.phbot.org/phbot-api/pets) |
| CONFIG-PET-TRANSPORT-PICK-AND-FELLOW | Pet / Transport, Pick and Fellow | Transport and horse status, pick-pet inventory and fellow status, skills and growth settings. | Verify the Blade's pick-pet inventory, absent and available states, mount status and fellow skills separately. | Partial · native categories, available stats, mount observation and the existing transport and pickup inventory contracts exposed. Fellow skill and growth settings and final checks remain. [phBot Pets API](https://plugins.phbot.org/phbot-api/pets) |

### Editable settings contract

Implement a typed catalog driving both the API and UI. Group fields by native panel and profile. Ask phBot for selected values and apply only individually supported keys or explicit list operations. Keep the native configuration file and account details private. A current Read grant can view allowed fields. Apply requires an unlocked owner or gameplay friend, current capability, exact owner/installation/account/server/name/profile, CSRF and a revision or observation from that context. Reject a stale change before dispatch and repeat the checks on the phBot event thread.

Every edit needs a completion receipt, a reread proving the selected value, and a confirmed restoration path for native verification. Test concurrent writers, interrupted saves, rejected native calls, retry idempotency, malformed/out-of-range values, ordered lists and old plugins. Use a disposable profile and check the native window saves and reloads the edited profile before comparing fields. Elsewhere the documented scoped training-radius setter already provides a narrow, verified example. Defaults and units in the reference remain unknown unless a field below has a typed mapping or the dated audit records an explicit value.

### Native setting acceptance fixtures

Use the corresponding fixture for each labeled control. Change only the intended option and compare result with a control encounter. For numeric fields test just below, at and just above the threshold. For lists and conditional panels test reordering, removal, unavailable inputs and dependency switches. Existing saved-read matches cover reading only. The whole settings editor remains open outside features explicitly called out.

| Fixture ID | Fixture | Behavior to verify |
| --- | --- | --- |
| FIXTURE-POTION-USE | Potion use | Vary the resource, percentage and cooldown on a disposable character. Check the chosen item and use time. |
| FIXTURE-SOCKET-ACTIVATION | Socket activation | Equip a fixture socket and vary its trigger. Check that only the configured socket activates. |
| FIXTURE-RETURN-CONDITION | Return condition | Replay telemetry on both sides of the configured condition. Check the resulting return, stop or disconnect decision. |
| FIXTURE-PET-RETURN-CONDITION | Pet return condition | Vary supplies and state for the relevant pet or transport. Check whether the fixture requests a return. |
| FIXTURE-BERSERK-ACTIVATION | Berserk activation | Replay the selected monster type, count or script state and a control encounter. Check the activation decision. |
| FIXTURE-TARGET-SELECTION | Target selection | Offer eligible and ineligible fixture targets and compare the selected target or skill order. |
| FIXTURE-SPIRIT-ACTIVATION | Spirit activation | Replay the specified encounter with spirit available and unavailable. Compare the activation decision. |
| FIXTURE-SCROLL-USE | Scroll use | Give the fixture the listed scroll and vary botting/tracing state. Verify the exact consumption decision. |
| FIXTURE-POINT-ALLOCATION | Point allocation | Feed a fixture unspent stat points and check the allocation policy and remaining balance. |
| FIXTURE-PROTECTION-DECISION | Protection decision | Trigger the named condition in a disposable profile and inspect the resulting native action. |
| FIXTURE-BUFF-SELECTION | Buff selection | Vary active buffs and available equipment in a fixture. Check cast order and weapon changes. |
| FIXTURE-PARTY-BUFF | Party buff | Move a fixture party member into and out of range. Verify casts and subsequent movement. |
| FIXTURE-RESURRECTION | Resurrection | Vary death, party membership, sender and attempt count. Verify the accepted or requested resurrection. |
| FIXTURE-HEALING | Healing | Cross the configured threshold for a fixture member, group or self. Check cast target and skill. |
| FIXTURE-LURE-DECISION | Lure decision | Replay the configured encounter and party positions. Verify lure movement, cast or termination. |
| FIXTURE-TOWN-PURCHASE | Town purchase | Run a fixture shopping list against a mock shop and compare item, quantity and repeat behavior. |
| FIXTURE-TOWN-LOOP | Town loop | Run a disposable town route with the named condition present. Compare stops, commands and inventory afterward. |
| FIXTURE-PATH-CHOICE | Path choice | Use a fixture route crossing the named obstacle, NPC or map. Compare the calculated path. |
| FIXTURE-TRAINING-DECISION | Training decision | Replay the stated training condition in a fixture. Compare the emitted action and selected area. |
| FIXTURE-SCRIPT-PROGRESSION | Script progression | Replay the specified movement, delay, death or stuck state. Verify the next script step. |
| FIXTURE-FLOWER-SUMMON | Flower summon | Replay a fixture training encounter with summon supplies. Check the summon decision. |
| FIXTURE-PICKUP-DECISION | Pickup decision | Offer controlled ground and bag items. Verify who picks, stores or sells each selected item. |
| FIXTURE-ATTRIBUTE-STORAGE | Attribute storage | Give two fixture items different blue attributes. Only the item matching the selected storage rule should enter storage. |
| FIXTURE-ATTRIBUTE-SALE | Attribute sale | Give two fixture items different blue attributes. Only the item matching the selected sale rule should be sold. |
| FIXTURE-STORAGE-GOLD | Storage gold | Move fixture gold above and below the configured limit. Reconcile carried, personal and guild balances. |
| FIXTURE-DISMANTLE-DECISION | Dismantle decision | Offer items of different degree, enhancement and rarity at a fixture NPC. Verify eligibility. |
| FIXTURE-CONDITION-DURING-SCRIPT | Condition during script | Trigger a configured condition while a fixture script is active and inspect whether its action runs. |
| FIXTURE-QUEST-TRANSITION | Quest transition | Vary the named level, EXP, location or completion condition. Check quest state and selected training area. |
| FIXTURE-ATTACK-PET-DECISION | Attack pet decision | Vary attack-pet status, inventory and location. Verify summon, recover, recall or combat behavior. |
| FIXTURE-FELLOW-BEHAVIOR | Fellow behavior | Vary fixture fellow skills, cooldowns and available growth or recall items. Check the selected action. |
| FIXTURE-TRADE-LOOP | Trade loop | Run a fixture route with transport, town or thieves as appropriate. Check mount state and next step. |
| FIXTURE-ALCHEMY-QUEUE | Alchemy queue | Supply eligible fixture gear with known outcomes. Compare resource selection, queue progression and stopping. |
| FIXTURE-ACADEMY-INVITE | Academy invite | Use fixtures with allowed and unlisted applicants. Verify invitations, graduation or admission decisions. |
| FIXTURE-ACADEMY-MATCHING | Academy matching | Vary a fixture applicant’s name, title and apprentice/assistant role. Verify the generated match. |
| FIXTURE-PARTY-INVITE | Party invite | Vary a fixture member’s name, list membership, leadership and position. Inspect the resulting invite or leave decision. |
| FIXTURE-PARTY-MATCHING | Party matching | Vary fixture match title, membership and admission criteria. Verify publication and join results. |
| FIXTURE-TAXI-EXPIRY | Taxi expiry | Advance a fixture taxi session over its expiry or admission threshold. Check the passenger and matching state. |
| FIXTURE-SUMMON-ACCEPTANCE | Summon acceptance | Present a Forgotten World summon to a fixture character and inspect whether it accepts. |
| FIXTURE-STALL-OPERATION | Stall operation | Vary fixture stock and town state. Check when the stall opens or refills. |


### All 455 observed native controls

The group column is the reference tab path under the named character sidebar section. Each control inherits the profile, role and round-trip acceptance contract above. Its fixture gives the domain result to prove. A mapped read refers to the typed read catalog below. A missing read mapping leaves that field's API input/default unspecified until supported native evidence is available.

#### Protection settings

Use the existing saved-field allowlist as the first editable family. Several controls expose a related threshold or unit. Clock strings and day masks still need their own mapping. Separate cash-shop/game item names from Sroster billing.

| ID | Tab/group | Observed control | Acceptance fixture | Read availability |
| --- | --- | --- | --- | --- |
| CFG-PROTECTION-POTIONS-AUTO-USE-HP | Potions | Auto use HP | FIXTURE-POTION-USE | Read verified READ-USEHP |
| CFG-PROTECTION-POTIONS-PREFER-HP-GRAINS | Potions | Prefer HP grains | FIXTURE-POTION-USE | Read verified READ-PREFER-HP-GRAINS |
| CFG-PROTECTION-POTIONS-USE-HP-GRAINS | Potions | Use HP grains | FIXTURE-POTION-USE | Read verified READ-USEHPGRAINS |
| CFG-PROTECTION-POTIONS-AUTO-USE-MP | Potions | Auto use MP | FIXTURE-POTION-USE | Read verified READ-USEMP |
| CFG-PROTECTION-POTIONS-PREFER-MP-GRAINS | Potions | Prefer MP grains | FIXTURE-POTION-USE | Read verified READ-PREFER-MP-GRAINS |
| CFG-PROTECTION-POTIONS-USE-MP-GRAINS | Potions | Use MP grains | FIXTURE-POTION-USE | Read verified READ-USEMPGRAINS |
| CFG-PROTECTION-POTIONS-AUTO-SIT-HP | Potions | Auto sit HP | FIXTURE-POTION-USE | Read verified READ-SITHP |
| CFG-PROTECTION-POTIONS-AUTO-SIT-MP | Potions | Auto sit MP | FIXTURE-POTION-USE | Read verified READ-SITMP |
| CFG-PROTECTION-POTIONS-AUTO-VIGOR-HP | Potions | Auto vigor HP | FIXTURE-POTION-USE | Read verified READ-USEVIGORHP |
| CFG-PROTECTION-POTIONS-AUTO-VIGOR-MP | Potions | Auto vigor MP | FIXTURE-POTION-USE | Read verified READ-USEVIGORMP |
| CFG-PROTECTION-POTIONS-AUTO-USE-UNIVERSAL-PILLS | Potions | Auto use universal pills | FIXTURE-POTION-USE | Read verified READ-USEUNI |
| CFG-PROTECTION-POTIONS-AUTO-USE-PURIFICATION-PILLS | Potions | Auto use purification pills | FIXTURE-POTION-USE | Read verified READ-USEPURIFICATION |
| CFG-PROTECTION-POTIONS-AUTO-USE-INVISIBILITY-DETECTION | Potions | Auto use Invisibility Detection | FIXTURE-POTION-USE | Read verified READ-USEINVISIBLEDETECT |
| CFG-PROTECTION-POTIONS-AUTO-HEAL-ATTACK-PET | Potions | Auto heal attack pet | FIXTURE-POTION-USE | Read verified READ-USERECOVERYPET |
| CFG-PROTECTION-POTIONS-AUTO-HEAL-TRANSPORT | Potions | Auto heal transport | FIXTURE-POTION-USE | Read verified READ-USERECOVERYHORSE |
| CFG-PROTECTION-POTIONS-AUTO-USE-CURE-POTIONS-ON-PET-TRANSPORT | Potions | Auto use cure potions on pet/transport | FIXTURE-POTION-USE | Read verified READ-TRANSPORTCURE |
| CFG-PROTECTION-POTIONS-AUTO-USE-HGP-POTIONS | Potions | Auto use HGP potions | FIXTURE-POTION-USE | Read verified READ-HGP |
| CFG-PROTECTION-SOCKETS-SOCKET-STONE-OF-LIBERATION | Sockets | Socket Stone of Liberation | FIXTURE-SOCKET-ACTIVATION | Read verified READ-SOCKET-STONE-OF-LIBERATION |
| CFG-PROTECTION-SOCKETS-SOCKET-STONE-OF-STAMINA | Sockets | Socket Stone of Stamina | FIXTURE-SOCKET-ACTIVATION | Read verified READ-SOCKET-STONE-OF-STAMINA |
| CFG-PROTECTION-SOCKETS-SOCKET-STONE-OF-RECOVERY | Sockets | Socket Stone of Recovery | FIXTURE-SOCKET-ACTIVATION | Read verified READ-SOCKET-STONE-OF-RECOVERY |
| CFG-PROTECTION-SOCKETS-SOCKET-STONE-OF-MAGIC-POWER | Sockets | Socket Stone of Magic Power | FIXTURE-SOCKET-ACTIVATION | Read verified READ-SOCKET-STONE-OF-MAGIC-POWER |
| CFG-PROTECTION-SOCKETS-SOCKET-STONE-OF-BLOCK | Sockets | Socket Stone of Block | FIXTURE-SOCKET-ACTIVATION | Read verified READ-SOCKET-STONE-OF-BLOCK |
| CFG-PROTECTION-SOCKETS-SOCKET-STONE-OF-IRON-WALL | Sockets | Socket Stone of Iron Wall | FIXTURE-SOCKET-ACTIVATION | Read verified READ-SOCKET-STONE-OF-IRON-WALL |
| CFG-PROTECTION-SOCKETS-SOCKET-STONE-OF-CONCENTRATION | Sockets | Socket Stone of Concentration | FIXTURE-SOCKET-ACTIVATION | Read verified READ-SOCKET-STONE-OF-CONCENTRATION |
| CFG-PROTECTION-SOCKETS-SOCKET-STONE-OF-RAPIDITY | Sockets | Socket Stone of Rapidity | FIXTURE-SOCKET-ACTIVATION | Read verified READ-SOCKET-STONE-OF-RAPIDITY |
| CFG-PROTECTION-RETURN-POTIONS-INVENTORY-HP-POTIONS-LTE | Return / Potions / Inventory | HP potions ≤ | FIXTURE-RETURN-CONDITION | Read verified READ-RETURN-HP, READ-RETURN-HPRETURNAMOUNT |
| CFG-PROTECTION-RETURN-POTIONS-INVENTORY-MP-POTION-COUNT-THRESHOLD | Return / Potions / Inventory | MP potion count threshold | FIXTURE-RETURN-CONDITION | Read verified READ-RETURN-MP |
| CFG-PROTECTION-RETURN-POTIONS-INVENTORY-OUT-OF-UNIVERSAL-PILLS | Return / Potions / Inventory | Out of universal pills | FIXTURE-RETURN-CONDITION | Read verified READ-RETURN-UNIVERSAL |
| CFG-PROTECTION-RETURN-POTIONS-INVENTORY-OUT-OF-VIGORS | Return / Potions / Inventory | Out of vigors | FIXTURE-RETURN-CONDITION | Read verified READ-RETURN-VIGOR |
| CFG-PROTECTION-RETURN-POTIONS-INVENTORY-OUT-OF-ARROWS-BOLTS | Return / Potions / Inventory | Out of arrows/bolts | FIXTURE-RETURN-CONDITION | Read verified READ-RETURN-ARROWS-BOLTS |
| CFG-PROTECTION-RETURN-POTIONS-INVENTORY-OUT-OF-SPEED-SCROLLS | Return / Potions / Inventory | Out of speed scrolls | FIXTURE-RETURN-CONDITION | Read verified READ-RETURN-SPEED |
| CFG-PROTECTION-RETURN-POTIONS-INVENTORY-INVENTORY-IS-FULL | Return / Potions / Inventory | Inventory is full | FIXTURE-RETURN-CONDITION | Read verified READ-RETURN-INVENTORY |
| CFG-PROTECTION-RETURN-POTIONS-INVENTORY-WEAPON-DURABILITY | Return / Potions / Inventory | Weapon durability | FIXTURE-RETURN-CONDITION | Read verified READ-RETURN-WEAPON-DURABILITY |
| CFG-PROTECTION-RETURN-POTIONS-INVENTORY-SHIELD-DURABILITY | Return / Potions / Inventory | Shield durability | FIXTURE-RETURN-CONDITION | Read verified READ-RETURN-SHIELD-DURABILITY |
| CFG-PROTECTION-RETURN-POTIONS-INVENTORY-ARMOR-DURABILITY | Return / Potions / Inventory | Armor durability | FIXTURE-RETURN-CONDITION | Read verified READ-RETURN-ARMOR-DURABILITY |
| CFG-PROTECTION-RETURN-POTIONS-INVENTORY-UNION-PARTY-TICKETS | Return / Potions / Inventory | Union Party Tickets | FIXTURE-RETURN-CONDITION | Read verified READ-RETURN-UNION-PARTY-TICKETS |
| CFG-PROTECTION-RETURN-POTIONS-INVENTORY-ENERGY-OF-LIFE | Return / Potions / Inventory | Energy of Life | FIXTURE-RETURN-CONDITION | Read verified READ-RETURN-ENERGY-OF-LIFE |
| CFG-PROTECTION-RETURN-TIME-RETURN-BEFORE-NEXT-HOUR | Return / Time | Return before next hour | FIXTURE-RETURN-CONDITION | Read verified READ-RETURN-RETURNBEFORENEXTHOUR, READ-RETURN-RETURNBEFORENEXTHOURMINUTES |
| CFG-PROTECTION-RETURN-TIME-RETURN-EVERY | Return / Time | Return every | FIXTURE-RETURN-CONDITION | Read verified READ-RETURN-RETURNEVERY, READ-RETURN-RETURNEVERYMINUTES |
| CFG-PROTECTION-RETURN-TIME-STOP | Return / Time | stop | FIXTURE-RETURN-CONDITION | Read verified READ-RETURN-RETURNATSTOP |
| CFG-PROTECTION-RETURN-TIME-RETURN-AT | Return / Time | Return at | FIXTURE-RETURN-CONDITION | Read verified READ-RETURN-RETURNAT |
| CFG-PROTECTION-RETURN-TIME-RETURN-DISCONNECT | Return / Time | Return/disconnect | FIXTURE-RETURN-CONDITION | Read verified READ-RETURN-RETURNANDDISCONNECT, READ-RETURN-RETURNANDDISCONNECTMINUTES |
| CFG-PROTECTION-RETURN-TIME-STYRIA | Return / Time | Styria | FIXTURE-RETURN-CONDITION | Read verified READ-RETURN-RETURNSTYRIA, READ-RETURN-RETURNSTYRIASTOP |
| CFG-PROTECTION-RETURN-TIME-MO | Return / Time | Mo | FIXTURE-RETURN-CONDITION | Open mapping |
| CFG-PROTECTION-RETURN-TIME-TU | Return / Time | Tu | FIXTURE-RETURN-CONDITION | Open mapping |
| CFG-PROTECTION-RETURN-TIME-WE | Return / Time | We | FIXTURE-RETURN-CONDITION | Open mapping |
| CFG-PROTECTION-RETURN-TIME-TH | Return / Time | Th | FIXTURE-RETURN-CONDITION | Open mapping |
| CFG-PROTECTION-RETURN-TIME-FR | Return / Time | Fr | FIXTURE-RETURN-CONDITION | Open mapping |
| CFG-PROTECTION-RETURN-TIME-SA | Return / Time | Sa | FIXTURE-RETURN-CONDITION | Open mapping |
| CFG-PROTECTION-RETURN-TIME-SU | Return / Time | Su | FIXTURE-RETURN-CONDITION | Open mapping |
| CFG-PROTECTION-RETURN-TIME-RETURN-IF-LESS-THAN | Return / Time | Return if less than | FIXTURE-RETURN-CONDITION | Read verified READ-RETURN-RETURNPARTYLESSTHAN, READ-RETURN-RETURNPARTYLESSTHANAMOUNT |
| CFG-PROTECTION-RETURN-TIME-DISCONNECT-EVERY | Return / Time | Disconnect every | FIXTURE-RETURN-CONDITION | Read verified READ-RETURN-DISCONNECT, READ-RETURN-DISCONNECTMINUTES |
| CFG-PROTECTION-RETURN-TIME-RESET-PLAY-TIME-VTC | Return / Time | Reset play time (VTC) | FIXTURE-RETURN-CONDITION | Read verified READ-RETURN-RESET-PLAY-TIME, READ-RETURN-RESET-PLAY-TIME-RATIO |
| CFG-PROTECTION-RETURN-TRAINING-DEAD | Return / Training | Dead | FIXTURE-RETURN-CONDITION | Read verified READ-RETURN-DEATH |
| CFG-PROTECTION-RETURN-TRAINING-NOT-RESURRECTED | Return / Training | Not resurrected | FIXTURE-RETURN-CONDITION | Open mapping |
| CFG-PROTECTION-RETURN-TRAINING-RETURN-IMMEDIATELY-IF-DEAD-OUTSIDE-OF-THE-TRAINING-AREA | Return / Training | Return immediately if dead outside of the training area | FIXTURE-RETURN-CONDITION | Read verified READ-RETURN-RETURNIMMEDIATELYDEADOUTSIDETRAININGAREA |
| CFG-PROTECTION-RETURN-TRAINING-RESURRECTION-SCROLL | Return / Training | Resurrection scroll | FIXTURE-RETURN-CONDITION | Open mapping |
| CFG-PROTECTION-RETURN-TRAINING-NOT-ATTACKED | Return / Training | Not attacked | FIXTURE-RETURN-CONDITION | Read verified READ-RETURN-RETURNIFNOTATTACKEDWITHIN, READ-RETURN-RETURNIFNOTATTACKEDWITHINMINUTES |
| CFG-PROTECTION-RETURN-TRAINING-UNIQUE-SPAWNS-NEAR-YOU | Return / Training | Unique spawns near you | FIXTURE-RETURN-CONDITION | Read verified READ-RETURN-UNIQUE |
| CFG-PROTECTION-RETURN-TRAINING-JOB-TRANSPORT-DIES | Return / Training | Job transport dies | FIXTURE-RETURN-CONDITION | Read verified READ-RETURN-TRANSPORTDEATH |
| CFG-PROTECTION-RETURN-TRAINING-PINK-STATUS | Return / Training | Pink status | FIXTURE-RETURN-CONDITION | Read verified READ-RETURN-RETURNPINKSTATUS |
| CFG-PROTECTION-RETURN-TRAINING-MURDER-STATUS-DISCONNECT | Return / Training | Murder status (disconnect) | FIXTURE-RETURN-CONDITION | Read verified READ-RETURN-RETURNMURDERSTATUS |
| CFG-PROTECTION-RETURN-TRAINING-CHANGE-PRIMARY-WEAPON-IF-BROKEN | Return / Training | Change primary weapon if broken | FIXTURE-RETURN-CONDITION | Open mapping |
| CFG-PROTECTION-PET-RETURN-POTIONS-INVENTORY-PET-RECOVERY-KITS | Pet Return / Potions / Inventory | Pet recovery kits | FIXTURE-PET-RETURN-CONDITION | Read verified READ-RETURN-PET-RECOVERY |
| CFG-PROTECTION-PET-RETURN-POTIONS-INVENTORY-PET-REVIVE | Pet Return / Potions / Inventory | Pet revive | FIXTURE-PET-RETURN-CONDITION | Read verified READ-RETURN-PET-REVIVE |
| CFG-PROTECTION-PET-RETURN-POTIONS-INVENTORY-PET-FEED | Pet Return / Potions / Inventory | Pet feed | FIXTURE-PET-RETURN-CONDITION | Read verified READ-RETURN-PET-FEED |
| CFG-PROTECTION-PET-RETURN-POTIONS-INVENTORY-ABNORMAL-STATE | Pet Return / Potions / Inventory | Abnormal state | FIXTURE-PET-RETURN-CONDITION | Read verified READ-RETURN-PET-ABNORMAL-STATE |
| CFG-PROTECTION-PET-RETURN-POTIONS-INVENTORY-TRANSPORT-RECOVERY-KITS | Pet Return / Potions / Inventory | Transport recovery kits | FIXTURE-PET-RETURN-CONDITION | Read verified READ-RETURN-TRANSPORT-RECOVERY |
| CFG-PROTECTION-PET-RETURN-POTIONS-INVENTORY-PICK-PET-FULL | Pet Return / Potions / Inventory | Pick pet full | FIXTURE-PET-RETURN-CONDITION | Read verified READ-RETURN-PICK-PET-FULL |
| CFG-PROTECTION-BERSERK-MONSTERS-ATTACKING-GT | Berserk | Monsters attacking > | FIXTURE-BERSERK-ACTIVATION | Open mapping |
| CFG-PROTECTION-BERSERK-EVEN-IF-NO-MONSTERS-ARE-ATTACKING | Berserk | even if no monsters are attacking | FIXTURE-BERSERK-ACTIVATION | Open mapping |
| CFG-PROTECTION-BERSERK-FULL | Berserk | Full | FIXTURE-BERSERK-ACTIVATION | Open mapping |
| CFG-PROTECTION-BERSERK-GIANT | Berserk | Giant | FIXTURE-BERSERK-ACTIVATION | Open mapping |
| CFG-PROTECTION-BERSERK-PARTY-GENERAL | Berserk | Party General | FIXTURE-BERSERK-ACTIVATION | Open mapping |
| CFG-PROTECTION-BERSERK-PARTY-CHAMPION | Berserk | Party Champion | FIXTURE-BERSERK-ACTIVATION | Open mapping |
| CFG-PROTECTION-BERSERK-PARTY-GIANT | Berserk | Party Giant | FIXTURE-BERSERK-ACTIVATION | Open mapping |
| CFG-PROTECTION-BERSERK-TITAN | Berserk | Titan | FIXTURE-BERSERK-ACTIVATION | Open mapping |
| CFG-PROTECTION-BERSERK-ELITE | Berserk | Elite | FIXTURE-BERSERK-ACTIVATION | Open mapping |
| CFG-PROTECTION-BERSERK-STRONG | Berserk | Strong | FIXTURE-BERSERK-ACTIVATION | Open mapping |
| CFG-PROTECTION-BERSERK-EVENT | Berserk | Event | FIXTURE-BERSERK-ACTIVATION | Open mapping |
| CFG-PROTECTION-BERSERK-UNIQUE | Berserk | Unique | FIXTURE-BERSERK-ACTIVATION | Open mapping |
| CFG-PROTECTION-BERSERK-SCRIPT | Berserk | Script | FIXTURE-BERSERK-ACTIVATION | Open mapping |
| CFG-PROTECTION-BERSERK-PILLARS | Berserk | Pillars | FIXTURE-BERSERK-ACTIVATION | Open mapping |
| CFG-PROTECTION-MONSTER-PREFERENCES-SWITCH-MONSTER-BASED-ON-POSITION-IN-THE-LIST | Monster Preferences | Switch monster based on position in the list | FIXTURE-TARGET-SELECTION | Open mapping |
| CFG-PROTECTION-MONSTER-PREFERENCES-ALLOW-ATTACKING-QUEST-MONSTERS | Monster Preferences | Allow attacking quest monsters | FIXTURE-TARGET-SELECTION | Open mapping |
| CFG-PROTECTION-DEVIL-S-SPIRIT-MONSTERS-MONSTERS-ATTACKING-GT | Devil's Spirit / Monsters | Monsters attacking > | FIXTURE-SPIRIT-ACTIVATION | Open mapping |
| CFG-PROTECTION-DEVIL-S-SPIRIT-MONSTERS-EVEN-IF-NO-MONSTERS-ARE-ATTACKING | Devil's Spirit / Monsters | even if no monsters are attacking | FIXTURE-SPIRIT-ACTIVATION | Open mapping |
| CFG-PROTECTION-DEVIL-S-SPIRIT-MONSTERS-READY | Devil's Spirit / Monsters | Ready | FIXTURE-SPIRIT-ACTIVATION | Open mapping |
| CFG-PROTECTION-DEVIL-S-SPIRIT-MONSTERS-GIANT | Devil's Spirit / Monsters | Giant | FIXTURE-SPIRIT-ACTIVATION | Open mapping |
| CFG-PROTECTION-DEVIL-S-SPIRIT-MONSTERS-PARTY-GENERAL | Devil's Spirit / Monsters | Party General | FIXTURE-SPIRIT-ACTIVATION | Open mapping |
| CFG-PROTECTION-DEVIL-S-SPIRIT-MONSTERS-PARTY-CHAMPION | Devil's Spirit / Monsters | Party Champion | FIXTURE-SPIRIT-ACTIVATION | Open mapping |
| CFG-PROTECTION-DEVIL-S-SPIRIT-MONSTERS-PARTY-GIANT | Devil's Spirit / Monsters | Party Giant | FIXTURE-SPIRIT-ACTIVATION | Open mapping |
| CFG-PROTECTION-DEVIL-S-SPIRIT-MONSTERS-TITAN | Devil's Spirit / Monsters | Titan | FIXTURE-SPIRIT-ACTIVATION | Open mapping |
| CFG-PROTECTION-DEVIL-S-SPIRIT-MONSTERS-ELITE | Devil's Spirit / Monsters | Elite | FIXTURE-SPIRIT-ACTIVATION | Open mapping |
| CFG-PROTECTION-DEVIL-S-SPIRIT-MONSTERS-STRONG | Devil's Spirit / Monsters | Strong | FIXTURE-SPIRIT-ACTIVATION | Open mapping |
| CFG-PROTECTION-DEVIL-S-SPIRIT-MONSTERS-EVENT | Devil's Spirit / Monsters | Event | FIXTURE-SPIRIT-ACTIVATION | Open mapping |
| CFG-PROTECTION-DEVIL-S-SPIRIT-MONSTERS-UNIQUE | Devil's Spirit / Monsters | Unique | FIXTURE-SPIRIT-ACTIVATION | Open mapping |
| CFG-PROTECTION-DEVIL-S-SPIRIT-MONSTERS-PILLARS | Devil's Spirit / Monsters | Pillars | FIXTURE-SPIRIT-ACTIVATION | Open mapping |
| CFG-PROTECTION-SCROLLS-ACCURACY | Scrolls | Accuracy | FIXTURE-SCROLL-USE | Open mapping |
| CFG-PROTECTION-SCROLLS-STRENGTH | Scrolls | Strength | FIXTURE-SCROLL-USE | Open mapping |
| CFG-PROTECTION-SCROLLS-INTELLIGENCE | Scrolls | Intelligence | FIXTURE-SCROLL-USE | Open mapping |
| CFG-PROTECTION-SCROLLS-DAMAGE-INCREASE | Scrolls | Damage Increase | FIXTURE-SCROLL-USE | Open mapping |
| CFG-PROTECTION-SCROLLS-DAMAGE-ABSORPTION | Scrolls | Damage Absorption | FIXTURE-SCROLL-USE | Open mapping |
| CFG-PROTECTION-SCROLLS-HP-INCREASE | Scrolls | HP Increase | FIXTURE-SCROLL-USE | Open mapping |
| CFG-PROTECTION-SCROLLS-MP-INCREASE | Scrolls | MP Increase | FIXTURE-SCROLL-USE | Open mapping |
| CFG-PROTECTION-SCROLLS-SUBSCRIPTION-CARD | Scrolls | Subscription Card | FIXTURE-SCROLL-USE | Open mapping |
| CFG-PROTECTION-SCROLLS-SKILL-POINT | Scrolls | Skill Point | FIXTURE-SCROLL-USE | Open mapping |
| CFG-PROTECTION-SCROLLS-EVASION | Scrolls | Evasion | FIXTURE-SCROLL-USE | Open mapping |
| CFG-PROTECTION-SCROLLS-EXP-INCREASE | Scrolls | EXP Increase | FIXTURE-SCROLL-USE | Open mapping |
| CFG-PROTECTION-SCROLLS-SP-EXP-INCREASE | Scrolls | SP EXP Increase | FIXTURE-SCROLL-USE | Open mapping |
| CFG-PROTECTION-SCROLLS-SPEED | Scrolls | Speed | FIXTURE-SCROLL-USE | Open mapping |
| CFG-PROTECTION-SCROLLS-TRIGGER | Scrolls | Trigger | FIXTURE-SCROLL-USE | Open mapping |
| CFG-PROTECTION-SCROLLS-EXP-TICKETS | Scrolls | EXP Tickets | FIXTURE-SCROLL-USE | Open mapping |
| CFG-PROTECTION-SCROLLS-SP-EXP-TICKETS | Scrolls | SP EXP Tickets | FIXTURE-SCROLL-USE | Open mapping |
| CFG-PROTECTION-SCROLLS-ONLY-USE-WHILE-BOTTING | Scrolls | Only use while botting | FIXTURE-SCROLL-USE | Open mapping |
| CFG-PROTECTION-SCROLLS-ONLY-USE-WHILE-TRACING | Scrolls | Only use while tracing | FIXTURE-SCROLL-USE | Open mapping |
| CFG-PROTECTION-STAT-POINTS-AUTOMATICALLY-ADD-STAT-POINTS | Stat Points | Automatically add stat points | FIXTURE-POINT-ALLOCATION | Read verified READ-STAT-ADD, READ-STAT-STR, READ-STAT-INT |
| CFG-PROTECTION-MISC-STOP-BOT-WHEN-YOU-DIE-GT | Misc. | Stop bot when you die > | FIXTURE-PROTECTION-DECISION | Open mapping |
| CFG-PROTECTION-MISC-STOP-IF-YOU-DIE-BY-A-STATUE-OF-JUSTICE | Misc. | Stop if you die by a Statue of Justice | FIXTURE-PROTECTION-DECISION | Open mapping |
| CFG-PROTECTION-MISC-STOP-BOT-AT-50-PERCENT-EXP-SILKROADR | Misc. | Stop bot at 50% EXP (SilkroadR) | FIXTURE-PROTECTION-DECISION | Open mapping |
| CFG-PROTECTION-MISC-STOP-BOT-AT-0-PERCENT-EXP-SILKROADR | Misc. | Stop bot at 0% EXP (SilkroadR) | FIXTURE-PROTECTION-DECISION | Open mapping |
| CFG-PROTECTION-MISC-REMOVE-BERSERK-FROM-THE-GAME | Misc. | Remove berserk from the game | FIXTURE-PROTECTION-DECISION | Open mapping |
| CFG-PROTECTION-MISC-REMOVE-INVISIBLE-FROM-THE-GAME | Misc. | Remove invisible from the game | FIXTURE-PROTECTION-DECISION | Open mapping |
| CFG-PROTECTION-MISC-RE-SPAWN-THE-JOB-TRANSPORT-IF-IT-DIES | Misc. | Re-spawn the job transport if it dies | FIXTURE-PROTECTION-DECISION | Open mapping |
| CFG-PROTECTION-MISC-DISCONNECT-IF-A-GM-SPAWNS | Misc. | Disconnect if a GM spawns | FIXTURE-PROTECTION-DECISION | Open mapping |
| CFG-PROTECTION-MISC-DISCONNECT-IF-A-PLAYER-ATTACKS-YOU-WHILE-BOTTING | Misc. | Disconnect if a player attacks you while botting | FIXTURE-PROTECTION-DECISION | Open mapping |
| CFG-PROTECTION-MISC-STOP-IF-A-THIEF-PLAYER-IS-FOUND-IN-TOWN | Misc. | Stop if a thief player is found in town | FIXTURE-PROTECTION-DECISION | Open mapping |
| CFG-PROTECTION-MISC-ONLY-REPAIR-EQUIPPED-ITEMS | Misc. | Only repair equipped items | FIXTURE-PROTECTION-DECISION | Open mapping |


#### Attack settings

Preserve order, target predicates, party rules, active buffs, resurrect/healing conditions and lure state. Keep unknown skill IDs independent from absent skills and check current weapon/profile before apply.

| ID | Tab/group | Observed control | Acceptance fixture | Read availability |
| --- | --- | --- | --- | --- |
| CFG-ATTACK-ATTACK-CAST-SKILLS-IN-ORDER | Attack | Cast skills in order | FIXTURE-TARGET-SELECTION | Open mapping |
| CFG-ATTACK-ATTACK-PRIORITIZE-TOP-SKILLS | Attack | Prioritize top skills | FIXTURE-TARGET-SELECTION | Open mapping |
| CFG-ATTACK-ATTACK-KILL-STEAL-MONSTERS | Attack | Kill steal monsters | FIXTURE-TARGET-SELECTION | Open mapping |
| CFG-ATTACK-ATTACK-DON-T-ATTACK-MONSTERS | Attack | Don't attack monsters | FIXTURE-TARGET-SELECTION | Open mapping |
| CFG-ATTACK-ATTACK-PROTECT-PARTY-MEMBERS | Attack | Protect party members | FIXTURE-TARGET-SELECTION | Open mapping |
| CFG-ATTACK-ATTACK-ATTACK-LOWER-MONSTERS-FIRST | Attack | Attack lower monsters first | FIXTURE-TARGET-SELECTION | Open mapping |
| CFG-ATTACK-ATTACK-SWITCH-MONSTER-AFTER-DOT | Attack | Switch monster after DOT | FIXTURE-TARGET-SELECTION | Open mapping |
| CFG-ATTACK-ATTACK-IGNORE-DOT-COUNT-FOR-GIANTS | Attack | Ignore DOT count for Giants+ | FIXTURE-TARGET-SELECTION | Open mapping |
| CFG-ATTACK-ATTACK-USE-LOWER-SKILLS-IF-SKILLS-FOR-A-SPECIFIC-MONSTER-TYPE-DO-NOT-EXIST | Attack | Use lower skills if skills for a specific monster type do not exist | FIXTURE-TARGET-SELECTION | Open mapping |
| CFG-ATTACK-ATTACK-SLOWER-ATTACK-MODE | Attack | Slower attack mode | FIXTURE-TARGET-SELECTION | Open mapping |
| CFG-ATTACK-ATTACK-LAGTASTIC | Attack | Lagtastic | FIXTURE-TARGET-SELECTION | Open mapping |
| CFG-ATTACK-ATTACK-AUTO-SELECT-NEARBY-UNIQUES-MUST-NOT-BE-BOTTING | Attack | Auto select nearby uniques (must not be botting) | FIXTURE-TARGET-SELECTION | Open mapping |
| CFG-ATTACK-ATTACK-AUTO-SELECT-NEARBY-TITANS-MUST-NOT-BE-BOTTING | Attack | Auto select nearby titans (must not be botting) | FIXTURE-TARGET-SELECTION | Open mapping |
| CFG-ATTACK-ATTACK-AUTO-SELECT-ATTACKABLE-PLAYERS-MUST-NOT-BE-BOTTING | Attack | Auto select attackable players (must not be botting) | FIXTURE-TARGET-SELECTION | Open mapping |
| CFG-ATTACK-ATTACK-USE-TELEPORT-SKILLS | Attack | Use teleport skills | FIXTURE-TARGET-SELECTION | Open mapping |
| CFG-ATTACK-BUFFS-BUFF-WHILE-ATTACKING-MONSTERS | Buffs | Buff while attacking monsters | FIXTURE-BUFF-SELECTION | Open mapping |
| CFG-ATTACK-BUFFS-USE-DEVIL-S-SPIRIT-ANGEL-S-SPIRIT | Buffs | Use Devil's Spirit / Angel's Spirit | FIXTURE-BUFF-SELECTION | Open mapping |
| CFG-ATTACK-BUFFS-CAST-MIRROR-REFLECT-DAMAGE-ABSORB | Buffs | Cast Mirror Reflect / Damage absorb | FIXTURE-BUFF-SELECTION | Open mapping |
| CFG-ATTACK-BUFFS-DO-NOT-SWITCH-WEAPONS-FOR-BUFFING | Buffs | Do not switch weapons for buffing | FIXTURE-BUFF-SELECTION | Open mapping |
| CFG-ATTACK-BUFFS-RECAST-ALL-BUFFS-WHEN-ONE-BUFF-ENDS-IF-IT-REQUIRES-A-WEAPON-SWITCH | Buffs | Recast all buffs when one buff ends if it requires a weapon switch | FIXTURE-BUFF-SELECTION | Open mapping |
| CFG-ATTACK-PARTY-OPTIONS-OPTIONS-WALK-BACK-TO-THE-CENTER-AFTER-BUFFING | Party Options / Options | Walk back to the center after buffing | FIXTURE-PARTY-BUFF | Open mapping |
| CFG-ATTACK-PARTY-OPTIONS-OPTIONS-BUFF-ALL-NEARBY-PLAYERS | Party Options / Options | Buff all nearby players | FIXTURE-PARTY-BUFF | Open mapping |
| CFG-ATTACK-PARTY-OPTIONS-OPTIONS-START-PARTY-BUFFING-IF-PLAYER-IS-NEARBY | Party Options / Options | Start party buffing if player is nearby | FIXTURE-PARTY-BUFF | Open mapping |
| CFG-ATTACK-PARTY-OPTIONS-OPTIONS-STOP-PARTY-BUFFING-IF-PLAYER-IS-NEARBY | Party Options / Options | Stop party buffing if player is nearby | FIXTURE-PARTY-BUFF | Open mapping |
| CFG-ATTACK-RESURRECT-RESURRECT-ALL-PARTY-MEMBERS | Resurrect | Resurrect all party members | FIXTURE-RESURRECTION | Open mapping |
| CFG-ATTACK-RESURRECT-RESURRECT-TRY-LIMIT | Resurrect | Resurrect try limit | FIXTURE-RESURRECTION | Open mapping |
| CFG-ATTACK-RESURRECT-ACCEPT-RES-FROM-OTHER-PLAYERS | Resurrect | Accept res from other players | FIXTURE-RESURRECTION | Open mapping |
| CFG-ATTACK-RESURRECT-ONLY-ACCEPT-RES-FROM-PARTY | Resurrect | Only accept res from party | FIXTURE-RESURRECTION | Open mapping |
| CFG-ATTACK-HEALING-HEAL-PARTY-MEMBER-WHEN-HP-MP-PERCENT-DROPS-BELOW | Healing | Heal party member when HP / MP % drops below | FIXTURE-HEALING | Open mapping |
| CFG-ATTACK-HEALING-GROUP-HEAL-ALL-PARTY-MEMBERS-WHEN-AVERAGE-HP-MP-PERCENT-DROPS-BELOW | Healing | Group heal all party members when average HP / MP % drops below | FIXTURE-HEALING | Open mapping |
| CFG-ATTACK-HEALING-HEAL-SELF-WHEN-HP-PERCENT-DROPS-BELOW | Healing | Heal self when HP % drops below | FIXTURE-HEALING | Open mapping |
| CFG-ATTACK-LURE-WALK | Lure | Walk | FIXTURE-LURE-DECISION | Open mapping |
| CFG-ATTACK-LURE-CAST-SKILL | Lure | Cast skill | FIXTURE-LURE-DECISION | Open mapping |
| CFG-ATTACK-LURE-BUFF-ONLY-AFTER-LURE-SCRIPT-ENDS | Lure | Buff only after lure script ends | FIXTURE-LURE-DECISION | Open mapping |
| CFG-ATTACK-LURE-STOP-IF-MORE-THAN | Lure | Stop if more than | FIXTURE-LURE-DECISION | Open mapping |
| CFG-ATTACK-LURE-STOP-IF-LESS-THAN | Lure | Stop if less than | FIXTURE-LURE-DECISION | Open mapping |
| CFG-ATTACK-LURE-STOP-IF-THERE-ARE-MORE-THAN | Lure | Stop if there are more than | FIXTURE-LURE-DECISION | Open mapping |
| CFG-ATTACK-LURE-RANDOM-WALK | Lure | Random walk | FIXTURE-LURE-DECISION | Open mapping |
| CFG-ATTACK-LURE-WALK-TO-SPAWNS | Lure | Walk to spawns | FIXTURE-LURE-DECISION | Open mapping |
| CFG-ATTACK-LURE-SMART-WALK | Lure | Smart walk | FIXTURE-LURE-DECISION | Open mapping |
| CFG-ATTACK-LURE-SCRIPT-USE-LURE-SCRIPT | Lure / Script | Use lure script | FIXTURE-LURE-DECISION | Open mapping |
| CFG-ATTACK-LURE-SCRIPT-BUFF-AFTER-EACH-SCRIPT-COMMAND | Lure / Script | Buff after each script command | FIXTURE-LURE-DECISION | Open mapping |
| CFG-ATTACK-LURE-SCRIPT-STOP-LURING-IF-PARTY-MEMBERS-ARE-NOT-NEAR-THE-TRAINING-AREA | Lure / Script | Stop luring if party members are not near the training area | FIXTURE-LURE-DECISION | Open mapping |


#### Town settings

Use item ID, quantities, activation level and request order. Keep private shopping rules separate from public stall listing. A stale shop observation must not trigger a purchase.

| ID | Tab/group | Observed control | Acceptance fixture | Read availability |
| --- | --- | --- | --- | --- |
| CFG-TOWN-BUY-BUY-GOLDCLAD-HORSE-ONCE | Buy | Buy Goldclad Horse once | FIXTURE-TOWN-PURCHASE | Open mapping |
| CFG-TOWN-BUY-BUY-GOLDCLAD-HORSE | Buy | Buy Goldclad Horse | FIXTURE-TOWN-PURCHASE | Open mapping |
| CFG-TOWN-OPTIONS-SKIP-GUILD-STORAGE-IF-A-GUILD-MEMBER-IS-NEARBY | Options | Skip guild storage if a guild member is nearby | FIXTURE-TOWN-LOOP | Open mapping |
| CFG-TOWN-OPTIONS-STOP-BOT-IF-THE-INVENTORY-IS-FULL-WHEN-BUYING-ITEMS | Options | Stop bot if the inventory is full when buying items | FIXTURE-TOWN-LOOP | Open mapping |
| CFG-TOWN-OPTIONS-DO-NOT-CAST-SPEED-OR-NOISE-DURING-THE-SCRIPT | Options | Do not cast speed or noise during the script | FIXTURE-TOWN-LOOP | Open mapping |
| CFG-TOWN-OPTIONS-SELL-EXCESS-POTIONS | Options | Sell excess potions | FIXTURE-TOWN-LOOP | Open mapping |
| CFG-TOWN-OPTIONS-SELL-EXCESS-ARROWS-BOLTS | Options | Sell excess arrows/bolts | FIXTURE-TOWN-LOOP | Open mapping |
| CFG-TOWN-OPTIONS-DROP-ITEMS-IN-TOWN | Options | Drop items in town | FIXTURE-TOWN-LOOP | Open mapping |
| CFG-TOWN-OPTIONS-RANDOMIZE-WALK-COORDINATES | Options | Randomize walk coordinates | FIXTURE-TOWN-LOOP | Open mapping |
| CFG-TOWN-OPTIONS-DO-NOT-USE-LOW-LEVEL-TOWN-SCRIPTS | Options | Do not use low level town scripts | FIXTURE-TOWN-LOOP | Open mapping |
| CFG-TOWN-OPTIONS-IGNORE-SLOTS | Options | Ignore slots | FIXTURE-TOWN-LOOP | Open mapping |
| CFG-TOWN-OPTIONS-SMART-TOWN-LOOP-VISIT-ONLY-NEEDED-NPCS-IN-OPTIMAL-ORDER | Options | Smart town loop (visit only needed NPCs in optimal order) | FIXTURE-TOWN-LOOP | Open mapping |


#### Bot settings

Compare training, collision, semantic waypoints, scripts, path options and flowers on a disposable camp profile. Keep timing and active/stored profile distinct.

| ID | Tab/group | Observed control | Acceptance fixture | Read availability |
| --- | --- | --- | --- | --- |
| CFG-BOT-COLLISION-ENABLE-COLLISION-DETECTION-IN-THE-TRAINING-AREA | Collision | Enable collision detection in the training area | FIXTURE-PATH-CHOICE | Open mapping |
| CFG-BOT-COLLISION-NAVIGATE-AROUND-OBSTACLES | Collision | Navigate around obstacles | FIXTURE-PATH-CHOICE | Open mapping |
| CFG-BOT-COLLISION-NAVIGATE-TO-ITEM-DROPS | Collision | Navigate to item drops | FIXTURE-PATH-CHOICE | Open mapping |
| CFG-BOT-COLLISION-DISABLE-SAMARKAND | Collision | Disable Samarkand | FIXTURE-PATH-CHOICE | Open mapping |
| CFG-BOT-COLLISION-DISABLE-ALEXANDRIA | Collision | Disable Alexandria | FIXTURE-PATH-CHOICE | Open mapping |
| CFG-BOT-COLLISION-DISABLE-GUIDE-ADVICE-NPCS | Collision | Disable Guide/Advice NPCs | FIXTURE-PATH-CHOICE | Open mapping |
| CFG-BOT-COLLISION-DISABLE-TAKLAMAKAN | Collision | Disable Taklamakan | FIXTURE-PATH-CHOICE | Open mapping |
| CFG-BOT-COLLISION-IGNORE-TELEPORT-LEVEL | Collision | Ignore teleport level | FIXTURE-PATH-CHOICE | Open mapping |
| CFG-BOT-OPTIONS-DON-T-WALK-AROUND | Options | Don't walk around | FIXTURE-TRAINING-DECISION | Open mapping |
| CFG-BOT-OPTIONS-USE-TREASURE-BOXES | Options | Use Treasure Boxes | FIXTURE-TRAINING-DECISION | Open mapping |
| CFG-BOT-OPTIONS-USE-EASTER-EGG-EVENT-NPCS | Options | Use Easter Egg event NPCs | FIXTURE-TRAINING-DECISION | Open mapping |
| CFG-BOT-OPTIONS-EQUIP-BETTER-ITEMS | Options | Equip better items | FIXTURE-TRAINING-DECISION | Open mapping |
| CFG-BOT-OPTIONS-USE-A-REPAIR-HAMMER | Options | Use a repair hammer | FIXTURE-TRAINING-DECISION | Open mapping |
| CFG-BOT-OPTIONS-USE-BERSERKER-REGENERATION-POTIONS | Options | Use berserker regeneration potions | FIXTURE-TRAINING-DECISION | Open mapping |
| CFG-BOT-OPTIONS-USE-ENERGY-OF-LIFE-POTIONS | Options | Use Energy of Life potions | FIXTURE-TRAINING-DECISION | Open mapping |
| CFG-BOT-OPTIONS-USE-ENERGY-OF-LIFE-BERSERK-REGENERATION | Options | Use Energy of Life berserk regeneration | FIXTURE-TRAINING-DECISION | Open mapping |
| CFG-BOT-OPTIONS-USE-A-REVERSE-RETURN-SCROLL-WHEN-YOU-DIE | Options | Use a reverse return scroll when you die | FIXTURE-TRAINING-DECISION | Open mapping |
| CFG-BOT-OPTIONS-USE-A-REVERSE-RETURN-SCROLL-AFTER-RETURNING-TO-TOWN | Options | Use a reverse return scroll after returning to town | FIXTURE-TRAINING-DECISION | Open mapping |
| CFG-BOT-OPTIONS-USE-MONSTER-SUMMON-SCROLLS-PANDORA-S-BOX-IN-THE-TRAINING-AREA | Options | Use monster summon scrolls & Pandora's Box in the training area | FIXTURE-TRAINING-DECISION | Open mapping |
| CFG-BOT-OPTIONS-WAIT-FOR-ALL-STRONG-MONSTERS-TO-BE-KILLED-BEFORE-SUMMONING | Options | Wait for all strong monsters to be killed before summoning | FIXTURE-TRAINING-DECISION | Open mapping |
| CFG-BOT-OPTIONS-USE-SPEED-DRUGS | Options | Use speed drugs | FIXTURE-TRAINING-DECISION | Open mapping |
| CFG-BOT-OPTIONS-ONLY-USE-SPEED-DRUGS-IN-THE-SCRIPT | Options | Only use speed drugs in the script | FIXTURE-TRAINING-DECISION | Open mapping |
| CFG-BOT-OPTIONS-STAY-IN-TRAINING-AREA | Options | Stay in training area | FIXTURE-TRAINING-DECISION | Open mapping |
| CFG-BOT-OPTIONS-ATTACK-STATUE-OF-JUSTICE | Options | Attack Statue of Justice | FIXTURE-TRAINING-DECISION | Open mapping |
| CFG-BOT-OPTIONS-DON-T-SPAWN-A-HORSE | Options | Don't spawn a horse | FIXTURE-TRAINING-DECISION | Open mapping |
| CFG-BOT-OPTIONS-RETREAT-AT-LOW-MP | Options | Retreat at low MP | FIXTURE-TRAINING-DECISION | Open mapping |
| CFG-BOT-OPTIONS-MAINTAIN-PANDORA-COUNT | Options | Maintain Pandora count | FIXTURE-TRAINING-DECISION | Open mapping |
| CFG-BOT-SCRIPT-SKIP-TOWN-SCRIPT-ENTIRELY | Script | Skip town script entirely | FIXTURE-SCRIPT-PROGRESSION | Open mapping |
| CFG-BOT-SCRIPT-CONTINUE-TOWN-SCRIPTS | Script | Continue town scripts | FIXTURE-SCRIPT-PROGRESSION | Open mapping |
| CFG-BOT-SCRIPT-RETURN-WHEN-CAN-T-CONTINUE-SCRIPT | Script | Return when can't continue script | FIXTURE-SCRIPT-PROGRESSION | Open mapping |
| CFG-BOT-SCRIPT-AVOID-STATUE-OF-JUSTICE-IN-SCRIPT | Script | Avoid Statue of Justice in script | FIXTURE-SCRIPT-PROGRESSION | Open mapping |
| CFG-BOT-SCRIPT-SCRIPT-WALK-DELAY | Script | Script walk delay | FIXTURE-SCRIPT-PROGRESSION | Open mapping |
| CFG-BOT-SCRIPT-GO-BACK-A-COORDINATE-IF-STUCK-AFTER | Script | Go back a coordinate if stuck after | FIXTURE-SCRIPT-PROGRESSION | Open mapping |
| CFG-BOT-SCRIPT-RETURN-IF-STUCK-IN-SCRIPT-AFTER | Script | Return if stuck in script after | FIXTURE-SCRIPT-PROGRESSION | Open mapping |
| CFG-BOT-SCRIPT-RIDE-FELLOW-PET-TO-TRAINING-AREA | Script | Ride fellow pet to training area | FIXTURE-SCRIPT-PROGRESSION | Open mapping |
| CFG-BOT-SCRIPT-REMOUNT-IN-CAVES | Script | Remount in caves | FIXTURE-SCRIPT-PROGRESSION | Open mapping |
| CFG-BOT-SCRIPT-USE-TOWN-NPC-TELEPORTER-FOR-LAST-RECALL | Script | Use town NPC teleporter for last recall | FIXTURE-SCRIPT-PROGRESSION | Open mapping |
| CFG-BOT-SCRIPT-USE-TOWN-NPC-TELEPORTER-FOR-LAST-DEATH | Script | Use town NPC teleporter for last death | FIXTURE-SCRIPT-PROGRESSION | Open mapping |
| CFG-BOT-FLOWERS-SUMMON-FLOWERS-IN-THE-TRAINING-AREA | Flowers | Summon flowers in the training area | FIXTURE-FLOWER-SUMMON | Open mapping |


#### Pick filter settings

Apply pick, pickup pet, sell and store flags independently. Several tab names carry nested predicates. Use exact item IDs, supported attributes and fixture ownership. Test group apply against a stable selection and commit only approved fields.

| ID | Tab/group | Observed control | Acceptance fixture | Read availability |
| --- | --- | --- | --- | --- |
| CFG-PICK-FILTER-OPTIONS-PICK-ITEMS-FIRST | Options | Pick items first | FIXTURE-PICKUP-DECISION | Open mapping |
| CFG-PICK-FILTER-OPTIONS-USE-PICK-PET | Options | Use pick pet | FIXTURE-PICKUP-DECISION | Open mapping |
| CFG-PICK-FILTER-OPTIONS-PICK-OTHER-PLAYER-S-ITEMS | Options | Pick other player's items | FIXTURE-PICKUP-DECISION | Open mapping |
| CFG-PICK-FILTER-OPTIONS-PICK-PARTY-ITEMS | Options | Pick party items | FIXTURE-PICKUP-DECISION | Open mapping |
| CFG-PICK-FILTER-OPTIONS-DON-T-PICK-ITEMS | Options | Don't pick items | FIXTURE-PICKUP-DECISION | Open mapping |
| CFG-PICK-FILTER-OPTIONS-ALLOW-SELLING-OF-ALL-ITEM-TYPES | Options | Allow selling of all item types | FIXTURE-PICKUP-DECISION | Open mapping |
| CFG-PICK-FILTER-OPTIONS-ONLY-PICK-RARE-OR-BLUE-ITEMS | Options | Only pick rare or blue items | FIXTURE-PICKUP-DECISION | Open mapping |
| CFG-PICK-FILTER-OPTIONS-ONLY-STORE-RARE-OR-BLUE-ITEMS | Options | Only store rare or blue items | FIXTURE-PICKUP-DECISION | Open mapping |
| CFG-PICK-FILTER-OPTIONS-ONLY-STORE-ITEMS-WITH-PLUS-GT | Options | Only store items with plus >= | FIXTURE-PICKUP-DECISION | Open mapping |
| CFG-PICK-FILTER-OPTIONS-PICK-EVEN-WHEN-INVENTORY-IS-FULL | Options | Pick even when inventory is full | FIXTURE-PICKUP-DECISION | Open mapping |
| CFG-PICK-FILTER-OPTIONS-PICK-WITH-CHARACTER-IF-PET-IS-UNSUMMONED-OR-FULL | Options | Pick with character if pet is unsummoned or full | FIXTURE-PICKUP-DECISION | Open mapping |
| CFG-PICK-FILTER-OPTIONS-DO-NOT-MOVE-PET-ITEMS-EXCEPT-FOR-STORING-SELLING | Options | Do not move pet items except for storing/selling | FIXTURE-PICKUP-DECISION | Open mapping |
| CFG-PICK-FILTER-OPTIONS-DO-NOT-SELL-ITEMS-WITH-PLUS-GT | Options | Do not sell items with plus >= | FIXTURE-PICKUP-DECISION | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-SELECTED-BLUES | Options | Sell items with selected blues | FIXTURE-PICKUP-DECISION | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-BURNED-ITEMS | Options | Sell burned items | FIXTURE-PICKUP-DECISION | Open mapping |
| CFG-PICK-FILTER-OPTIONS-DO-NOT-PICK-ITEMS-ON-GREY-BAR | Options | Do not pick items on grey bar | FIXTURE-PICKUP-DECISION | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-ARMOR-DAMAGE | Options | Store items with Armor Damage | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-ARMOR-DAMAGE | Options | Sell items with Armor Damage | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-ASSIMILATION-PREVENTION | Options | Store items with Assimilation Prevention | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-ASSIMILATION-PREVENTION | Options | Sell items with Assimilation Prevention | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-ASTRAL | Options | Store items with Astral | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-ASTRAL | Options | Sell items with Astral | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-ATTACK-RATE | Options | Store items with Attack Rate | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-ATTACK-RATE | Options | Sell items with Attack Rate | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-AVATAR-INT | Options | Store items with Avatar Int | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-AVATAR-INT | Options | Sell items with Avatar Int | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-AVATAR-STR | Options | Store items with Avatar Str | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-AVATAR-STR | Options | Sell items with Avatar Str | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-BLOCK | Options | Store items with Block | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-BLOCK | Options | Sell items with Block | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-CRITICAL | Options | Store items with Critical | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-CRITICAL | Options | Sell items with Critical | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-CSMP-RESIST | Options | Store items with CSMP Resist | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-CSMP-RESIST | Options | Sell items with CSMP Resist | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-DAMAGE-ABSORPTION | Options | Store items with Damage Absorption | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-DAMAGE-ABSORPTION | Options | Sell items with Damage Absorption | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-DAMAGE-INCREASE | Options | Store items with Damage Increase | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-DAMAGE-INCREASE | Options | Sell items with Damage Increase | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-DAMAGE-REDUCTION | Options | Store items with Damage Reduction | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-DAMAGE-REDUCTION | Options | Sell items with Damage Reduction | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-DAMAGE-TO-HP | Options | Store items with Damage to HP | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-DAMAGE-TO-HP | Options | Sell items with Damage to HP | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-DAMAGE-TO-MP | Options | Store items with Damage to MP | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-DAMAGE-TO-MP | Options | Sell items with Damage to MP | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-DESTRUCTION-BOSS-EXP | Options | Store items with Destruction Boss EXP | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-DESTRUCTION-BOSS-EXP | Options | Sell items with Destruction Boss EXP | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-DESTRUCTION-MONSTER-EXP | Options | Store items with Destruction Monster EXP | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-DESTRUCTION-MONSTER-EXP | Options | Sell items with Destruction Monster EXP | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-DISEASE-RESIST | Options | Store items with Disease Resist | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-DISEASE-RESIST | Options | Sell items with Disease Resist | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-DODGE-FATAL-DAMAGE | Options | Store items with Dodge Fatal Damage | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-DODGE-FATAL-DAMAGE | Options | Sell items with Dodge Fatal Damage | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-DURABILITY-DECREASE | Options | Store items with Durability Decrease | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-DURABILITY-DECREASE | Options | Sell items with Durability Decrease | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-DURABILITY-INCREASE | Options | Store items with Durability Increase | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-DURABILITY-INCREASE | Options | Sell items with Durability Increase | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-EVADE-BLOCK | Options | Store items with Evade Block | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-EVADE-BLOCK | Options | Sell items with Evade Block | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-EVADE-CRITICAL | Options | Store items with Evade Critical | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-EVADE-CRITICAL | Options | Sell items with Evade Critical | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-FEAR-RESIST | Options | Store items with Fear Resist | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-FEAR-RESIST | Options | Sell items with Fear Resist | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-FIRE-RESIST | Options | Store items with Fire Resist | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-FIRE-RESIST | Options | Sell items with Fire Resist | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-FROSTBITE-RESIST | Options | Store items with Frostbite Resist | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-FROSTBITE-RESIST | Options | Sell items with Frostbite Resist | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-HP | Options | Store items with HP | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-HP | Options | Sell items with HP | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-HP-INCREASE | Options | Store items with HP Increase | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-HP-INCREASE | Options | Sell items with HP Increase | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-HP-PER-KILL | Options | Store items with HP per Kill | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-HP-PER-KILL | Options | Sell items with HP per Kill | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-HP-RECOVERY | Options | Store items with HP Recovery | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-HP-RECOVERY | Options | Sell items with HP Recovery | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-HP-MP-REGENERATION | Options | Store items with HP/MP Regeneration | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-HP-MP-REGENERATION | Options | Sell items with HP/MP Regeneration | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-IGNORE-MONSTER-DEFENSE | Options | Store items with Ignore Monster Defense | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-IGNORE-MONSTER-DEFENSE | Options | Sell items with Ignore Monster Defense | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-IMMORTAL | Options | Store items with Immortal | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-IMMORTAL | Options | Sell items with Immortal | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-INT | Options | Store items with Int | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-INT | Options | Sell items with Int | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-ITEM-REINFORCE | Options | Store items with Item Reinforce | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-ITEM-REINFORCE | Options | Sell items with Item Reinforce | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-LIGHTNING-RESIST | Options | Store items with Lightning Resist | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-LIGHTNING-RESIST | Options | Sell items with Lightning Resist | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-LUCK | Options | Store items with Luck | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-LUCK | Options | Sell items with Luck | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-LUCK-INCREASE | Options | Store items with Luck Increase | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-LUCK-INCREASE | Options | Sell items with Luck Increase | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-MAX-REPAIR | Options | Store items with Max Repair | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-MAX-REPAIR | Options | Sell items with Max Repair | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-MOVEMENT-SPEED | Options | Store items with Movement Speed | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-MOVEMENT-SPEED | Options | Sell items with Movement Speed | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-MP | Options | Store items with MP | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-MP | Options | Sell items with MP | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-MP-INCREASE | Options | Store items with MP Increase | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-MP-INCREASE | Options | Sell items with MP Increase | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-MP-PER-KILL | Options | Store items with MP per Kill | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-MP-PER-KILL | Options | Sell items with MP per Kill | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-MP-RECOVERY | Options | Store items with MP Recovery | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-MP-RECOVERY | Options | Sell items with MP Recovery | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-NASRUN-BLOCK-RATE | Options | Store items with Nasrun Block Rate | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-NASRUN-BLOCK-RATE | Options | Sell items with Nasrun Block Rate | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-NOT-REPAIRABLE | Options | Store items with Not Repairable | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-NOT-REPAIRABLE | Options | Sell items with Not Repairable | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-PARRY-RATIO-INCREASE | Options | Store items with Parry Ratio Increase | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-PARRY-RATIO-INCREASE | Options | Sell items with Parry Ratio Increase | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-POISON-RESIST | Options | Store items with Poison Resist | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-POISON-RESIST | Options | Sell items with Poison Resist | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-RESIST-ALL | Options | Store items with Resist All | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-RESIST-ALL | Options | Sell items with Resist All | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-RUNE-MAGIC-DAMAGE | Options | Store items with Rune Magic Damage | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-RUNE-MAGIC-DAMAGE | Options | Sell items with Rune Magic Damage | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-RUNE-MAX-HP | Options | Store items with Rune Max HP | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-RUNE-MAX-HP | Options | Sell items with Rune Max HP | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-RUNE-MAX-MP | Options | Store items with Rune Max MP | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-RUNE-MAX-MP | Options | Sell items with Rune Max MP | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-RUNE-PHYSICAL-DAMAGE | Options | Store items with Rune Physical Damage | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-RUNE-PHYSICAL-DAMAGE | Options | Sell items with Rune Physical Damage | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-RUNE-SKILL-COOLDOWN | Options | Store items with Rune Skill Cooldown | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-RUNE-SKILL-COOLDOWN | Options | Sell items with Rune Skill Cooldown | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-SELF-PARTY-DAMAGE-UP | Options | Store items with Self Party Damage Up | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-SELF-PARTY-DAMAGE-UP | Options | Sell items with Self Party Damage Up | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-SHARE-PARTY-DAMAGE-UP | Options | Store items with Share Party Damage Up | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-SHARE-PARTY-DAMAGE-UP | Options | Sell items with Share Party Damage Up | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-SKY-TEMPLE-EXP | Options | Store items with Sky Temple EXP | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-SKY-TEMPLE-EXP | Options | Sell items with Sky Temple EXP | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-SLEEP-RESIST | Options | Store items with Sleep Resist | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-SLEEP-RESIST | Options | Sell items with Sleep Resist | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-STEADY | Options | Store items with Steady | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-STEADY | Options | Sell items with Steady | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-STR | Options | Store items with Str | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-STR | Options | Sell items with Str | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-STUN-RESIST | Options | Store items with Stun Resist | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-STUN-RESIST | Options | Sell items with Stun Resist | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-WEAPON-REFLECT-DAMAGE | Options | Store items with Weapon Reflect Damage | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-WEAPON-REFLECT-DAMAGE | Options | Sell items with Weapon Reflect Damage | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-STORE-ITEMS-WITH-ZOMBIE-RESIST | Options | Store items with Zombie Resist | FIXTURE-ATTRIBUTE-STORAGE | Open mapping |
| CFG-PICK-FILTER-OPTIONS-SELL-ITEMS-WITH-ZOMBIE-RESIST | Options | Sell items with Zombie Resist | FIXTURE-ATTRIBUTE-SALE | Open mapping |
| CFG-PICK-FILTER-STORE-GOLD-GOLD-KEEP-AMOUNT | Store Gold | Gold keep amount | FIXTURE-STORAGE-GOLD | Open mapping |
| CFG-PICK-FILTER-STORE-GOLD-TAKE-GOLD-FROM-STORAGE | Store Gold | Take gold from storage | FIXTURE-STORAGE-GOLD | Open mapping |
| CFG-PICK-FILTER-STORE-GOLD-TAKE-GOLD-FROM-GUILD-STORAGE | Store Gold | Take gold from guild storage | FIXTURE-STORAGE-GOLD | Open mapping |
| CFG-PICK-FILTER-STORE-GOLD-STORE-GOLD-IN-STORAGE-MAXIMUM-AMOUNT-0-NO-LIMIT | Store Gold | Store gold in storage (maximum amount, 0 = no limit) | FIXTURE-STORAGE-GOLD | Open mapping |
| CFG-PICK-FILTER-STORE-GOLD-STORE-GOLD-IN-GUILD-STORAGE-MAXIMUM-AMOUNT-0-NO-LIMIT | Store Gold | Store gold in guild storage (maximum amount, 0 = no limit) | FIXTURE-STORAGE-GOLD | Open mapping |
| CFG-PICK-FILTER-DISMANTLE-WHITE-ITEMS | Dismantle | White items | FIXTURE-DISMANTLE-DECISION | Open mapping |
| CFG-PICK-FILTER-DISMANTLE-PLUSSED-ITEMS-LT | Dismantle | Plussed items < | FIXTURE-DISMANTLE-DECISION | Open mapping |
| CFG-PICK-FILTER-DISMANTLE-BLUE-ITEMS | Dismantle | Blue items | FIXTURE-DISMANTLE-DECISION | Open mapping |
| CFG-PICK-FILTER-DISMANTLE-RARE-ITEMS | Dismantle | Rare items | FIXTURE-DISMANTLE-DECISION | Open mapping |
| CFG-PICK-FILTER-DISMANTLE-AUTO-DISMANTLE-BEFORE-BLACKSMITH | Dismantle / Auto dismantle before... | Blacksmith | FIXTURE-DISMANTLE-DECISION | Open mapping |
| CFG-PICK-FILTER-DISMANTLE-AUTO-DISMANTLE-BEFORE-GROCERY-TRADER | Dismantle / Auto dismantle before... | Grocery trader | FIXTURE-DISMANTLE-DECISION | Open mapping |
| CFG-PICK-FILTER-DISMANTLE-AUTO-DISMANTLE-BEFORE-HERBALIST | Dismantle / Auto dismantle before... | Herbalist | FIXTURE-DISMANTLE-DECISION | Open mapping |
| CFG-PICK-FILTER-DISMANTLE-AUTO-DISMANTLE-BEFORE-STORAGE | Dismantle / Auto dismantle before... | Storage | FIXTURE-DISMANTLE-DECISION | Open mapping |
| CFG-PICK-FILTER-DISMANTLE-AUTO-DISMANTLE-BEFORE-GUILD-STORAGE | Dismantle / Auto dismantle before... | Guild storage | FIXTURE-DISMANTLE-DECISION | Open mapping |


#### Conditions settings

Keep a builder with named ordered actions and all-of predicates. Resolve control behavior during a native script from the audit and supported adapter surface.

| ID | Tab/group | Observed control | Acceptance fixture | Read availability |
| --- | --- | --- | --- | --- |
| CFG-CONDITIONS-OPTIONS-EXECUTE-CONDITIONS-DURING-SCRIPTS | Options | Execute conditions during scripts | FIXTURE-CONDITION-DURING-SCRIPT | Open mapping |


#### Quest settings

Keep linked quest identity, active/catalog states, and ordered progression with the correct character and region. Exercise each option in a fixture before any native change.

| ID | Tab/group | Observed control | Acceptance fixture | Read availability |
| --- | --- | --- | --- | --- |
| CFG-QUEST-OPTIONS-RETRIEVE-QUESTS-ABOVE-YOUR-LEVEL | Options | Retrieve quests above your level | FIXTURE-QUEST-TRANSITION | Open mapping |
| CFG-QUEST-OPTIONS-DO-NOT-TURN-IN-QUESTS-IF-EXP-RATIO-IS-NOT-100-PERCENT | Options | Do not turn in quests if EXP ratio is not 100% | FIXTURE-QUEST-TRANSITION | Open mapping |
| CFG-QUEST-OPTIONS-WALK-BACK-TO-TOWN-FROM-YOUR-TRAINING-AREA-TO-TURN-IN-QUESTS | Options | Walk back to town from your training area to turn in quests | FIXTURE-QUEST-TRANSITION | Open mapping |
| CFG-QUEST-OPTIONS-DO-NOT-TURN-IN-QUESTS-UNTIL-ALL-ENABLED-QUESTS-ARE-COMPLETED | Options | Do not turn in quests until all enabled quests are completed | FIXTURE-QUEST-TRANSITION | Open mapping |
| CFG-QUEST-OPTIONS-COMPLETE-QUESTS-ON-THE-WAY-TO-THE-TRAINING-AREA | Options | Complete quests on the way to the training area | FIXTURE-QUEST-TRANSITION | Open mapping |
| CFG-QUEST-OPTIONS-COMPLETE-EVENT-QUESTS-WHILE-IN-TOWN | Options | Complete event quests while in town | FIXTURE-QUEST-TRANSITION | Open mapping |
| CFG-QUEST-OPTIONS-DANGER-MODE | Options | Danger mode | FIXTURE-QUEST-TRANSITION | Open mapping |
| CFG-QUEST-OPTIONS-CHANGE-TRAINING-AREA-WHEN-QUEST-COMPLETES | Options | Change training area when quest completes | FIXTURE-QUEST-TRANSITION | Open mapping |


#### Pet settings

Separate attack, transport, pickup and fellow context and independently confirm status, supply, growth and allowed commands for the active pet.

| ID | Tab/group | Observed control | Acceptance fixture | Read availability |
| --- | --- | --- | --- | --- |
| CFG-PET-ATTACK-PET-DON-T-ATTACK-MONSTERS | Attack Pet | Don't attack monsters | FIXTURE-ATTACK-PET-DECISION | Open mapping |
| CFG-PET-ATTACK-PET-USE-ATTACK-PET | Attack Pet | Use attack pet | FIXTURE-ATTACK-PET-DECISION | Open mapping |
| CFG-PET-ATTACK-PET-ONLY-IN-TOWN | Attack Pet | only in town | FIXTURE-ATTACK-PET-DECISION | Open mapping |
| CFG-PET-ATTACK-PET-ONLY-AT-TRAINING-AREA | Attack Pet | only at training area | FIXTURE-ATTACK-PET-DECISION | Open mapping |
| CFG-PET-ATTACK-PET-AUTO-SUMMON-ATTACK-PET | Attack Pet | Auto summon attack pet | FIXTURE-ATTACK-PET-DECISION | Open mapping |
| CFG-PET-ATTACK-PET-ONLY-IF-HP-POTIONS-ARE-PRESENT | Attack Pet | only if HP potions are present | FIXTURE-ATTACK-PET-DECISION | Open mapping |
| CFG-PET-ATTACK-PET-AUTO-REVIVE-ATTACK-PET | Attack Pet | Auto revive attack pet | FIXTURE-ATTACK-PET-DECISION | Open mapping |
| CFG-PET-ATTACK-PET-ONLY-IF-THERE-AREN-T-ANY-REVIVE-ITEMS | Attack Pet | only if there aren't any revive items | FIXTURE-ATTACK-PET-DECISION | Open mapping |
| CFG-PET-ATTACK-PET-RETURN-TO-TOWN-WHEN-THE-ATTACK-PET-DIES | Attack Pet | Return to town when the attack pet dies | FIXTURE-ATTACK-PET-DECISION | Open mapping |
| CFG-PET-ATTACK-PET-AUTO-RECALL-STUCK-ATTACK-PET | Attack Pet | Auto-recall stuck attack pet | FIXTURE-ATTACK-PET-DECISION | Open mapping |
| CFG-PET-ATTACK-PET-PROTECT-THE-ATTACK-PET | Attack Pet | Protect the attack pet | FIXTURE-ATTACK-PET-DECISION | Open mapping |
| CFG-PET-FELLOW-ENABLE-FELLOW-UNIQUE-SKILLS | Fellow | Enable fellow unique skills | FIXTURE-FELLOW-BEHAVIOR | Open mapping |
| CFG-PET-FELLOW-ENABLE-FELLOW-READIED-SKILLS | Fellow | Enable fellow readied skills | FIXTURE-FELLOW-BEHAVIOR | Open mapping |
| CFG-PET-FELLOW-USE-POTION-OF-GROWTH | Fellow | Use Potion of Growth | FIXTURE-FELLOW-BEHAVIOR | Open mapping |
| CFG-PET-FELLOW-USE-FELLOW-PET-SP-RECALL-IN-TOWN | Fellow | Use fellow pet SP recall in town | FIXTURE-FELLOW-BEHAVIOR | Open mapping |


#### Trade settings

Use disposable routes and cargo. Tie loop acceptance to ordered itinerary, active transport, quantities and job state.

| ID | Tab/group | Observed control | Acceptance fixture | Read availability |
| --- | --- | --- | --- | --- |
| CFG-TRADE-OPTIONS-REPEAT-TRADE-LOOP | Options | Repeat trade loop | FIXTURE-TRADE-LOOP | Open mapping |
| CFG-TRADE-OPTIONS-ATTACK-SPAWNED-THIEVES | Options | Attack spawned thieves | FIXTURE-TRADE-LOOP | Open mapping |
| CFG-TRADE-OPTIONS-USE-RETURN-SCROLL-AFTER-LOOP-COMPLETES | Options | Use return scroll after loop completes | FIXTURE-TRADE-LOOP | Open mapping |
| CFG-TRADE-OPTIONS-SKIP-TOWN-LOOP | Options | Skip town loop | FIXTURE-TRADE-LOOP | Open mapping |
| CFG-TRADE-OPTIONS-STAY-ON-TRANSPORT | Options | Stay on transport | FIXTURE-TRADE-LOOP | Open mapping |
| CFG-TRADE-OPTIONS-STAY-OFF-TRANSPORT | Options | Stay off transport | FIXTURE-TRADE-LOOP | Open mapping |
| CFG-TRADE-OPTIONS-REMOUNT-TRANSPORT | Options | Remount transport | FIXTURE-TRADE-LOOP | Open mapping |


#### Alchemy settings

Use eligible disposable gear and mode-specific materials. Validate queue order, revision, availability, target change, stop behavior and receipt. Never run a destructive operation on the production inventory during verification.

| ID | Tab/group | Observed control | Acceptance fixture | Read availability |
| --- | --- | --- | --- | --- |
| CFG-ALCHEMY-GEAR-SHOW-EVERY-ITEM-LIKE-PHBOT-NOT-ONLY-GEAR-THAT-TAKES-ELIXIRS | Gear | Show every item (like phBot), not only gear that takes elixirs | FIXTURE-ALCHEMY-QUEUE | Open mapping |
| CFG-ALCHEMY-GEAR-LUCKY-POWDER-PROOF | Gear | Lucky powder / Proof | FIXTURE-ALCHEMY-QUEUE | Open mapping |
| CFG-ALCHEMY-GEAR-ASTRAL | Gear | Astral | FIXTURE-ALCHEMY-QUEUE | Open mapping |
| CFG-ALCHEMY-GEAR-STEADY | Gear | Steady | FIXTURE-ALCHEMY-QUEUE | Open mapping |
| CFG-ALCHEMY-GEAR-IMMORTAL | Gear | Immortal | FIXTURE-ALCHEMY-QUEUE | Open mapping |
| CFG-ALCHEMY-GEAR-LUCKY-STONE | Gear | Lucky stone | FIXTURE-ALCHEMY-QUEUE | Open mapping |
| CFG-ALCHEMY-GEAR-STOP-AFTER-ATTEMPT | Gear | Stop after attempt | FIXTURE-ALCHEMY-QUEUE | Open mapping |
| CFG-ALCHEMY-GEAR-MOVE-ON-AFTER-PLUS-FAILURE | Gear | Move on after plus failure | FIXTURE-ALCHEMY-QUEUE | Open mapping |
| CFG-ALCHEMY-GEAR-STOP-ALL-IF-DESTROYED | Gear | Stop all if destroyed | FIXTURE-ALCHEMY-QUEUE | Open mapping |


#### Social settings

Partition party, union, guild and nearby players. Review exact recipients in fixture actions, native role capability and current relationship.

| ID | Tab/group | Observed control | Acceptance fixture | Read availability |
| --- | --- | --- | --- | --- |
| CFG-SOCIAL-OPTIONS-ACCEPT-INVITE-ACCEPT-ALL-PARTY-INVITES | Options / Accept / Invite | Accept all party invites | FIXTURE-PARTY-INVITE | Open mapping |
| CFG-SOCIAL-OPTIONS-ACCEPT-INVITE-ACCEPT-PARTY-INVITES-FROM-LIST | Options / Accept / Invite | Accept party invites from list | FIXTURE-PARTY-INVITE | Open mapping |
| CFG-SOCIAL-OPTIONS-ACCEPT-INVITE-INVITE-ALL-PLAYERS | Options / Accept / Invite | Invite all players | FIXTURE-PARTY-INVITE | Open mapping |
| CFG-SOCIAL-OPTIONS-ACCEPT-INVITE-INVITE-ONLY-FROM-THE-LIST | Options / Accept / Invite | Invite only from the list | FIXTURE-PARTY-INVITE | Open mapping |
| CFG-SOCIAL-OPTIONS-ACCEPT-INVITE-LEAVE-IF-LEADER-IS-NOT-IN-THE-LIST | Options / Accept / Invite | Leave if leader is not in the list | FIXTURE-PARTY-INVITE | Open mapping |
| CFG-SOCIAL-OPTIONS-ACCEPT-INVITE-LEAVE-IF-LEADER-IS-IN-THE-TRAINING-AREA | Options / Accept / Invite | Leave if leader is in the training area | FIXTURE-PARTY-INVITE | Open mapping |
| CFG-SOCIAL-OPTIONS-ACCEPT-INVITE-INVITE-OTHER-PLAYERS-TO-THE-PARTY-ENABLES-INVITE | Options / Accept / Invite | Invite other players to the party (enables invite) | FIXTURE-PARTY-INVITE | Open mapping |
| CFG-SOCIAL-OPTIONS-ACCEPT-INVITE-ONLY-ACCEPT-INVITES-AT-THE-TRAINING-AREA | Options / Accept / Invite | Only accept invites at the training area | FIXTURE-PARTY-INVITE | Open mapping |
| CFG-SOCIAL-OPTIONS-ACCEPT-INVITE-SELECT-NEW-SPAWNS-AS-A-PARTY-BOTS-ON-THIS-PC | Options / Accept / Invite | Select new spawns as a party (bots on this PC) | FIXTURE-PARTY-INVITE | Open mapping |
| CFG-SOCIAL-OPTIONS-ACCEPT-INVITE-ACCEPT-PARTY-INVITES-FROM-OTHER-PLAYERS | Options / Accept / Invite | Accept party invites from other players | FIXTURE-PARTY-INVITE | Open mapping |
| CFG-SOCIAL-OPTIONS-ACCEPT-INVITE-ALLOW-OTHER-PARTY-MEMBERS-TO-INVITE-PLAYERS | Options / Accept / Invite | Allow other party members to invite players | FIXTURE-PARTY-INVITE | Open mapping |
| CFG-SOCIAL-OPTIONS-ACCEPT-INVITE-REFUSE-INVITES-FROM-PLAYERS-NOT-IN-THE-LIST | Options / Accept / Invite | Refuse invites from players not in the list | FIXTURE-PARTY-INVITE | Open mapping |
| CFG-SOCIAL-MATCHING-AUTO-FORM-PARTY-MATCHING | Matching | Auto form party matching | FIXTURE-PARTY-MATCHING | Open mapping |
| CFG-SOCIAL-MATCHING-DO-NOT-AUTOMATICALLY-REMOVE-MATCHING | Matching | Do not automatically remove matching | FIXTURE-PARTY-MATCHING | Open mapping |
| CFG-SOCIAL-MATCHING-JOIN-BY-NAME | Matching | Join by name | FIXTURE-PARTY-MATCHING | Open mapping |
| CFG-SOCIAL-MATCHING-JOIN-BY-TITLE | Matching | Join by title | FIXTURE-PARTY-MATCHING | Open mapping |
| CFG-SOCIAL-MATCHING-BLOCK-PLAYERS-THAT-ARE-NOT-IN-THE-LIST-MAX-20 | Matching | Block players that are not in the list (max 20) | FIXTURE-PARTY-MATCHING | Open mapping |
| CFG-SOCIAL-MATCHING-PASSWORD | Matching | Password | FIXTURE-PARTY-MATCHING | Open mapping |
| CFG-SOCIAL-TAXI-OPTIONS-SETTINGS-KICK-PLAYERS-FROM-PARTY-WHEN-TIME-IS-UP | Taxi Options / Settings | Kick players from party when time is up | FIXTURE-TAXI-EXPIRY | Open mapping |
| CFG-SOCIAL-TAXI-OPTIONS-SETTINGS-ADD-PARTY-MATCHING-JOINS-TO-TAXI | Taxi Options / Settings | Add party matching joins to taxi | FIXTURE-TAXI-EXPIRY | Open mapping |
| CFG-SOCIAL-TAXI-OPTIONS-SETTINGS-BLACKLIST-AFTER | Taxi Options / Settings | Blacklist after | FIXTURE-TAXI-EXPIRY | Open mapping |
| CFG-SOCIAL-FORGOTTEN-WORLD-ACCEPT-SUMMONS | Forgotten World | Accept summons | FIXTURE-SUMMON-ACCEPTANCE | Open mapping |


#### Academy settings

Test unjoined and enrolled members, invite selections, applicant matching and credential placeholders. A password is a sensitive write-only field if supported. Use fixture values and never expose saved secret text.

| ID | Tab/group | Observed control | Acceptance fixture | Read availability |
| --- | --- | --- | --- | --- |
| CFG-ACADEMY-OPTIONS-ACCEPT-INVITE-ACCEPT-ALL-ACADEMY-INVITES | Options / Accept / Invite | Accept all academy invites | FIXTURE-ACADEMY-INVITE | Open mapping |
| CFG-ACADEMY-OPTIONS-ACCEPT-INVITE-ACCEPT-ACADEMY-INVITES-FROM-LIST | Options / Accept / Invite | Accept academy invites from list | FIXTURE-ACADEMY-INVITE | Open mapping |
| CFG-ACADEMY-OPTIONS-ACCEPT-INVITE-INVITE-ALL-PLAYERS | Options / Accept / Invite | Invite all players | FIXTURE-ACADEMY-INVITE | Open mapping |
| CFG-ACADEMY-OPTIONS-ACCEPT-INVITE-INVITE-ONLY-FROM-THE-LIST | Options / Accept / Invite | Invite only from the list | FIXTURE-ACADEMY-INVITE | Open mapping |
| CFG-ACADEMY-OPTIONS-ACCEPT-INVITE-ACCEPT-JOIN-INVITATIONS | Options / Accept / Invite | Accept join invitations | FIXTURE-ACADEMY-INVITE | Open mapping |
| CFG-ACADEMY-OPTIONS-ACCEPT-INVITE-INVITE-PLAYERS-TO-THE-ACADEMY | Options / Accept / Invite | Invite players to the academy | FIXTURE-ACADEMY-INVITE | Open mapping |
| CFG-ACADEMY-OPTIONS-ACCEPT-INVITE-AUTO-GRADUATE-FROM-ACADEMY | Options / Accept / Invite | Auto graduate from academy | FIXTURE-ACADEMY-INVITE | Open mapping |
| CFG-ACADEMY-OPTIONS-ACCEPT-INVITE-REFUSE-INVITES-FROM-PLAYERS-NOT-IN-THE-LIST | Options / Accept / Invite | Refuse invites from players not in the list | FIXTURE-ACADEMY-INVITE | Open mapping |
| CFG-ACADEMY-OPTIONS-ACCEPT-INVITE-PASSWORD | Options / Accept / Invite | Password | FIXTURE-ACADEMY-INVITE | Open mapping |
| CFG-ACADEMY-MATCHING-AUTO-FORM-ACADEMY-MATCHING | Matching | Auto form academy matching | FIXTURE-ACADEMY-MATCHING | Open mapping |
| CFG-ACADEMY-MATCHING-APPRENTICE | Matching | Apprentice | FIXTURE-ACADEMY-MATCHING | Open mapping |
| CFG-ACADEMY-MATCHING-ASSISTANT | Matching | Assistant | FIXTURE-ACADEMY-MATCHING | Open mapping |
| CFG-ACADEMY-MATCHING-JOIN-BY-NAME | Matching | Join by name | FIXTURE-ACADEMY-MATCHING | Open mapping |
| CFG-ACADEMY-MATCHING-JOIN-BY-TITLE | Matching | Join by title | FIXTURE-ACADEMY-MATCHING | Open mapping |


#### Economy settings

Stall automation is a native setting family. Public listing consent, native stock acceptance and private sales retention remain separate features.

| ID | Tab/group | Observed control | Acceptance fixture | Read availability |
| --- | --- | --- | --- | --- |
| CFG-ECONOMY-OPTIONS-AUTOMATICALLY-STALL-ITEMS-WHEN-AT-LEAST | Options | Automatically stall items when at least | FIXTURE-STALL-OPERATION | Open mapping |
| CFG-ECONOMY-OPTIONS-EXECUTE-TOWN-SCRIPT-BEFORE-OPENING-THE-STALL | Options | Execute town script before opening the stall | FIXTURE-STALL-OPERATION | Open mapping |
| CFG-ECONOMY-OPTIONS-DO-NOT-REFILL-STALL-UNTIL-IT-IS-EMPTY | Options | Do not refill stall until it is empty | FIXTURE-STALL-OPERATION | Open mapping |


### Verified saved protection read catalog

The previously exercised Blade comparison covers 92 explicitly projected fields. Read source is the active saved profile with exact owner/installation/account/profile scope. The UI distinguishes unavailable snapshot, omitted field and configured false or zero. Changed values publish on the next report with periodic full refresh. Current APIs expose these as reads. Editing each field and its gameplay effect remain separate acceptance work. [Field schema](backend/src/protection-fields.json) · [Dated read comparisons](PLAN.md#saved-protection-comparisons-on-2026-11-30) · [Private endpoint](docs/api.md#saved-protection-settings)

| Read ID | Native section | Observed field | API key | Validated value |
| --- | --- | --- | --- | --- |
| READ-USEHP | Potions | Auto use HP | `UseHP` | Boolean |
| READ-HPUSEPERCENT | Potions | HP potion threshold | `HPUsePercent` | 0–100 percent |
| READ-HPUSEDELAY | Potions | HP potion delay | `HPUseDelay` | 0–600,000 ms |
| READ-USEHPGRAINS | Potions | Use HP grains | `UseHPGrains` | Boolean |
| READ-PREFER-HP-GRAINS | Potions | Prefer HP grains | `Prefer HP Grains` | Boolean |
| READ-SITHP | Potions | Auto sit HP | `SitHP` | Boolean |
| READ-HPSITPERCENT | Potions | HP sit threshold | `HPSitPercent` | 0–100 percent |
| READ-USEVIGORHP | Potions | Auto vigor HP | `UseVigorHP` | Boolean |
| READ-VIGORHPUSEPERCENT | Potions | HP vigor threshold | `VigorHPUsePercent` | 0–100 percent |
| READ-VIGORHPDELAY | Potions | HP vigor delay | `VigorHPDelay` | 0–600,000 ms |
| READ-USEMP | Potions | Auto use MP | `UseMP` | Boolean |
| READ-MPUSEPERCENT | Potions | MP potion threshold | `MPUsePercent` | 0–100 percent |
| READ-MPUSEDELAY | Potions | MP potion delay | `MPUseDelay` | 0–600,000 ms |
| READ-USEMPGRAINS | Potions | Use MP grains | `UseMPGrains` | Boolean |
| READ-PREFER-MP-GRAINS | Potions | Prefer MP grains | `Prefer MP Grains` | Boolean |
| READ-SITMP | Potions | Auto sit MP | `SitMP` | Boolean |
| READ-MPSITPERCENT | Potions | MP sit threshold | `MPSitPercent` | 0–100 percent |
| READ-USEVIGORMP | Potions | Auto vigor MP | `UseVigorMP` | Boolean |
| READ-VIGORMPUSEPERCENT | Potions | MP vigor threshold | `VigorMPUsePercent` | 0–100 percent |
| READ-VIGORMPDELAY | Potions | MP vigor delay | `VigorMPDelay` | 0–600,000 ms |
| READ-USEUNI | Potions | Auto use universal pills | `UseUni` | Boolean |
| READ-UNIVERSALDELAY | Potions | Universal pill delay | `UniversalDelay` | 0–600,000 ms |
| READ-USEPURIFICATION | Potions | Auto use purification pills | `UsePurification` | Boolean |
| READ-PURIFICATIONDELAY | Potions | Purification pill delay | `PurificationDelay` | 0–600,000 ms |
| READ-USEINVISIBLEDETECT | Potions | Auto use Invisibility Detection | `UseInvisibleDetect` | Boolean |
| READ-USERECOVERYPET | Potions | Auto heal attack pet | `UseRecoveryPet` | Boolean |
| READ-RECOVERYPETPERCENT | Potions | Attack pet heal threshold | `RecoveryPetPercent` | 0–100 percent |
| READ-USERECOVERYHORSE | Potions | Auto heal transport | `UseRecoveryHorse` | Boolean |
| READ-RECOVERYHORSEPERCENT | Potions | Transport heal threshold | `RecoveryHorsePercent` | 0–100 percent |
| READ-TRANSPORTCURE | Potions | Auto use cure potions on pet/transport | `TransportCure` | Boolean |
| READ-HGP | Potions | Auto use HGP potions | `HGP` | Boolean |
| READ-HGP-AT-AMOUNT | Potions | HGP threshold | `HGP At Amount` | 0–100 percent |
| READ-SOCKET-STONE-OF-LIBERATION | Sockets | Socket Stone of Liberation | `Socket Stone of Liberation` | Boolean |
| READ-SOCKET-STONE-OF-STAMINA | Sockets | Socket Stone of Stamina | `Socket Stone of Stamina` | Boolean |
| READ-SOCKET-STONE-OF-STAMINA-PERCENT | Sockets | Stamina threshold | `Socket Stone of Stamina Percent` | 0–100 percent |
| READ-SOCKET-STONE-OF-RECOVERY | Sockets | Socket Stone of Recovery | `Socket Stone of Recovery` | Boolean |
| READ-SOCKET-STONE-OF-RECOVERY-PERCENT | Sockets | Recovery threshold | `Socket Stone of Recovery Percent` | 0–100 percent |
| READ-SOCKET-STONE-OF-MAGIC-POWER | Sockets | Socket Stone of Magic Power | `Socket Stone of Magic Power` | Boolean |
| READ-SOCKET-STONE-OF-MAGIC-POWER-PERCENT | Sockets | Magic Power threshold | `Socket Stone of Magic Power Percent` | 0–100 percent |
| READ-SOCKET-STONE-OF-BLOCK | Sockets | Socket Stone of Block | `Socket Stone of Block` | Boolean |
| READ-SOCKET-STONE-OF-BLOCK-PERCENT | Sockets | Block threshold | `Socket Stone of Block Percent` | 0–100 percent |
| READ-SOCKET-STONE-OF-IRON-WALL | Sockets | Socket Stone of Iron Wall | `Socket Stone of Iron Wall` | Boolean |
| READ-SOCKET-STONE-OF-IRON-WALL-PERCENT | Sockets | Iron Wall threshold | `Socket Stone of Iron Wall Percent` | 0–100 percent |
| READ-SOCKET-STONE-OF-CONCENTRATION | Sockets | Socket Stone of Concentration | `Socket Stone of Concentration` | Boolean |
| READ-SOCKET-STONE-OF-RAPIDITY | Sockets | Socket Stone of Rapidity | `Socket Stone of Rapidity` | Boolean |
| READ-RETURN-HP | Return · Potions and inventory | Return at HP potion threshold | `return.HP` | Boolean |
| READ-RETURN-HPRETURNAMOUNT | Return · Potions and inventory | HP potion threshold | `return.HPReturnAmount` | 0–1,000 count |
| READ-RETURN-MP | Return · Potions and inventory | 5 or fewer MP potions left | `return.MP` | Boolean |
| READ-RETURN-UNIVERSAL | Return · Potions and inventory | Out of universal pills | `return.Universal` | Boolean |
| READ-RETURN-VIGOR | Return · Potions and inventory | Out of vigors | `return.Vigor` | Boolean |
| READ-RETURN-ARROWS-BOLTS | Return · Potions and inventory | Out of arrows/bolts | `return.Arrows/Bolts` | Boolean |
| READ-RETURN-SPEED | Return · Potions and inventory | Out of speed scrolls | `return.Speed` | Boolean |
| READ-RETURN-INVENTORY | Return · Potions and inventory | Inventory is full | `return.Inventory` | Boolean |
| READ-RETURN-WEAPON-DURABILITY | Return · Potions and inventory | Weapon durability | `return.Weapon Durability` | Boolean |
| READ-RETURN-SHIELD-DURABILITY | Return · Potions and inventory | Shield durability | `return.Shield Durability` | Boolean |
| READ-RETURN-ARMOR-DURABILITY | Return · Potions and inventory | Armor durability | `return.Armor Durability` | Boolean |
| READ-RETURN-UNION-PARTY-TICKETS | Return · Potions and inventory | Union Party Tickets | `return.Union Party Tickets` | Boolean |
| READ-RETURN-ENERGY-OF-LIFE | Return · Potions and inventory | Energy of Life | `return.Energy of Life` | Boolean |
| READ-RETURN-RETURNBEFORENEXTHOUR | Return · Time | Return before next hour | `return.ReturnBeforeNextHour` | Boolean |
| READ-RETURN-RETURNBEFORENEXTHOURMINUTES | Return · Time | Minutes before next hour | `return.ReturnBeforeNextHourMinutes` | 0–59 minutes |
| READ-RETURN-RETURNEVERY | Return · Time | Return every interval | `return.ReturnEvery` | Boolean |
| READ-RETURN-RETURNEVERYMINUTES | Return · Time | Return interval | `return.ReturnEveryMinutes` | 0–100,000 minutes |
| READ-RETURN-RETURNAT | Return · Time | Return at a set time | `return.ReturnAt` | Boolean |
| READ-RETURN-RETURNATSTOP | Return · Time | Stop after scheduled return | `return.ReturnAtStop` | Boolean |
| READ-RETURN-RETURNANDDISCONNECT | Return · Time | Return and disconnect | `return.ReturnAndDisconnect` | Boolean |
| READ-RETURN-RETURNANDDISCONNECTMINUTES | Return · Time | Return and disconnect interval | `return.ReturnAndDisconnectMinutes` | 0–100,000 minutes |
| READ-RETURN-RETURNSTYRIA | Return · Time | Return for Styria | `return.ReturnStyria` | Boolean |
| READ-RETURN-RETURNSTYRIASTOP | Return · Time | Stop for Styria | `return.ReturnStyriaStop` | Boolean |
| READ-RETURN-RETURNPARTYLESSTHAN | Return · Time | Return below party size | `return.ReturnPartyLessThan` | Boolean |
| READ-RETURN-RETURNPARTYLESSTHANAMOUNT | Return · Time | Party size threshold | `return.ReturnPartyLessThanAmount` | 0–8 count |
| READ-RETURN-DISCONNECT | Return · Time | Disconnect every interval | `return.Disconnect` | Boolean |
| READ-RETURN-DISCONNECTMINUTES | Return · Time | Disconnect interval | `return.DisconnectMinutes` | 0–100,000 minutes |
| READ-RETURN-RESET-PLAY-TIME | Return · Time | Reset play time (VTC) | `return.Reset Play Time` | Boolean |
| READ-RETURN-RESET-PLAY-TIME-RATIO | Return · Time | Reset play time EXP ratio | `return.Reset Play Time Ratio` | 0–100 percent |
| READ-RETURN-DEATH | Return · Training | Return when dead | `return.Death` | Boolean |
| READ-RETURN-RETURNIMMEDIATELYDEADOUTSIDETRAININGAREA | Return · Training | Return immediately if dead outside the training area | `return.ReturnImmediatelyDeadOutsideTrainingArea` | Boolean |
| READ-RETURN-RETURNIFNOTATTACKEDWITHIN | Return · Training | Return if not attacked | `return.ReturnIfNotAttackedWithin` | Boolean |
| READ-RETURN-RETURNIFNOTATTACKEDWITHINMINUTES | Return · Training | Time without an attack | `return.ReturnIfNotAttackedWithinMinutes` | 0–100,000 minutes |
| READ-RETURN-UNIQUE | Return · Training | Unique spawns near you | `return.Unique` | Boolean |
| READ-RETURN-TRANSPORTDEATH | Return · Training | Job transport dies | `return.TransportDeath` | Boolean |
| READ-RETURN-RETURNPINKSTATUS | Return · Training | Pink status | `return.ReturnPinkStatus` | Boolean |
| READ-RETURN-RETURNMURDERSTATUS | Return · Training | Murder status (disconnect) | `return.ReturnMurderStatus` | Boolean |
| READ-RETURN-TELEPORTWAIT | Return · Training | Teleport wait | `return.TeleportWait` | 0–600,000 ms |
| READ-RETURN-PET-RECOVERY | Pet return | Pet recovery kits | `return.Pet Recovery` | Boolean |
| READ-RETURN-PET-REVIVE | Pet return | Pet revive | `return.Pet Revive` | Boolean |
| READ-RETURN-PET-FEED | Pet return | Pet feed | `return.Pet Feed` | Boolean |
| READ-RETURN-PET-ABNORMAL-STATE | Pet return | Abnormal state | `return.Pet Abnormal State` | Boolean |
| READ-RETURN-TRANSPORT-RECOVERY | Pet return | Transport recovery kits | `return.Transport Recovery` | Boolean |
| READ-RETURN-PICK-PET-FULL | Pet return | Pick pet full | `return.Pick Pet Full` | Boolean |
| READ-STAT-ADD | Stat points | Automatically add stat points | `stat.Add` | Boolean |
| READ-STAT-STR | Stat points | Strength | `stat.Str` | 0–1,000 count |
| READ-STAT-INT | Stat points | Intelligence | `stat.Int` | 0–1,000 count |


## 3D viewer

**Schedule.** Design and record the full viewer scope now. Start its implementation only after all non-3D and legacy acceptance closes. All Sroster 3D paths are open. The reference work used one specifically approved scene and reported what actually rendered. [Dated 3D reference checks](PLAN.md#3d-reference-checks--2026-11-30)

| ID | Reference or Sroster requirement | Acceptance |
| --- | --- | --- |
| 3D-FIRST-OPEN | The character Map and 3D entry warns that first opening an unseen scene may upload assets from phBot’s local game files. The reference offers Open and a remember-choice control. A permission granted for one scene covers that scene. | Use licensed/authorized game assets and a dedicated scene target. Verify disclosure before transfer, dismissal, consent for the current region/scene and the intended scope of remembering. Inspect that unrelated paths and private configuration cannot be transferred. |
| 3D-ACCESS | Authorize each scene subscription against current character access, server/region and installation. Equipment-sensitive appearance comes from eligible private reports. Unshared appearance uses the reference approximation without private inventory. | Exercise owner, read, gameplay, unrelated, anonymous and revoked connections. Drop queued parts and interactions when visibility changes. Check detached views, wrong region, stale instance frames and recovery. |
| 3D-INACTIVITY | Reference paused live map/3D after 15 minutes idle and offered Continue. Viewer settings also expose a duration selector. | Verify default and one supported changed value. Observe pause and no repeated transfer while idle. Resume the same reporter, region and current view after reconnect. |
| 3D-SCENE | The authorized Mirror Dimension scene rendered terrain, trees, party models, character and guild labels, effects and a local status HUD. Use this as the comparison case after non-3D parity. | Match observed geometry, elevation, model placement and movement, visible labels, buff effects and HUD through the same accessible telemetry. Include geometry, appearance and effects separately in acceptance evidence. |
| 3D-ASSET-PROVENANCE | Resolve asset region, version and authorized source separately from live actor state. Show category, loading progress, ready/total and retriable failure. In the recorded reference first load rendered, then two cached reopens stalled while waiting for server. | Reproduce cold load, warm reload, interrupted/rejected data, version change, stalled server, map navigation and resume. Keep stale character data/asset requests from exposing a revoked scene. |
| 3D-INPUT-PERMISSIONS | Camera controls are presentation. Ground movement requires an authorized gameplay role, exact stopped bot and supported scene. Teleport interaction needs a usable target. The reference viewer does not support interactions with NPCs and stalls. | Use a disposable character and safe known teleport. Reject running, wrong account/region/installation, stale grant, scenery and unsupported interactions before dispatch. Use scaled region coordinates with matching native receipts. |


| ID | Viewer entry | Reference evidence | Acceptance | Sroster state |
| --- | --- | --- | --- | --- |
| 3D-ASSET-LOADING | Asset loading | On first open the images stage showed 134 ready files at 53%, then the terrain appeared. On two later opens of the same authorized Mirror Dimension scene, progress reached 67% and the viewer reported 196 ready files, waiting for the server. The second check ended by returning to Map. | Verify first-load progress, cached reopens and recovery when the asset server stops advancing. | Open · reference exercised fully or partly. First render exercised. Cached reopen attempted twice, neither returned to terrain during observation. |
| 3D-LOCAL-CHARACTER-HUD | Local character HUD | Name, level, HP, MP and active buff icons appeared over the canvas. | Reconcile the four measurements and buff list with the same live character report. | Open · reference exercised fully or partly. Exercised |
| 3D-PARTY-RENDERING | Party rendering | Party members had distinct labels and moving models over the terrain. Guild names and animated rings were visible. | Compare same-tick positions, nameplates and effects for two party members. | Open · reference exercised fully or partly. Exercised |
| 3D-OWNED-AND-SHARED-APPEARANCE | Owned and shared appearance | The viewer describes real equipment for owned and shared characters. | Compare worn items for an owned character and an explicitly shared character. | Open · reference UI/help observed. Observed only |
| 3D-UNSHARED-PLAYERS | Unshared players | The viewer describes approximate appearance inferred from race and last skill. | Render an unrelated fixture with the approximation and verify private equipment data stays inaccessible. | Open · reference UI/help observed. Observed only |
| 3D-ROTATE | Rotate | Drag rotates the view according to the in-scene help. | Drag over the canvas and compare the camera angle without changing the character position. | Open · reference UI/help observed. Observed only |
| 3D-ZOOM | Zoom | The viewer advertises scroll-to-zoom. | Scroll in and out over the canvas and confirm bounds and restoration. | Open · reference UI/help observed. Observed only |
| 3D-GROUND-WALKING | Ground walking | Help limits click-to-walk to a stopped bot. | Verify rejection while running and an acknowledged route on a stopped test character. | Open · reference UI/help observed. Observed only |
| 3D-TELEPORT-INTERACTION | Teleport interaction | The help distinguishes usable teleports from scenery. | Use a disposable scene with a known portal and verify the destination. | Open · reference UI/help observed. Observed only |
| 3D-NPCS-AND-STALLS | NPCs and stalls | The viewer identifies NPC and stall interaction as unsupported. | Select a fixture NPC or stall without sending a town or trade command. | Excluded · unsupported interaction in reference. Verify no action is dispatched. |
| 3D-SCENE-AUDIO | Scene audio | The viewer describes silent rendering. | Verify the default sound behavior against the reference scene. | Open · reference UI/help observed. Observed only |
| 3D-PAGE-EXPANSION | Page expansion | Expand covered the page, then Back into the page restored the embedded view. | Round-trip the two layouts while preserving the selected character. | Open · reference exercised fully or partly. Exercised |
| 3D-BROWSER-FULLSCREEN | Browser fullscreen | A separate Full screen button is available. | Enter and exit browser fullscreen without losing camera or scene. | Open · reference UI/help observed. Observed only |
| 3D-DETACHED-WINDOW | Detached window | A separate window action is available. | Open the viewer in its own window and enforce permissions on revocation. | Open · reference UI/help observed. Observed only |
| 3D-CHARACTER-INVENTORY-OVERLAY | Character inventory overlay | Opening and closing the inventory toggled the toolbar’s pressed state. The button advertises the I shortcut. | Verify pointer and keyboard activation and reconcile displayed slots with the inventory API. | Open · reference exercised fully or partly. Exercised for pointer, shortcut observed only |
| 3D-PET-INVENTORY-OVERLAY | Pet inventory overlay | Pet inventory independently toggled its pressed state. | Open and close a summoned pet’s bag and compare it with the pet data. | Open · reference exercised fully or partly. Exercised for pointer |
| 3D-SETTINGS-DEFAULTS | Settings defaults | A Default control is present on all three settings tabs. | Change one value and restore defaults without disturbing the character’s phBot settings. | Open · reference UI/help observed. Observed only |
| 3D-VIDEO-GRAPHIC-QUALITY | Video / Graphic Quality | The settings dialog offers a selector for this setting. | Switch between low, middle, high, large-scale battle and custom presets and inspect the resulting values. | Open · reference UI/help observed. Observed only |
| 3D-VIDEO-SHADOW-DETAIL | Video / Shadow Detail | The settings dialog offers a selector for this setting. | Compare disabled, circle and detailed shadows around the same character. | Open · reference UI/help observed. Observed only |
| 3D-VIDEO-BACKGROUND-SIGHT-RANGE | Video / Background Sight Range | The settings dialog offers a selector for this setting. | Compare near and far terrain visibility at the minimum and maximum values. | Open · reference UI/help observed. Observed only |
| 3D-VIDEO-CHARACTER-SIGHT-RANGE | Video / Character Sight Range | The settings dialog offers a selector for this setting. | At a fixed camera position, verify the distance at which a fixture character appears. | Open · reference UI/help observed. Observed only |
| 3D-VIDEO-WATER-REFLECTION | Video / Water Reflection | The settings dialog offers a selector for this setting. | Toggle reflections on a water scene and compare its surface. | Open · reference UI/help observed. Observed only |
| 3D-VIDEO-WATER-DETAIL | Video / Water Detail | The settings dialog offers a selector for this setting. | Compare low and high water detail in the same scene. | Open · reference UI/help observed. Observed only |
| 3D-VIDEO-METALLIC-SHEEN | Video / Metallic Sheen | The settings dialog offers a selector for this setting. | Compare the same metallic equipment while changing sheen. | Open · reference UI/help observed. Observed only |
| 3D-VIDEO-LIGHT-EFFECT | Video / Light Effect | The settings dialog offers a selector for this setting. | Toggle scene lighting effects and verify the selected setting persists. | Open · reference UI/help observed. Observed only |
| 3D-VIDEO-TEXTURE-FILTERING | Video / Texture Filtering | The settings dialog offers a selector for this setting. | Compare an angled texture with filtering on and off. | Open · reference UI/help observed. Observed only |
| 3D-VIDEO-TEXTURE-DETAIL | Video / Texture Detail | The settings dialog offers a selector for this setting. | Compare low and high resolution on the same surface. | Open · reference UI/help observed. Observed only |
| 3D-VIDEO-LENS-FLARE | Video / Lens Flare | The settings dialog offers a selector for this setting. | Toggle lens flare while looking toward the scene light. | Open · reference UI/help observed. Observed only |
| 3D-VIDEO-BLOOM-EFFECT | Video / Bloom Effect | The settings dialog offers a selector for this setting. | Toggle bloom around a known bright effect. | Open · reference UI/help observed. Observed only |
| 3D-VIDEO-DYNAMIC-ANIMATION | Video / Dynamic Animation | The settings dialog offers a selector for this setting. | Compare repeated animation with the setting enabled and disabled. | Open · reference UI/help observed. Observed only |
| 3D-VIDEO-EFFECT-QUALITY | Video / Effect Quality | The settings dialog offers a selector for this setting. | Compare the same skill at two effect quality levels. | Open · reference UI/help observed. Observed only |
| 3D-VIDEO-DISPLAY-FRIENDLY-ENEMY | Video / Display Friendly/Enemy | The settings dialog offers a selector for this setting. | Check the display of friendly and enemy fixture entities separately. | Open · reference UI/help observed. Observed only |
| 3D-NAMES-OWN-NAME | Names / Own Name | The settings dialog offers a switch for this setting. | Toggle only the selected character’s nameplate. | Open · reference UI/help observed. Observed only |
| 3D-NAMES-OTHER-NAME | Names / Other Name | The settings dialog offers a switch for this setting. | Toggle a second player’s name independently of the owner’s. | Open · reference UI/help observed. Observed only |
| 3D-NAMES-MONSTER-NAME | Names / Monster Name | The settings dialog offers a switch for this setting. | Check a monster label before and after toggling it. | Open · reference UI/help observed. Observed only |
| 3D-NAMES-NPC-NAME | Names / NPC Name | The settings dialog offers a switch for this setting. | Check a town NPC label before and after toggling it. | Open · reference UI/help observed. Observed only |
| 3D-NAMES-GUILD-NAME | Names / Guild Name | The settings dialog offers a switch for this setting. | Toggle the guild line while preserving the character name. | Open · reference UI/help observed. Observed only |
| 3D-VIEWER-CHARACTER-HP-MP | Viewer / Character (HP / MP) | The settings dialog offers a switch for this setting. | Toggle only the character HUD and compare its values when restored. | Open · reference UI/help observed. Observed only |
| 3D-VIEWER-EXPERIENCE-EXP | Viewer / Experience (EXP) | The settings dialog offers a switch for this setting. | Toggle the experience display and match the restored value to telemetry. | Open · reference UI/help observed. Observed only |
| 3D-VIEWER-BUFFS | Viewer / Buffs | The settings dialog offers a switch for this setting. | Toggle buff icons independently of particles on the character. | Open · reference UI/help observed. Observed only |
| 3D-VIEWER-SELECTED-TARGET | Viewer / Selected target | The settings dialog offers a switch for this setting. | Select a fixture target and toggle its HUD. | Open · reference UI/help observed. Observed only |
| 3D-VIEWER-SHOW-FPS | Viewer / Show FPS | The settings dialog offers a switch for this setting. | Toggle the switch and confirm the overlay reports a frame rate, then restore the original setting. | Open · reference exercised fully or partly. Exercised switch and restored it; FPS value unverified |
| 3D-VIEWER-PAUSE-WHEN-UNUSED-FOR | Viewer / Pause when unused for | The settings dialog offers a selector for this setting. | Set a short idle period and confirm pause and resume at the configured interval. | Open · reference UI/help observed. Observed only |
| 3D-VIEWER-HIDE-BUFF-EFFECTS | Viewer / Hide buff effects | The settings dialog offers a switch for this setting. | Suppress visual auras while retaining active buff icons. | Open · reference UI/help observed. Observed only |
| 3D-VIEWER-HIDE-SKILL-EFFECTS | Viewer / Hide skill effects | The settings dialog offers a switch for this setting. | Suppress projectiles and hit effects while retaining the casting animation. | Open · reference UI/help observed. Observed only |
| 3D-VIEWER-HIDE-WEAPON-EFFECTS | Viewer / Hide weapon effects | The settings dialog offers a switch for this setting. | Suppress enhancement glows and rare-item particles on eligible equipment. | Open · reference UI/help observed. Observed only |
| 3D-VIEWER-QUALITY | Viewer / Quality | The settings dialog offers a selector for this setting. | Compare two picture presets without changing source game data. | Open · reference UI/help observed. Observed only |
| 3D-VIEWER-SMOOTH-EDGES-AND-SHARPEN | Viewer / Smooth edges and sharpen | The settings dialog offers a switch for this setting. | Compare a high-contrast edge at the same zoom. | Open · reference UI/help observed. Observed only |
| 3D-VIEWER-SHARPER-GROUND-TEXTURES | Viewer / Sharper ground textures | The settings dialog offers a switch for this setting. | Compare a distant road or floor at a fixed camera angle. | Open · reference UI/help observed. Observed only |
| 3D-VIEWER-SOFTER-GLOW | Viewer / Softer glow | The settings dialog offers a switch for this setting. | Verify the relationship with the Video bloom setting. | Open · reference UI/help observed. Observed only |
| 3D-VIEWER-MIST-IN-THE-VALLEYS | Viewer / Mist in the valleys | The settings dialog offers a switch for this setting. | Compare terrain fog at two elevations. | Open · reference UI/help observed. Observed only |
| 3D-VIEWER-LIGHT-THAT-FOLLOWS-THE-CLOCK | Viewer / Light that follows the clock | The settings dialog offers a switch for this setting. | Compare a fixed location at two in-game times. | Open · reference UI/help observed. Observed only |
| 3D-VIEWER-STEADIER-CAMERA | Viewer / Steadier camera | The settings dialog offers a switch for this setting. | Follow the character on a step or past a wall and compare camera movement. | Open · reference UI/help observed. Observed only |
| 3D-VIEWER-FINER-CHARACTER-LIGHTING | Viewer / Finer character lighting | The settings dialog offers a switch for this setting. | Compare a lit model with the option on and off. | Open · reference UI/help observed. Observed only |


**Settings persistence.** Resolve where the observed reference saves settings once browser behavior needs it. Keep per-viewer adjustments durable when the intended reference does so. Defaults on Video, Names and Viewer should reset the corresponding viewer controls and avoid touching native phBot settings. Compare graphics presets and independent name, HUD and effects toggles against fixed camera fixtures. Coordinate this check with avatar and item rendering and detached window ownership before extending the viewer.

## Recovery, production acceptance and cutover

The recovery and deployment contract covers the current Sroster receiver, publisher and gateway. Use the sibling infra definitions as the authority for identity provisioning, public HTTPS and deployment. The live PartyStats monitor remains an independent comparison until cutover succeeds. [Milestones](PLAN.md#implementation-milestones-and-dependencies) · [Delivery order](PLAN.md#delivery-order) · [PiKVM runbook](../infra/deployments/homelab/pikvm/README.md) · [Existing production monitor](../infra/deployments/homelab/cluster/apps/legion-party/README.md)

| ID | Gate | Required evidence |
| --- | --- | --- |
| RELEASE-SOURCE | Complete the code-first feature and regression work, then run the complete verification pass. Build frontend and backend independently and exercise phBot adapter against the real API contract and fixtures. | Verified committed revision, written and passing test/artifact entries linked to the affected catalog IDs. Resolve unknown source, status, role and native parity cases rather than equating passing unit tests with a reference match. |
| RELEASE-DB-UPGRADE | Make an owner-readable private snapshot before migration. Migrations preserve identities, installation and account affiliations, receipts and schedule/grant links. | Practice migration on a disposable restored DB. Confirm foreign keys, roster membership, old payloads and preserved receipt and grant semantics. Document expected count checks without including private payloads. |
| RELEASE-BACKUP | Use consistent SQLite online snapshots during operation. Verify permissions, foreign keys and content in an isolated receiver. Production encryption, retention and off-site backup retrieval belong to infra. | Backup, retrieve off-site during release verification when approved, restore into a separately bound local API, inspect data/role/retention boundaries and verify safe rollback. Deferred identity-state Backblaze check is still distinct from app restore. |
| RELEASE-RESTORE-REPLAY | Restore clears sensitive/ephemeral credentials and recipient deliveries where specified. It pauses schedules, cancels queued gameplay and keeps previously dispatched outcomes unconfirmed for reconciliation. Restored item pictures, OBS source state, Discord credentials and pending route requests follow their revocation or disabled contracts. | Exercise a restored historical snapshot with active browser sessions, new/old tokens, queued and dispatched commands, asset links, grants/revocations, route queue, offline timers, active stall and scheduled future occurrence. Review access changes since the snapshot before reconnecting publishers. |
| RELEASE-CANARY | Use verified PiKVM and exact phBot target. Reload the current tested adapter on the owned Blade, then the other five telemetry-only instances. Compare PartyStats, Sroster and SROverseer on the same common observation window. | Record all six names, report ages, botting states, selected native values and at least one scoped action receipt on the Blade. Restore any changed state. Re-run legacy freshness, XP/min and read-only boundaries. Distinguish latest built hash from latest installed hash. |
| RELEASE-NON3D | All applicable noncommercial behaviors, supported native settings and known reference gaps have an accepted scoped check before Sroster 3D implementation. | Confirm each incomplete outcome against its ID and its named fixture/live requirement. Compare native and SROverseer on the same state. Exercise owner, read friend, gameplay friend, anonymous and unrelated provisioned role. |
| RELEASE-3D | Match the vetted scene and all 3D controls after the non-3D gate. Extend authorization audit to upload admission, asset cache, scene frames and interaction commands. | Cold and cached scenes, grant changes, role restrictions, permitted action only, viewer presets, detached views, keyboard/touch and independent native values. Recheck established non-3D behavior on the release candidate. |
| RELEASE-PUBLIC-HTTPS | Publish sroster.fahrican.com via infra’s public gateway, DNS, certificate, managed secrets and Flux conventions. Verify external anonymous projections and provisioned ZITADEL login with the exact production callback. | Real HTTPS tests from outside the LAN, public link/market/overlay/image scope, cookies/CSRF, old address revocation and installed plugin credentials. Test provisioned roles without extra infrastructure permissions and clean up temporary identities afterward. |
| RELEASE-TRANSITION | Keep phbot.fahrican.com and its publishers available during side-by-side production comparison. Roll back ingress and publishers on a failed gate. Retire only after all six production senders and their replacement views pass. | Demonstrate stop/backout mechanics in infra. Compare dates, cadence and all six scoped live publishers. Record final retirement after verification and keep the release evidence and clear rollback decision in PLAN.md. |

## Website layout and settings walkthrough

This section covers the signed-in website’s information architecture, page layouts, and settings. The feature IDs above cover the underlying behavior, permissions, and API. The UI entries describe how related options are grouped and which front-end checks demonstrate Sroster parity. In the **Evidence** column, **Prior** refers to the original signed-in walkthrough in PLAN.md, **Direct** identifies what the main agent inspected in the signed-in browser during the follow-ups, and **Open** identifies a detail still unavailable or unverified. The background catalog agent structured the observations and earlier evidence. Selected values describe the observed account state unless the source establishes a product default. The follow-ups opened menus and changed unsaved form choices. Account details and secret values are omitted. [Prior roster and account walkthrough](PLAN.md#roster-and-account-workflows) · [Prior character panel walkthrough](PLAN.md#character-subpanels)

Sroster uses its own Base UI components, typography, icons and composition. Keep the same useful task paths, information priority, control states and permission boundaries. On the small-screen layout, preserve keyboard access and touch-size controls, allow wide data to scroll inside its own panel, and keep navigation, confirmations and visible feedback reachable at any supported width. Durable preferences go through the documented API. Device-local interactions, such as expansion and preview selection, must have a specified scope before implementation.

### Shell, roster and personalization

The sidebar navigation exposes these settings and page entry points. [Characters](https://sroverseer.com/) · [Preferences](https://sroverseer.com/preferences) · [Changelog](https://sroverseer.com/changelog)

| UI ID | Surface and visible layout or setting | Original Sroster acceptance | Evidence |
| --- | --- | --- | --- |
| UI-SHELL-DESTINATIONS | Sidebar starts with an unread notifications bell and hide-menu button. Characters has a live count and links for the six reported characters. Below it the observed order is World map, History, Schedules, Notes, Items, Market, Stream overlay, Alerts (unread count), Connect phBot, Account, Preferences, Plan & billing, Changelog. Chat is in Console. | Make personal, gameplay and integration destinations reachable from one shell on desktop and phone. Use one recognizable label per destination, show the active route, preserve supported deep links and distinguish private from public destinations. See `UI-COMMERCIAL-BOUNDARY` for disposition. | Direct · shell structure and navigation order on Account; Prior · Chat location. |
| UI-SHELL-FOOTER | Footer offers Feedback, Discord community, Language, the light/dark control and an account menu. The account menu also exposes Language with the active choice and Sign out. | Separate personal display controls and help links from core navigation. Ensure accessible labels and dismissible menus on keyboard and narrow displays. Sign out should terminate the corresponding session and return to a safe route. | Direct · controls and account menu contents. |
| UI-SHELL-LANGUAGE | Language radio choices were English (selected), Türkçe, Deutsch, Español and Português (Brasil). The account menu indicated English as active. | Preserve current route and selected character when switching locale. Translate navigation, labels, validation states and formatting consistently, with correct language attributes and keyboard access. Confirm equivalent supported locales on both device layouts. | Direct · menu options and observed choice. Persistence and fallback unverified. |
| UI-SHELL-THEME | Account menu radio choices are Light, Dark and System (selected). A separate light/dark control is present in the footer. | Provide explicit light, dark and system choices. Verify system changes reactively update only the system mode. Check contrast and legibility in overlays, popovers, charts and phone navigation. Determine how the quick toggle interacts with the three states. | Direct · menu options, observed choice and quick control. Quick-toggle cycling unverified. |
| UI-SHELL-CONTEXT | Roster-level controls act on the fleet or current selection. Character-level pages provide a map, overview and nested phBot panels. Desktop dashboard blocks are separate from character-level settings. | Use route context and selection labels to keep fleet, group and single-character actions distinct. Switching the reporter updates the title and panels without leaking state from the previous character. See `AUTH-INVALIDATION` and `COMMAND-DISPATCH`. | Prior · visible route and toolbar scopes. |
| UI-DASHBOARD-PANELS | In the follow-up the roster was stacked at 1305×1224: Next steps, Today, Characters table, Live, Recent Alerts, selected-character vitals, Console. The four layout editor blocks are Today, Characters, Live and Console. In the earlier Advanced grid, the computer preset put Today first, Characters next to Live and Console below, using 12 columns, 24 px rows and 16 px gaps. | Establish equivalent priorities in Sroster’s own layout. Summary precedes the roster, the selected character’s live panel has an obvious route to detail, and Console remains available when the live panel is hidden. Compare default and customized layouts at multiple widths. See `ROSTER-LAYOUT-ADVANCED-GRID`. | Direct · observed As it comes stack. Prior · Advanced editor geometry. |
| UI-DASHBOARD-TOOLBAR | The Characters heading is followed by Search characters, Set up the lock, Columns, Layout: As it comes, Hide live panel, and New group. Hide live panel indicates the live pane is showing. | Keep search and the active layout discoverable. Expose show/hide as one labeled reversible toggle with explicit state. Keep roster controls operable when the live panel is absent and avoid losing a selected reporter. | Direct · action order and observed state. Written · per-device Hide/Show that preserves the focused reporter and script drafts in the open roster. Browser persistence and grant-loss comparison remain. |
| UI-DASHBOARD-NEXT-STEPS | The dismissible Next steps card includes Alerts, Make the chat key, and opening a character, along with a commercial plan link. | Offer contextual onboarding for alert setup, authorized chat and character details. Give a working dismissal and document its scope. Omit the commercial plan link. | Direct · card links and Close control. Dismissal untested. |
| UI-DASHBOARD-TODAY | Today offers Change what it counts and Day summary in addition to summary values. | Link directly to the matching Gold settings and the equivalent period in History → Summary. Confirm consistent filtering and totals between pages. See `UI-PREFERENCES-FEATURES`. | Direct · linked actions visible; transition results not independently verified. |
| UI-DASHBOARD-LAYOUTS | The Layout menu shows On a computer, As it comes, Edit layout, New layout and Manage layouts. In the earlier audit, Edit layout created a named layout. Editor controls were Simple, Advanced, Computer, Phone, name, Duplicate, Delete, Clear and Restore default. Simple has full and half widths and per-block hide. Advanced places and resizes blocks, and other blocks move when footprints collide. Cleared boards can show blocks again. | Reuse the current Sroster layout APIs. Provide an explicit copy/edit workflow with keyboard-operable block movement, pointer and touch handle equivalents, collision resolution, per-device restoration and unchanged default layout. Verify all four blocks can disappear and be restored without a reload. See `ROSTER-LAYOUT-DEFAULT-AND-EDITING` through `ROSTER-LAYOUT-DELETE`. | Direct · menu choices; Prior · editor controls and restoration. Follow-up left saved layouts intact. |
| UI-ROSTER-COLUMNS | Columns menu order is Zone, Status, HP, MP and EXP, EXP per hour, EXP %, Level up in, Gold, Gold / h, Premium, SP per hour, Kills, Kills / h, Deaths, Ping, Botting for, VIP, Job, Job goods and Inventory. HP, MP and EXP is one switch. Checked were Zone, Status, the combined HP/MP/EXP, EXP per hour, Gold / h and Premium. Status is locked. | One accessible saved menu with checked, independent, mandatory and unavailable states. Read scoped telemetry for visible columns, preserve hidden choices after reload, and preserve accessible row identity during table scroll. See the `ROSTER-*` column entries. | Direct · observed choices and checked values; several metrics still need native measurement checks. |
| UI-ROSTER-ORGANIZATION | Each row has a character link, selection checkbox, Start/Stop by state, and up/down actions with first/last bounds. Groups have separately collapsible online/total counts and group actions. Active group and roster selection can be mixed. Fleet access exposes a dashboard PIN entry. | Use a grouped list/table state with labeled selection, indeterminate checkboxes, a bounded reorder control and a selected-target toolbar. Test that grouping and reorder do not change ownership, granted access or report continuity. PIN state is a visible session-level read-only mode. See `ROSTER-PIN-LOCK` and `AUTH-MATRIX`. | Direct · observed roster row and PIN entry. Prior · group controls, counts and action scope. |
| UI-DASHBOARD-LIVE | Live has a character combobox, map visibility controls for other reporters, zoom in/out, and Stop, To town and open-character actions for the running selection. Native capability, fresh telemetry and grant scope affect available gameplay controls. | Retain a usable map in read-only mode and show only eligible gameplay controls. On reporter/grant changes, reset target-dependent pending dialogs while preserving current view intent. Compare selected reporter, other reporter visibility and API scope. See `ROSTER-DASHBOARD-LIVE-PANEL-ACCESS-CHANGES`. | Direct · selected panel and controls; Prior · two isolated Sroster roles. |
| UI-DASHBOARD-CONSOLE | Console tabs are Log and Chat. Log has All plus server/character tabs, Show, Clear and fold. | Keep log and encrypted chat distinct. Indicate the active reporter scope and whether clearing affects only the visible stream. Do not echo private log values to public views. See `CHAT-CHANNELS` and `CHAT-KEY`. | Direct · tabs and log controls. |
| UI-CONSOLE-LOG-SOURCES | Console → Log → Show exposes SROverseer events and Commands (both checked), and phBot log (unchecked) in the inspected account. | Independently filter application events, scoped command receipts and native log lines. Verify that changing a category leaves other enabled sources and the active reporter filter intact. | Direct · exact choices and observed check state. |
| UI-CONSOLE-LOG-PHBOT | Under Show → phBot log lines, Experience, Gold, Walking, Skill and mastery level ups, Return to town, Notifications, Plugins and Everything else were all checked but disabled while phBot log was off. | Preserve child selections while the parent source is off. Test enabling restores the selected categories and source and child filters compose with reporter scope and keyboard navigation. Keep native categories out of unauthorized views. | Direct · exact subgroup and dependency. The parent switch was left intact. |
| UI-CONSOLE-CHAT-SETUP | Console → Chat has All and a tab for each of the six live characters, Search the chat and a Tabs menu. The unpaired view shows encrypted setup guidance and Make the chat key linking to Connect phBot. | Offer a usable unpaired state with an explicit setup path. Test empty, missing-key, wrong-key, revoked and locked states. Show private messages and the composer only in their appropriate authenticated, paired and capable state. | Direct · controls and unpaired setup. Paired private content, composer, and persistence unverified. |
| UI-CONSOLE-CHAT-FILTERS | Console → Chat → Tabs gives independently checkable General, Private, GM, Party, Party Union, Guild, Global, Notice, Stall, Union, Academy, Note, Unique and Other. All 14 were checked in the inspected unpaired state. Tabs for All and individual characters are a separate control. | Verify per-category filtering, distinguish Party Union from Union, and preserve Other for unmapped eligible native events. Combine search, category and reporter scope and cover independent choices and filters across refresh. | Direct · exact menu choices and checked state. Saved preferences and paired-only choices unverified. |
| UI-CONSOLE-CHAT-UNIQUES | Unpaired Chat still displays nonprivate Unique events. A repeated sighting was shown once, with the caption seen by 6 characters. | Aggregate authorized same-occurrence sightings without conflating distinct spawns. Test one and multiple reporters, revoked scope, the same unique in two places or times, and independence from encrypted private chat. | Direct · visible aggregate and reporter count in the unpaired state. |
| UI-PREFERENCES-APPEARANCE | Preferences declares account-wide settings across devices and opens separate Appearance and Features tabs. Appearance groups sidebar icons, the character page, character Overview layout, Characters dashboard layout and guided tours. | Give each scope an identifiable choice. Keep browser-only preview separate from account-wide saved state. Test a concurrent edit on another device. See `ROSTER-PREFERENCES-APPEARANCE`. | Direct · tabs, scope statement and sections. |
| UI-PREFERENCES-ICONS | Sidebar icon choices are Standard (gray, selected), Soft color (faint color becomes full on active/hover), and Color badge (small colored square). | Provide three independently recognizable original icon treatments with visible focus and an active-route indicator that does not rely on color. Save on one device and confirm on the other. | Direct · choices, selected state and described behavior. |
| UI-PREFERENCES-CHARACTER-PAGE | Full (selected) displays all tabs in four groups. Simple surfaces Overview, Statistics, Map, Inventory, Training area and More, with a link back to the Characters roster. | Verify both views against the same authorization matrix. Simple retains access to allowed in-depth tools through More. Switching modes preserves the character context and active route when available. | Direct · choices, grouping and selected state. Written · account preference, Full navigation, Simple and More, and regressions for implemented panels. Desktop, phone and scope changes remain to exercise in the browser. |
| UI-PREFERENCES-OVERVIEW-LAYOUT | Character Overview has separate Computer and Phone comboboxes, As it comes selected for both, an empty personal layout list and New layout. The Overview’s local layout menu can override the default for one character. Custom character layouts choose cards, order and width. | Exercise a shared account-wide default, separate per-device values and one-character override. Override changes only the intended character. Hidden cards remain available in the editor. | Direct · controls, state and override workflow description. Written · device boards, defaults, overrides, lifecycle and scoped cards. Browser, touch and live data checks remain. |
| UI-PREFERENCES-ROSTER-LAYOUT | Characters dashboard has separate Computer and Phone comboboxes, As it comes selected for both, an empty personal layout list and New layout. Custom dashboard layouts choose blocks, arrangement and size. | Exercise both device defaults independently from Overview defaults. Expose layout management from Preferences and the dashboard without duplicating its API. See `UI-DASHBOARD-LAYOUTS`. | Direct · controls and selected state. Written · independent device selections and shared editor, including old saved selections. Browser verification remains. |
| UI-PREFERENCES-TOURS | Guided tours explains that pages introduce themselves on first visit. Show the tours again is the reset action. | Record tour completion at the intended personal scope. Reset only tour state, restore focus after dismissal and reopen each tour once on its next eligible visit. | Direct · explanation and control. Reset was left intact. |
| UI-PREFERENCES-FEATURES | Features is a separate Preferences tab. The observed sections group counted Gold components and Premium/VIP expiry presentation. Gold choices reach the Characters dashboard, History Gold/Summary and single-character Overview according to their scope. | Centralize these settings in one contract and give each an explicit surface. Recompute authorized aggregates with the same settings in the API and browser. Validate reload and independent device changes. See `ROSTER-PREFERENCES-FEATURES`. | Direct · tab, sections and effect scope. |
| UI-PREFERENCES-GOLD-PICKUP | Picked up is checked. The reference names the `Picked 1234 gold` native log format. It explains that Hide Gold Logs moves pickups into an estimate. | Replay a tagged pickup with simultaneous spending, a duplicate report, a restart and an untagged gain. Verify Sroster counts an accepted receipt once, reuses the same selected total across Today, History and Overview, and puts the untagged amount in the residual until estimates are available. | Direct · exact format and setting. Written · private receipts, selection and usage across the Gold views. Live phBot validation remains. |
| UI-PREFERENCES-GOLD-STALL-SALES | Stall sales is checked and uses exact phBot log records. | Replay a priced sale and verify total exactly once alongside residual balance changes, including a replayed event. | Direct · control, state and described source. |
| UI-PREFERENCES-GOLD-TOWN-SALES | Sales in town is checked and estimates positive unexplained balance change in town. | Replay known pickup, storage withdrawal, same-merchant positive residual, teleport and out-of-town residual. Confirm a real merchant sale on the Blade during the final pass. | Direct · control and observed source. Written · positive residual from a continuous merchant observation. The reference’s broader placement of pickups hidden from logs remains to compare. |
| UI-PREFERENCES-GOLD-TOWN-SPEND | Spent in town is checked and estimates negative unexplained balance change in town. A purchase and sale in the same report expose only their net delta. | Replay a negative residual and same-window opposite transactions. Expose estimated attribution and preserve measured net when individual amounts are unknown. Compare a real Blade purchase or repair and a teleport. | Direct · control and documented limit. Written · signed negative residual, preference switch and reporting. Live merchant, gap and day-boundary checks remain. |
| UI-PREFERENCES-GOLD-OTHER | Other is checked and carries residual changes, including historical and offline changes, quest rewards or trades when attribution is missing. Legacy days use net. Storage transfers are excluded from the stated Net calculation. | Handle older and partial reports, offline gaps and confirmed transfers explicitly. Check that enabling both existing components recovers the adjusted sampled balance change and disabling both still distinguishes a measured zero from unknown data. See `HISTORY-GOLD-TRANSFER-RECONCILIATION`. | Direct · control and explained residual/legacy rules. Written · Other subtracts confirmed pickups and adds back confirmed personal deposits. Town, stall and remaining transfer inputs still need attribution. |
| UI-PREFERENCES-GOLD-AGGREGATION | Gold is currently Net. Aggregate choice is All summed (selected) or By group, one row per group and per ungrouped character. Leave out of the gold is a character multiselect affecting dashboard and history. An excluded character’s individual Overview still shows its own data. | Compare both modes and exclusions with two groups and two ungrouped characters. Verify per-character gold history remains independent, roster changes recompute grouped totals, and historical rows cannot leak revoked characters. | Direct · observed controls and exclusion scope. Written · preference API, React and regressions. Real browser comparison and account revocation checks are queued for the final pass. |
| UI-PREFERENCES-EXPIRY-STYLE | Premium/VIP expiry style offers In color (selected) and Pulsing. Warning threshold offers 1 (selected), 3 and 7 days. Applies to roster and Overview. | Render one consistent threshold in both views, offer a static accessible equivalent when reduced motion is requested, and preserve exact remaining-time behavior independently of alert delivery rules. | Direct · options, selection and destination screens. |
| UI-RESPONSIVE-EVIDENCE | At 1305×1224 the expanded desktop rail measured 248 CSS px, with 32 px roster insets and 16 px gaps. The Console was also inspected at 1265×720. At 360, 390, 760, 761, 767, 768 and 1023 CSS px the character page used the compact header and bottom navigation. At 1024 CSS px it switched to the desktop rail. On the inspected narrow pages, the document's horizontal scroll width matched its available width. | Check Sroster’s responsive breakpoints with long labels, panel reordering, menu focus and overflow, wide tables and tabs, and saved device layouts. Test pointer and touch on real devices separately. | Direct · measured browser viewports and the 1023/1024 shell transition. Touch input and installed-app shell remain open. |
| UI-SHELL-PHONE-HEADER | At 390 CSS px the top banner shows the current page, Live status, Install the app, notifications and Account. Character pages add a Back link before the title. The bottom bar has Characters, Map, History, Alerts and More. | Keep these common paths and active statuses at a stable location in the compact shell. Exercise Back from a character deep link, opening and dismissing notifications, and bottom navigation around tall content and device safe areas. | Direct · Account, roster and character pages at phone width. Install prompt left unopened. |
| UI-SHELL-PHONE-MORE | The bottom More control expands secondary navigation. One group contains Light, Dark and System, the five language choices, Account, Preferences, Plan & billing, Changelog, Discord community and Sign out. A separate More navigation group contains Schedules, Notes, Items, Market, Stream overlay, Connect phBot and Feedback. | Keep overflow destinations and profile controls discoverable with touch and keyboard. Verify More closes after choosing Preferences, focus returns on dismissal, and the selected primary destination is clear. Omit commercial destinations. | Direct · opened More from Account and followed Preferences. Theme, locale and sign-out actions left intact. |
| UI-DASHBOARD-PHONE-LAYOUT | At 390 CSS px the roster retains Search characters, Layout, Hide live panel and New group. The main content flows through Next steps, Today, roster, Live panel, Recent alerts and Console. Layout reads On a phone and still offers selected As it comes, Edit layout, New layout and Manage layouts. Preferences keeps Appearance and Features and both device selectors. | Verify the compact roster remains usable without page overflow and loads the phone board. Keep both device defaults editable from either form factor. Exercise the same Gold and Premium/VIP settings on phone and desktop. | Direct · phone editor entry menu and both Preferences tabs. Saved edits, drag and touch behavior remain open. |

### Character page layout and nested controls

| UI ID | Surface and visible layout or setting | Original Sroster acceptance | Evidence |
| --- | --- | --- | --- |
| UI-CHARACTER-HEADER | Selected character's persistent header shows the name, Stop bot in the observed running state, Return to town, Share and More. The first navigation level organizes second-level destinations. | Preserve exact active reporter identity across navigation. Group durable sharing and immediate gameplay controls distinctly. Present state and permissions before interaction. Omitting unavailable actions must not hide reasons in read mode. | Direct · selected running reporter, header and route hierarchy. |
| UI-CHARACTER-HEADER-MORE | The Full character header's More menu exposes Disconnect and Remove for the selected character. | Keep report or ownership removal distinct from game disconnect. Show the exact character and consequences before either action and verify the outcome through its corresponding API. | Direct · owner menu choices. Both actions remained untouched in this pass. |
| UI-CHARACTER-MONITOR | Monitor contains Overview, Statistics, Map & 3D, Inventory and Chat. | Show granted telemetry and real-time content, indicate empty and unavailable observations separately, and prevent private chat or unshared inventory from reaching public views. See `UI-3D-SETTINGS` and `CHAT-KEY`. | Direct · group and tabs. Written · Sroster routes to existing Overview, Statistics, 2D Map, Inventory and owner Chat. 3D and final verification remain. |
| UI-CHARACTER-BOT | Bot contains Training area, Attack, Protection, Town, Pick filter, Conditions, Auto configure and Notifications. | Render supported settings in a consistent scoped editor and show their character/profile/native connection context. Keep Auto configure and Notifications explicit because they have wider effects than one field. See [Editable settings contract](#editable-settings-contract). | Direct · group and tabs. |
| UI-CHARACTER-SOCIAL | Social contains Party, Union party, Players, Guild and Academy. | Authorize social data separately from eligible actions. Keep character names scoped, clearly distinguish party membership from nearby players, and make unsupported native actions evident without impersonating a command. | Direct · group and tabs. |
| UI-CHARACTER-ECONOMY | Economy contains Stall, Trade, Alchemy, Masteries, Quest and Pet. | Separate private stock from owner-published items. Show active job or pet context, keep authorization at dispatch, and require exact durable receipts on supported writes. | Direct · group and tabs. |
| UI-CHARACTER-OVERVIEW | Observed document order is Now, Live map, Pace, Last drops, Last deaths, Controls, Supplies in the bag, Training area, Party, Stall, Pet and transport, Details, Console. | Preserve relative urgency and direct paths to details using original cards. Verify fresh and stale reporter states, read and gameplay friends, empty drops/pet/stall, and per-character layout override. See `UI-PREFERENCES-OVERVIEW-LAYOUT`. | Direct · cards and document order. Written · 13 configurable card slots. Party shows native member observations. Pet and transport show observed container counts. |
| UI-CHARACTER-OVERVIEW-LAYOUT-MENU | The Overview layout menu identifies its scope as Every character, on a computer. As it comes is the checked radio choice. Only for this character is a separate unchecked option labeled with the character's name. Edit layout, New layout and Manage layouts follow. | Show device and target scope alongside the current layout. Verify a per-character override leaves another character and the other device's default unchanged. Restore the inherited value from the same menu. See `UI-PREFERENCES-OVERVIEW-LAYOUT`. | Direct · opened the desktop owner menu with the inherited layout selected. Persistence and switching were left for acceptance. |
| UI-CHARACTER-OVERVIEW-CONTROLS | The Controls card shows Start bot when stopped, Return to town, Disconnect, Job suit, a Player to trace field with Trace disabled while blank, a Profile selector, then Reverse. Supplies in the bag follows and lists HP, MP and vigor potions, ordinary return scrolls and free slots. | Keep the active character and current native capabilities visible. Verify read access retains the useful observations and write access can submit eligible actions. Treat the ordinary return-scroll supply and the consumable for Reverse as separate native values. | Direct · observed card order, empty trace field and stopped character state. No command sent. |
| UI-CHARACTER-REVERSE | Reverse opens a four-choice selector in the Controls card. Last return point was selected on entry. Last death point also makes Reverse available without another field. A player presents a blank Player name input. A place presents Pick a place. In the last two modes, Reverse is disabled until the required target is provided. The help text states a one-Reverse-Return-Scroll cost and that player destinations depend on server support. | Use exact character and destination context, display reported capability and cost, and keep choosing or dismissing a destination free of gameplay effects. Cover all four modes, missing targets, different server capabilities and receipts that distinguish dispatch from confirmed travel. | Direct · opened all four modes, observed the field and disabled states, and restored the original selection. Player form was left blank. No scroll used. |
| UI-CHARACTER-REVERSE-PLACES | Pick a place opens a dialog with an initially focused Search field and a list of named choices. The list narrowed to Alexandria (South) and Alexandria (North) for `Alexandria`. An unmatched query showed an empty result message. Escape returned to the unselected form. Choosing Hotan closed the dialog, labeled the picker Hotan and made Reverse available. See the observed Legion choices below. | Filter the eligible server catalog by label, preserve a stable destination identifier, and handle an empty catalog and an empty search separately. Check keyboard focus and dismissal, close-on-selection and invalidation when the selected reporter or server changes. | Direct · search, empty result, Escape and choosing a named place exercised in the reference form. Native destination identifiers, other server lists and travel outcomes remain open. |
| UI-CHARACTER-PHONE-SECTIONS | At 390 CSS px the full character page retains name, level and status, Stop bot, Return to town and its own More action. A Character sections bar has Monitor, Bot, Social and Economy. The Monitor bar has Overview, Statistics, Map & 3D, Inventory and Chat. The local Layout control is above Now; the global bottom bar is still present. | Keep system navigation, character sections and gameplay actions distinguishable on a narrow screen. Verify changing sections preserves the current reporter, the view-only role sees no write actions, and keyboard and touch can reach all links without page-wide horizontal scrolling. | Direct · one live reporter in Full, Monitor selected. Simple and permission-specific phone states remain open. |
| UI-CHARACTER-PARTY-TABS | Party subroutes are Party, Options, Matching, Taxi, Taxi Options and Forgotten World. | Put live membership apart from configuration and match/taxi subviews. Keep selected route after a safe read refresh and send each permitted action to the scoped native operation. | Direct · nested navigation. Native behaviors are cataloged above. |
| UI-CHARACTER-STALL-TABS | Stall subroutes are Stall, Inventory, Filter, Consignment, Sales and Options. | Make private inventory, pricing/filtering, market publishing and recorded sales distinct. Verify a read friend cannot publish and the public market never returns unpublished inventory. | Direct · nested navigation. Native behaviors are cataloged above. |
| UI-TRADE-LOOP | Trade has Loop, Items and Options tabs. Loop has Start, Stop and Edit above an ordered table with Start, End, Transport, Star and Script. With no configured runs, Add run is also visible in the table. Edit presents Save, Cancel and per-row Move up, Move down and Remove. The draft's first row had move buttons disabled. | Separate immediate gameplay from configuration edits. Preserve row order, keep the first and last moves bounded and discard a cancelled draft. Preview the active native profile when starting. | Direct · populated an unsaved draft and cancelled. Sroster start/stop and private Trade view written. Loop edit and native save remain. |
| UI-TRADE-RUN-CHOICES | Both town pickers show Jangan, Donwhang, Hotan, Samarkand, Constantinople and Alexandria. Purchase modes are Use quantity, 1, 2, 3, 4, 5 and Fill. The new draft showed Jangan → Donwhang, Donkey and Fill. The script help describes choosing among walk scripts near the loop script and in phBot's Scripts folder. The script picker was still loading during this check. | Treat town, purchase rule, transport and script as separate typed fields. Use native choices for each server, including stable script IDs that expose no path. Verify exact quantities, stale script lists and no saved row when the draft is discarded. | Direct · town and purchase lists, draft choices and script help. Native enum and script availability remain. |
| UI-TRADE-TRANSPORT | The picker showed 29 options on Legion. Some choices shared the label Dino or Dark horse trade pet. See the observed labels below. | Filter by compatible native transport identifiers. Distinguish different items with the same display name and preserve the selected identifier on reordering and reload. | Direct · first-to-last visible entries. Stable model identifiers and server eligibility remain to qualify. |
| UI-TRADE-ITEMS | Trade Items has Name or ID search, Change and Refresh, and sortable Name, Buy, Quantity and ID columns. It describes Ctrl-click to add, Shift-click for a range, Ctrl+A to select all, and a row context menu. The inspected view had zero loaded items and Change and Refresh were disabled. | Verify selection and range behavior with a populated scoped catalog, including sorting, filtering, exact saved quantities, batch edits and fresh native readback. | Direct · controls and empty state. Populated item and selection behavior remain. |
| UI-TRADE-OPTIONS | Repeat trade loop has a 0–10000 integer count and an independent checkbox. Attack spawned thieves has a 0–1000 integer radius and its own checkbox. The other choices are Use return scroll after loop completes, Skip town loop and one of Stay on transport, Stay off transport or Remount transport. The observed values were 0, 25 and Stay on transport, with all four checkboxes clear. | Preserve the independent thresholds and switches and keep the three transport modes mutually exclusive. Verify the attack option against the two dismount modes supported by phBot. Round-trip unchanged and boundary values against a disposable profile. | Direct · controls, input limits and observed states. Native mappings and changes remain. [phBot Trade guide](https://guide.phbot.org/phbot/trade) |
| UI-QUEST-ACTIVE | Quest → Active has State, Name, NPC, Monster and ID columns. The Blade had one Incomplete quest, ID 1044, with a named NPC and no monster value. Help points to a quest context menu and says numeric progress, abandonment and training area selection are unavailable through phBot's API. | Verify available flags without inventing counts. Join NPC and monster labels by game identity when the native catalog supplies them. Keep overlapping IDs isolated by server and characterize the context menu on a disposable profile. | Direct · populated active table and help. Written · active states, scoped API and filtered Sroster table. |
| UI-ALCHEMY-GEAR | Alchemy groups Gear and History. Gear exposes Plus, Attribute, Alchemic, Dismantle, Disjoint, Upgrade and Job Blues. Plus showed a carried gear picker, a show-every-item switch, target plus excluding advanced elixirs, 2000 ms success and 5000 ms failure delays, five optional from-plus thresholds, optional 100 attempts, move on after failure and stop all if destroyed. Stop all was checked. | Verify conditional inputs, exact native gear eligibility and independent state for the named modes. Compare the five threshold encodings on disposable gear. | Direct · Gear layout, disabled-state inputs and observed values. Plus path written with a positive required attempt limit pending native qualification. |
| UI-ALCHEMY-QUEUE | Plus has Add to queue, Start and Stop. The separate Queue lists site additions, with Type and Item columns and Clear queue. The help says additions go directly to phBot, locally entered jobs are not visible in the site's queue, and Clear empties both. | Verify the displayed entries correspond to confirmed publisher additions, recheck gear before Start, and confirm native-wide Start and Clear. | Direct · controls, empty queue and help. No live operation sent. Sroster queue and receipts written. |
| UI-ALCHEMY-HISTORY | Gear shows a Last 24 h table with Item, Elixirs, Best and Now. History has 24 h, 7 days and 30 days. The observed 7-day period was empty. | Verify whole-period totals and per-attempt outcomes separately, including empty history, current read scope, pagination and missing latest plus. | Direct · summary and period options. Sroster elixir summary and history written. |
| UI-MASTERY-TREE-AND-AUTOMATION | Masteries groups current levels and Auto labels by discipline. Its help describes right-click operations on a mastery, series or skill. A separate panel gives Gap from 0–9, ordered Auto Mastery and Auto Skill lists with individual Remove actions, and independent Clear Auto Mastery and Clear Auto Skill. The Blade showed Gap 0, with Bicheon and Fire at 120 and automated. | Verify equivalent grouping, levels, exact skill books, unlearned choices, add/remove, order, independent clears and save while the expected native profile remains active. Verify known and unknown choices in the two lists on a disposable profile. | Direct · opened the Gap menu and inspected the populated lists on the signed-in reference. Sroster's grouped catalog, filtered skill rows and editor are written. Context-menu parity and live validation remain. |
| UI-QUEST-ALL | All has Name, NPC, monster or ID search, Search, Clear, Update, result count and sortable ID, Name, NPC, Monster, Level, Enabled, Return and Script. Help describes Ctrl, Shift and Ctrl+A selection and the row menu. The visible state was Asking phBot with zero counted rows and Update disabled. | Exercise a populated catalog with all search modes, column sorts, bulk selection and native profile readback. Keep loading separate from a confirmed empty catalog. | Direct · controls and loading state. Populated catalog behavior remains. |
| UI-QUEST-OPTIONS | Retrieve quests above your level was checked with a 0–255 integer input showing 5. The remaining seven toggles included Change training area when quest completes. | Round-trip the enable switch and level difference independently. Check each remaining toggle and its locale and profile constraints. | Direct · limits and checked values. Native mappings and writes remain. [Quest settings](#quest-settings) |
| UI-PET-ATTACK | Attack Pet groups use, passive behavior, summon location, revival, return, protection and recall. Auto revive has a 0–1000 count with 0 meaning unlimited. Attack radius has a 0–1000 input and showed 50. The reporter had no summoned attack pet. | Compare no pet with visible summons and their HP. Verify all settings, dependent inputs and boundary values on a disposable profile. | Direct · layout, observed values and empty state. Native settings remain. [Pet settings](#pet-settings) |
| UI-PET-PICK-TRANSPORT-FELLOW | Transport showed no transport or horse. Pick showed a summoned unnamed pet with 0/28 slots and an empty Inventory. Fellow split unique/readied skills from growth potion and town SP recall, showed no summoned fellow and explained the skills cast only while clientless. | Distinguish absent, unavailable, summoned with no name, and summoned with empty or populated stock. Match fellow casting constraints before enabling writes. | Direct · observed states and options. Sroster reads each native pet category and checks stock separately. |
| UI-CHARACTER-TRAINING-TABS | Training area subroutes are Training, Conditions, Collision, Options, Script and Flowers. | Preserve active profile context and appropriate disabled/empty states per panel. Compare the same setting via form and API and require a confirmed native reread before claiming a change took effect. | Direct · nested navigation. Native controls are cataloged above. |

The Trade transport list appeared in this order for the observed Legion reporter. Repeated labels are separate visible options.

1. Donkey, Dino, Thoroughbred, White Horse, Arabian camel, Bactrian camel, Indian camel, Ironclad trade Horse, Silverclad trade Horse, Goldclad trade Horse.
2. Fire bull, Kunlun ox, Indian ox, Dark Lizard, Behemoth, White Elephant, Five Horned Rhinoceros, Buffalo, Dino, `ITEM_COS_T_BLACKELEPHANT_SCROLL`.
3. `ITEM_COS_T_BLACKELEPHANT_MEDIUM_SCROLL`, `ITEM_COS_T_BLACKELEPHANT_LOW_SCROLL`, Dark horse trade pet, War elephant scroll, Dark horse trade pet, Lizard trade pet, Dino, Ghost Gondola Summon Scroll, Beast Chariot Summon Scroll.

The Reverse picker listed 40 places for the observed Legion reporter, in this order. Treat the list as browser evidence for this server and version. Resolve eligible destinations and identifiers from a verified native source before enabling gameplay. [Character panel walkthrough](PLAN.md#character-subpanels)

1. Constantinople, Forest of Sorrow, Garden of Gods, Pond Ruins, Cleopatra's Gate, Samarkand, Ong Habitat, Huns Garrison, Roc Mountain, Heart Peak.
2. Lost Town, Shepherd Town, Wind Town, Niya Remains, Mysterious Death Desert, Fertility Temple, Hotan, Grassland Road, Karakoram Cross Road, Ancient Remains.
3. Spider Forest, Black Robber Den, Tarim Basin, Donwhang, Hyungno Homeland, Jangan, Grassland, Bandit's Mountain Stronghold, Donwhang Stone Cave, Tomb of Qin-Shi Emperor lv.2.
4. Tomb of Qin-Shi Emperor lv.3, East Snake Cave (Re), West Snake Cave (Re), South Snake Cave (Re), North Snake Cave (Re), Tomb of Qin-Shi Emperor lv.4, Alexandria (South), Alexandria (North), Red ground, Salt Desert.

### Account, sharing and integrations

Account and installation settings are separate signed-in pages. [Account](https://sroverseer.com/account) · [Connect phBot](https://sroverseer.com/connect)

| UI ID | Surface and visible layout or setting | Original Sroster acceptance | Evidence |
| --- | --- | --- | --- |
| UI-ACCOUNT-CARDS | Account heading precedes sections in this order: E-mail, Password, Nickname, Sessions, Lock, Your data, Delete account, Characters, New characters, Sharing. Characters and Sharing can collapse. | Group identity, access security, owned characters and sharing in recognizable sections. Give each navigation focus and accessible headings, and keep destructive workflows distinct from ordinary edits. | Direct · signed-in Account layout and section order. |
| UI-ACCOUNT-PROFILE | E-mail has New e-mail, Password and Change e-mail. Password has Current password, New password and Change password. Nickname appears instead of e-mail to others and Save is disabled until changed. The earlier audit recorded 2–24 characters and clearing back to the account identity. | Present app display name and provisioning identity separately. Delegate e-mail/password to ZITADEL. Validate nickname in the form and API and preserve the actual issuer identity independently. See `ACCOUNT-NICKNAME` and `AUTH-IDENTITY`. | Direct · entrance fields and quiescent Save state. Prior · nickname constraints. |
| UI-ACCOUNT-SESSIONS | Browser sessions displays platform/browser labels, sign-in and last-use times, This browser, Sign out for another browser and Sign out other browsers. | Distinguish active browser from other sessions before confirmation. Verify one-row termination and collective termination independently. Already-open revoked sessions and sockets lose access. See `ACCOUNT-BROWSER-SESSIONS`. | Direct · sign-out controls; Prior · row details and isolated Sroster acceptance. |
| UI-ACCOUNT-LOCK | The Lock card offers Set up the lock. The earlier dashboard dialog requested a 4–8 digit PIN twice and described read-only commands, phBot settings and account changes until unlocked. | Reuse one lock workflow from Account and the dashboard. Show what remains accessible and restore the initiating view after successful unlock. See `ROSTER-PIN-LOCK`. | Direct · Account entry. Prior · dashboard dialog fields. |
| UI-ACCOUNT-CHARACTERS | Collapsible Characters has a count, select all, individual selection and per-character Delete. | Distinguish removal from normal navigation and selection. Confirm scope and ramifications for ownership, history, plugin re-admission and shares. Preserve unaffected characters. Reference deletion outcome requires a disposable comparison. | Direct · controls. Open · deletion result. |
| UI-ACCOUNT-ADMISSION | New characters offers Join at once (selected) and Ask me first. The earlier Ignored characters state was empty and describes those characters as never syncing. | Group admission policy, pending records and ignored records. Show exact character/server/install context for review. Preserve existing reports and disclose no pending character to friends until admission. See `ACCOUNT-CHARACTER-ADMISSION` and `ACCOUNT-IGNORED-CHARACTERS`. | Direct · selection. Prior · ignored-state description. |
| UI-ACCOUNT-DATA | Your data has Download my data. Delete account is a separate destructive entry. The previous audit established JSON as the offered data format. | Keep export and deletion visibly separate. Export only the requesting account’s projection. Deletion requires fresh sign-in proof, shows consequences, and needs explicit typed confirmation with an obvious cancel path. See `ACCOUNT-DOWNLOAD-MY-DATA` and `ACCOUNT-LIFECYCLE`. | Direct · offered controls. Prior · export format. |
| UI-ACCOUNT-SHARING | Collapsible Sharing offers Share every character, Copy friend code and New code. Prior audit described outgoing and incoming access and dialogs for e-mail or code, access duration of 1 hour, 1 day, 7 days, 30 days or until ended, and view, operator, settings, full and custom permissions. | Show owned outgoing and incoming grants separately. Expose Sroster’s read/gameplay roles and selected-character, one-account and explicit all-current-and-future-accounts scopes. Confirm named recipient and scope before the broadest grant. Document any reference permission differences. See `ACCOUNT-CHARACTER-SHARE` and `ACCOUNT-SHARE-EVERY-CHARACTER`. | Direct · sharing entry controls. Prior · dialog choices. |
| UI-SHARING-PRESETS | Share every character defaults to View only and Until one of you ends it in the inspected form. View only includes status, map, inventory, statistics, history and phBot log. Operator adds running the bot, walking, training area and script changes, and returning to town. Settings adds phBot settings. Full adds item operations in inventory, alchemy, trade and guild GP. Duration also offers 1 hour, 1 day, 7 days and 30 days. The form says private chat, schedules, alerts and account settings stay with the owner. | Keep role descriptions and duration beside the recipient and scope preview. Compare each projected data and write boundary with the approved read and full gameplay roles. For any additional granularity adopted for parity, exercise each role through direct API calls and already-open views. | Direct · read each preset description and the duration menu. No invitation submitted. Grant behavior and precedence under overlapping reference scopes remain open. |
| UI-SHARING-CUSTOM | Custom has 12 permission switches. Run the bot covers start, stop, walk, profile and back to town. The settings switches are Training area (areas, radius, spot, script, flowers), Attack (skills, buffs, lure, monsters), Protection (potions, resurrection, scrolls), Town (shopping, repair, storage, town loop), Pick filter, Conditions, Notifications, Party/union/guild/academy, Stall/trade/masteries/quests and Everything else (auto configure and restoring a config). Use its items independently covers inventory, alchemy, trade and guild GP. Training area only selected just that switch in the unsaved form. | Track each permission independently when comparing parity gaps. For finer grants, test least privilege through reads, WebSockets, command submission and native dispatch. An isolated training grant must only change the named settings and may never change sharing or credentials. | Direct · inspected the unsaved Custom form and shortcut. Invite remained disabled with the recipient empty. Server enforcement and grant edits remain open. |
| UI-SHARING-CHARACTER-FORM | Character header → Share opens a dialog titled with the selected character's name. It focuses the e-mail or share-code field and initially selects View only and Until one of you ends it. The five presets, 12 Custom switches, Training area only shortcut and five duration choices match the options observed in the account-wide form. Invite remains disabled with a blank recipient. The dialog covers signed-in friend invitations. | Reuse one grants form while visibly retaining the selected character boundary. Verify switching presets and closing the form creates no grant, and confirm the named recipient and target before saving. Apply the approved role and scope rules and keep anonymous publication a separate owner action. | Direct · compared both form scopes and the selected-character menus. The form was closed without sending an invitation. |
| UI-ACCOUNT-PUBLIC-SHARES | Public links are character-specific. Sroster’s approved design starts with a basic profile and opt-in sections. | Keep public-link visibility separate from friend permissions. Show sections with a short description, expiry if supported, open/copy, edit and revoke. On an already-open anonymous page, removal of a section removes its data. See `AUTH-MATRIX` and `ACCOUNT-PUBLIC-CHARACTER-EDIT-AN-ISSUED-LINK`. | Prior · Sroster requirement and isolated Sroster verification. Reference control inventory incomplete. |
| UI-INTEGRATION-INSTALL | Connect phBot groups Tokens with Create token and Revoke, Chat key with Make the chat key, and Bots on another connection with Bind IP and USB modems. Prior audit describes installation-level token scope and independent end-to-end chat pairing. | Integrate setup instructions, installation list, scoped lifecycle and status. Display a newly created secret once and prevent old secrets from appearing in ordinary page states. Treat chat-device enrollment as separate from publisher admission. Verify support and documentation for authenticated installs on different egress connections. See `INSTALL-RECONNECT`, `INSTALL-ROTATION` and `CHAT-KEY`. | Direct · section headings and controls. Prior · reporter lifecycle and pairing description. No credential shown or created. |
| UI-COMMERCIAL-BOUNDARY | The reference has Plan, capacity, subscription and redemption. These pages can identify paid boundaries on gameplay features. | Omit paid tiers, quotas tied to payment, checkout and redemption. Keep every supported gameplay feature available to provisioned people subject to scope and native capability. See `PRODUCT-FREE` and `PRODUCT-EXCLUSIONS`. | Prior · commercial control categories. |

### Contextual website settings

These settings and filters are reached from their page rather than a global form. [Alerts](https://sroverseer.com/alerts) · [Stream overlay](https://sroverseer.com/overlay) · [World map](https://sroverseer.com/map) · [History](https://sroverseer.com/history) · [Schedules](https://sroverseer.com/schedules) · [Notes](https://sroverseer.com/notes) · [Items](https://sroverseer.com/items) · [Market](https://sroverseer.com/market)

| UI ID | Surface and visible layout or setting | Original Sroster acceptance | Evidence |
| --- | --- | --- | --- |
| UI-ALERTS-DELIVERY | Page order is Where to send alerts, What sends an alert, Quiet hours and Recent alerts. In the app is on, with a test. Push is off with no devices, Turn on here and a test option. Discord is off. Add webhook opens an empty Discord webhook URL field and Save webhook. | Make toggles, setup, test and delivery state independent. Show which device is current and do not reveal destination details in receipts, exports or other profiles. Verify the disabled tests when setup is incomplete. See `ALERT-DEVICE-PUSH` and `ALERT-DISCORD-SCOPE`. | Direct · section order, current channel states and empty webhook setup. No external tests sent. |
| UI-ALERTS-RULES | What sends an alert → Botting stopped lists Character offline, Disconnected from the game, Back in the game, Bot stopped on its own, Stuck: no progress, Died, Dying repeatedly, Pet or transport died and Through the login queue. No progress offers 10, 15, 20, 30 or 60 minutes, with 15 selected. | Label every supported trigger, explain time and eligibility conditions beside the switch, and distinguish API/UI readiness from native telemetry availability. Test each condition and the separate external channels. See the `ALERT-ALERTS-*` entries. | Direct · group and exact controls, interval options and selection. |
| UI-ALERTS-PEOPLE | People around you includes GM nearby, GM message, Private message, Attacked by a player, Hunter nearby and Thief nearby. | Explain event conditions, respect opted-in shared scope and ensure message alerts reveal no private plaintext to other principals. | Direct · option labels. |
| UI-ALERTS-PROGRESS | Progress and loot includes Level up, Unique spawned, Alchemy finished, Stall sale and Premium / VIP ending. Drops has Rares, Weapons, Armor, Shields and Accessories. | Compare matching and nonmatching events for each option. Keep in-game entitlement expiry independent of display preferences and preserve rarity when category rules are combined. | Direct · option groups and labels. |
| UI-ALERTS-WATCH-LIST | Items on my list has a text input and Add. It matches words in item names when they enter inventory via pickup, buy or trade. | Add, validate and remove fixture terms, match supported events from each source, de-duplicate a concurrent tagged report and keep watch terms private. See `ALERT-ALERTS-WATCH-WORDS`. | Direct · entry and described sources; mutations deferred. |
| UI-ALERTS-SHARED | Shared-with-you toggle applies the recipient’s alert settings and channels to eligible granted characters. | Verify the grantee’s choices independently from the owner’s. Recheck current grant at queue time and dispatch, and ensure revocation stops delivery and removes no unrelated alert choices. | Direct · toggle and scope description. |
| UI-ALERTS-QUIET | Quiet hours uses From and To in the displayed timezone. The seven exceptions are Died, Disconnected from the game, GM nearby, GM message, Attacked by a player, Unique spawned and Reminders. The schedule keeps in-app history and skips phone and Discord during quiet hours unless applicable exceptions permit them. The earlier audit recorded disabled exceptions while the schedule is off. | Provide a distinct schedule with time-zone context, enable prerequisites and readable examples. Test overnight and DST intervals and verify no suppressed outbound event is replayed. See `ALERT-QUIET-CROSS-TRANSPORT`. | Direct · settings, exceptions and delivery scope. Prior · disabled exception behavior. |
| UI-OVERLAY-EDITOR | Overlay groups Its address, Characters, What it shows and Preview. In Its address, the independent drop-source toggle separates panels from cards. The complete address is hidden until revealed and can be copied. New session is distinct from New address, which invalidates the previous address. Placement options are Top left, Top right, Bottom left and Bottom right. | Group link ownership, appearance and preview; distinguish resetting counters from rotating the source. Keep secrets out of DOM text until explicit reveal, and verify open prior sources lose access on rotation. See `OVERLAY-LINK-ROTATION-AND-REVOCATION`. | Direct · groups, actions and placement options. Addresses remained hidden. |
| UI-OVERLAY-CHARACTERS | Characters has per-reporter selection and Hide names. What it shows can switch each character panel on/off and exposes Level + EXP, HP + MP, job level + EXP + nickname, and session EXP/gold/kills/deaths/drops. | Verify per-owner scope, server-side projections, anonymized names when hidden, each field independently, and separate session stats. Test a real reporter for the native measurements. | Direct · selections, visibility and field groups. |
| UI-OVERLAY-DROPS | What it shows has Drops cards on/off, Rares only / Rares and blues / Every drop, Popping up for a while / Always the last ones, and 5/8/12/20-second temporary durations. A private preview can Test rare, Test blue and show sample characters for 20 seconds. | Ensure card filtration, temporary time bounds and persistent capacity are distinct. Test samples are preview-only and must not publish or change the counters. See `OVERLAY-SESSION-CARD-TIMING`. | Direct · visible behavior options, durations and test entry points. No test notifications sent. |
| UI-OVERLAY-LOOK | The overlay’s appearance choices are Dark / Light and 75 / 100 / 125 / 150 percent. Preview presents the selected combination separately from the copyable source. | Confirm appearance changes preview and matching authorized source without changing subscribed fields or application theme. Verify corner alignment at each scale. | Direct · choice labels and preview separation. |
| UI-MAP-LAYERS | World map exposes each character’s training area, nearby mobs, radar, deaths at event locations, group visibility and a marker list. Its UI describes nearby mobs refreshing with each character every 10 seconds and radar requested of a character or group every 10 seconds. Show all, zoom in/out, Plan route and Console are available. The earlier character map audit also recorded NPC, player, ground drop and event layers where applicable. | Keep filters and gameplay actions distinct. Remember each layer preference independently and distinguish unsupported observations from an empty area. Schedule opted-in native radar work separately from the render loop. Verify grouping, role scope, stale marker expiry, time semantics, keyboard and touch. See `MAP-REMEMBERED-LAYERS`. | Direct · world map controls and cadence labels. Prior · character layer inventory and partial native availability. |
| UI-HISTORY-FILTERS | History groups Events, Drops, Levels, Guild storage, Gold and Summary. Events has a What happened type filter, 24 hours / 7 days / 30 days / All periods, Search and Older events paging. | Preserve represented selections independently for each view. Paginate repeatable scoped results without losing filters, compare the same interval in the dashboard and History, and show useful empty states. | Direct · routes and Events filters. Prior · detailed per-tab behavior. |
| UI-SCHEDULES-FORM | Schedules form exposes Every character as the observed target, Return to town / Stop bot / Start bot / Disconnect from game actions, time, Every day / Weekdays / Weekends presets, and Mon–Sun day buttons. Scheduled entries follow the form. | Display effective scope, time zone and next occurrence before confirmation. Verify preset/custom days, target change, enabled capability and per-character results from one grouped schedule. | Direct · visible form and options. Prior · local time and recurring dispatch checks. |
| UI-NOTES-FILTERS | Notes has a text entry, search, character filter and All / Open / Done status controls. | Keep the note editor independent of filter changes. Changing character visibility removes inaccessible links and leaves the author's own unsaved text intact. Distinguish creating, filtering, completing and scheduling reminders. | Direct · top-level entry and filters. Prior · nested task/reminder workflows. |
| UI-ITEMS-FILTERS | Items has search and Everywhere / Carried / Storage / Guild / Stall filters. | Keep query and selected container type keyboard-accessible. Count authorized results across pages and preserve stale storage observation time. Recheck item-card scope on revocation. | Direct · search and scope controls. Prior · results and item-card behavior. |
| UI-MARKET-FILTERS | Market has a server picker, Search items, All / Weapons / Armor / Shields / Accessories / Other categories and sort with Cheapest selected. The earlier audit recorded Dearest and By name as alternatives. | Exercise each option with publicly opted-in fixture stock, an empty server, search and multiple pages. Confirm sorting never selects a private listing. | Direct · top-level controls and selected sort. Prior · other sort choices. |
| UI-3D-SETTINGS | Viewer settings are website settings available under Map & 3D when the viewer is ready. Video, Names and Viewer each have Default. The independent rendering, labels and HUD inventory is in the 3D catalog. | Preserve the three behavioral groups, sensible preview and restore per group, accessible UI separate from canvas input, and explicit consent and scope on asset load. Implement after non-3D gates. See `3D-SETTINGS-DEFAULTS` and `RELEASE-NON3D`. | Prior · 54 distinct viewer checks, including approved rendering in one scene. |
| UI-NATIVE-SETTINGS-BOUNDARY | The character’s phBot configuration controls are served inside the website, with values sourced from the active native profile. The website’s own personal settings do not change that native profile. | Name and test both scopes separately. Native writes require current gameplay authority, publisher, profile, revision, receipt and reread. Keep personal page controls independently available when safe. See [all observed native controls](#all-455-observed-native-controls). | Prior · 455 named native controls and 92 mapped read comparisons. |

Saved preferences and reset behavior, actual touch input, setup and revocation outcomes, paired private chat, protected native writes and other 3D scenes remain open. Check these when an implementation depends on them. The Advanced layout and 3D settings inventories above retain the evidence from the earlier walkthrough. A visible setting establishes what this signed-in owner could see. Role-specific availability and product defaults have separate acceptance checks.
