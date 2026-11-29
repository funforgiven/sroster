# Sroster parity and release plan

## Setup record — 2026-11-30

| Check | Finding | Next verification |
| --- | --- | --- |
| SROverseer | Authenticated subscribed dashboard, build `v2026.11.29-2151`. Onboarding gave way to a live roster showing six of six online and six botting. | Use the populated dashboard for the reference audit. |
| Gorgonzola | Running phBot Testing product and file version `35.1.3.0`. Confirmed the Blade window and enabled the embedded plugin. The Bard and Warrior began reporting with the shared configuration. Reloaded and verified the SROverseer checkbox on the Cleric, Warlock and Wizard via PiKVM. | Recheck plugin version when repeating the audit. |
| Burrata | Pinned SSH and the authenticated switch API confirmed active port 1.1. Verified the Windows desktop and exact Blade title before input. | Recheck the target before future console actions. |
| Marketplace | Signed in. Added SROverseer 1.1.9 by verified author Drugo. My Plugins showed Listed in my bot on. Reloaded the Blade's plugins, enabled the entry, and observed its plugin tab. | Use the same marketplace entry for subsequent updates. |
| Enrollment | Created one Gorgonzola token, saved it through the Blade's plugin UI and saw its Live indicator. Verified Rooftrollen, RooftrollenB, RooftrollenC, RooftrollenL, RooftrollenM and RooftrollenW on the website. | Last-verified roster is the six-character baseline for Sroster. |
| Legacy monitor | All four existing regression tests passed. Live APIs and the SROverseer browser roster agreed on all six names after enrollment. PartyStats showed every character online with reports aged 1–13 seconds. | Repeat comparison against Sroster through development and cutover. |

Sources include the [install guide](https://sroverseer.com/install), [Connect phBot](https://sroverseer.com/connect), [PiKVM runbook](../infra/deployments/homelab/pikvm/README.md), [Legion notes](../lsro-legion/AGENTS.md), and [monitor contract](../infra/deployments/homelab/cluster/apps/legion-party/README.md).

## Reference audit

Record the entry point, prerequisite, observed result, reproducible Sroster check, and evidence status for each behavior. **Exercised** means the result was observed after the relevant action. **Observed only** means the UI or documentation exposed the behavior. **Blocked** means the test still has a named prerequisite. A passing reference check establishes a requirement; Sroster needs its own passing result.

| Entry point and behavior | Prerequisite | Reference result | Sroster acceptance check | Evidence |
| --- | --- | --- | --- | --- |
| Characters → first-run onboarding | Signed-in account with no linked character | Shows install, create token, paste in phBot, enter game | Walk a newly provisioned user through connection and replace onboarding with fresh character data | Observed only |
| Install → plugin library and embedded enable | Marketplace account and compatible phBot | Installed 1.1.9 via library, reloaded the Blade, and enabled its embedded tab | Install the Sroster plugin on the Blade while the existing monitor stays current | Exercised |
| Plugin → Save agent token | An enabled plugin and one PC token | Blade showed Live; Blade and Bard appeared on the dashboard | Save once and verify a second character reports under the same installation | Exercised |
| Connect phBot → installation tokens | Authenticated owner | Token creation per PC and revocation described | Enroll two installations, revoke one, and verify the other can still report | Observed only |
| Connect phBot → chat key | Connected plugin and browser | UI describes an end-to-end chat key shared between plugin and browsers | Verify encryption, key setup and behavior of a browser without the key using test content | Observed only |
| Characters → live roster | Six live reporters | Six distinct names in SROverseer and PartyStats after enrollment; SROverseer reported 6/6 online and botting | Match identity and up-to-date state for every owned character on both dashboards | Exercised |

After enrollment, walk each sidebar route, nested tab, dialog, filter, bulk action, and plugin control. Include World map, History, Schedules, Notes, Items, Market, Stream overlay, Alerts, notifications, chat, sharing, account, and preferences. Cross-check changelog entries, paid-tier descriptions, reconnect behavior, pet and inventory views, and installation/update guides. Record one row per distinct behavior. Give commercial-only entries an explicit disposition. Keep untested actions or unavailable game states visible in the matrix.

### Existing monitor baseline

| Entry point and behavior | Prerequisite | Reference result | Sroster acceptance check | Evidence |
| --- | --- | --- | --- | --- |
| PartyStats → 20-second reports | Running phBot instances | Six distinct live reporters on the legacy API | Observe every owned character updating independently | Exercised |
| Roster → stale and last seen | Reports stop | Regression test marked the character offline after 90 seconds; duplicate reports did not extend freshness | Repeat the interruption and duplicate cases | Exercised |
| Roster → experience rate | At least one minute of usable XP samples | Regression covered level rollover and clearing the rate after a reporting gap | Repeat with the same XP thresholds and reporting window | Exercised |
| Receiver → identity and ordering | Two servers with identical names | Tests kept them distinct, ignored duplicate timestamps and rejected older reports | Repeat within an owner and test owner isolation | Exercised |
| Receiver → retention | Last report more than 24 hours old | Regression excluded the expired member from the current roster | Verify current roster expiration independently of persistent history | Exercised |
| Receiver → field filtering | Report includes unrecognized private values | Regression excluded those values from the roster | Assert the response field list for each viewer role | Exercised |
| HTTP → separate viewer and publisher | Start both listeners | Regression accepted a viewer read, rejected a viewer write and required a publisher credential | Exercise equivalent boundaries with revocable installation credentials | Exercised |
| Roster → statistics and nearby monsters | Fresh reports | UI source displays HP, MP, XP, equipment, profile, camp, radius, position, party size, common nearby monsters and fleet mean XP rate | Compare each field on the same six live characters | Observed only |
| Skills & buffs | Character has skills or buffs | UI renders mastery levels, SP, and active buffs | Compare populated and empty states on live data | Observed only |
| Supplies | Inventory and storage data | UI renders potion counts, free slots, lowest durability, carried gold and storage gold | Compare against the Blade's current supplies | Observed only |

The reference regression suite is [test_reports.py](../infra/deployments/homelab/cluster/apps/legion-party/tests/test_reports.py). Run `python3 -B -m unittest discover -s tests -v` from the legacy app directory.

## Delivery order

1. **Establish the reference.** Complete the Blade connection, roll out to the five remaining instances, and inventory the live product. Compare against the legacy monitor independently. Use the completed evidence rows to order implementation milestones and link each to its acceptance tests.
2. **Build and run locally.** Run the web app and backend on the development machine. Implement Sroster plugin enrollment, identity, telemetry, roster and freshness, then the audited gameplay features. Exercise plugin updates on real phBot instances in the staged order above. Keep Sroster and PartyStats credentials independent.
3. **Identity and collaboration.** Register a dedicated client with the provisioned ZITADEL issuer and separate exact development and production callbacks. Validate issuer, audience, state, nonce and PKCE using a maintained OIDC implementation. Use secure server-managed sessions and server-side grants for whole accounts or selected characters. Test owner, reader, gameplay writer, unrelated user, and anonymous viewer. Test new characters under existing grants, wrong-target commands, revocation during an open stream, and owner-selected public sections. [Infra identity configuration](../infra/components/homelab/providers/identity/main.tf) · [OAuth security best practice](https://www.rfc-editor.org/rfc/rfc9700.html) · [Session handling](https://cheatsheetseries.owasp.org/cheatsheets/Session_Management_Cheat_Sheet.html)
4. **Verify all non-3D behavior.** Require a passing Sroster check for each applicable non-3D reference behavior and each legacy monitor regression. Verify reconnects, service restarts, credential rotation, database backup and restore, and rollback. Verify six current reporters on both dashboards and document discrepancies.
5. **Implement 3D last.** Include the reference 3D entry points, inputs, controls and visible outcomes in the live audit. Begin 3D implementation only after the previous milestone passes. Verify every observed 3D behavior against the same game context and recheck non-3D regressions before release.
6. **Cut over.** Deploy through infra's public HTTPS gateway, DNS, certificates, secrets, and Flux. Verify anonymous links from outside the LAN and sign-in using a provisioned account. Keep the existing monitor and its publishers available until production checks pass; restore the previous route/publishers if verification fails. Then retire the legacy deployment through infra.
