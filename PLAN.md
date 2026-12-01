# Sroster parity and release plan

[FEATURES.md](FEATURES.md) is the detailed implementation catalog assembled from the signed-in audit, current source and project requirements. Use its stable feature IDs to choose work and track acceptance. This plan keeps the dated observations, operational evidence, sequencing and cutover criteria.

The [website layout and settings walkthrough](FEATURES.md#website-layout-and-settings-walkthrough) records the main agent’s inspections in the signed-in browser. The background catalog agent organized the evidence and lacked access to that browser. Start with the [navigation and evidence index](FEATURES.md#navigation-and-evidence-index). Use its `UI-*` entries for desktop and phone composition, navigation, nested settings, exact choices, observed values and dependencies. The [dated follow-up](#reference-follow-up-layouts-and-site-settings) records page-specific observations. Use the existing evidence with Sroster’s own visual design and reopen the browser for a named [remaining fixture](FEATURES.md#remaining-browser-fixtures) or a change in the reference.

## Setup record — 2026-11-30

| Check | Finding | Next verification |
| --- | --- | --- |
| SROverseer | Authenticated subscribed dashboard, build `v2026.11.29-2151`. Onboarding gave way to a live roster showing six of six online and six botting. | Use the populated dashboard for the reference audit. |
| Gorgonzola | Running phBot Testing product and file version `35.1.3.0`. Confirmed the Blade window and enabled the embedded plugin. The Bard and Warrior began reporting with the shared configuration. Reloaded and verified the SROverseer checkbox on the Cleric, Warlock and Wizard via PiKVM. | Recheck plugin version when repeating the audit. |
| Burrata | Pinned SSH and the authenticated switch API confirmed active port 1.1. Verified the Windows desktop and exact Blade title before input. | Recheck the target before future console actions. |
| Marketplace | Signed in. Added SROverseer 1.1.9 by verified author Drugo. My Plugins showed Listed in my bot on. Reloaded the Blade's plugins, enabled the entry, and observed its plugin tab. | Use the same marketplace entry for subsequent updates. |
| Enrollment | Created one Gorgonzola token, saved it through the Blade's plugin UI and saw its Live indicator. Verified Rooftrollen, RooftrollenB, RooftrollenC, RooftrollenL, RooftrollenM and RooftrollenW on the website. | Last-verified roster is the six-character baseline for Sroster. |
| Legacy monitor | All four existing regression tests passed. Live APIs and the SROverseer browser roster agreed on all six names after enrollment. PartyStats showed every character online with reports aged 1–13 seconds. | Repeat comparison against Sroster through development and cutover. |
| Sroster publisher on Gorgonzola | All six resumed botting after the overnight coordinator's bank phase. The evening read-only PiKVM recheck found port 1.1 active. Neither the Blade title nor the Reload control matched its previously verified image. The check sent no console input. | The last installed publisher has SHA-256 `e95f9fd66133d466996f6c45c3faa8cc0f3091a77997f21a5512c00e411c1af8`. Candidate `36fdfe1641dfea67472a18202ef03372c974c82db64edcb9009c99f3501e2889` adds opt-in encrypted sends to chat capture, no-progress, trace, profile, camp, native route, travel, sorting, guild storage, drop and item changes. In the final pass, check direct upgrades from v4 through v9 on disposable databases and confirm the optional AES-GCM provider loads in phBot. Verify the Blade window and Reload control before staging the publisher. |

Sources include the [install guide](https://sroverseer.com/install), [Connect phBot](https://sroverseer.com/connect), [PiKVM runbook](../infra/deployments/homelab/pikvm/README.md), [Legion notes](../lsro-legion/AGENTS.md), and [monitor contract](../infra/deployments/homelab/cluster/apps/legion-party/README.md).

## Reference audit

Record the entry point, prerequisite, observed result, reproducible Sroster check, and evidence status for each behavior. **Exercised** means the result was observed after the relevant action. **Observed only** means the UI or documentation exposed the behavior. **Blocked** means the test still has a named prerequisite. A passing reference check establishes a requirement; Sroster needs its own passing result.

### Reference follow-up, layouts and site settings

On 2026-11-30 the signed-in browser refreshed from `v2026.11.29-2342` to `v2026.11.30-1745`. The initial build offered only private layout management in the inspected menu. The refreshed build added Layouts and News to the sidebar and linked the gallery from the Characters and Overview menus. Use the new [layout gallery acceptance rows](FEATURES.md#layout-gallery-and-publication) for implementation and the [website settings walkthrough](FEATURES.md#website-layout-and-settings-walkthrough) for page composition. [Layouts gallery](https://sroverseer.com/layouts) · [November 30 changes](https://sroverseer.com/changelog)

| Area | Reference result | Next verification |
| --- | --- | --- |
| Layout menus and gallery | Opened both layout menus and confirmed a disabled Share this layout on the built-in preset. Changed gallery page, screen and sort filters, saw a filtered empty list and opened a published computer layout preview. The preview showed block labels, author, device, social counts and actions. | Verify the gallery on desktop and phone, keyboard and touch, two independent accounts, public and link-only reads, and the affected device and page after adopting or leaving a layout. |
| Author and adopter operations | The release notes describe publishing by device, public/link-only visibility, stop sharing, read-only adoption, author updates reaching adopters and a fallback to the preset when an adopter stops. The inspected browser retained its personal layout and social state. | Use disposable authors and viewers to exercise exact forms, defaults, propagation and withdrawal. Sroster offers the noncommercial workflow without purchase. |
| Overview metrics and News | The editor showed the complete Pace order as EXP/h percentage, time to level, gold/h, kills/h, botting duration, deaths and Gold today. Now has HP, MP, EXP, Gold and Job. All twelve tiles were enabled in the new layout. The editor offered eight more measures. The release notes describe standalone and inline placement. Opened the News list and article with numbered image selectors. | Exercise extra-metric placement and persistence on a disposable account, including shared layouts and missing measurements. Verify the reference’s percentage rate and death-count window. Verify News localization and signed-out visibility. [Editor controls](FEATURES.md#character-page-layout-and-nested-controls) |
| History and route planning | Opened all six History tabs, enumerated the Events and Drops menus, and recorded the period and date-boundary controls. Opened the Blade's empty planner, all three teleport options, the server-scoped empty library and the paste dialog. | Compare compound filters with populated fixtures, local day transitions, ferries-only route results and native availability. |
| Connect phBot and public character links | Read installation row structure and the website's network selection and failure guidance. In the observed reference header, Share opened a friend invitation and More contained Disconnect and Remove. | Exercise explicit outbound interface selection and disappearance on a disposable host. Reference anonymous character publishing remains unconfirmed. Sroster's public character section grants have their own existing acceptance cases. |
| Desktop shell and notifications | Measured the visible navigation rail and title alignment at 1305×1224 CSS px. Opened the bell and read the populated notification rows, explicit unread markers, Mark all as read and All alerts. Escape dismissed the panel. | Check focus restoration and read-state behavior with repeatable alerts. Verify the full-page handoff on desktop and phone. |
| Roster column states | The browser showed desktop resize/reset handles, a positive Premium timer and live Ping in milliseconds. Temporarily showed Job goods and VIP, observed `0` and a dash respectively on the Blade, and restored the original column choices. | Compare native Premium, VIP and ping measurements, active VIP and a nonempty job-goods shipment. Check column width bounds, persistence and reset. Alerts identifies phBot Statistics as its entitlement source. |
| Contextual controls | Read the World map Events options and restored the inactive layer. Opened schedule target and recurrence lists and compared the available options and selected state. The Market showed all its filters above an empty-server message. | Compare the map with populated markers, schedule target availability when capabilities differ, and the Market with public listings and filtered-empty results. |
| Character Statistics | Walked Live, History, Events and Drops. Recorded the current metric and chart order, the time windows, every event and item type option and the empty drops state. The Live Ping value matched the Blade’s roster reading. | Verify the missing and stale cases, mark/filter interactions and the source of sampled native latency. |
| Preference persistence | Selected Soft color and saw tinted menu icons. Color badge added 24×24 CSS px tinted squares to the inspected menu icons and survived reload. The 3-day Premium/VIP warning also survived reload while In color stayed selected. The roster’s Change what it counts link opened Features directly. Restored Standard and the one-day warning and checked both after reload. | Verify both menu and character tab rendering in a second signed-in browser, and exercise the entitlement warnings in roster and Overview with matched native values. |
| Preferences layout and character Simple mode | Measured the desktop Preferences title, tabs and card sequence. Read the six unchecked Gold exclusion choices. Temporarily selected Simple and reloaded the Blade in a second tab. Navigation More listed 19 destinations. Selecting Party exposed it as an active direct tab while that page was open. Restored Full and verified it after reload. | Compare both Sroster navigation modes at wide and compact sizes. Verify active overflow routes, keyboard behavior, and independence from character permissions and Gold preferences. [UI inventory](FEATURES.md#shell-roster-and-personalization) |
| Party layout and controls | Opened every Party tab, one member menu and the four Party type choices. Recorded the invite policies, delay bounds, literal leader list and regex list, the two different title fields in Matching, Taxi Options and the Forgotten World switch. Taxi reported that passenger observations are unavailable. | Map each saved value and policy against a disposable phBot profile. Verify unaffected native lists and profile fields after each change, and compare member capabilities and unavailable states. [Party UI inventory](FEATURES.md#character-page-layout-and-nested-controls) |
| Map, Alerts, Overlay and Feedback | Read the 2D map toolbar beside the closed 3D tab. Rechecked the alert trigger cutoffs, disabled quiet-hours fields and delivery prerequisites, and the overlay selections and reporter limit. Opened all six Feedback categories and read its unsent form. | Exercise layout and dependency cases with fixture events and disposable recipients. Keep reference viewer asset consent separate from 2D navigation. [Contextual settings](FEATURES.md#contextual-website-settings) |

Reference evidence still needs paired chat, preference persistence where only a selected value was observed, actual touch, populated conditional panels, and writes involving a disposable profile or test identity. The [455 native controls](FEATURES.md#all-455-observed-native-controls) and [3D viewer catalog](FEATURES.md#3d-viewer) retain their own prerequisites and acceptance checks.

#### Layout editor and publication follow-up — 2026-11-30

The main agent checked the signed-in browser on `v2026.11.30-1745`. Both Appearance layout lists started empty and each of the four Computer or Phone selectors offered only the selected As it comes preset. All five Gold sources remained checked and all six reporter exclusions remained unchecked. Notes showed the empty state, disabled Add for empty text, Every character, No character and six reporter choices, plus All, Open and Done with Open selected. Reminder controls require an existing note. [Settings index](FEATURES.md#navigation-and-evidence-index)

Overview → New layout immediately created Layout 1 and selected it for the account’s Computer Overview. A separate refreshed tab confirmed the save and unchanged Phone selection. The Simple editor exposed 13 cards with two available columns on Computer and one on Phone. The Advanced Computer grid used 12 columns, 24 px rows and 16 px gaps. The custom Layout menu enabled Share this layout. The form showed a preview, the layout name, Computer and Phone choices with Computer selected, and Public and Link only with Public selected. The form was closed without publishing. Automatic approval review blocked exercising an extra-metric save because it changes account preferences. Deleting the temporary layout restored As it comes in both tabs after reload. [Editor evidence](FEATURES.md#character-page-layout-and-nested-controls) · [Publication evidence](FEATURES.md#layout-gallery-and-publication)

#### Website composition and conditional controls follow-up — 2026-11-30

The main agent revisited the active subscribed browser on `v2026.11.30-1745`. The background catalog agent compared existing rows to the requested coverage and incorporated the new browser findings. This was a read-only walkthrough of visible pages and menus. The selected values describe the inspected account or reporter. [Navigation and evidence index](FEATURES.md#navigation-and-evidence-index)

| Area | Browser finding | Next verification |
| --- | --- | --- |
| Account and Preferences | At 1305×1224 CSS px, the Account page groups its three identity cards in one row, keeps Sessions and Lock full width, pairs export and deletion in a second card row, and stacks Characters, New characters and Sharing. Reopened Features and counted six unchecked reporter exclusions. | Compare focus and reading order on a narrow screen. Use Sroster’s ZITADEL identity workflow and verify separately where changes take effect across browsers or devices. |
| Inventory | Opened all nine tabs. The first eight share Slot, Item and Quantity columns with per-container availability, capacity and freshness. Inventory alone exposed Sort beside Refresh. Storage had a last-observed time, Guild showed its unopened-or-empty caveat, and Exchange described where native actions are handled. | Exercise container updates, sort and trade handling on disposable state. Verify pointer and touch item previews and the distinction between confirmed empty and unavailable data. |
| Bot → Auto configure and Notifications | Read the profile and restore selectors and four configuration switches. Read 20 event and log controls, two logging options and the explicit link from native Notifications to website Alerts for phone or Discord delivery. | Verify the observed fields, saved readback, profile handoff and restore on disposable native profiles. Verify website delivery independently with dedicated test recipients. |
| History | Guild storage displayed the reason it was empty. Gold placed period selection above the tab content and the day boundary by its chart. Summary kept date navigation visible alongside an empty day. | Compare the same layouts on desktop and phone with populated guild observations, local day rollover and real data in both directions from the selected date. |
| Social | Opened the six Union party type choices. Read the Players table and its adjacent Trace editor, the member-qualified Guild table, and Academy’s empty membership, invitation options and matching form. | Compare each allowed action and permission boundary with its documented API and a disposable profile. Repeat with live union, guild and academy fixtures to verify populated and unavailable states. |
| Economy → Stall | Opened all six tabs. The Market switch is paired with listing disclosure. The inventory and filter display item-type settings, and the consignment and sales views explain what produces records. Recorded the exact automation controls and the town prerequisite. | Check an open and closed fixture stall, a nonempty consignment, exact sales windows, filter capability and a private listing. Verify the website listing control independently from phBot’s native stall automation. |

#### Notes and shell settings follow-up — 2026-11-30

In the signed-in browser on `v2026.11.30-1745`, the main agent opened Notes at 1305 × 1224 CSS px, measured the composer and created one disposable note. The walkthrough captured editor field order and limits, checklist controls and character selection. Each of the six reminder types was selected to expose its required fields. The five character-based types required a link. The level and gold types also required a threshold. The Character picker offered the two characters selected in the draft. Cancel discarded the draft, including the checklist and links. Confirmed deletion of the temporary note and saw the empty list again after reload. Saved reminder delivery, threshold boundaries and the narrow editor remain open. [Notes UI and fixture](FEATURES.md#contextual-website-settings)

The footer quick theme control changed the observed dark System palette to explicit Light, then explicit Dark. Dark survived reload. Restored System through Account and verified it after reload. The Language menu changed Notes to German in place and set the document language to `de`. The two tabs reflected German after reload in the same browser. Restored English and verified `en` in both. Check separate browsers, locale fallback and live OS palette changes with their own fixtures. [Shell and personalization](FEATURES.md#shell-roster-and-personalization)

Sroster now uses the title composer as the create action, opens a responsive editor for the saved note and offers a revision-checked Done or Reopen command in the list. Open is the initial status filter. No character means no currently visible links, including after a grant is revoked. The editor exposes the six conditional reminder forms and retains Sroster’s optional character context for clock reminders. Earlier long note bodies can be kept or shortened. The final pass should check lost-response creation retry, scroll and focus on desktop and phone, Cancel after creation, edit and delete conflicts across two sessions, a character-filter revocation while the editor holds unsaved text, and one-shot reminder state across Done and Reopen. [Notes API](docs/api.md#personal-notes) · [Notes UI inventory](FEATURES.md#contextual-website-settings)

On 2026-12-01 Sroster added the account-scoped Light, Dark and System choices and a quick toggle that saves the opposite of the current palette. Schema v48 adds a System default and preserves the prior appearance revision and values. Signed-out views use System, and the OBS output keeps its independently selected palette. Verify the v47 upgrade, all three choices, a live OS change in each mode, a stale preference revision, sign-out and account switching, and a second browser using another OS palette. Compare keyboard focus, forms, tables, map overlays, charts and dialogs on both phone and desktop. [Appearance API](docs/api.md#appearance-preferences) · [Shell preferences](FEATURES.md#shell-roster-and-personalization)

#### Premium and VIP warning preferences — 2026-12-01

The reference’s 3-day warning persisted across a reload while In color stayed selected. Restoring one day also persisted. Sroster’s Features tab now saves Warn and Show independently under a separate account revision. It uses the observed one-day and In color choices as defaults and displays all five languages. Schema v93 adds a private preference table and the account export includes saved values. The Premium countdown uses these settings in roster and Overview. [Preference evidence](FEATURES.md#shell-roster-and-personalization) · [Warning preference API](docs/api.md#premium-and-vip-warning-preferences)

During final verification, check the v92 upgrade, each choice and account export, separate sessions and accounts, a stale revision, a locked dashboard, and language changes while the panel is open. Compare both timers in roster and Overview at 1, 3 and 7 days, including absent data, a measured expiration and a renewed entitlement. Compare In color and Pulsing with reduced motion enabled. Verify that these display settings leave push, Discord and in-app alert thresholds unchanged.

#### Premium Gold Time and expiry alerts — 2026-12-01

The native `0x3206` Gold Time frame reports the calendar period and the sampled previous-day and current-day bonus quota separately. The opt-in vSRO adapter resolves the reference item through phBot and validates the current session. The private Premium column and Overview use the period for the countdown and preserve the quota as its own observed field. Schema v98 tracks 3-day and 1-day alert crossings by character, linked game account and period, including relog and renewal. [Native Premium API](docs/api.md#native-premium-gold-time) · [Alerts API](docs/api.md#in-app-gameplay-alerts)

Verify the v97 migration, then use the Blade to compare phBot Statistics and SROverseer with a fresh state, paused quota, observed zero period, expiry and next activation. Include initial discovery below one day, exact time boundaries, clock correction, a reporting gap and a relog. Compare owner, shared read-only friend and revoked access, per-group mute, both external queues and a changed visual threshold. Compare two characters on different accounts and check the public profile.

#### VIP expiry and warnings — 2026-12-01

The Global/iSRO parser identifies an independent four-byte VIP expiry word in character login data. The adapter supports that layout on phBot locale 18 for opted-in characters whose server uses a confirmed Unix-seconds date. Schema v101 tracks exact VIP periods separately from Premium Gold Time. Roster, Overview and Live Statistics expose the source-backed timer and distinguish expired, inactive and unavailable data. The shared alert setting applies independent 3-day and 1-day rules to each entitlement. [Native VIP API](docs/api.md#native-vip-expiry)

Verify the v100 upgrade with existing Premium periods and queued alerts. Compare a permitted iSRO login with a known positive VIP expiry and an inactive reading, including fragmented login, same-period relog, declined or missing report, a newer expiry and a character/account swap. Compare both timers together with phBot and SROverseer. Verify a shortened period, a 3-day or 1-day first sighting, display warning style and same-period retries. Check the inbox, quiet-hour queues, grant revocation, queued delivery after renewal and a public profile. An in-session change needs a fresh login for this source. Legion vSRO still needs its own positive native VIP source if it provides one.

#### Party distribution history — 2026-12-01

The vSRO `0x3068` loot notice carries the recipient’s party ID and the item model. phBot supplies the current party member’s name and the item’s name and type. The ordered opt-in witnesses let one reporter publish the notice even when the first witness receives the item. Schema v99 persists the typed receipt. History and Statistics show the recipient and witness using the witness’s current character and account grants. [Party distribution API](docs/api.md#party-distribution-journal)

In the final pass, confirm the v98 upgrade and compare the same live notice on two reporters in an Item Share party. Include an equipped item with plus, a stack, two identical notices in one second, a recipient outside Sroster, and a receipt assigned to the first witness. Check the behavior across a relog, a missing witness and different party views. Confirm the Party distribution and All views, native names, model and type search, paging, marks, owner export, no additional rare-drop alerts and unchanged session counters. Verify that revoking the witness’s grant removes its receipts while a separate grant on the recipient still works for that character.

#### Game-host Ping — 2026-12-01

The published phBot character and client fields contain no latency measure. The vSRO gateway handoff supplies the current game host, which the opt-in Windows publisher matches to its own established socket. The sampler uses native ICMP round-trip time to that address with the same local IPv4 source. Schema v100 retains private samples. The optional roster column, Live Statistics and History share the same units. The chart computes the mean from real samples, with peaks, counts and missing buckets retained. [Ping API](docs/api.md#game-host-ping)

During final verification, check the v99 upgrade and compare the Blade’s live roster and Statistics with SROverseer and native phBot at the same time. Confirm packet callbacks during the gateway handoff, direct and bound traffic, clientless operation, zero, spikes, timeout, a mismatched proxy endpoint, reload while joined, reconnect and the 90-second stale state. If the reference measures a different round trip, record the result and qualify its native source before marking parity. Verify period sizing, empty buckets, marks, owner export, a reader on the current account, grant revocation and anonymous field exclusions. Check publication cadence with all six reporters enabled.

#### Reference Fatigue and Traffic counter — 2026-12-01

In the signed-in Blade’s Live Details, Fatigue read `Not affected` and Traffic counter read `0` with no visible unit or tooltip. The nearby Ping row displayed an average in milliseconds. The documented Character and Client readers supply neither a traffic counter nor a fatigue state. The callbacks describe packets flowing in each direction. That source alone does not establish what the reference counter measures. During final verification, compare a nonzero counter and a server that reports an active fatigue state. Keep unknown, inactive and measured zero distinct in both API and browser. [phBot Character API](https://plugins.phbot.org/phbot-api/character) · [phBot Client API](https://plugins.phbot.org/phbot-api/client) · [phBot callback scope](https://plugins.phbot.org/phbot-api/events)

#### Gold preference readout and exclusions — 2026-12-01

The Features card now places the four supported Gold sources and their signed daily amounts in a labeled table. It shows the saved total separately from the draft switches. The exclusion picker summarizes the selected characters, uses the API’s current visible choices, and preserves native reporter names and servers when the display language changes. The backend’s save and aggregation contracts apply as before. The exact phBot stall-sale format still needs a fixture for the fifth source. [Gold Preferences API](docs/api.md#gold-preferences) · [Reference layout](FEATURES.md#shell-roster-and-personalization)

In the final pass, compare measured gains, losses, zero and unavailable values with Today, History and Overview. Switch languages with a draft, test zero, one and several exclusions, and verify keyboard focus on open, Escape and close. Check that a grant revoked while the picker is open removes that reporter from the visible choices and save payload, and preserves the remaining draft. Compare the saved grouped and individual values after save, discard, reload and a competing edit from another session. Verify the table and popup at a narrow phone viewport with long native names.

#### Offline note reminders — 2026-12-01

Sroster keeps the observed **Goes offline** choice. The publisher already pairs phBot’s `disconnected()` callback with its last accepted game report. The server delivers the reminder on a matching, newly recorded disconnect after arming, or when an active publisher stops reporting for more than 90 seconds. Notes and Notifications identify the cause in the selected language. Schema v88 keeps the fired and read state of existing reminders. Earlier receipts have an unknown cause, and existing pending reminders acquire a native-event cutoff on their next accepted report. [Reference reminder choices](FEATURES.md#contextual-website-settings) · [Reminder API](docs/api.md#note-reminders-and-notifications) · [phBot events](https://plugins.phbot.org/phbot-api/events)

During final acceptance, confirm both causes on separate fixtures, then replay a pre-arming event, retry an accepted disconnect, and reconnect before the timer can add a receipt. Start another reminder against a stale character and wait for the next accepted report before disconnecting. Verify a revoked publisher, a note author who lost their grant, the v87 upgrade and old receipts, unchanged note edits, and one generic outbound receipt through each enabled channel.

#### Overlay session gold — 2026-12-01

The OBS panel and private preview now add back personal-storage deposits that Sroster confirmed using the native phBot log and two matching wallet and bank observations. The public projection includes the adjusted and carried changes only when session totals are enabled on that character panel. Session timestamps and the existing event checkpoint apply to each total. Withdrawals and guild-storage movements need their own qualified native evidence. [Overlay API](docs/api.md#stream-overlays) · [Gold History source](docs/api.md#gold-history) · [phBot Store Gold guide](https://guide.phbot.org/phbot/pick-filter#storegold)

During final acceptance, compare a confirmed deposit with an ordinary spend and earnings in the same report interval. Compare the OBS panel and preview after a reset in the same second, a different game account, and an absent or measured zero change. Verify that disabling session totals and reading the separate drop source both withhold the gold amounts.

#### Original event locations — 2026-12-01

The publisher reads the native zone name during the phBot death or equipment-drop callback and sends it with the original reporter coordinates. Alerts, the bell and map pins show the saved name as the character moves. The map returns each marker’s actual region, including adjacent outdoor sections. Schema v89 preserves existing marker coordinates and leaves earlier names unknown. The receiver accepts older publishers, and the top-level event field keeps new publishers compatible with older receivers. [World map events API](docs/api.md#world-map-events) · [phBot Game Data API](https://plugins.phbot.org/phbot-api/game-data)

During final acceptance, compare one outdoor and one cave event with the native region and recognized zone name. Move to another region before delivery, then resend the event and confirm its coordinates and name remain stable. Check a missing native name, a legacy event, an adjacent outdoor marker, the v88 upgrade and a revoked grant with Alerts and Map already open.

#### Party member locations — 2026-12-01

Party and Overview now show native zone names and the relative distance from the reporting character. phBot’s party API gives the spawn indicator and coordinates. The publisher names the member’s own region through phBot, using the existing outdoor grid when the party entry omits the region and the reporter’s outdoor coordinates match that grid. The existing frame scoping applies. Unspawned members have no qualified location source. [Party location API](docs/api.md#party-member-locations) · [Reference roster](FEATURES.md#character-page-layout-and-nested-controls)

During final acceptance, compare the six characters in Party and Overview against live phBot, including a member across an outdoor section boundary and one in the reporter’s cave region. Verify zero distance, a missing name, an unspawned member, a publisher without either new field, a stale frame, and access revocation with both views open. Compare the reference’s distance display against the native coordinate calculation.

#### Training-area friend access — 2026-12-01

The audited Custom shortcut grants Training area only. Sroster offers it alongside the other presets for selected characters, one account or explicitly all current and future accounts. The permission applies to area geometry, selection, radius, reviewed scripts, area-switch rules, flowers and the associated native training settings. The shared script command distinguishes Lure assignments, and the standalone Conditions switch has its own permission. Schema v90 preserves earlier grants and expiry. [Reference permission register](FEATURES.md#account-sharing-and-integrations) · [Friend-grant API](docs/api.md#sharing) · [phBot Training Area guide](https://guide.phbot.org/phbot/training-area)

During final acceptance, check an owner, a training-only recipient, a full-gameplay recipient and an unrelated player. Verify all three scopes, a newly enrolled account when the broad scope is selected, a mixed-permission bulk request and expiry while a roster and training editor remain open. Verify API queue and plugin claim before and after expiry with a separate read grant. Compare coordinate and script choices with the native profile and confirm that attempts to operate the bot, switch the profile, edit Lure or standalone Conditions, or share the character are rejected.

#### Operator, Settings and Custom friend access — 2026-12-01

Sroster now supports Operator, Settings and every audited Custom permission in the existing grant editor and API. The reference scope applies to supported commands and saved settings. The API combines only current grants and sends the ordered result with roster and character reads. The character header, section editors and bulk controls use the same capabilities as the server. Profile switching belongs to Run the bot. Trace settings and Lure assignment use Attack. The Gold storage editor uses Town from either page. Separate grant scopes govern mixed training and standalone Conditions changes. Friend-code invitations and the existing owner/full-gameplay scheduling policy are unchanged. [Reference settings](FEATURES.md#account-sharing-and-integrations) · [Permission API](docs/api.md#sharing)

During final acceptance, compare every preset and each single Custom capability through direct API calls and both desktop and phone views. Verify a mixed command across overlapping active scopes and rejection after one expires, duplicate permissions from multiple scopes, the bulk toolbar when selected recipients have different rights, and native claim and readback for each applicable family. Check that Settings can save trade rules while Use items controls the configured loop. Verify that personal Pick filter access leaves locale-wide rules owner-scoped. Reopen a limited editor during revocation and confirm the remaining grant still controls the available reads and actions.

#### Friend access by verified email — 2026-12-01

Owners can use a friend code or the verified email of an existing Sroster profile. The dedicated local ZITADEL client already includes requested UserInfo claims in the ID token. Schema v91 indexes a keyed digest of the verified address after sign-in. The email flow reviews the resolved player, targets, rights and duration before creating the grant. The review expires after at most five minutes and is bound to the sending browser session and the unique verified address. The receiver uses the stable Sroster profile for the resulting grant. The grant appears in Received access inside Sroster. [Sharing API](docs/api.md#sharing) · [Infra OIDC client](../infra/components/homelab/providers/identity/sroster.tf) · [ZITADEL claims](https://zitadel.com/docs/apis/openidoauth/claims)

During final acceptance, use the dedicated provisioned identities to verify first sign-in, missing and unverified email, duplicate or changed addresses, cross-session and expired reviews, and an account with a rotated OIDC client secret. Check the existing friend-code flow, all three scopes and recipient confirmation on desktop and phone. Confirm that grants remain with the recorded profile when its address changes and that restoring a snapshot invalidates its browser-bound reviews. The reference walkthrough exercised the form without submitting an invitation. Any separate outbound mail behavior still needs its own reference evidence.

#### Public news — 2026-12-01

Sroster now serves its own announcements through the signed-out home, News archive, and individual article routes. The API negotiates the five audited locale choices and falls back to English. The lead article includes two original illustrations with localized captions and numbered keyboard-operable tabs. Verify anonymous and signed-in responses, weighted browser preferences and explicit locale links, back navigation, unavailable slugs, keyboard and touch media selection, and picture rendering in both palettes during the final pass. The shell-wide language preference remains open. [News API](docs/api.md#public-news) · [Content and illustration source](backend/assets/news/README.md)

#### Public changelog — 2026-12-01

Opened the reference Changelog in the signed-in browser. Site and Plugin selected `kind=site` and `kind=plugin`. Site → Older moved to `page=2`, and selecting All returned to the first page. Entries showed the component, date, build and bulleted changes, with ten entries on the first page. The inspected Plugin list fit on one page and hid the pager. German translated the heading, filter and entry date. The first note stayed in English. Restored English and All after inspection. [SROverseer Changelog](https://sroverseer.com/changelog)

Sroster now serves 19 curated development entries from Git history through a public API and a separate Changelog page. Verify the first and last pages and a one-page filter, reload and browser history, the invalid-page recovery link, language selection and original build date in another time zone, and keyboard and touch access. Repeat the public comparison alongside News. [Changelog API](docs/api.md#public-changelog) · [Curated entries](backend/assets/changelog.json)

#### Feedback — 2026-12-01

Sroster’s footer opens the six-category form with the current pathname and blank optional contact. Schema v49 adds the private inbox, durable receipts and a UUID-only login continuation for reviewer links. The submission text and contact stay in the inbox. A configured Discord webhook receives a reviewer-only link. The optional destination remains unset for this implementation pass. Verify form validation and focus, query and fragment exclusion, cancellation, a lost-response retry, reviewer access from a new sign-in, account export and deletion, and disposable Discord delivery including rate limits and snapshot restore. [Feedback API](docs/api.md#feedback)

#### Signed-in settings and layout recheck — 2026-12-01

The main agent reopened the signed-in website and the background catalog agent incorporated those observations. The direct pass rechecked the desktop Account and both Preferences tabs, the lock setup dialog, Alerts, Stream overlay, Connect phBot, World map, Schedules, Layouts, Notes, Items, Market, History and Characters. The roster’s bulk toolbar showed which controls remain available with every reporter offline. All eight Bot settings pages on the Blade displayed the plugin and in-game prerequisite. The catalog retains the earlier eligible-state observations for native controls and the prior compact-width measurements. [Navigation and evidence index](FEATURES.md#navigation-and-evidence-index)

Use the catalog to implement each screen with Sroster’s own components and visual style. Save outcomes, live capability states and features that need populated data stay attached to their fixtures. This pass left account, bot, sharing and delivery settings untouched. [Remaining browser fixtures](FEATURES.md#remaining-browser-fixtures)

A second signed-in inspection on `v2026.11.30-1745` opened all eight Bot routes on the in-game Bard. Each displayed its settings, including the ordered local tabs on Training area, Attack, Protection, Town, Pick filter and Conditions. Auto configure and Notifications opened directly to their controls. The Blade was offline. A future fixture should check the transition on one reporter and the persistence of each selected subpanel. [Bot layout](FEATURES.md#character-page-layout-and-nested-controls)

At 1305×1224 CSS px, both Appearance layout cards used side-by-side Computer and Phone selectors above the personal layouts list. Features exposed signed daily amounts beside the five Gold sources and a total above aggregation and exclusions. Escape closed the six-character exclusion menu and restored focus to its trigger. In Account, selecting all six displayed Delete and ignore 6 and Delete 6. Clearing restored the empty selection. The site describes a return on a later phBot login for Delete and persistent exclusion for Delete and ignore. Verify both outcomes with disposable reporters. No preference, native configuration or character record changed during this inspection. [Preferences layout](FEATURES.md#shell-roster-and-personalization) · [Account behavior](FEATURES.md#account-sharing-and-integrations)

The main agent followed both Today shortcuts, opened the unsaved New group form, and checked Account, Alerts, Stream overlay, Items and Layouts at 390×844 CSS px. The group form focused Name on open and left focus on the document body after Escape. The phone-width PIN dialog filled the usable width, delivery and overlay controls stacked, and the wide Items results table scrolled inside its panel. A published layout preview opened and returned to the gallery with its observed filter selection. The background catalog agent organized these observations into a desktop and phone layout reference. Actual touch input, item-card activation and dependent save outcomes remain fixture checks. [Layout reference](FEATURES.md#layout-reference) · [Remaining browser fixtures](FEATURES.md#remaining-browser-fixtures)

#### Conditional settings and keyboard walkthrough — 2026-12-01

The main agent used the signed-in browser with the Blade in game. The background catalog agent documented the observations. Training area → Conditions offered four trigger types. The separate Conditions → Builder exposed 104 predicates, six comparison operators, and 75 actions. Each predicate and action was selected in a draft to record its visible inputs in order. Build was left unused. The walkthrough also opened Script, the five-slot Flowers editor and its type picker, and both Auto configure pickers. Verify each supported draft through the API and browser, then qualify save, active-profile readback and ordered native effects on disposable profiles. [Character settings and exact Builder choices](FEATURES.md#character-page-layout-and-nested-controls) · [Browser fixture coverage](FEATURES.md#coverage-by-observation-type)

In populated Items results, Tab moved from Search to the active filter and then to a Character link. The item name and icon offered a pointer hint and had no keyboard focus target in that state. On News, Enter switched between the two labeled media selectors and restored the first. On Changelog, Plugin → Older opened `?kind=plugin&page=2`. Newer returned to `?kind=plugin` with Newer disabled and the Plugin filter still selected. The pass restored the initial selections and returned the browser to the roster. Keep actual touch, signed-out editorial access, and item card hover in the remaining browser fixtures. [Contextual settings and Items](FEATURES.md#contextual-website-settings) · [News and Changelog](FEATURES.md#layout-gallery-and-publication) · [Remaining browser fixtures](FEATURES.md#remaining-browser-fixtures)

The attached browser confirmed the desktop Preferences geometry, all four device preset menus, and the live Training, Town Buy and Pick Filter layouts. The browser pass recorded the Training area action menu and four forms, the populated Buy table, every Pick category and subcategory, the Pick Filter row menu and inline drafts, and the EZ Filter matrix. The background agent incorporated these observations into the catalog after its own browser connection was unavailable. The forms were dismissed, and save outcomes, the populated monster selection and the Items hover card remain open fixtures. [Dated browser evidence](FEATURES.md#signed-in-read-only-follow-up--2026-12-01) · [Remaining browser fixtures](FEATURES.md#remaining-browser-fixtures)

#### Alchemy modes and inventory scopes — 2026-12-01

The background agent flagged six incompletely documented Alchemy modes. Its retry confirmed that the signed-in browser was unavailable from its session. The main agent opened all seven Gear tabs on the live Blade in the attached browser. Plus exposed the action form. Attribute, Alchemic, Disjoint, Upgrade and Job Blues displayed guidance to use phBot, and Dismantle displayed the website’s destruction boundary. The desktop layout kept Item and mode controls on the left, with Last 24 h and Queue on the right. The all-items checkbox changed the picker from zero eligible choices to 14 carried-item choices. Both checked and unchecked values survived reload in the same browser, and the original unchecked state was restored. No item or queue action was submitted. Use the seven documented states for presentation acceptance. Compact layout, cross-device checkbox scope, eligible gear and native command execution still need disposable fixtures. [Alchemy layout and mode inventory](FEATURES.md#alchemy-gear-modes-and-layout)

Sroster now offers all seven modes with one carried-item picker, summary and queue. The display filter uses the private character report’s `inventory` and `alchemy_plus_items`, with no changes to eligibility at queue or claim. The v68 migration adds the saved filter to appearance preferences. Sroster applies the player’s choice across sessions. The reference was verified across same-browser reloads, and its cross-device behavior is unverified. Run the migration, preference, API and `test:alchemy` regressions in the final pass. Compare all seven modes at desktop and phone widths, the populated and empty bag, missing eligibility, a moved or replaced slot, an existing queue, owner and read-only viewer, and two sessions saving the filter at the same time. Verify that guidance tabs and the item-scope switch dispatch no gameplay command and that Start and Clear still require native-queue confirmation. An unlimited attempt setting needs a verified native encoding on a disposable fixture. [Private Alchemy contract](docs/api.md#private-alchemy) · [Appearance preferences](docs/api.md#appearance-preferences) · [phBot Alchemy API](https://plugins.phbot.org/phbot-api/alchemy)

The v78 migration preserves older elixir attempts and lets new publishers attach the model returned by phBot for the callback slot. The 24-hour summary groups by model and slot within each character-account history. Its Now column requires a newer, fresh inventory report with the same model in the same slot, and exact attempt outcomes remain in History. The native fields identify item models, so replacing one copy with another of the same model in that slot is indistinguishable. During the final pass, verify the v77 upgrade, retries, account transfer and revoked grants, different models with the same name, a renamed presentation of the same model, and an empty or replaced slot after item destruction. Compare Best and Now on a live disposable item across a failed attempt, a newer inventory report and stale data. Stone attempts still need their own native observation source. [Private Alchemy contract](docs/api.md#private-alchemy) · [phBot Inventory API](https://plugins.phbot.org/phbot-api/inventory)

#### Native alchemy stone history — 2026-12-01

The reference distinguishes its Last 24 h **Elixirs** count from attempt History. phBot documents its alchemy callback for elixirs. The vSRO stone exchange has two native slots, a separate result and a dedicated failed-roll code. Sroster captures manual magic, bless and attribute stone attempts from that verified layout and resolves the exact gear and material names and models from phBot. Schema v104 adds optional stone metadata to the existing attempt history. The opt-in is scoped to an exact publisher character and login. [History API and packet evidence](docs/api.md#private-alchemy)

During final verification, upgrade v103 with existing elixir attempts and account associations. On a disposable fixture, compare a successful magic and attribute stone, bless material, a failed roll, cancelled or refused actions, moved gear, wrong-model results, a duplicate reply, concurrent requests and successive native logins. Verify mixed History, native material search, owner export, an unrelated or revoked viewer, and unchanged Elixirs totals. Confirm the installed client exposes both request and result callbacks and qualify additional native emitters or older response layouts separately.

#### Roster next steps — 2026-12-01

The Sroster roster now shows Next steps above its dashboard panels once a character is visible. It links to Alerts, an authorized Overview, and the Chat keys section when an owned character is present. Schema v50 saves dismissal per player independently of page-tour progress. Verify the v49 upgrade with existing tour progress, the transition from first report, an offline roster and a roster with shared characters only. On desktop and phone, follow all three links, then dismiss by keyboard, refresh, revisit in another browser session, reset page tours and sign in as another player. Check locked-session dismissal, a lost-response retry, account export and deletion. [Next steps API](docs/api.md#roster-next-steps)

#### Owned character management — 2026-12-01

Account shows every owned character, including older records. Owners can choose Delete for a single row or Delete and Delete and ignore for a selection. The confirmation names the selected characters and requires an unlocked owner session. Schema v51 adds a deletion cutoff and v53 records the ending game session for Delete. The current admission policy applies to a new session, or to a fresh report when an older publisher lacks a session identifier. Delete and ignore requires Reconsider before readmission. The API treats a request without a mode as Delete and ignore. [Owned characters API](docs/api.md#owned-characters) · [Account audit](FEATURES.md#account-sharing-and-integrations)

Verify the v52 upgrade with existing ignore decisions and cutoffs. Compare both deletion modes on disposable reporters. Cover repeated reports from the deleted session, an older publisher, automatic admission and approval, blocked buffered events, back navigation and confirmation focus, a mixed-owner and stale selection, rollback on a failed bulk request, grant and public-link invalidation on open views, surviving overlay sources and unrelated commands and notes.

The official phBot guide confirms that a stall sale appears in the bot log. Sroster’s Sales, Alerts and Gold use native stall acknowledgments and sale packets. Verify a disposable sale against phBot’s item, buyer, quantity, exact gold amount and wallet change. [Stall sale receipts](docs/api.md#stall-sale-receipts)

#### Inventory item pick rules — 2026-12-01

Right-clicking the Blade’s worn Dragon Blade in Inventory opened the Pick Filter menu. It listed Pick up (character), Pick up (pet), Sell, Store in storage, Store in guild storage, Take from storage, Take from guild storage and Drop. The first pickup-pet slot exposed the same menu with the two pickup flags and personal storage visibly checked. Right-clicking a populated personal-storage row and an empty Avatar slot opened no item menu. No setting was changed. [Reference Inventory](https://sroverseer.com/c/Legion/Rooftrollen/inventory)

Sroster opens a one-item editor from the carried or pickup-pet row menu or its visible Pick rules button. The same published pickup-rule catalog supplies the exact model, source, revision and supported flags. The review identifies the character and profile or shared locale before using the existing save. A changed slot, read-only grant, stale frame or missing editable profile leaves the write unavailable. [Saved rule API](docs/api.md#saved-per-item-pick-rules)

In the final pass, open the shortcut by right-click, keyboard and touch. Confirm it resolves the worn Dragon Blade and one pickup-pet stack by model even with equal item names, or reports a code mismatch. Check hidden controls on other inventory tabs, unavailable flags, a replaced slot, stale revision, access lost before dispatch, personal and shared review, and observer access with only the Pick filter permission. Use the disposable Blade profile to change one rule, compare its exact phBot readback and restore it. Run `test:inventory-pick-rules` and the scoped API cases in the final suites.

#### Job equipment — 2026-12-01

Inventory now presents separate tabs, including Job and Job Pouch. A vSRO publisher tags the existing equipment frame when it recognizes the worn job suit or observes an empty job slot. The API projects slot 8 into Job, with the same report, account and installation binding. An older publisher can still report general Equipment, and loss of the job observation makes the Job view unavailable. Verify the Blade with a known suit, an empty slot, a carried spare and separate pouch cargo. Check Refresh, keyboard and phone tab navigation, the first report from an older publisher, a stale replay, account or installation changes, friend revocation, the private card and exactly one item-search result per slot. Qualify additional locales and Avatar equipment separately. [Container API](docs/api.md#private-inventory-containers)

#### Publisher network selection — 2026-12-01

The phBot tab now offers Automatic, a discovered Windows adapter and address, Refresh networks and Save network. Each publisher in the same configuration directory uses the local saved choice. Direct HTTPS connections in explicit mode bind to that adapter and address, preserving certificate and hostname checks. Verify save from one phBot and source selection in a second instance, both IPv4 and IPv6, login while offline, unlinking and reconnecting the selected interface, a new address, and resuming in Automatic. Check that the pinned receiver observes the selected route through reports, commands and auxiliary requests while the game stays connected independently. Verify the same transport for authorized scene assets when the 3D publisher is implemented. [Publisher transport](docs/api.md#publisher-network)

#### Avatar inventory — 2026-12-01

The documented phBot inventory reader supplies the carried bag and ordinary equipment. The vSRO 1.188 parser places a separate five-slot own-avatar block after that bag in the login stream. The opt-in Sroster adapter uses those packets, the current character model and phBot’s item catalog. It projects only native slots, models, names, quantity and optional plus. The same private container feeds the Avatar tab, cards, account export and search. [Container API](docs/api.md#avatar-inventory)

In the final pass, compare the callback sequence on the Blade and inspect a populated and empty avatar grid in both products. Include a fragmented login, an active rented pickup pet in the bag, a rental avatar, a worn spirit, a successful equip with both callback orders, a rejected move and an unequip that also removes an attachment. Confirm malformed or unknown data becomes unavailable without publishing raw login data. Verify freshness across a relog, reload while already connected, older publisher, account and installation changes. Compare private cards and search for an owner and reader, the revoked reader’s open view, and the anonymous profile.

#### Language preference and Notes localization — 2026-12-01

Schema v52 adds the optional appearance language without changing existing appearance settings or revisions. The five-language menu is available in the signed-in header and footer. The default is English for a player who has yet to select a language. Signed-out views follow the browser. The first translated surfaces cover navigation and shell controls, Notes and its editor, reminder fields and their inbox, and News and Changelog. Explicit public locale links keep their own language and retain their filters or article. The remaining screen, dialog, tour and server-error translations stay open in the parity catalog. Verify switching Deutsch from Notes with an unsaved title and active filters, all five menus at keyboard and phone widths, matching `lang` attributes, locked-session access, two independent sessions, a stale revision, account export and the v51 migration. [Appearance API](docs/api.md#appearance-preferences)

Account now uses the saved language for its page guide, profile and nickname form, browser session controls and timestamps, JSON export, account and character deletion dialogs, and dashboard PIN. Both deletion dialogs render the literal `DELETE` confirmation within the selected language. Device descriptions and server-supplied account errors are marked as English. Run `npm --prefix frontend run test:locale` in the final pass. On desktop and phone, switch locales with a draft nickname or character selection, and check guide step retention, all four PIN dialog states, one and many selected characters, expired ZITADEL verification, focus, and mixed-language screen-reader labels. Use disposable characters and identities for the full confirmation checks.

History navigation and the Events, Levels and Drops journals use the five saved languages, including filters, marks, pagination, dates and event measurements. The same journal component is used in character Statistics, and the roster and Statistics mark forms use the shared translations. Console event rows reuse the localized descriptions. Native names and decimal model IDs stay verbatim. Verify a language switch with an unsaved mark name, selected character, mark, populated search and older page, and confirm API filter IDs and cursor values stay stable. Cover zero, absent values, unknown model IDs, mixed-language native names and keyboard navigation at phone and desktop widths. [History journal API](docs/api.md#character-history) · [Language preference](docs/api.md#appearance-preferences)

Gold, Guild Storage and Daily Summary now use the saved language for controls, observed measurements and empty states. History’s page guide, the dashboard Today panel, and shared inventory table and item details are localized. Today links to its exact local date, and moving between dates updates the URL. The API still receives the canonical calendar date and browser time zone. In final verification, switch all five languages with a draft day start, group filter, selected guild observer, item card open and historical summary day. Compare the chart, coverage table and signed amounts for positive, negative, zero and unavailable observations. Exercise reload and browser Back across midnight and daylight-saving changes, malformed and future dates, sample counts, a draft date, and the English fallback on embedded views. [Daily summary API](docs/api.md#daily-summary) · [Gold history API](docs/api.md#gold-history)

Character Statistics and its marked charts in History now use the saved locale for tabs, status, measures, period and mark controls, report timestamps, chart labels and coverage tables. The hourly EXP list uses the time zone sent with the query and displays its numeric offset. Chart and table percentages keep the same API unit and preserve measured zero and gaps. In final verification, switch languages with an open mark, an older period, an expanded coverage table and an open event filter. Inspect both occurrences of the repeated hour on a fall-back day and compare the displayed time, offset and sample value with the API. Repeat with a shared character and after access changes. The native Ping source remains open. [Statistics API](docs/api.md#character-statistics-history)

Console Log now uses the saved language for its tabs, filters, clear and restore controls, time display, command receipts and typed phBot records. The Console retains the same reporter, source IDs, category IDs and clear cursor when the language changes. Successful command receipts describe confirmation by the publisher. Reverse Return keeps its request-specific label. Verify all five languages on the roster and a character Statistics page with mixed sources, both filter levels, an active clear cursor and revoked access. Compare native names, numeric zero, version segments and the raw fallback for a future command code, and exercise the translated labels with keyboard navigation. [Console API](docs/api.md#phbot-console-log)

Console Chat and character chat now localize search and categories, Unique sightings, key management, send controls, client validation, and acknowledgements. Reporter and channel IDs, decrypted messages, the active search and the draft stay as entered. In the final pass, change between the five locales with multiple reporter keys, a missing or invalid key, an older loaded page, a channel filter, and a global confirmation or failed send visible. Compare native names and text with the same ciphertext, confirm the outgoing API keeps its sealed envelope, and exercise revocation and an account lock while a message draft is open. Native Party Union and Note attribution remain open. [Chat display preferences](docs/api.md#chat-display-preferences) · [Outgoing encrypted chat](docs/api.md#outgoing-encrypted-chat)

#### Alerts and gameplay notifications localization — 2026-12-01

The gameplay bell and Recent alerts use the saved language for receipt titles, unread counts, time and coordinates. The in-app settings, supported rules, watch list, Quiet hours and By group use the same translated rule labels. Native labels, watch terms, group names and region IDs retain their source values. Push and Discord setup, client messages, delivery receipt labels and the Alerts tour also use the saved language. Server diagnostics retain their English text. Outbound notification text is independent of the browser presentation and its language needs separate reference evidence. [Gameplay alert API](docs/api.md#in-app-gameplay-alerts) · [Reference settings](FEATURES.md#contextual-website-settings)

In the final pass, run the locale regression suite and switch all five languages with a quiet-hours draft and a roster group expanded. Open the bell in each language and compare the same native named drop, zone, zero coordinate, level and no-progress threshold against Recent alerts. Exercise empty, loading and error states, Escape focus, one read, all read, the Alerts link and revoked character access. Confirm that the locale changes leave the selected rule IDs, draft, group link, read state and request values intact on phone and desktop.

Switch languages with the second guide step showing, a typed device name, and a disposable masked webhook draft. Compare the generated device name before editing, the enrolled name after saving, denied permission, unsupported or unconfigured push, and an older device that needs enrollment. Verify the queued, sending, accepted, muted, expired, cancelled, failed and unconfirmed receipts with both transports. Compare the push service acceptance time with a real device and check that neither language changes nor rerenders initiate enrollment, alter the saved endpoint or start a test.

Item picture previews and downloads now localize the controls, accessible captions, rendered labels, counts and known categories. Native names and decimal model IDs are preserved. Unnamed drops use the explicit absence flag so opening their picture works across languages. Schema v81 gives existing picture links an English language while preserving their PNG bytes, address, expiry and revision. Owners can update the stored language at the existing URL. Verify all five languages, both themes, literal and missing native names, sharing with and without the character name, a stale item fingerprint and link revision, and download or clipboard output in the final browser pass. Check `Content-Language` from an anonymous request with a different browser language. Native item art, seal and blue-option evidence, external previews and server-supplied error localization remain open. [Item picture API](docs/api.md#private-inventory-containers)

#### Console reporter tabs and clear scope — 2026-12-01

Log and Chat each have All and current server/character tabs. The selected reporter in each view survives switching between Log and Chat. A reporter that disappears from the visible roster drops out of the tabs and its view returns to All. Clear and Show earlier entries use a browser cursor for the selected reporter and current source filters. The unpaired owner’s Chat view links to the publisher’s chat key instructions. [Console API](docs/api.md#roster-dashboard-and-console)

In the final browser pass, open the roster Console at 390 px and on desktop, select the last reporter by keyboard and touch, then switch between both views. Include equal character names on different servers, a revoked grant, a missing decryption key and an unpaired installation. Clear one reporter's filtered log, confirm entries remain visible in another view, restore the original view and verify the precise cursor boundary. Compare an owned and a friend’s character page with the fleet Console.

#### Overlay drop filters — 2026-12-01

The owner can save Every drop, Rares only or Rares and blues. Existing overlays continue to show every drop by default. The private preview and published drop source filter before the card limit, using the phBot callback and exact catalog match for rarity. The blue test card follows the selected filter. The vSRO publisher now reads the equipment’s native magic-option count from a supported successful pickup under `item_watch_characters`. It adds that count to a same-model drop callback when both observations occur without ambiguity in the current login. Blue cards display the observed count and available native option lines. [Overlay API](docs/api.md#stream-overlays) · [Pickup and callback correlation](docs/api.md#equipment-drop-journal)

Drop details and pictures show the same observed count, including zero when the publisher verified it. During the final pass, open and download pictures for a blue drop, a verified zero and an older drop with unknown options. Confirm the value agrees with the History detail and that the fingerprint rejects a changed value. [Item card API](docs/api.md#private-inventory-containers)

In the final pass, verify pickup and callback order on the Blade for ordinary and blue equipment acquired directly, by its pick pet and by party assignment where available. Check same-model duplicates, callback-only events, a relog, and receiving a report after disabling observation. Confirm that undecided records keep their original drop counts and omit the optional field. Compare more than eight recent ordinary drops with earlier rare and blue drops, check both preview samples, save and reload each filter, and keep the same public link open while switching the choice. Verify separate sources, expiry, session counts and anonymous scope in OBS. The publisher and API regressions are written and queued for the final suites.

#### Native drop card art — 2026-12-01

Matched native equipment icons are written for the authenticated overlay preview and the permitted OBS drop source. Lookup uses the exact server, recorded equipment model, and the name resolved by phBot when the event was recorded. The OBS asset set requires the importer’s explicit public setting. Icon bytes use separate bearer-protected reads for OBS so frame polling carries only the content key. The same card projection controls whether the key is still visible and usable on the source. [Stream API](docs/api.md#stream-overlays) · [Native art configuration](README.md#configure-native-item-art)

In the final pass, compare an authorized Legion icon with the Blade’s native gear and rendered OBS card. Check private-only art, a matching name on a different model or server, an unavailable file, merged and split sources, filter edits, card expiry, session reset and credential rotation or revocation. Confirm a text card stays visible with unavailable art and that an old icon URL cannot be fetched after the card leaves the source. These API regressions and the OBS comparison are pending.

#### Native blue-attribute display — 2026-12-01

A read-only query of the installed Legion catalog found 481 unique `magicoption.id` values and 475 nonempty `display` and `line` values. The `line` column includes flat, percent, time-count and fixed text formats. A supported pickup supplies the rolled unsigned value and exact option ID. The publisher matches the item against the configured catalog by model and code, then uses the native option template when possible. It leaves the total intact when some option text is unavailable. The optional `%2` quality percentage remains open. [Native item display contract](docs/api.md#equipment-drop-journal) · [Native equipment record](https://github.com/JellyBitz/xBot-WinForms/blob/cf8edb338d290b4e3da8cd965bd4a3e8ecccfd96/xBot/Game/PacketParser.cs#L441-L481)

In the final pass, compare matched flat, percentage and fixed-text blue options against the same items in the native client. Verify one unresolved ID, catalog replacement, a model/code mismatch and an ambiguous same-model pickup. Compare the native lines and count in History, the localized PNG, an owner-issued picture, the preview and the OBS source. Regression cases cover invalid lengths, legacy events, mismatched login scope, a backlog of large translated labels and the separate public projection.

#### Ground drop attributes — 2026-12-01

The private map frame now keeps phBot’s item model, enhancement, blue-attribute flag and pickup availability for each reported ground observation. Blue items have distinct marker styling, and marker details show known enhancement and pickup availability. The publisher retains the native pick ID locally. A collected-drop event supplies a model ID that can refer to multiple ground instances. Collected-drop blue attribution still needs a native source that identifies the exact item. [Private map API](docs/api.md#private-2d-map) · [phBot drops](https://plugins.phbot.org/phbot-api/drops) · [phBot callbacks](https://plugins.phbot.org/phbot-api/events)

In the final pass, observe two instances with the same model and different attributes, a blocked pickup and an empty ground layer. Compare the Blade’s map with the native views and verify stale data, a hidden Drops layer, account reassignment and revoked friend access.

#### Native nearby player spawns — 2026-12-01

phBot documents the general Players reader as disabled. The vSRO record source identifies the single and grouped spawn formats, variable gear widths, visible name and native region. Sroster can now recover typed nonparty sightings through native body and item data when the general reader is unavailable. The same partial observation reaches Social → Players, the regular Players layer and requested radar. Exact despawns remove the observation and movement invalidates its spawn position. [Nearby player API and sources](docs/api.md#nearby-players)

During final verification, opt in only the Blade. Compare the general reader, single spawn and grouped records with an ordinary nonparty player in the same outdoor area. Compare armor, ammunition and avatar widths, native name, missing character level, stationary coordinates, both despawn formats, teleport and relog. Check unsupported buff metadata and masks, a mixed group with an unknown first record, split group chunks, a stale party member, native player IDs and privacy on existing and revoked grants. [Movement and cave acceptance](#nearby-player-movement-and-stops--2026-12-01) · [Inline buff acceptance](#inline-buffs-on-nearby-actor-spawns--2026-12-01) · [Mixed group acceptance](#nearby-player-sightings-in-mixed-groups--2026-12-01) · [Masked player acceptance](#nearby-player-transformation-masks--2026-12-01)

#### Nearby player movement and stops — 2026-12-01

The vSRO sources identify `0xB023` as an observed stop or position correction and `0xB021` as an accepted movement with an optional source. The source coordinates have a different precision from the destination. phBot’s cave position convention is documented by a publisher implementation that encodes its own `get_position()` into a native spawn. Sroster projects stationary cave positions and native stops. It labels outdoor destination estimates separately, switches grid sections when needed, and replaces the estimate on a native stop. The same value reaches Players, map and radar. [Movement contract and native evidence](docs/api.md#nearby-players)

During final verification, compare walk and run speeds, a destination with and without source, a cross-section leg, estimated arrival without a stop and a native correction before arrival. Check heading-only runs, a stopped player in the same cave, signed region IDs, an adjoining cave, invalid local positions, removal by despawn or teleport, and a revoked read grant on an open radar. Compare estimates with real movement around obstacles. Heading-only runs and moving cave actors remain separate parity cases. [Ride and pace acceptance](#nearby-player-rides-and-pace-changes--2026-12-01)

#### Nearby player rides and pace changes — 2026-12-01

Native ride and transport spawns share the player’s motion prefix and identify their class via phBot’s monster model data. The rider’s own spawn and the successful ride response bind an exact vehicle. Sroster follows that vehicle’s movement without adding a second player marker. Native gait and speed updates rebase active estimates. A rider’s foot speed can arrive ahead of vehicle removal and dismount, and Sroster applies it when the rider is on foot again. [Nearby players contract and protocol evidence](docs/api.md#nearby-players)

During final verification, use a mounted player already in view and a rider who mounts a visible horse or job transport. Check a walk/run change during a leg, a changed mounted pace, a foot-speed packet before dismount, disappearance of the vehicle before the dismount response, a later stop on foot and a reuse of the vehicle ID. Compare the same rider’s marker and privacy across Social, Map and radar. Verify no vehicle-only row or ID reaches the API. [Mixed group acceptance](#nearby-player-sightings-in-mixed-groups--2026-12-01)

#### Inline buffs on nearby actor spawns — 2026-12-01

The vSRO entity-spawn source gives the inline buff count and skill-dependent creator byte. Read-only inspection of two saved Legion phBot Data copies confirmed `skills.id` as the primary key, `servername` as the native code and `attributes` as a comma-delimited decimal list or null. The catalog has 82 exact `1701213281` tags among 10,007 skills, including Recovery Division rank 1 at native ID 11784. The publisher uses the exact server’s configured `mastery_catalogs` file and checks each ID and case-sensitive code against `get_skill()`. Null or malformed attributes leave the width unknown. The decoded actor uses the existing map, Players and radar contract. [Native buff layout](https://www.elitepvpers.com/forum/sro-coding-corner/3970615-release-characterdata-entityspawn.html) · [phBot skill lookup](https://plugins.phbot.org/phbot-api/game-data#get_skill-id) · [Nearby players API](docs/api.md#nearby-players)

During final verification, compare a nonparty player using an ordinary buff and Recovery Division against the Blade’s native observation. Check the buff creator and recipient in singles and on both sides of a supported mixed-group boundary. Compare names, gear, guild, map positions, vehicle linkage and requested radar, and confirm private grants still govern the frame. Run the publisher fixture for multi-buff actors, an invalid creator flag, a missing skill, a code mismatch and a catalog change. Verify that an unqualified catalog leaves buffed rows unavailable while unbuffed rows can still be decoded.

#### Nearby player sightings in mixed groups — 2026-12-01

The saved Legion phBot Data catalog maps town NPCs such as `NPC_CH_SMITH` to `(tid1,tid2,tid3)=(2,2,0)` and pulleys to `(2,2,1)`. The same table maps field monsters such as `MOB_CH_TIGER` to `(2,1,1)` and job monsters to `(2,1,2)` and `(2,1,3)`. The native readers identify independent NPC interaction and monster appearance widths. The catalog’s three gold models use `(3,5,0)` and the phBot item API provides those type fields on a model lookup. Some model IDs occur in multiple tables, including one `teleport.model` that resolves to a quest item, so the decoder checks monster lookup and the configured portal models before attempting drop classification. Players following a supported record can now appear in Social, map and radar. [NPC spawn layout](https://github.com/TheOpenSRO/OpenSRO/blob/3b2bd7207a4b0c00cae328dde9fea5a01c65c5de/docs/protocol/npc_spawn.md) · [vSRO entity reader](https://github.com/JellyBitz/xBot-WinForms/blob/master/xBot/Game/PacketParser.cs) · [Nearby players API](docs/api.md#nearby-players)

In the final pass, use the Blade to observe a nonparty player entering view in town and in a combat area with mobs and ground loot. Compare ordinary and job monsters, shop interactions, plain and owner-bound drops, gear and gold, and the item layers across an already-open map and radar. Run the split-frame publisher fixture with trade and quest data, a colliding ID, a wrong catalog and an invalid record after a known player. Verify that skipped records create no player rows or vehicle motion. [Portal and special actor acceptance](#nearby-player-sightings-around-portals-and-special-actors--2026-12-01)

#### Nearby player sightings around portals and special actors — 2026-12-01

The saved Legion catalog supplies 165 positive values in `teleport.model`. The native Jangan gate uses model 2094 and link ID 1. The NPC and portal tables both refer to ferry models, and one portal model also resolves to a quest item. The decoder keeps the native NPC classification for ferries and stops at the ambiguous item/portal overlap. The vSRO reference defines regular, dimensional and event store records and the `0xFFFFFFFF` skill-zone form. Legion’s `monsters.tid2` and `tid3` also match the COS families, fortress guards and fortress structures. The publisher uses those fields with the exact native `get_monster()` code and advances across their known record widths. [NPC and portal native lookup](https://plugins.phbot.org/phbot-api/npc) · [Portal and skill-zone wire layout](https://www.elitepvpers.com/forum/sro-coding-corner/3970615-release-characterdata-entityspawn.html) · [Native COS client reader](https://github.com/TheOpenSRO/OpenSRO/blob/3b2bd7207a4b0c00cae328dde9fea5a01c65c5de/client/scripts/net/cos_spawn.gd) · [Nearby players API](docs/api.md#nearby-players)

During final verification compare player sightings around a regular gate, ferry, summoned growth and pickup pets, and a skill zone. Use disposable packet fixtures for dimensional and store suffixes, guild and quest COS, a fortress guard and structure, duplicate catalog link rows, and an item/portal overlap. Check the supported prefix when an invalid portal kind or COS flag interrupts the group. Verify groups with no players preserve their normal source behavior, and that the existing ride linkage remains correct. [Masked player acceptance](#nearby-player-transformation-masks--2026-12-01)

#### Nearby player transformation masks — 2026-12-01

Two vSRO sources show the mask ID after the avatar block and the optional clone scale and counted appearance IDs when the target has the player type. The saved Legion catalog contains 52 player bodies with `monsters` types `(1,0,0)` and classifies the Tiger model 1947 as `(2,1,1)`. Sroster matches the target’s native code to choose the right width and projects the player’s own name, guild, gear and position through Players, map and radar. Native player body families can identify a clone without the catalog. A different qualified body can use its catalog type even when its code uses a different naming convention. [vSRO mask reader](https://github.com/JellyBitz/xBot-WinForms/blob/master/xBot/Game/PacketParser.cs) · [Native mask layout](https://www.elitepvpers.com/forum/sro-coding-corner/3970615-release-characterdata-entityspawn.html) · [Nearby players API](docs/api.md#nearby-players)

During final verification compare an ordinary masked player and a player clone around the Blade. Check name, native guild, worn gear, movement, and the trailing player in a mixed group. Compare a masked respawn and a later unmasked respawn under the same native observation. Run the fixtures for zero and multiple clone appearance models, a catalog-only actor code, native code mismatch, invalid mask flag and truncated clone list. Verify clone appearance models and raw masks stay local. [Equipment broadcast acceptance](#nearby-player-equipment-changes--2026-12-01)

#### Nearby player equipment changes — 2026-12-01

The native equip and unequip broadcasts identify the actor and item model. Equipped equipment includes the effective enhancement byte. phBot supplies the model’s native type triplet and the item label. The saved Legion catalog maps garment chest model 899 to `(1,1,3)`, bow model 4188 to `(1,6,6)`, and arrow and bolt models to `(3,4,1)` and `(3,4,2)`. Sroster resolves the corresponding visual slots and applies the change to the current sighting. Avatar changes match their own model before the next report. The source has no general observer read of hidden accessories or ammunition quantity. Model-switch extensions and mask changes delivered independently of a spawn still need separate evidence. [Native equipment broadcasts](https://github.com/TheOpenSRO/OpenSRO/blob/3b2bd7207a4b0c00cae328dde9fea5a01c65c5de/server/internal/session/equip_broadcast.go#L16-L50) · [Native visible slots](https://github.com/TheOpenSRO/OpenSRO/blob/3b2bd7207a4b0c00cae328dde9fea5a01c65c5de/docs/protocol/EQUIP_SLOTS.md) · [Nearby Players API](docs/api.md#nearby-players)

During final verification, keep a nonparty visitor in view and compare a chest replacement, weapon swap, shield change, and avatar equip and removal in the Blade’s next Players report. Compare enhancement and verify that motion and the other nearby player remain independent. Run the fixture for a repeated equip, an old model’s removal after a replacement, a mismatched slot, an unknown model, malformed lengths and an update after despawn. Compare a fresh respawn under the reused ID, a revoked read grant in an already-open view and `get_players()` taking precedence when available.

#### Live map inactivity — 2026-12-01

World map, the character map and the roster Live panel share a saved 5, 15, 30 or 60-minute inactivity setting. Schema v84 initializes absent settings to 15 minutes and keeps existing layer and event preferences. A paused map hides its scene and stops polling the map views and issuing radar demand. **Continue** resumes the same view. Authenticated roster access updates still apply while paused. A paused map can retain its authored route draft and account settings. [Map preferences API](docs/api.md#private-2d-map)

In the final pass, change the interval in one signed-in browser and reload the second. Verify the v83 upgrade, CSRF and lock rules, a foreground deadline, a browser returning after the deadline, and tabbing to Continue. Compare map requests and native radar demand across pause and resume, and revoke a friend grant while paused. Reuse the saved preference for the 3D viewer when that phase begins.

#### Map controls and events in the saved language — 2026-12-01

The World map, character map and roster Live panel now use the saved language for focus, layers, pan and zoom, marker labels, waypoints, event filters, report ages and draft recovery. The World map guide also follows the saved language. Character, zone, player, monster and item names retain their native text. Coordinate readouts label the axes and use local decimal formatting. Map and event requests continue to use exact native region IDs and the existing numerics. [Map API](docs/api.md#private-2d-map)

In final verification, change language on the same World map, character map and Live panel with a selected character, open event list, group radar and route draft. Check focus and retained draft text, empty and unavailable layers, capture timestamps, decimal-comma coordinates, Unicode names and screen reader labels on desktop and phone. Server-provided error descriptions retain their original language.

Route calculation, the waypoint editor, route preview and the script library likewise use the saved language. Calculation receipts and clipboard feedback are translated at render time. Request modes, script bytes, server and script names stay as stored. Verify in each language with an open calculation, selected library entry and unsaved script name. Compare pending, complete, unavailable and stale results, paid, free and unknown fares, and copied and downloaded scripts across a language change. [Route preview API](docs/api.md#private-2d-map)

#### World map group radar — 2026-12-01

The World map can switch between its focus character and a named roster group. The backend reads the group from the viewer’s roster organization and returns fresh phBot frames for characters they can still access in the selected server and map area. The map labels observations by reporter and shows each contributor’s report time. **Request live radar** issues demand every ten seconds while the page is visible. An opted-in publisher reads phBot on its native thread once per valid claim. Schema v83 stores demand and its latest sample separately from the regular map frame. The receiver rechecks account and viewer scope before accepting a response. [Private map API](docs/api.md#private-2d-map) · [Reference walkthrough](FEATURES.md#contextual-website-settings)

During the final pass, verify the v82 upgrade and compare the regular cadence with the opted-in cadence on the Blade. Set two distinct reporters in one group, open the same group in two browsers, and switch back to the focus. Hide a member, move a member to another region, background the browser, expire a claim and revoke a friend grant with a sample pending. Compare empty, unavailable and stale layers, the 16-reporter limit, report timestamps, passive fallback and marker labels on desktop and phone.

#### Outdoor map sections — 2026-12-01

The phBot character example reports Jangan section 25000 at (6428.2373, 1086.6726). The Legion native catalog places a Jangan gate in the same section, and the dated party note places camp in section 25038 near (13669, 983). Both positions match the 192-unit outdoor grid. The recorded Donwhang Stone Cave position uses signed region −32767, which normalizes to 32769 and keeps cave scope exact. Spawned members from phBot’s documented party reader have coordinates and a player ID, and the sample omits their own region. The publisher now derives verified outdoor sections for those actor markers and preserves any explicit region. [phBot character](https://plugins.phbot.org/phbot-api/character) · [phBot party](https://plugins.phbot.org/phbot-api/party) · [phBot script coordinates](https://guide.phbot.org/phbot/script-commands)

The World, character and Live maps use the adjoining sections for compatible roster positions and marker layers. Private group radar, live demand and event reads apply the same scope before their caps. In the final pass, compare the Blade with a reporter or spawned actor over a section boundary. Check the training radius, route picker, event position after the reporter moves, signed cave regions, mismatched or missing coordinates, stale frames and revoked access. Run the map API, publisher and frontend coordinate regressions. Confirm anonymous links still expose only their selected profile sections. [Private map API](docs/api.md#private-2d-map)

#### Private 2D terrain — 2026-12-01

Client-file observations and OpenSilkroadMap’s loader identify outdoor tiles as `Media/minimap/{column}x{row}.ddj`. The tile filename identifies its north edge. The file at column 168, row 97 covers game X from 6336 to 6528 and Y from 960 to 1152, which includes the phBot documentation’s Jangan position. The importer decodes those local textures as PNG and records their calibrated bounds. The private API lists tiles for the current server and map space, and rechecks access and floor eligibility on image reads. Indoor entries accept exact native regions and optional height intervals. Actual Legion cave filenames, level bounds and images still need a calibrated native fixture. [phBot character coordinates](https://plugins.phbot.org/phbot-api/character) · [Client minimap naming](https://github.com/Egezenn/OpenSilkroadMap/blob/main/scripts/generate_tiles.py) · [Client minimap coordinates](https://github.com/Egezenn/OpenSilkroadMap/blob/main/map/src/coord.ts) · [Terrain API](docs/api.md#private-2d-terrain)

The Legion Media table binds the `donwhang` folder to region 32769 and the `jinsi` folder to regions 32770–32775. Donwhang's 36 images use four `dh_a01_floorNN_` groups. The six Qin-Shi definitions each have one native floor and name that level in the DOF filename, matching six `qt_a01_floorNN_` groups with 1,748 images. A read-only comparison placed 5,740 of 5,746 Donwhang mesh centroids and 10,255 of 10,740 Qin-Shi floor-two centroids on painted pixels using a north-up 128/128 grid. Vertically flipped placement matched 1,830 and 9,470 respectively. The real Donwhang room collision ranges overlap at some stairs. The importer preserves distinct height bands and withholds tiles in those intervals. In the final pass compare portal landmarks against phBot, a height change across all four Donwhang floors, an ambiguous stair position, an unmatched cave, an older manifest and a revoked tile request. [Cave terrain API](docs/api.md#private-2d-terrain) · [phBot cave maps](https://guide.phbot.org/phbot/map)

For final verification, import authorized Legion tiles and run the importer and direct API regressions. Compare a known gate and two adjacent native sections on desktop and phone at several zooms. Compare a portal transition and the first-floor Stone Cave position against calibrated indoor bounds and the reporter’s current Z. Check missing tiles and Z, another server, overlapping floor coordinates, an already-open view after access revocation, paused maps, and anonymous links. Check that routes, point picking and existing training and event overlays still align with the image. Keep the terrain files in the private backend directory during development and cutover. [Local configuration](README.md#configure-private-2d-terrain)

#### Native teleport fares — 2026-12-01

The Legion phBot Data snapshot has 398 rows in `teleport`, including 331 directed rows with positive destination IDs. Of those links, 85 carry a positive gold fare and 246 carry zero. The documented Donwhang-to-Jangan script matches native IDs 2 and 1 with a 5,000-gold fare. The catalog includes an asymmetric Styria-to-Hotan pair, so the publisher prices the exact direction returned by phBot. Schema v82 preserves existing calculations and stores fare estimates with each new result. The map preview breaks out named steps and carries a total only when every teleport is priced. [Route API](docs/api.md#calculate-a-route-from-the-live-position) · [phBot Paths API](https://plugins.phbot.org/phbot-api/paths)

In the final pass, configure the verified exact catalog filename on the Blade. Compare a known paid route, a zero-fare leg, a direction with a different fare, and a partial estimate. Check the v81 upgrade, unchanged script export, retry, stale scope and revoked access. The native path API still needs an independently qualified source for a job-safe ferry constraint.

#### Outdoor section boundaries in native walking — 2026-12-01

The documented walking reader takes world X and Y and returns a regional tuple only in caves. The map uses the native section grid to identify an outdoor destination. A new opt-in publisher capability extends walking requests to a different section when the source and destination both match the grid. The queue, claim and local publisher recheck their scopes. Outdoor results remain one world-coordinate route, and cave routes retain their exact region. Legacy publishers use the earlier region format. [phBot Paths API](https://plugins.phbot.org/phbot-api/paths) · [Route API](docs/api.md#calculate-a-route-from-the-live-position)

In the final pass, pick a point across a known section boundary and type the same XY into the planner on the World, character and Live maps. Compare the submitted section and actual path with phBot on the same start. Try a farther reachable destination, a native no-path response, a forged section, an old publisher, an exact cave route, a transition into a cave before claim and a revoked read grant. Verify that a walking preview produces no teleports, fare, or gameplay action. The APIs take the live character as their start, so explicit off-character starts and automatically routed intermediate stops still need a qualified path source.

#### Saved route fare estimates — 2026-12-01

Schema v92 keeps a calculation’s timestamp and ordered phBot fare estimates with the exact text of a saved route. Reloading or copying that library entry preserves known and unknown fares and the original timestamp, including after the calculation expires. The server copies an estimate only from a result that matches its requester, reporter and exact script, or from the viewer’s own library on that server. Pasted scripts without a calculation and older library entries have no stored estimate. [Route API](docs/api.md#calculate-a-route-from-the-live-position) · [phBot teleport data](https://plugins.phbot.org/phbot-api/teleport)

In the final pass, check the v91 upgrade and export, save and reload native routes with a paid fare, a zero fare and an unavailable leg. Verify the exact text through copy and download, an edited script, a repeat save, a copied library entry, a second character on the same server, a different server, an expired result and a revoked grant. Compare the localized timestamp and amounts on the world, character and dashboard maps.

#### Reverse calculated and saved routes — 2026-12-01

The reference Reverse control exchanged the first and last points of its inspected walking draft. phBot scripts use ordered walk, wait, and named teleport commands. The read-only Legion Data snapshot identifies four `Ferry Ticket Seller` rows. IDs `3↔4` and `6↔9` have a 500-gold fare in both directions. Other native examples have asymmetric fares. The catalog has `destination`, `gold` and `level`, with no cargo-eligibility field. Sroster reverses the supplied script in memory and uses a return fare only where phBot and the directed catalog row confirm the same reversed IDs. This supports walking drafts, eligible calculated and saved teleport routes, and an exact Undo in the browser. [Route API](docs/api.md#reverse-a-route-preview) · [Native script commands](https://guide.phbot.org/phbot/script-commands)

During the final pass, compare the reference reverse preview on a matching route. Test a walking script with waits and comments, exact cave coordinates, a reciprocal ferry, asymmetric and zero fares, a one-way link, and an older saved quote. Verify the return journey across copy, download, save, reload, reverse again and Undo. Check same-server library access, grants, edited text, expiry and an open view losing access.

#### Native ferry data for Job routes — 2026-12-01

The locally installed Legion client’s `Media.pk2` has enabled links with zero condition fields for 12 directed ferry crossings among 11 stations. Matching phBot Testing 35.1.3.0 Data rows include ferry ticket sellers, boat ticket sellers, and harbor NPCs. All 12 quote 500 gold in both matching sources. One other native ferry-coded station has no link. The enabled Jangan → Donwhang town gate has a nonzero restriction field and is outside the ferry code family. The importer joins the native numeric IDs and case-sensitive codes, keeps the phBot display names, and keeps the boarding position separate from where the character arrives. All 11 station XYs agreed to within 0.001 world units in the read-only source comparison. [Ferry source](docs/api.md#job-route-ferry-source)

The two documented phBot pathfinding calls start at the live character. Job mode needs walking paths between arbitrary points so that it can search the ferry graph without moving the character. The local Legion `Data.pk2/navmesh` includes the outdoor section mesh `nv_61a8.nvm` and `object.ifo`. Evaluate terrain connectivity and object collision data for that solver. In the final pass run the importer fixtures and the actual Legion import. Compare a gate shortcut and the ferry alternative using the same endpoints, including the westbound counterpart, a blocked endpoint, an asymmetric or one-way fixture, missing native data, and grant revocation. Verify cargo eligibility on a permitted existing crossing before marking the Job selector ready. [Native asset format](https://github.com/ferdoran/silkroad-docs/blob/main/docs/asset_formats.md#4-jmxvnvm---navigation-mesh) · [phBot Paths API](https://plugins.phbot.org/phbot-api/paths)

#### Native outdoor terrain connectivity — 2026-12-01

A read-only comparison covered Jangan, its western neighbor, ferry sections and several field sections in the Legion archive. Across 12 sampled sections, all 452 boundary records had exact reverse geometry and swapped cell IDs in the neighboring files. Tile indices matched the section-local cell rectangles. The Jangan section has 72 open terrain cells, of which 71 reference placed objects. A native terrain reader now preserves those references, height samples and per-direction connectivity. [Terrain source](docs/api.md#outdoor-walking-terrain-source)

The archive scan found 6,244 named outdoor meshes. Of those, 101 use compact four-byte tile records, and 60 of the compact files omit the surface planes. Across all compact files, the first 16-bit value indexed the cell containing the tile and the second matched the native blocked bit in every tile. Two other sections have cells but zero open cells. The reader preserves these cases as native states.

In the final pass, run the reader fixtures and compare the exported Legion sections with the archive counts. Check the town gate, a wall crossing, a legal cross-section walk, shared objects whose placement owner is in the neighboring region, both ferry endpoints and a section with no usable neighbor. Exercise malformed offsets, object references, one-way edges and truncated or version-mismatched files. Compare the finished solver against phBot and the reference at those same points before enabling the Job selector.

#### Native placed-object collision geometry — 2026-12-01

The local archive has 47,575 outdoor NVM placement records using 1,879 asset IDs. All of those IDs appear in `object.ifo`, and their resource chains resolve in the same archive. The index also contains unused entries whose files are missing. The archive includes collision-bearing `.bsr` and `.cpd` chains, explicit empty references and BMS meshes with native event flags. The collision reader retains triangles, outlines, directed edges, optional event fields and the outline grid. A separate source scan confirmed the documented event field widths and that the 25 distinct collision meshes with header bit 3 have the same record layout and no extra tail. [Collision source](docs/api.md#outdoor-object-collision-source)

All 46 repeated placement IDs in the sampled sections matched in world space after applying the **containing section’s** offset. For example the same structure owned by section 24744 appears at local X 860.635 in section 25000 and 2780.635 in its western neighbor 24999. The collision inspection projects the object using each file’s stored local pose and retains the owner ID for matching. In the final pass, compare both copies at the same wall, a rotated gate, a bridge above a lower path and an object with an empty collision reference. Check one-way and blocked native edges, missing and malformed assets and the exact waypoint heights. [Native object mesh format](https://github.com/DummkopfOfHachtenduden/SilkroadDoc/wiki/JMXVBMS)

#### Walking surfaces and native handoffs — 2026-12-01

The Legion archive has 2,532 object link records. Of those, 2,154 use an invalidating sentinel and all 378 usable records have a reciprocal link. Of those reciprocal records, 368 have projected outline endpoints within three native units, including matching in the opposite vertex order. The remaining records need local bridge or structure comparison before they can be used as crossings. The surface scan also observed 220 native ice planes and a separate, unresolved plane type 3. The probe interpolates terrain heights, evaluates the projected object triangles separately and keeps the native height on ice. [Walking probe contract](docs/api.md#walking-surfaces-and-directed-handoffs)

The probe checks direct legs across the full tile span and tests directional object walls at the crossed height. Its candidate handoffs include ground edges, stair or bridge approaches, and native links between object pieces. In the final pass compare walking below a bridge, entering it through a ramp, traversing both directions, trying to step through an underpass railing, and walking on ice whose terrain is closed. Check a one-way wall, an unresolved plane on blocked terrain, a blocked tile between open endpoints, an adjacent section, and a reciprocal link whose endpoints disagree.

#### Outdoor Job route search and script preview — 2026-12-01

The planner searches from arbitrary outdoor world endpoints using the matched walking and ferry sources. It considers detours around blocked tiles and object edges, follows directed cross-section connections, and keeps an elevated surface across neighboring copies of the same bridge. Each ferry starts at native boarding coordinates and continues at native arrival coordinates. The output is a phBot preview with directed fare evidence. Existing preview timing determines the route cost. [Job preview](docs/api.md#outdoor-job-route-search)

Schema v105 adds Job to the existing calculation queue and preserves prior results and fare quotes. Axum advertises the mode per character after checking route assets and starts the local worker when an exact server dataset is configured. It checks access at claim, commit and result read, and checks the stored route against the directed catalog. The World, character and dashboard maps offer Job in the route selector and can use automatic height for a picked point. The preview supports existing script copy, download and library behavior.

In the final pass, run the search and HTTP fixtures, rehearse v104 migration and use an authorized Legion export to compare a walk around a wall, two adjacent sections, a bridge crossing, walking under the same bridge, and a frozen corridor. Compare one directed harbor or ferry crossing with phBot and the reference, including its boarding position, arrival height, native labels, fare and reverse availability. Compare the Job result with the reference’s town-gate shortcut on the same endpoints and record any gaps caused by blocked or sampled seams. Check the bound on long scripts, missing data, explicit and automatic height, expiry, restart, and the route status across grant revocation and login changes. Verify the map selector and route output on desktop and a phone.

#### Calculated outdoor waypoints — 2026-12-01

Schema v106 stores the optional route itinerary with its existing scoped request. The World, character and Live waypoint editors can calculate Walking and Job routes from an edited start through up to 30 ordered stops. The search carries the actual surface through an automatic-height stop. The worker output must include each requested stop in order and respect explicitly entered heights. The existing manual script path and the direct phBot calculations remain available. [Itinerary API](docs/api.md#outdoor-waypoint-calculations)

In the final pass start at a manually placed point and add, reorder, drag, remove and repeat stops across native sections. Compare Walking with Job on the same plan, including a route split by a ferry. Verify an automatic stop shared by two levels, an explicit height, Train here with zero and with the active radius, invalid XY, missing terrain, an edit while a result is pending, reverse and Undo. Check request retries, the v105 upgrade, grant revocation and browser parity on desktop and phone.

#### Native outdoor teleport routes through waypoints — 2026-12-01

A read-only comparison of Legion’s installed client text data and phBot Testing 35.1.3.0 qualified 90 directed outdoor links across 61 connected stations. The candidate station set included 51 placements from the client building table and 27 from phBot’s NPC placement table. Eleven matched stations had distinct boarding and arrival regions. At Donwhang the boarding point is in region 26521 and arrival is in region 26265. The 90 matched links split into 33 unrestricted, 23 subject to the transport restriction, 29 subject to both level and transport restrictions, and five subject only to level. The importer reads the exact client range and conditions and confirms the directed fare against phBot. [Native teleport catalog](docs/api.md#native-outdoor-teleport-catalog)

The scoped waypoint editor now offers Allow teleports with an exact matching outdoor catalog. It can use walking and any supported eligible teleport through the ordered stops. Recheck the vSRO type-2 transport restriction on Legion in the final pass, including an empty transport pet, and exercise type-1 lower and upper bounds, unknown observations, separate boarding and arrival regions, asymmetric fares, arrival-only stations, and a level or pet change while a calculation is running. Compare the same waypoint draft in Allow teleports, Walking and Job and compare saved scripts with the reference and native phBot. Cave geometry and unsupported world, event and link conditions remain open for automatic routes.

#### Native cave definitions — 2026-12-01

The Legion `Data.pk2` contains 34 DOF assets and 27 AI navigation files. The enabled client table maps 25 regional slots to explicit paths, of which 23 agree with the authored DOF region. Slots 32791 and 32792 select assets authored as 32774 and 32786, so the reader holds those regions unavailable pending native coordinate and alias evidence. The table also disables slot 32776. The enabled Donwhang entry for 32769 resolves to `dunhwang_cv.dof`. The unwired clone and another asset have the same authored ID and block count. The client table therefore controls selection. [Cave definition source](docs/api.md#native-cave-definition-source)

The source comparison found the vSRO 60-byte point body in 33 DOF assets, including every enabled table entry. The cave reader keeps native positions, yaw, level and room indices, walking neighbors, and collision props for subsequent geometry work. Its Donwhang source has 151 room blocks and 14 collidable props. The separate AI navigation headers agree with the supported DOFs on region and block count. Evaluate inter-room links against the original collision meshes before using any AI cell indices. In the final pass compare overlapping floors, a walkable room seam, a blocked prop, a disabled slot, a mismatched alias, and explicit cave waypoint coordinates with phBot. Automatic cave calculation still requires the geometry and scoped itinerary integration.

#### Cave walking geometry and doorways — 2026-12-01

Across the 23 matching Legion cave definitions, 157,710 native floor triangles had a zero cell flag. Projecting room meshes with the recorded yaw aligned 1,599 global rim pairs within three native units across 491 of 512 named neighbor pairs. The probe requires an explicit native connection, global rims between opposite triangle sides, and a permitted direction. The 21 neighbor pairs without a match need geometry or transition evidence before routing through them. In Donwhang two authored seams at 3.77 and 3.84 native units await a comparison with the actual path. [Cave walking geometry](docs/api.md#cave-walking-geometry-and-doorways)

The 27 placed collision props in the matching definitions resolve to three BSR resources with empty navigation mesh paths, paired collision boxes and no matrix. Their placements are in dungeon coordinates. The probe checks those bounds for each walking segment and preserves uncertainty about opened or moved props. In the final pass compare an overlapping lower and upper floor, a rotated cross-room doorway in each direction, a leg beside a stone, the same leg through its bounds, an opened door, and a native connection with unmatched rims.

The private route worker uses that geometry for edited starts and ordered waypoints within one cave. It preserves a reachable floor through automatic-height stops and retains the cave region in the phBot script. In the final pass compare the exported walk lines with live phBot in an authorized cave region, exercise overlap with explicit and automatic heights, and record routes that need a transition outside the one-region solver.

#### Cave waypoint API and editor — 2026-12-01

The cave catalog importer qualifies enabled native regions with a matching definition and usable room geometry. The signed-in character’s fresh position and exact region determine whether Walking is offered. The World, character and Live editors use the same scoped API and accept automatic or explicit heights. Axum checks the worker’s regional walk leg and rechecks scope before retaining it. Regression fixtures cover cave-only configuration, a different configured region, a wrong floor, a mixed script, a move while pending, CSRF, access loss, and a later read using the result ID. [Cave waypoint API](docs/api.md#cave-waypoint-calculations)

In the final pass import the authorized Legion cave assets, compare the populated editor across the three maps and exercise a placed start, reordered stops, explicit and automatic floor heights, radius, save and download. Leave the cave before claim and before completion, revoke an open reader’s grant, try a stale report and empty geometry, and compare with the direct phBot route from the same starting point. Transitions across cave regions, runtime doors and the two native map aliases remain open.

#### Native cave teleport event sources — 2026-12-01

The Legion client lists 71 enabled directed links involving a cave in world 1. Fifty stay within one cave, 16 connect cave regions, two enter from outdoors, and three leave for outdoors. The source station has model ID 0 on 66 of those links. The matching phBot catalog reports zero boarding XY for the Donwhang entrance and exit and the first Qin-Shi floor entrance. Their explicit native arrival coordinates match phBot once the cave region is normalized and the 128/128 origin is applied. The existing building and NPC placement comparison confirms four directed Qin-Shi links, all with zero fare and the native transport restriction. That placement source leaves model-zero departures unresolved. Several outbound-only Qin-Shi records also use a zero local arrival triple, which needs independent arrival evidence before use as a destination. [Native teleport catalog](docs/api.md#native-outdoor-teleport-catalog) · [Legion operating notes](../lsro-legion/AGENTS.md)

The client's `eventzonedata.txt` contains 77 enabled `TELEPORT` rows. The Donwhang outdoor entrance and cave exit resources both resolve to collision meshes with a matching named event and four inline edges carrying event byte `0x40`. Their event names use lowercase and match the event zone rows by case-folded identifier. The rows bind to the exact station codes in the native teleport catalog. This provides a placed geometry source for model-zero departures. Qualify the event cell or rim, preserve boarding and arrival as separate positions, and compare the exact event traversal and script syntax with phBot before treating it as a route edge. Verify the outdoor entrance, cave exit, ordinary object-based gates, an outbound-only portal and conditional Qin-Shi links. [Native event fields](https://github.com/DummkopfOfHachtenduden/SilkroadDoc/wiki/JMXVBMS#navmeshobj) · [Donwhang asset investigation](https://www.elitepvpers.com/forum/sro-private-server/4608177-problem-cave-teleport.html)

#### Placed walk-on teleport rims — 2026-12-01

The Donwhang samples have each tagged rim vertex referenced twice. Every tagged edge joins a native exterior and interior walkable triangle. The triangles themselves carry no event byte in these two meshes. The outdoor entrance appears in four mesh copies of one placement owned by section 27028, while the phBot catalog lists the arrival in section 27027. The cave exit has one matching placement in the enabled Donwhang definition, in room block 75 of region 32769. It was the single matching cave rim using a `0x40` edge tag in the 23 qualified cave definitions. [Native walk-on teleport events](docs/api.md#native-walk-on-teleport-events)

The private importer now projects crossing points on either side of each permitted rim with the exact source region and height. During final verification run the importer fixtures and compare the reconstructed Donwhang rim with phBot’s actual route on both sides. Check a named event with an open contour, adjacent height layers, blocked entry, a repeated outdoor mesh copy, and a nearby arrival that uses another region. Confirm what phBot emits for a walk-on transition and any mount-dependent behavior before enabling exported itineraries that cross it. [phBot training script recording and cave mounts](https://guide.phbot.org/phbot/training-area)

The walking graphs now keep native tagged gate rims out of ordinary movement even when terrain or a neighboring room also covers that position. In the final pass compare a route detouring around the entrance, a waypoint directly on the rim, and a path on an overlapping floor without that event. Check the intentionally conservative behavior on the reverse side and a nearby unrelated event or exit-only tag. [Native walk-on teleport events](docs/api.md#native-walk-on-teleport-events)

The Qin-Shi room collision resources use nav flags `0x06`. A separate read-only scan found 58 name matches to enabled Media teleport events across native floor regions 32775–32772. Each match had two walkable cells tagged with `0xC0 | event_index` and a closed boundary of four inline edges. Twelve more names across the six floors had no enabled match in that export. The importer now derives the boundary from neighboring cell membership and applies the same placement and direction checks as the edge-tag format. During final verification compare the resulting directed links against phBot for a same-floor portal, a floor transition, a conditional route and an unmatched name. Verify that the walking graph keeps the tagged pad’s internal seam while avoiding its boundary. Native boarding and arrival proofs, eligibility and replay remain separate checks. [BMS cell and edge records](https://github.com/DummkopfOfHachtenduden/SilkroadDoc/wiki/JMXVBMS#navmeshobj)

#### Directed cave teleport catalog — 2026-12-01

The importer connects independent object or event boarding evidence to the native station IDs, exact names, arrival geometry, phBot fare and directed restrictions. Event stations with multiple enabled destinations remain unavailable until a selection source is confirmed. Zero-coordinate cave arrivals remain unavailable while independently verified outbound boardings are retained. The fixtures exercise both Donwhang directions and a Qin-Shi-style outbound-only object. During final verification compare generated catalogs against the observed assets and phBot, including signed cave regions, asymmetric paths, flags and fees. [Native cave teleport catalog](docs/api.md#native-cave-teleport-catalog)

The private regional worker composes the existing outdoor and cave walking graphs through eligible named gates and carries ordered stops and heights across a region change. Compare a qualified Qin-Shi gate and a route that combines a cave gate and an outdoor gate. Verify wrong-region input, one-way travel, missing geometry, level and transport restrictions, exact regional walk lines, fare direction and the script limit. Confirm phBot replay of walk-on events before emitting scripts that use them. [Regional route worker](docs/api.md#private-regional-route-worker)

The worker can calculate an inspection itinerary that mixes walking, named gates and cataloged walk-on events. Compare both Donwhang directions against the exact approach, rim and arrival the report identifies. Record the phBot lines, its waypoint stop tolerance around the rim, the wait placement and mounted or unmounted behavior. Verify that an event missing on the current floor leaves the result unavailable, and that changing the same character's level or observed transport state changes its eligible crossings. [Regional route worker](docs/api.md#private-regional-route-worker)

The event catalog now retains the full native rim so the recorded entry can occur away from the planner’s sample midpoint. The recording importer binds the observed walk and wait sequence to the directed native gate, departure floor and actual arrival. Old catalogs can still preview routes. Verify the installed recorder’s shape from one confirmed entry and exit on the Blade, an off-center entry and a same-floor event. Check the preserved wait sequence, signed region normalization, wrong-side and wrong-height rejection, and rejection of ambiguous recordings. Keep the native recording files private. [Recording evidence contract](docs/api.md#native-walk-on-recordings)

The offline worker can compose a reviewed recording with ordinary walking and named gates, and emits both phBot text and the script line numbers for each portal crossing. Schema v108 binds independently validated crossing markers to the exact calculation script. The library retains that evidence with the scoped fare so a same-floor jump stays split after save and reload. The browser can copy, download and save a route when every walk-on step has a matching recording, and keeps preview-only output for unrecorded crossings. During final verification compare the movement and waits with the installed recorder, exercise the v107 upgrade, forged or missing markers, altered waits, stale eligibility and exact copy and load. Check that browser waypoint reversal makes a fresh calculation and never reuses the original recording in the opposite direction. [Recorded route output](docs/api.md#native-walk-on-recordings)

Training script validation now accepts the hyphen in native Qin-Shi gate codes in both Axum and the publisher. In the final pass assign a mixed recorded and named route containing a hyphenated gate to a disposable training area on the Blade, compare the saved file, then restore the previous area script. Verify that the existing path-like operand and unrecognized command rejection cases still pass. [Native cave gate names](docs/api.md#native-cave-teleport-catalog)

The saved route editor now recalculates the return direction for a recorded walk-on. It swaps endpoints from the checked phBot script and preserves known stops and training settings from the calculation. Older saved recordings supply endpoints only when their itinerary was unavailable. Final checks cover a reciprocal recording, a preview-only return, a one-way route, each stop in reversed order, and restoration of the exact original draft with Undo. [Reverse API](docs/api.md#reverse-a-route-preview)

Schema v107 stores the checked walk-on preview on the same private calculation receipt. The API verifies the catalog’s directed crossing, exact approach and trigger, arrival, requested stop order, region and travel restrictions, and retains the native fare. Final verification covers the v106 upgrade, same-floor and mixed named routes, a forged trigger or fare, a lower-level reporter, revocation and a legacy script-bearing result. [Regional waypoint API](docs/api.md#regional-waypoint-calculations)

The three map surfaces can show a walk-on result with separate walking legs and a diamond at the portal trigger in the displayed area. Fare details show the destination and exact arrival area and coordinates. While the preview is shown, the author’s script draft stays in the text field. In the final browser pass inspect the marker and fit, expand the fare details, change the waypoint draft and close the planner. Compare a route with a same-floor jump, one with a landing outside the displayed area, and a named-gate-only route that supports the normal script actions. [Regional waypoint API](docs/api.md#regional-waypoint-calculations)

World and Live now open the planner from a menu of live reporters visible to the signed-in player. The selected name is shown in the waypoint editor, and Allow teleports is the initial policy when the API advertises it. In the final pass use the menu with keyboard and touch, switch between two reporters in different areas without submitting a calculation, check that each path starts at its selected reporter, and preserve the typed script across a focus change. Verify fallback modes, a stale or revoked reporter, and the character map's single-reporter entry. [Reference planner controls](FEATURES.md#contextual-website-settings)

The three maps can review each area represented in a route, using the native cave labels when available. Selecting another area fits its route legs, triggers and terminal radius. Live location layers and their reads resume when returning to the selected reporter’s area. In the final pass inspect a mixed route from a reporter who stays outside, a same-area route with no extra area choice, and a pasted script in a different cave. Check zoom, recenter, draft invalidation, grant loss and that a remote review cannot place a point in the reporter’s home area. [Regional waypoint API](docs/api.md#regional-waypoint-calculations)

Calculated route terrain has a separate scoped read. The API qualifies each tile using the stored waypoint’s native region and height, then repeats current access and receipt checks for each PNG. In the final pass exercise a named route and a walk-on preview, two heights in one cave, an invalid waypoint, a different player with access to the same character, an expired receipt and an immediate grant revocation. [Route terrain endpoints](docs/api.md#private-2d-terrain)

The browser anchors off-area terrain at the first waypoint of the first leg in the selected area. It stops showing those tiles when the receipt expires. Verify the floor and landmarks on all three maps, the coordinate-grid fallback for a pasted script or missing tiles, and that switching back restores the live terrain query. Leave one preview open past its receipt lifetime and verify that the route geometry stays visible on the grid. [Route terrain endpoints](docs/api.md#private-2d-terrain)

#### Regional waypoint API and editor — 2026-12-01

The map editors use the authenticated `allow_teleports` itinerary mode for available named links, preserve the area of every waypoint, and render the part of a route and terminal radius belonging to the current area. The API rechecks the points, native teleport pair, boarding and arrival before storing a quote. The fixtures cover a cave region with only an unresolved event, incorrect boarding and arrival, a missing teleport line, reverse boarding that differs from forward arrival, and a level change while the request is pending. During final verification compare the menu and labels, entered and map-picked coordinates, reorder, reverse, fit and script export on the three maps. Check a moving character, revoked grant, two independently configured servers, and omission of a named gate when its geometry is missing. [Regional waypoint API](docs/api.md#regional-waypoint-calculations)

The read-only Legion phBot database reports Donwhang Stone Cave at region 32769 and six distinct Qin-Shi area labels at regions 32770–32775. The teleport table uses different names for some stations in those same regions. The importer now joins `zones.name` to the qualified cave region, while fare labels still come from the teleport rows. In the final pass reimport the Legion catalog, compare the names and region IDs with phBot, and verify an old manifest, a localized name, conflicting signed and unsigned aliases, a floor display ID and a character already standing in an area with only a walk-on link. [Cave definition source](docs/api.md#native-cave-definition-source)

#### Native item art — 2026-12-01

The read-only Legion phBot catalog has 18,068 model rows, including 18,042 with DDJ icon paths. The three native Dragon Blade variants, models 4083–4085, share the same texture path. Their model IDs and item codes stay distinct. The importer uses the actual catalog paths and exported client textures. The API matches the report’s server and model with its exact code or native name. Item rows, detail cards and private pictures use these icons when present. Schema v87 stores any icon included in a new public picture so theme or language changes can redraw the same art. [Item art API](docs/api.md#native-item-art) · [phBot inventory guide](https://guide.phbot.org/phbot/inventory)

In the final pass import an authorized Legion texture export and compare the Dragon Blade, a stack item, a natural drop, missing art and the same model on a second server. Verify the v86 upgrade with existing pictures, grant revocation, private and public art settings, loss of the asset file after issue, redraw and withdrawal, keyboard and touch cards, and downloads in both themes. Exact rolled white-stat values still need native comparison. [Local configuration](README.md#configure-native-item-art) · [Base range evidence](#native-equipment-combat-catalog--2026-12-01)

#### Native item rarity — 2026-12-01

A read-only query of the Legion phBot Data snapshot found 18,068 models with a native `rare` field. The catalog reports 9,296 as standard and 8,772 as rare. The documented inventory example’s Mirage Illusion Bow (model 4188) matches the catalog’s exact code and is marked rare. The publisher now reads the configured vSRO server’s catalog and includes the flag for an exact live ID and code match in bag slots, private containers and equipment drop facts. Private cards and PNGs display it in the selected language. The phBot callback still drives drop-related counters, filters and alerts. [Item facts API](docs/api.md#private-inventory-containers) · [Native inventory example](https://plugins.phbot.org/phbot-api/inventory)

During the final pass, map the verified Data filename on the Blade and compare one rare item, one standard item and a new drop against phBot. Check an unmapped server, a catalog replacement, an ID/code mismatch, older reports, both picture themes and the stale item fingerprint. Compare the owner and friend views with anonymous inventory and an owner-issued picture. Record a separate source for individual seal grades and native artwork before extending the item display.

#### Native equipment combat catalog — 2026-12-01

The installed Legion phBot Data catalog contains `items.combat`. All 14,031 nonempty equipment records had 43 comma-separated finite, nonnegative numbers, and all matched the local Legion `Media.pk2` by ID and case-sensitive code. The selected fields agreed within float precision across 3,378 weapons, 456 shields, 7,917 armor pieces and 774 accessories. For example, positions 0 and 3 map to the lowest minimum and highest maximum physical attack for weapons. Positions 10–11 and 14–15 refer to defensive reinforcement for armor and shields, while weapons use 10–13 and 14–17 for the two attack reinforcement ranges. The publisher keeps these explicit mappings at the catalog boundary. [OpenRoad item stat columns](https://github.com/ferdoran/openroad/blob/c9811e8f48c56c730313f6756bdee7d44c32a35d/client/src/assets/textdata/itemdata.rs#L67-L114) · [RSBot reference field names](https://github.com/vasilealfredbrad/rsbot/blob/7199f525d72ac579818ad5af80a42215c7292897/Library/RSBot.Core/Client/ReferenceObjects/RefObjItem.cs#L317-L359)

Sroster writes the supported catalog bounds in the existing facts object for private inventories and drops. Item search, details and pictures display them as base equipment ranges. The model’s base durability capacity and the item’s currently observed durability remain distinct. The written regression cases cover type conversions, family-specific mapping, mismatched codes, unsupported or empty rows, report-size fallback, picture identity, and the private/public boundary. Compare a weapon, shield, armor piece and accessory in the final pass, including the exact Legend variant, an older publisher, and the same item in both PNG themes. [Item facts API](docs/api.md#private-inventory-containers)

The signed-in Inventory showed the worn Dragon Blade and Dragon Shield with a `[Legend]` label and `+10`. Capture the matching item code and visible white lines on the same game build before assigning instance values or seal labels. The catalog supplies model bounds. The native equipment record supplies a separate 64-bit variance, enhancement, and current durability. Verify variance offsets and enhancement scaling across a weapon, shield, armor piece and accessory. Include an all-zero combat row and a changed model/code. [Reference Inventory](https://sroverseer.com/c/Legion/Rooftrollen/inventory) · [Native equipment record](https://github.com/ferdoran/openroad/blob/main/packets/src/agent/character_data.rs#L100-L123)

#### Responsive dashboard navigation — 2026-12-01

The signed-in desktop shell uses a separately scrollable rail from 1024 CSS px. It contains roster counts, current character shortcuts and the noncommercial navigation destinations. A browser-local preference remembers whether the rail is collapsed. Smaller widths use a sticky current-page header and a safe-area-aware bottom bar with Roster, Map, History, Alerts and More. The More sheet links to the remaining pages and character shortcuts. The Account menu links to the shared theme and language controls in the footer. Alerts and dashboard lock remain reachable from the header. The signed-out and anonymous character pages keep a simple header, and OBS retains its dedicated view.

Check 360, 390, 760, 761, 1023, 1024 and 1305 px in both palettes and with long translated labels. Verify dock overlap and horizontal scroll, the board’s separate device breakpoint, browser-local rail persistence, focus after route navigation or Escape, skip-to-content, character Back navigation, opening Account and notifications, and resizing with More open. Keep a friend view open while a grant is revoked, and switch between two signed-in sessions to confirm that shortcuts and counts reflect current access. Verify public and OBS views alongside the authenticated shell. Touch and installed-app behavior retain their own fixtures. [Navigation catalog](FEATURES.md#shell-roster-and-personalization)

#### Installable dashboard — 2026-12-01

The web manifest opens `/` in standalone mode and supplies 192 and 512 px launcher artwork and a 180 px Safari touch icon. The localized header action accepts browser-provided installation offers in secure top-level pages. iPhone and iPad users can open the Safari Home Screen instructions. The standalone launcher uses Sroster’s ZITADEL sign-in and current access checks. Push enrollment is a device action under Alerts. [Chrome install guide](https://developer.chrome.com/docs/modern-web-guidance/guides/pwa/install-web-app) · [Safari Home Screen guide](https://support.apple.com/en-ie/guide/iphone/iphea86e5236/27/ios/27)

In the final pass, run `npm --prefix frontend run test:install` and verify prompt eligibility, native cancellation and retry, the one-use event fallback and installation from the browser menu. On Android and iOS, verify safe-area placement, launcher icon masking, sign-in through the installed root, navigation from a notification and push state before and after enrollment. Check an unsupported browser, an insecure LAN origin, an iframe, a shared character link and an OBS source for the expected header controls. [Browser fixtures](FEATURES.md#remaining-browser-fixtures)

#### Party and player map layers — 2026-12-01

The character map, world map and roster Live panel offer independent Party members and Nearby players layers. Party uses spawned phBot observations, including party members who have no publisher. Nearby players uses the optional native reader and shares that single read with Social → Players. phBot documents that the reader is disabled on some builds. The API and browser distinguish that unavailable state from an empty layer. Scoped frames expire when a reporter becomes stale, and personal layer settings and character visibility control markers independently. [Private map API](docs/api.md#private-2d-map) · [phBot party reader](https://plugins.phbot.org/phbot-api/party) · [phBot player reader](https://plugins.phbot.org/phbot-api/players)

Verify both map toggles with one locally reported character, a spawned party member without Sroster and a separate visible player. Compare an unsupported reader, positive and zero native spawn IDs, signed cave regions, explicit region changes, duplicate and hidden roster pins, blank and stale frames, credential changes and a revoked grant on an open map. Replay a prior publisher frame and check that other layers remain usable. Real nonparty positions need a supported phBot build to qualify.

#### Group alert rules — 2026-12-01

In the signed-in reference, Alerts on a temporary one-character group opened `/alerts` at its expanded By group panel. Rules disabled above were inactive in the group. The group was removed and the six-character roster verified afterward. Sroster links to the matching panel and stores recipient-specific mutes for the supported gameplay alert rules. Schema v54 adds group mutes. The receiver checks current group membership for every alert channel, cancels matching queued external deliveries after rule or membership edits, and rechecks group scope at dispatch. [Group alert API](docs/api.md#group-alert-rules) · [Reference UI](FEATURES.md#contextual-website-settings)

Verify the v53 upgrade, deep links on desktop and phone, disabled global options, per-recipient shared alerts, one and multiple groups, concurrent rule and roster changes, removing a group, and queued cancellation in the final pass. Compare in-app history, a disposable push device and a disposable Discord destination. Confirm unmuting does not replay a suppressed delivery. Include the written Stall sale group rule. Check login queue and entitlement expiry group options when their alert sources become available.

#### Saved Berserk and Devil’s Spirit conditions — 2026-12-01

The Blade’s saved `LegionOvernight` profile on Gorgonzola exposed 15 `Berserk` fields and 14 `Devil's Spirit` fields in a read of field names and types. Both attacking counts were Int32 and the other fields were Boolean. The signed-in reference showed separate switch and count controls, with no bounds exposed in the inputs. Sroster now projects and edits those 29 fields through the existing Protection schema and reviewed profile handoff. This brings the catalog to 121 fields. The API uses the saved integer type to cap nonnegative counts. [Field catalog](backend/src/protection-fields.json) · [Protection API](docs/api.md#saved-protection-settings) · [phBot Protection guide](https://guide.phbot.org/phbot/protection#monster)

In the final pass, use a disposable profile to check separate thresholds, threshold switches, readiness with and without attackers, each monster trigger and Berserk’s script trigger. Confirm native count clamping, restoration of the previous profile, and persistence after the next report. Compare an older publisher, a read-only friend, a gameplay friend, a profile change during review and a native save during handoff. Verify unobserved and unrelated settings survive the round trip. Observe actual activation on controlled encounters separately from settings saves.

#### Saved bot notification settings — 2026-12-01

A metadata-only read of the Blade’s saved `LegionOvernight` profile confirmed 23 Boolean names in `Notification`. The catalog includes the 22 controls observed on the reference page and the native `Hide Condition Skill Logs` field. Sroster now uses the existing scoped profile editor for Events, Log visibility and Options. Schema v55 adds the private frame and `set_bot_notifications` action. The publisher transmits those saved Booleans. The owner’s settings export uses the same allowlist. Delivery settings remain in Alerts and encrypted chat retains its own pairing. [Field catalog](backend/src/bot-notification-fields.json) · [Bot notifications API](docs/api.md#saved-bot-notification-settings) · [phBot Notifications guide](https://guide.phbot.org/phbot/notifications)

In the final pass, verify the v54 upgrade preserves old command row order, schedule links, account attribution and saved Auto configure frames. Verify desktop and phone access, an older publisher, opt-in withdrawal, a read-only and gameplay friend, export scope, and a native profile change while a save is pending. On a disposable profile, confirm the three PvP options independently, verify both logging toggles and six suppression fields after reload, and compare native output and typed gold-pickup evidence. Confirm restored settings and unaffected Sroster delivery and chat pairing.

#### Pick filter options, gold storage and dismantle — 2026-12-01

The signed-in reference showed 142 Options controls, eight Store Gold controls and 30 Dismantle controls. A metadata-only read of the Blade’s saved `LegionOvernight` profile confirmed the two separate 62-attribute objects, dismantle merchant and rarity switches, degrees 1–20 and the `GoldStorage` fields. Sroster adds the 172 Options and Dismantle fields to `pick_filter` and completes the eight gold fields on the existing Town API. Both pages use the same gold revision. The reference number inputs exposed no bounds. Sroster uses a nonnegative signed 32-bit range for the three enhancement thresholds and keeps the existing safe-integer range for gold. Schema v56 adds the Pick frame and command. The main and EZ item filters and four native pickup timing fields still need their own mappings. [Pick filter catalog](backend/src/pick-filter-fields.json) · [Pick filter API](docs/api.md#saved-pick-filter-settings) · [phBot Pick Filter guide](https://guide.phbot.org/phbot/pick-filter)

In the final pass, verify the v55 upgrade preserves queue order, schedule links, account attribution and saved Notifications frames. On a disposable profile confirm full catalog advertisement, one patch across nested sections, independent changes to the same attribute under Store and Sell, degree and merchant eligibility, the three threshold bounds, gold cap zero and independent personal and guild options. Compare pending reviews across tabs and the shared gold frame from Town and Pick filter, then recheck private export, stale-profile rejection, native readback and settings restoration. Use disposable items to verify actual sale and dismantle behavior.

#### Saved per-item pick rule catalog — 2026-12-01

Gorgonzola’s read-only SQLite metadata showed a character-level `pickfilter` table with 18,068 item IDs and integer 0/1 rule columns. Eighty-two rows had no display name. The same native file also contains unrelated data, including a chat table. The implementation sends only the allowlisted item projection from opted-in reporters. Schema v57 stores a private revision-scoped frame. The browser supports name, code and exact ID search, category and enabled-rule filters, sorting and paging. Rows lacking a name use their code or ID. The signed-in reference showed separate Pick Filter and EZ Filter tabs, with five rule columns and 14 group rows in EZ Filter. A usable native reload path for saved rule edits and the exact EZ category predicates still need qualification. [API](docs/api.md#saved-per-item-pick-rules) · [phBot Pick Filter guide](https://guide.phbot.org/phbot/pick-filter)

#### EZ Filter groups — 2026-12-01

The signed-in Bard view described applying complete flag presets to the groups with a checked box. I checked HP → Pick, observed Apply become available, and cleared the draft without applying it. Quest exposed Pick, Pet pick and Sell. The publisher now derives disjoint group identities from native item type tuples and code families. The browser stages individual or whole-column choices, previews the exact matched and changed counts, and applies a reviewed draft against the same revision. API and publisher regressions cover stale revisions, missing flags, gameplay access, groups larger than the per-item selection limit, and preserving Quest storage and unrelated rules.

| Group | Reference count | Native count with Sroster’s mapping |
| --- | ---: | ---: |
| Armor | 8,818 | 7,917 |
| Weapons | 3,824 | 3,378 |
| HP | 9 | 6 |
| MP | 6 | 6 |
| Vigors | 5 | 5 |
| Universal | 8 | 6 |
| Purification | 5 | 5 |
| Elixirs | 265 | 233 |
| Materials | 821 | 821 |
| Elements | 60 | 60 |
| Tablets | 392 | 394 |
| Stones | 570 | 570 |
| Quest | 631 | 722 |

Counts are from the reference and read-only aggregates from the Bard’s native 18,068-row table. A matching count gives a check on group size. Exact reference item membership still needs comparison, including the differing Armor, Weapons, HP, Universal, Elixirs, Tablets and Quest counts. The final native pass must compare exact IDs, exercise a selected group and a whole-column draft on a disposable fixture, verify the active filter uses the new rules, and restore the original values. [EZ Filter API and mapping](docs/api.md#ez-filter-groups)

In the final pass, verify the v56 upgrade and a full Blade-sized upload without delaying other reports. Compare present and absent names, false versus unknown flags, combined filters, paging, empty and stale states, and fresh observations after a disposable native edit. Verify opt-out, account and installation changes, read-only friend access, open-view revocation and owner-only export. Use the same disposable fixture to prove exactly when phBot reloads a committed row before qualifying selected-item and EZ bulk writes.

#### Selected personal pick rule edits — 2026-12-01

A read-only Gorgonzola schema check confirmed the character’s WAL-mode personal database has an integer primary item ID, Boolean values for the original five rule columns, and no triggers on `pickfilter`. The Blade’s saved profile has a separate Boolean `Shared Pick Filter` switch. The existing Legion loot plugin uses a SQLite transaction on this same table. Sroster now offers reviewed patches of 1–100 item IDs through the UI and `edit_pick_rules`. The receipt confirms the committed rows and the next report refreshes the private catalog. The command requires separate publisher opt-in and a confirmed personal filter. Native refresh and the shared locale filter remain open. [Per-item rules API](docs/api.md#saved-per-item-pick-rules) · [Legion loot plugin](../lsro-legion/LegionOvernightLoot.py)

#### Drop, withdrawal and quantity rules — 2026-12-01

Read-only inspection found `drop_item`, `takestorage`, `takeguildstorage`, `take_quantity`, `quantity` and `sound` in both the Blade and Bard personal tables. All 36,136 sampled rows stored integer zero for the three flags and two quantities, and an empty string for sound. The signed-in reference showed the corresponding columns and separate editors for the two quantities. Both accepted 100,000 and disabled Apply at 100,001. The audit cancelled all drafts. The reference’s Gold results also included Golden Glow Changer, so the three gold currency IDs alone are insufficient to reproduce that category. [Native schema mapping](docs/api.md#saved-per-item-pick-rules)

The per-item editor and command now use the five native write fields and preserve omitted values. New quantity values accept whole numbers from 0 to 100,000, with larger supported saved values readable. Legacy tables and bounded catalog fallback may omit the extra fields. EZ presets continue to edit their original flags. Final checks cover a native save and reload with each new flag, independent use of zero and positive quantity, multi-row review and grant changes, and phBot’s actual drop, withdrawal and pickup behavior. API and publisher regressions are written. [phBot Pick Filter guide](https://guide.phbot.org/phbot/pick-filter)

In the final pass, exercise the v58 upgrade with a pending condition receipt and existing rule frame. Confirm an owner and both friend roles, all five flags, selection across pages, null flags, conflicts after a native edit and a busy SQLite writer. Verify only selected columns change and chat, unrelated rules, and other native tables stay unchanged. On a disposable profile compare the commit, reload and active pickup, sale and storage behavior, including how the Legion overlay behaves on a profile switch. Restore the prior rows. Qualify the shared filter, each EZ category, overlapping groups and the native refresh action independently.

#### Per-item pickup sounds — 2026-12-01

Both sampled personal Pick Filter tables expose `sound` as text and all observed values were empty. The reference offered Set Sound and Remove Sound and prompted for a WAV path on the phBot PC. Sroster offers operator-configured, content-verified WAV choices using opaque IDs and writes or clears the native string in the existing selected-rule transaction. Sound presence is visible under normal item-rule access. The available choices require fresh gameplay access for the matching profile. Final verification needs a populated native assignment, both assignment and removal over Sroster, reload and playback with phBot, and restoration of the original row. API and publisher regressions cover missing and changed files, raw path changes with unchanged presence, mixed flag and sound edits, exact readback and private choice visibility. [Pickup sound API](docs/api.md#per-item-pickup-sounds) · [phBot WAV API](https://plugins.phbot.org/phbot-api/misc)

#### Pick Filter sorting and selection — 2026-12-01

The personal grid sorts all fourteen columns using the private native catalog before paging. Its pointer, checkbox and keyboard controls select exact IDs, including inclusive ranges and all filtered results across pages. A row menu stages the existing flag, quantity and sound changes in the reviewed editor. Updated publishers can accept an explicit selection of up to 40,000 IDs in one native transaction. Earlier publishers retain the 100-ID limit. Search, category, rule filter and sort changes clear the current selection.

In the final pass, compare both sort directions, including zero, false and unavailable values, and exercise Ctrl or Command, Shift and Select All across pages. Open actions for a selected and an unselected row with pointer and keyboard. Confirm the reviewed IDs, save a disposable selection exceeding 100 items, and verify the active filter reload, equipped-item protection and SOX sale protection. Check a full Blade-sized selection, stale revision, restored grant, publisher downgrade and native rollback. Exact category and subcategory mappings and shared locale rules remain open. [Per-item rules API](docs/api.md#saved-per-item-pick-rules)

#### Pick Filter native category facets — 2026-12-01

The open reference's Bard catalog showed 18,068 items. The same-size phBot Data snapshot has `items.id`, `servername`, `name`, `tid1`–`tid3`, `rare` and `cash_item`. A read-only check on Gorgonzola confirmed the personal `pickfilter` identity, display names, item codes, types and rarity fields. It has no separate degree, gender or cash flag. phBot documents the three types and cash flag in `get_item`. The browser uses the matching private frame for category choices and results. The server evaluates the type and code mappings before sorting, paging, or returning an exact selection. Wearable degree and gender choices come from recognized codes in the frame. [Native phBot API](https://plugins.phbot.org/phbot-api/game-data) · [Category mappings](backend/src/pick_rules/facets.rs)

Reference and native checks matched Gold's four IDs (three `3/5/0` coins plus Golden Glow Changer), the nine HP rows (including three recovery kits), 1,332 CH Heavy and 240 Blade rows, and 90 CH Heavy rows at degree one with 45 for women. The native code and type combinations also match the reference counts for Trade Goods (44), Trade Suit (184), Forgotten World Teleport (22), Forgotten World Talisman (32), eight pet potions, and 12 Job quest rows. Two illustrated code mismatches need further evidence. The 1,205 reference Mall rows differ from the 1,191 native Mall-prefixed rows, and the native cash flag excludes the two Mall damage scrolls shown by the reference. The broad native armor and accessory assignments also overcount the 12,091 Wearable All results.

The other nested selectors have explicit type or code mappings and still need exact comparisons. Prioritize Wearable All, gender on avatars and trade suits, the difference between Alchemy and EZ membership, Pet and Event boundaries, Quest All, Other and Mall. Check additional locales and missing codes, valid zero-result categories, invalid facet requests, the no-category view, default Trade and Forgotten World subcategories, filter changes with an open review, and ID-stable Shift and Select All under active filters. Shared native filter access remains open. [Pick Filter API](docs/api.md#saved-per-item-pick-rules)

#### Locale-wide Pick Filter — 2026-12-01

The reference exposes the Boolean **Use shared pick filter (locale based)**. Gorgonzola had 21 owned profiles with the setting explicitly off and four without it. A read-only schema query found no separate `pickfilter` table in the other `.db3` files at the phBot installation root or directly under `Config` and `Data`. The published phBot API describes the configuration directory, profile path and numeric character locale. It does not give a shared filter path. The existing phBot build's shared database name and format remain unverified. [phBot config API](https://plugins.phbot.org/phbot-api/config) · [phBot character locale](https://plugins.phbot.org/phbot-api/character#get_character_data)

The publisher now distinguishes personal, confirmed shared, and unconfirmed modes. An owner can map the actual local SQLite source by native locale once verified. A confirmed shared mode with no source returns unavailable and clears any personal-frame fallback. The API binds shared frames, saves, previews and receipts to their source and requires ownership of both the target and installation. An explicit local `edit` opt-in enables changed rows and EZ updates for the owner's shared filter. The browser names the shared effect before saving. Schema v75 adds the persisted source and defaults existing frames to personal. [Shared filter API](docs/api.md#locale-wide-pick-filter)

In final verification, open a disposable phBot profile with shared filtering enabled and identify the file and schema from its actual reads or saved output. Map that file and compare it with the browser results. Use a second disposable character on the same locale to verify native reload, shared effects, a competing save and restoration. Compare another locale, a missing mapping, an unconfirmed switch, installation ownership change, read-only and gameplay friends, export and live revocation. Confirm a previously reviewed draft cannot cross modes, an older publisher still works with personal rules, and a v74 upgrade preserves existing scope, command ordering and receipts.

#### Saved training conditions and execution switch — 2026-12-01

The reference’s Training area dialog offered Level, Time, Not Attacked and Script Finished and a target area. Three of 25 owned profiles had 54 training rules. Every sampled rule used `Loop.Conditions` with integer `Type` 0, an exact `Name` in `Loop.Script`, and a numeric string `Value` between 7 and 119. Sroster projects level rules, preserves other native entries, and uses reviewed add, replace, remove and clear operations with a distinct saved revision. Schema v58 adds the frame columns and command. The editor accepts levels 1–255, the receiver’s supported character level range. The standalone builder displayed an all-of predicate group and ordered actions. None of the 25 sampled profiles contained a populated top-level `Conditions` list. Its separate `Loop.ConditionExecuteDuringScript` switch is mapped through the existing Training settings API. [Training conditions API](docs/api.md#saved-training-conditions) · [phBot Training Area guide](https://guide.phbot.org/phbot/training-area#conditions) · [phBot standalone Conditions guide](https://guide.phbot.org/phbot/conditions)

In the final pass, verify the v57 upgrade preserves saved areas, pick-rule frames and command receipts. Exercise the first rule, repeated level targets, overlapping levels, edits and clear on a disposable profile. Compare exact level boundaries, changed target names, preserved rule order, a native edit during review and an unsupported row with private values. Confirm the original profile returns after editing and the native area transition occurs for a matching condition. Qualify the three other Training Condition encodings and the standalone predicate/action format with disposable phBot saves, then compare the script switch with that builder’s native execution.

#### Protection scrolls, miscellaneous controls and targeting switches — 2026-12-01

The signed-in reference showed 16 scroll types, two timing switches, Enable all and Disable all, 11 miscellaneous switches with a separate 0–1000 death limit, and two Monster Preferences switches. A metadata-only read matched those controls to saved fields in `Scrolls`, `Town`, `Skills`, `Loop`, `Monster Priority` and the profile root. The native `Scrolls.Premium` Boolean is offered individually. The review stages the observed scroll types together. Equipped-only repair edits the same saved field as Town. Sroster now projects 154 Protection fields. The ordered Monster Preferences list was empty in all 25 sampled owned profiles. [Field catalog](backend/src/protection-fields.json) · [Protection API](docs/api.md#saved-protection-settings) · [phBot Protection guide](https://guide.phbot.org/phbot/protection)

In the final pass, compare reference bulk scope and check one reviewed bulk save that preserves timing and premium settings and omits unavailable fields. Verify the death count at 0 and 1000, exact readback of miscellaneous settings, stale reviews from both Town and Protection, and an older publisher’s partial frame. Use disposable native fixtures for target selection, scroll timing, SilkroadR-only effects and the populated monster preference list.

#### Saved return clocks and recovery settings — 2026-12-01

The signed-in Return panel showed a daily clock, a separate UTC clock and seven weekday controls for Styria, a 0–100,000 minute resurrection wait, a 0–86,400 second resurrection-scroll delay and the broken-primary-weapon switch. A read-only check of the Blade’s saved data confirmed `Town.Return.ReturnAtTime` and `ReturnStyriaTimeUTC` in `HH:mm`, four fields in `Auto Resurrect` and `Town.Switch Primary Weapon`. Sroster now projects and edits those seven fields through its existing reviewed Protection command, bringing the catalog to 161 fields. The 21 owned profile files with a saved `ReturnStyriaDaysUTC` value all had zero. The Styria weekdays stay open until a disposable native profile establishes the meaning of each bit. [Protection API](docs/api.md#saved-protection-settings) · [phBot Return guide](https://guide.phbot.org/phbot/protection#return)

In the final pass, compare both clocks at midnight and 23:59 through the browser, API and saved native profile. Check exact UTC readback for Styria and confirm the daily clock’s behavior on the host. Change a wait or delay independently of its switch and verify the observed bounds, one combined edit, an older partial publisher and a native edit before the save. Restore the disposable profile after checking return, scroll use and weapon change events. Save each Styria day by itself, then a multi-day and an empty selection, to qualify the native mask before exposing weekday edits.

#### Profile backup restore — 2026-12-01

The signed-in reference showed three Blade backup choices from `Config/Backup`. A read-only Gorgonzola check confirmed 18 dated named-profile files using `<server>_<character>.<profile>_YYYY-MM-DD.json` and two default-profile files using `<server>_<character>_YYYY-MM-DD.json` across the six owned characters. Sroster lists eligible backups by source and date and requires a separate restore opt-in. The review explicitly names the active destination. The same-character restore command keeps raw contents on the host, checks the source and the full destination revision again during handoff, saves a local rollback copy and confirms exact readback. Schema v60 adds the command. [Profile restore API](docs/api.md#profile-backup-restore)

In the final pass, verify the v59 upgrade preserves the existing Pick Filter receipt and game-account scope. Check a named and default backup, an empty catalog, a removed or modified backup, an older profile version, a native destination edit, overlapping saves and loss of gameplay access. Restore on a disposable active profile, confirm phBot reloads that destination, verify other profiles stay unchanged and exercise the rollback copy after a simulated interruption. The reference identifies daily copies but its help does not specify the destination for a backup from a different profile. Verify that behavior separately. Sroster shows both names and restores to the active destination.

#### Saved Town Buy catalog and rule edits — 2026-12-01

The signed-in reference showed Item, Level, Quantity, From lvl, Once, Buy and ID, with 0–100,000 exposed for both numeric inputs. A read-only Gorgonzola check found 2,308 rows and no triggers in the Blade’s character-wide `town` table. Every row matched its item level by ID and code. Four rows lacked a name or code and 505 display names occurred more than once. Sroster uses the saved catalog, handles unknown fields, searches exact ID or text, and saves independent quantity, activation level and Boolean changes for one selected item. The existing nearby NPC view retains merchant, slot and page. Schema v61 adds the private catalog and its command. [Town Buy API](docs/api.md#saved-town-buy-rules) · [phBot Town guide](https://guide.phbot.org/phbot/town)

In the final pass, verify the v60 upgrade preserves the restore receipt, command order and game-account scope. Compare the full catalog with the installed phBot version, including duplicate names, unknown labels, disabled rules and a character away from town. Check both friend roles, one checked item by exact ID, independent flags and numeric bounds, a conflicting native writer and an unrelated table. After a disposable save, determine when phBot reloads the updated rule and verify buying on the town loop, the minimum level and the meaning of Buy once. Restore prior fields. Verify the catalog separately from the NPC goods sample and from any future realm-wide merchant browser.

#### Saved town-loop options — 2026-12-01

The signed-in Options tab showed ten switches and three counters. The Blade’s saved profile carries their exact fields in `Town` and `Loop`. The reference exposes 0–100 for guild storage retries and walk coordinate variation and 0–200 for the ignored-slot count. Sroster adds the 13 fields to the existing Town editor, bringing its catalog to 23. The variation and slot counters retain their own enable switches. [Town field catalog](backend/src/town-fields.json) · [Town API](docs/api.md#town-settings-and-nearby-goods) · [phBot Town guide](https://guide.phbot.org/phbot/town)

In the final pass, patch a counter independently of its switch, then compare a multi-section edit through the API, browser and native profile. Check bounds, an older publisher, stale reviews from Training and Protection for fields that share the same file, and the separate per-item shopping rules. Use disposable fixtures to check skipped and retried guild storage, excess supplies, ignored slots and smart routing.

#### Saved training collision, options and script controls — 2026-12-01

The signed-in Collision, Options and Script panels exposed eight, 21 and 14 fields respectively, including dependent counters and delays. A read-only Gorgonzola check matched them to `Loop`, `Town` and `AutoPotions` and confirmed the saved timings use the values shown in the UI. The walk delay uses milliseconds. The backtrack and return delays use seconds. Sroster maps all 43 fields and the existing Conditions switch through the same reviewed Training command. The retreat threshold preserves decimals, and the independent Pandora target uses a whole-number count. [Training field catalog](backend/src/training-fields.json) · [Training API](docs/api.md#saved-training-areas-and-settings) · [phBot Training Area guide](https://guide.phbot.org/phbot/training-area)

In the final pass, compare one patch spanning the three sections, exact fractional MP readback and both time units. Cover zero, the inclusive maximum, an older profile with omitted fields, a changed grant and a concurrent Town edit to the shared script switch. Exercise supported and unavailable navmesh, distinct travel exclusions, controlled equipment and consumable choices, and both stuck-script actions. Preserve the training area geometry, saved paths, Flowers slots and unrelated potion settings during writes.

#### Saved training flowers — 2026-12-01

The signed-in Flowers panel showed the master switch, five ordered slots, six item choices and spot controls. A read-only sample of 25 Gorgonzola profiles found `Town.SummonFlower` and 21 profiles with all five `Town."Flower Slots"` entries. Every sampled slot had `Enabled=false`, an empty `Item`, and a zero `Region`, `X` and `Y`. The installed game catalog maps the five named flowers to `ITEM_ETC_SUMMON_FLOWER_01` through `05`. Sroster uses those codes in the native `Item` field. A filled native slot is still needed to confirm the encoding.

The separate `training_flowers` opt-in enables a reviewed patch of the master switch and individual slots. The character panel offers typed regions and coordinates, the current position, map placement and drag, and explicit spot removal. The API binds edits to the matching account, installation, profile and revision. The publisher preserves untouched fields and provides a native readback receipt. [Training flowers API](docs/api.md#saved-training-flowers) · [Training settings inventory](FEATURES.md#character-page-layout-and-nested-controls)

In final verification, exercise the v61 upgrade, all five native item choices, spot set and clear, a signed cave region, unavailable legacy slots and unrelated native fields. Compare owner and friend permissions, assignment to another reporter, map placement by pointer and touch, manual inputs, stale drafts and profile reload. On a disposable Blade profile, fill a slot through phBot to confirm the native item and position encodings, then compare the stored result and observe an actual summon before restoring the original configuration.

#### Saved training area names and removal — 2026-12-01

A read-only Gorgonzola scan found 71 areas across 17 owned profiles with saved training lists. All had one enabled area. There were 54 saved level rules with exact targets, an integer `Type` of 0 and a string `Value`. Of these, 53 targeted inactive areas. The scan found no other exact references to the saved names in those profiles. The signed-in Training area menu from the previous pass exposes Rename, Delete and Copy coordinates. Delete was disabled for the live active sole area. [Training area browser evidence](FEATURES.md#signed-in-read-only-follow-up--2026-12-01) · [phBot training areas](https://guide.phbot.org/phbot/training-area#trainingarea)

Sroster adds reviewed Rename and Delete under the existing `training_area_edit` opt-in, plus Copy coordinates for readers. A rename keeps geometry and activation and retargets recognized level rules. An inactive area with linked rules can be deleted with explicit confirmation of their removal. A possible native reference with an unverified encoding blocks the operation. The revision includes the saved rule state, and the done receipt requires native readback after the profile reload. [Area API](docs/api.md#saved-training-areas-and-settings)

During final verification, rename an enabled area and an inactive polygonal area on a disposable Blade profile. Compare area order, current area, paths and surviving rules after readback. Delete an inactive area with and without linked levels. Confirm denial for an active or sole area, an opaque rule, a stale native writer and a change to the active area after enqueue. Compare the clipboard and manual copy paths, old publisher behavior and both friend roles. Restore the prior profile from its backup.

#### Walk scripts on saved training areas — 2026-12-01

All 71 sampled native areas stored `Path` as an empty string. Twelve had inline scripts in `Data`. Their 1,722 entries were single-line strings with 1,620 three-coordinate `walk` commands, 68 one-argument `wait` commands and 34 two-argument `teleport` commands. The native plugin API also documents file paths for the active area. Sroster uses the observed inline format for saved-area library assignments. Clearing an assignment clears both sources through the existing backup and profile reload. Reads report assignment presence without disclosing native paths or commands. [Native script guide](https://guide.phbot.org/phbot/training-area#trainingarea) · [Sroster script contract](docs/api.md#assign-a-saved-walk-script)

In final verification, assign a disposable library script to an inactive area and confirm the active camp, geometry and rules survive the reload. Activate that area separately and verify the actual walk, wait and teleport behavior. Check supported world, cave and section coordinate forms, independent script opt-in, revoked access, stale revisions, clearing a path-backed and an inline script, and the older active-area delivery. Restore the original configuration.

#### PC-local walk script picker — 2026-12-01

Gorgonzola had no `Scripts`, `WalkScripts` or `Config/Scripts` directory. The compatible-looking files inside the installation were in `Town` and `Data/cache`. The native guide allows players to choose where to save their own walk scripts. Sroster exposes explicitly named files from each reporter’s publisher config. The selection ID binds the profile, session, configured label, file path and content. The receiver stores the menu in schema v63 and gives it to current gameplay principals. The publisher opens the selected file locally, rechecks it during the guarded write and stores its path as the area’s native script source. [Native guide](https://guide.phbot.org/phbot/training-area#trainingarea) · [Local picker contract](docs/api.md#assign-a-saved-walk-script)

In final verification, use author-owned PC-local fixtures to check the v62 upgrade, empty and populated lists, gameplay versus read-only access, separate reporter scopes, queue cancellation after disappearance, and an edit between claim and the profile save. Check the Windows parser for the offered text encodings, phBot execution after reload, clearing the link while retaining the file, and whether a later local file edit is honored by phBot on activation. Compare a local file and a library choice for the same area, then restore the original configuration.

#### Training walk scripts from saved areas — 2026-12-01

A read-only scan of 43 owned configurations and backups found 84 training areas, no populated polygons, and 54 Level conditions. It found zero populated standalone conditions. Earlier inspection found compatible inline walk scripts in 12 saved areas, with ordered `walk`, `wait` and `teleport` commands. The native Training Area guide documents linked walk files and the `set_training_script` path API. The picker now derives choices from compatible saved assignments under the current profile and labels them with exact native area names. Schema v77 stores the opaque catalog separately from operator-configured file choices. A reviewed assignment copies the source area’s inline data or links its validated absolute file. Mixed and relative native paths still need evidence of phBot’s resolution rules. The source text and path remain local. [phBot Training Area guide](https://guide.phbot.org/phbot/training-area) · [Saved script API](docs/api.md#assign-a-saved-walk-script)

In final verification, check the v76 upgrade, a populated native inline source and an absolute linked file, active and inactive destinations, read and gameplay friends, an unavailable source format, self-copy, source removal, and a file modified after review. Confirm the source area, current camp, destination geometry and conditions survive the save. Activate a disposable destination, compare native playback, and restore the original assignments.

#### Selected training area map and current position — 2026-12-01

In the signed-in reference, Get current’s tooltip describes moving the active area to the character or creating one there when none is active. The button’s title and the independent Show on the map control were observed without submitting a change. Sroster offers the same entry points with a reviewed position snapshot and prefilled, editable 50-unit radii for a new area. Its map reads saved geometry separately from the character’s current location and groups fresh, same-region monster sightings by name and available level. The read-only Legion game database inspected on Gorgonzola contains monster identities and levels, quest locations and region bounds. It contains no general monster spawn-coordinate table. [Reference UI inventory](FEATURES.md#character-page-layout-and-nested-controls) · [Area map contract](docs/api.md#saved-training-area-map) · [phBot monster data](https://plugins.phbot.org/phbot-api/game-data)

Verify map selection without activation, circle boundaries, pickup overlap, absent and empty samples, unknown levels, stale reports, narrow layouts, and hover, keyboard and touch highlighting. Compare same-region and off-region selections, then use a disposable active and inactive camp to verify both position shortcuts and restore the originals. Polygon geometry still needs a populated native fixture. [Monster location implementation](#training-monster-locations--2026-12-01)

The saved area map draws the imported 2D tiles using the selected phBot profile entry’s coordinates and optional height. A cave camp loads its own floor while the character remains outdoors. Each image read rechecks the current profile, game account, installation and character grant. In the final pass compare an off-region camp, two heights in the same region, a missing height and an unconfigured asset catalog. Switch or revoke the profile or grant while the map is open, and check alignment of the terrain and area rings at each zoom. [Saved area map API](docs/api.md#saved-training-area-map) · [phBot training area metadata](https://plugins.phbot.org/phbot-api/training-area#get_training_area)

Saved area terrain, the character pin and nearby counts now share the calibrated floor bands. The phBot nearby-monster examples provide planar coordinates and omit height. The publisher uses each sighting’s own height when the native data supplies it. Same-region sightings with missing or unresolved heights get a separate count when the reporter is on a known selected floor. With no configured band for the region, sightings still group by native region. Verify with stacked cave floors at the same X and Y, a height at each band edge, a shared tile band, overlapping calibration, a missing or stale reporter and an unavailable monster layer. [Native terrain contract](docs/api.md#private-2d-terrain) · [phBot nearby monsters](https://plugins.phbot.org/phbot-api/monsters)

The nearby species list uses the native model and level, with a name-and-level group for reports without a model. Highlighting uses the same identity as the counts. The list shows model IDs when rows share a display label. Verify two models with the same reported name, a renamed sighting of one model, a legacy sighting without a model and a highlighted group that disappears on refresh. [Species response](docs/api.md#saved-training-area-map)

The saved training map now offers nearby sightings and server spawn locations as separate layers when native spawn data matches its server and locale. The spawn layer uses the saved position even when the character is offline. In the final pass, compare two adjoining outdoor sections, a stacked cave, an unresolved floor, an empty catalog and a dense camp with more than 128 points. Verify the total and in-radius counts, native-model highlighting, source switching and revocation while open. [Area map overlay contract](docs/api.md#saved-training-area-map)

#### Training monster locations — 2026-12-01

The native phBot Data snapshot contains the monster model, localized name and level without general spawn coordinates. The greatest number of `MOB_` models at one level in the sampled Legion catalog was 137. phBot’s nearby-monster API provides a game model and live coordinates. The publisher now includes the native model in its scoped map frame and the receiver retains the most recent actual point for each model and location cell. Schema v76 adds this bounded private index. The picker follows level, model and observed location, then hands the coordinates to the existing reviewed circular-area editor. It keeps distinct models with the same name and labels positions as sightings. Authoritative spawn coverage and the reference’s populated area matching remain open. [phBot nearby monsters](https://plugins.phbot.org/phbot-api/monsters) · [Locations API](docs/api.md#training-monster-locations)

In final verification, upgrade from v75, confirm a real report with model metadata across reconnect and region changes, and compare the behavior for native empty and unavailable layers. Use multiple reporter scopes on the same server, a different server, two identical display names and a grant revoked while the picker is open. Check coordinate and age paging, location expiry, same-region saved height, cross-region manual height, no mutation on cancellation, profile changes and the exact native round trip on the disposable Blade. Compare a populated reference and investigate a source for authoritative spawns where its matches extend beyond observed locations.

Schema v109 preserves existing observations and adds a cave-height key to the location index. The picker resolves stored heights through the current server’s calibrated altitude bands, retaining the latest sighting within each band and keeping uncalibrated elevations distinct. Cave choices display the reported Z, and a missing Z opens the draft with a blank height field. Verify the v108 upgrade, two floors at the same X and Y, a later report on one floor, a missing height, revised calibration, paging, retention and grant revocation. [Location picker API](docs/api.md#training-monster-locations)

The picker accepts an optional exact-server spawn catalog prepared from an authorized vSRO nest export. The importer joins native nest positions to IDs and names from the matching phBot Data database. The private API checks the game locale and separates imported spawn points from live sightings. In final verification import a qualified field nest and a cave nest, compare both positions with phBot, then check missing and empty data, invalid model joins, game locale changes, source switching, paging and current grants. An authorized matching Legion nest export is still needed to compare populated spawn choices with SROverseer. [Native spawn catalog contract](docs/api.md#native-monster-spawn-catalog)

#### Training row activation and pasted coordinates — 2026-12-01

The existing live training-area selection is available through each supported saved row’s Enable action. Review binds the selected character, exact current camp, profile and live revision, with no command queued for the active row. The coordinate draft accepts the three forms recorded in the reference. Outdoor pairs use the same sector grid as route previews. Cave input requires a region, accepts the signed native form and shows its unsigned equivalent in the draft. Omitted height preserves the saved Z, or fills zero when the legacy row has no height. [Training area controls](docs/api.md#saved-training-area-map) · [Native training-position API](https://plugins.phbot.org/phbot-api/training-area#set_training_position)

In the final pass, compare a negative outdoor sector boundary through both coordinate preview and phBot, along with signed cave IDs and an older profile with no height. Verify that preview alone creates no command, then confirm save and reread for a disposable circular camp. Compare per-row Enable with the existing selector when the current area changes during review and check that selecting a row for the map leaves the camp unchanged. Restore the original camp after the native check.

#### Saved Union party policies — 2026-12-01

The read-only sample of 25 owned Gorgonzola profiles found `Union Party` in 21. The section held two Booleans, two empty arrays, and integer `UnionPartyType` set to `0` in every sampled profile. The signed-in Blade panel showed the corresponding default distribution and five alternatives. The official guide confirms the policies and independent lists. Its plugin API documents the regular party. Sroster reads invitation values from the current profile, uses the existing Party opt-in and accepts reviewed changes to the two switches and lists. It shows the one observed distribution as read-only and preserves the native value. Legacy omissions stay unavailable. [API mapping](docs/api.md#union-party) · [Native guide](https://guide.phbot.org/phbot/union-party) · [Party plugin API](https://plugins.phbot.org/phbot-api/party)

Use disposable profiles to qualify populated list shape, anchored additions, existing regex retention and removal, both switches, and round-trip native readback without affecting ordinary Party. Compare owner, read and gameplay grants and test revocation while a save is queued. Verify the Full and Simple navigation paths and unavailable values on an older profile. Determine additional distribution ordinals and which choices each supported reporter can supply before offering distribution edits. The live union roster and membership actions remain open pending a verified native source.

#### Saved Party Matching and invitation policies — 2026-12-01

A read-only metadata sample of 21 owned phBot profiles confirmed `MatchingTitle`, `Matching Join Title`, `matchingStartLvl`, `matchingEndLvl`, `DoNotRemoveMatching`, `Accept Delay`, `LeaveIfLeaderNotInList` and `LeaveIfLeaderIsInTrainingArea`. It reported kinds and lengths for strings and never returned their contents. All sampled profiles used levels 1–140 and a zero-second delay. The signed-in Matching panel limited both title inputs to 64 UTF-16 code units. Sroster now reads those values from the active profile and applies the existing revision-scoped Party write. The receiver and publisher validate the merged level pair, and switching the leave policy changes only its two saved flags. [phBot Party guide](https://guide.phbot.org/phbot/party) · [Party API](docs/api.md#saved-party-settings)

During final verification, use a disposable profile to save different titles, a cleared join title, an equal-bound level range, the maximum accepted delay and both leave modes. Check partial and reversed level edits, missing bounds, UTF-16 limits and control characters, read and gameplay grants, stale revisions, and legacy profiles. Compare readback, matching results and live leave behavior. [Additional Party switches](#saved-summon-and-matching-switches--2026-12-01)

#### Saved Taxi Options — 2026-12-01

A read-only metadata check found all nine Taxi Options fields across 21 owned Gorgonzola profiles. The native `Taxi` section held the hourly rate, expiry and addition switches, the blacklist switch and threshold, and an empty blacklist array. `Party` held the two message strings and the kick delay. The signed-in reference stacked Settings, Messages and Blacklist at 1305×1224 CSS px, exposed both message limits at 200 UTF-16 code units and left the blacklist threshold editable with automatic blacklisting off. Sroster uses the reported profile values and the reviewed Party save for all nine fields. [Taxi Options contract](docs/api.md#taxi-options) · [phBot Taxi guide](https://guide.phbot.org/phbot/party#taxi)

Use a disposable profile to verify a populated blacklist’s native representation, boundary prices including a value beyond 32-bit range, a zero and maximum kick threshold, independent switches, both `%0` substitutions and a changed delay. Check combined edits across both native sections, that a newer profile revision rejects a stale save, and that read-only access cannot submit edits. Compare keyboard and phone layout and verify that editing Taxi Options leaves the passenger roster and other Party settings intact.

#### Guild invitations and roster locations — 2026-12-01

The read-only Gorgonzola profile scan found `Guild.Invite All`, `Guild.Invite All Level`, `Guild.Accept All` and `Guild.Decline All` in 21 of 25 owned profiles. The three Booleans were off and the signed integer level was 0. On the signed-in Bard’s Guild page the main agent found the same three switches and a level text field reading 0. The table showed Master and Member types, with dashes for Location. The agent restored the original browser page without saving a change. Sroster now reads and writes the four observed settings through the reviewed profile flow. It resolves online member locations through the documented native region lookup. Schema v86 adds the Guild settings frame and command. [Guild API](docs/api.md#guild-roster-and-invitations) · [phBot Guild guide](https://guide.phbot.org/phbot/guild)

In the final pass verify the v85 upgrade and prior Academy receipts, account bindings and settings frames. Try each invitation switch independently, the zero threshold, a near-threshold level, stale profile and revoked grants. Verify a named outdoor region, a signed cave region, unknown and offline locations, and older frames without a zone. Compare actual invitation handling on a disposable profile. Verify the manual flow separately. [Manual invitation checks](#guild-invitation-authority-and-manual-invites--2026-12-01)

#### Native Guild member roles — 2026-12-01

The Bard’s reference Guild table showed Master and Member. The documented phBot guild-union reader supplies the guild name and named master. Sroster derives the Type column at read time when that guild name exactly matches the character’s bound guild and the named master is in the same native roster. Missing or incomplete matches show a dash. This also works on previously stored frames that contain both observations. The raw authority flags remain visible separately. Guilds whose own union row is absent still need a qualified native source for the master’s identity. [Reference table](FEATURES.md#character-page-layout-and-nested-controls) · [phBot Guild API](https://plugins.phbot.org/phbot-api/guild) · [Guild roster contract](docs/api.md#guild-roster-and-invitations)

During the final pass compare the Bard’s exact roles to phBot and the reference on the same guild state. Check guilds with and without a union, an offline master, an allied guild whose master also appears by name, an incomplete roster, and a changed guild or login. Verify the API rejects uploaded role labels, retains numeric flags, and hides the data after a grant ends. Check the new Type column at desktop and phone widths and keep GP donation and membership actions in their own native verification cases.

#### Guild point donations — 2026-12-01

The reference exposed Donate GP. Native vSRO sends the reviewed SP as an unsigned word, with an amount-bearing success or a failure code. Sroster exposes one opt-in donation for a current member, scoped to Social and Use items access and the exact guild, native member observation, and login. Schema v102 adds the single-target command and preserves old receipts and account bindings. [Donation API](docs/api.md#donate-guild-points)

Verify v101 migration and spend only against a simulator fixture during final verification. Compare exact SP amount and guild on both review screens, the game’s credited GP, a rejected amount, a missing acknowledgement and simultaneous local input. Include exact request retries and a replay using a different request UUID, changing SP and guild before dispatch, account and login changes, and revoked Social access before claim. Verify the receipt on desktop and phone. Compare the production publisher capability read without spending SP on Gorgonzola.

#### Guild invitation authority and manual invites — 2026-12-01

The reference showed a current-member invitation qualification in Guild. phBot documents the current roster’s numeric authority and the nearby Players list’s Guild Invite action. The vSRO invitation handler requires bit `0x01` of the character’s native member authority and targets a spawned UID. Sroster renders the reported qualification and offers opt-in manual invitations in Guild and Players. The native party reader supplements the nearby list with confirmed nearby spawns when the documented Players reader is unavailable or incomplete. Schema v103 adds the invitation action and preserves earlier command receipts. [Reference Guild and Players](FEATURES.md#character-page-layout-and-nested-controls) · [Manual invitation API](docs/api.md#invite-a-guild-member)

During final verification, upgrade v102 and check the earlier donation receipt and its account. Use a disposable vSRO simulator with nearby player records, party-only spawns, no usable player source, a known empty list, duplicate names and conflicting IDs. Verify each authority state, a master mask, the auto-invitation switch, target respawn, guild or login change, a stale frame and exact request replay. Check that a read-only grant receives no control, a current Social grant can confirm one invitation, and revocation before claim or account change before acknowledgement blocks it. Compare a target joining, an unrelated member joining, native rejection, expiry and a competing local invite. Check both browser entry points and anonymous visibility. Qualify `get_players()` on Gorgonzola’s build by reading available nearby players and authority during final verification.

#### Guild member authority dialog — 2026-12-01

In the signed-in Blade’s Guild, the row context menu contained one item, **Edit authority…**. Opening it for the Blade and the guild master displayed Join, Withdraw, Union, Storage and Notice in that order. All were checked and disabled in both dialogs. The help said the game reserved permission changes for the guild master and the phBot plugin API lacked the operation. The dialogs offered Close and the prior page was restored. Sroster uses a member-name action and row context menu to present the same five native flag readings as a read-only dialog. The API decodes masks from the same vSRO social observation and preserves the raw mask. [Guild API](docs/api.md#guild-roster-and-invitations) · [phBot Guild roster](https://plugins.phbot.org/phbot-api/guild) · [vSRO Guild permissions](https://github.com/TheOpenSRO/OpenSRO/blob/3b2bd7207a4b0c00cae328dde9fea5a01c65c5de/docs/protocol/guild.md)

During final verification, compare a member with mixed bits, a member with all bits clear, the master, and a higher unknown bit against phBot. Check older and unsupported reports, missing guild and mask, a report update while the dialog is open, guild change and revocation for an already-open friend view. Verify keyboard focus returns to the selected member, desktop context menu and phone name controls open the same reading, and anonymous visitors cannot retrieve the social frame.

#### Academy member roles and notice — 2026-12-01

The signed-in reference audit reached Academy with no members. phBot’s guide confirms a roster and a read-only Notice View, and its plugin reader provides native member names, type codes and the academy ID. The verified vSRO member layout identifies Guardian, Assistant guardian and Apprentice as native class bytes 0–2. Its CampInfo and notice-change push supply the notice title and body. Sroster projects those fields for the exact reporter’s current academy and omits native member and academy IDs. Unknown classes keep their raw type. [Academy roster API](docs/api.md#academy-roster-and-notice) · [Reference Academy options](FEATURES.md#character-page-layout-and-nested-controls)

During final verification, compare each phBot `type` with the populated reference roles and native client. Check one older publisher, an unknown code and a supported locale with an observed empty academy. Use a disposable academy to compare the initial, blank, updated and line-wrapped notice, including non-ASCII text in the native encoding, and a plugin reload while already joined. Check malformed packets, login and academy changes, a reporter missing from the roster and revocation while the notice is open. Verify owners and read-only friends can view the same report and anonymous visitors cannot read it.

#### Saved Academy options and matching — 2026-12-01

The signed-in Blade’s Options tab explains that **Show academy invites** is a local phBot control whose state is absent from the saved profile. The reference provides guidance for changing it in phBot. The audit returned to the original page without applying a setting. [Reference Academy controls](FEATURES.md#character-page-layout-and-nested-controls)

A read-only scan of 25 owned Gorgonzola profiles found the same 20 Academy keys in 21. The sampled profiles selected accept all, invite all and Apprentice, with independent automation switches off and graduate level 40. All 21 shared invite lists were empty. The metadata scan returned field types and switch values and kept password and title text on the PC. The official guide confirms the independent invite and matching controls. The signed-in Bard reference set a 64-code-unit limit on all three Matching text fields. The main agent restored the prior view after reading the bounds. Sroster maps the three native Boolean pairs and exposes the 15 editable settings plus two read-only statuses in Social → Academy. Schema v85 adds a scoped Academy frame and reviewed command. [Academy API](docs/api.md#saved-academy-settings) · [phBot Academy guide](https://guide.phbot.org/phbot/academy)

Verify the v84 upgrade preserves scheduled and standalone receipts and their accounts. Use a disposable profile to test both invitation modes and matching roles, graduate level bounds, each title and target, missing and conflicting flags, a private password removed before dispatch, unchanged native list entries and unrelated settings after reload. Compare owner and friend roles, stale revisions, queued revocation, export and anonymous scope. Qualify a populated native invite list. Verify the separate native roster roles and notice against a populated academy. Use phBot for live invite inspection, listing and join by number. [Academy roster acceptance](#academy-member-roles-and-notice--2026-12-01)

#### Saved summon and matching switches — 2026-12-01

Read-only metadata from 21 owned Gorgonzola phBot profiles confirmed `Party.PartySelectOnSpawn`, `Party.Block Players`, `Party.Accept FGW`, and `Party.Require Password` as Booleans. The three non-secret switches were false in the sampled profiles. The matching password field was identified by type alone. The reference browser confirmed the three switch labels and the separate password toggle and text field. The Sroster Party editor now shows all four switches. The publisher reports matching password presence without its value. Enabling the requirement needs an existing password in the active phBot profile. [Contract](docs/api.md#saved-party-settings) · [phBot Party guide](https://guide.phbot.org/phbot/party)

For the final pass, compare scope on two reporters sharing a PC, the matching block rule and its twenty-player limit, and on/off summon acceptance with an eligible fixture. Test enabling and disabling the password requirement with populated, blank and legacy profiles. Remove the password locally between queue and claim and between claim and the profile edit. Verify the raw value stays out of reports, logs, command history, and export. Check legacy missing switches, current friend access, and the compact layout. Remote write-only entry of the matching password remains open.

#### Saved Party type — 2026-12-01

Both native Legion Direct Parties use `Party.PartyInviteType` value `3`, and their operating notes identify the setting as sharing experience and items. The signed-in audit recorded four choices and saw both shares selected. The documented `get_party()` API supplies member observations. Sroster reads the selected type from the active native profile, and Party Options and the API show the confirmed vSRO value as read-only. Other integer values show as unrecognized. Profiles without an integer type and older publishers leave the field unavailable. [Audited choices](FEATURES.md#character-page-layout-and-nested-controls) · [Legion Direct Parties](../lsro-legion/Direct-Parties/README.md) · [phBot Party API](https://plugins.phbot.org/phbot-api/party) · [Sroster Party settings](docs/api.md#saved-party-settings)

With a disposable vSRO profile, compare all four native selections to the saved integer. Verify the confirmed label, unknown locales and values, a legacy profile, private reads by both friend roles, and command rejection for this field. Edit Allow other party members to invite players separately and compare the raw Party type before and after. Enable distribution edits only after confirming the remaining values and native behavior.

#### Saved Attack Pet and Fellow settings — 2026-12-01

Read-only metadata from 21 owned Gorgonzola profiles confirmed all 17 keys for the browser controls in `Attack Pet` and `Fellow Pet`. `FellowPetSPRecall` lives under `Attack Pet`, and the other three Fellow switches use `Fellow Pet`. The signed-in reference showed the eleven Attack Pet switches, two numeric inputs and four Fellow switches even with no pet summoned. Summon and revival subcontrols stayed available with their parent switches off. Sroster keeps the saved editor available alongside the live pet observations and uses independent edits with the `pet` opt-in. Schema v64 adds the pet frame and `set_pet` command. [Field catalog](backend/src/pet-fields.json) · [Pet settings API](docs/api.md#saved-pet-settings) · [phBot Pet guide](https://guide.phbot.org/phbot/pet)

Verify the v63 upgrade with an existing command receipt, original account linkage, and current training scripts. On a disposable pet profile, verify both tabs, missing and legacy values, read and gameplay grants, queued edits after grant or profile changes, owner export and independent saved reads during live pet disappearance. Round-trip the two numeric boundaries and conditional summon, potions, revival, return, recall and protection behavior. Compare both fellow skill modes, growth potion and SP recall, including clientless and town restrictions. Use a summoned fixture to check whether the reference exposes a live unsummon action. [phBot pet observation API](https://plugins.phbot.org/phbot-api/pets)

#### Saved Quest Options — 2026-12-01

Read-only metadata from 21 owned Gorgonzola profiles confirmed the eight Booleans and the integer above-level limit in `Loop`. The signed-in Quest Options form showed a limit of 5 with above-level retrieval on and seven other switches off. The existing `Quest Training Area` object remains local to phBot. Sroster exposes the nine confirmed fields with review and saved readback using the `quest_options` opt-in. Schema v65 adds an independent frame and command. [Field catalog](backend/src/quest-option-fields.json) · [Quest Options API](docs/api.md#saved-quest-options) · [phBot Quest guide](https://guide.phbot.org/phbot/quest#options)

Verify the v64 upgrade with an existing Pet frame and linked command receipt. Test a disposable active and legacy profile, `0` and `255`, independent changes to the above-level switch and limit, unavailable values, expired revisions, friend revocation, export and preservation of unrelated `Loop` keys. Check the EXP restriction on an eligible iSRO fixture, turn-in and event behavior with matching prerequisites, and the training-area switch with a known native assignment. Qualify quest-specific enabled, return, script and training-area data separately.

#### Per-quest automation flags — 2026-12-01

Read-only Windows SQLite queries on the Blade’s personal database found a `quest` table with an integer primary ID, `quest_servername`, `enabled`, `return_scroll` and `script`. It held 751 rows, including ID 0. The sampled flag values were integer zero, the script cells were empty text, and no quest triggers were present. All 21 sampled `Loop.Quest Training Area` objects were empty. Sroster joins the personal flags and script presence to the reported catalog by exact ID and code. Schema v66 adds the private projection and reviewed `edit_quest_rules` command for the two flags. [Per-quest rules contract](docs/api.md#per-quest-rules) · [phBot Quest guide](https://guide.phbot.org/phbot/quest#all)

Verify the v65 upgrade with an existing saved Options receipt, cross-page selection, duplicate and cross-code IDs, ID 0, missing flags, sort order and read versus gameplay access. On a disposable character, compare real phBot readback and behavior, bulk rollback under a concurrent change, an already-open view after revocation, and export. See the next entry for the script assignment and selection evidence. The training-area assignment still needs a populated native fixture.

#### Quest walk script assignment — 2026-12-01

The signed-in All tab loaded 751 quests. Right-click opened View, Enable, Use Return Scroll, Set Walk Script…, Disable, Don't Use a Return Scroll, and Clear Walk Script. The unsaved Walk script form showed a local Windows path input and explained its PC scope. Cancel dismissed the form. Selecting the first row and Shift-selecting the third selected three rows. A native read-only count found 751 empty script cells in each of the six owned character databases. Sroster now assigns or clears the native script text through the reviewed per-quest command. Its picker derives choices from operator-configured PC files and sends opaque IDs. Schema v67 adds private catalog metadata to the existing rule frame. [API contract](docs/api.md#quest-walk-scripts) · [phBot Quest Return Script](https://guide.phbot.org/phbot/quest#questreturnscript)

Verify v66 upgrade with an existing rule frame, label and profile scope, read versus gameplay access, stale and removed file choices, script-only and combined edits, and clearing without deleting the file. Use a disposable phBot quest and script to check that its native UI recognizes the written absolute path, turn-in follows documented behavior, configured relative names resolve to the expected file, and unrecognized encodings remain unavailable. Compare exact menu and keyboard selection on desktop and phone. Individual training-area assignment remains a separate native fixture.

#### Quest catalog selection and row menu — 2026-12-01

The reference’s Quest All help describes Ctrl, Shift and Ctrl+A. The signed-in table confirmed an inclusive Shift range and selection on right-click. Sroster adds these controls, Command as the macOS modifier, explicit full-filter selection and an Actions button for keyboard or touch. Its View dialog uses the current native catalog row and personal rule flags. The reference View outcome is still unverified. Mutating menu actions open a review for the exact selection. The walk-script picker remains limited to publisher-validated PC files. [Reference observations](FEATURES.md#character-page-layout-and-nested-controls) · [Quest catalog API](docs/api.md#quest-catalog)

The full-selection API uses the same native search and sort as the paged table. A capable publisher accepts compact native IDs bound to the active profile and both revisions. The receiver and publisher resolve the IDs against the native catalog and confirm each personal row’s code. Older publishers still accept explicit ID/code pairs. The route for personal observations now accepts up to 8 MiB, which covers 751 rows and leaves room for the supported 8,192. Regression cases cover the 751-row upload and local save, code mismatches, ID zero, range ordering inputs, permissions and the publisher command response bound. Run them in the final pass. Exercise full selection on the live-sized catalog, Shift in both directions across page boundaries, keyboard and touch menus, changed search and profile mid-selection, revoked access during review, and native readback and rollback on a disposable character.

#### Native quest descriptions — 2026-12-01

Opened View from both Active and All on the same signed-in Blade quest. Both reference dialogs showed the native code and the Objective, Reward, Format and NPC sections. A second quest showed different heading labels and a multi-line Scenario. The unnamed event guide fell back to its code and displayed a message about missing game text. Two read-only Legion phBot Data snapshots confirmed 749 descriptions for 751 quests. The `quest_speech` table associates the description by exact quest code and its `SN_PAYCON_` key. The `SN_CON_` entries are separate objective strings whose `%d` placeholders carry no live progress. Sroster now uses the game descriptions in All → View and queries them only for the opened ID. [Description contract](docs/api.md#quest-catalog) · [phBot Quest View](https://guide.phbot.org/phbot/quest#view)

Run the added description parity regressions in the final pass. Confirm the actual 751 results, personal rule and game-catalog identity, one quest with closed paragraphs, one with a multi-line scenario, a missing notice, another server or language, and a read grant revoked while View is open. Compare both list routes and ensure previous publishers and missing optional tables still keep the basic catalog usable.

#### Active quest row actions — 2026-12-01

The signed-in Active row menu offered View, disabled Abandon and an Auto Quest submenu. Opening the submenu showed the same Enabled, Return and Walk Script actions as All plus two disabled training-area actions. No save or gameplay command was issued. Sroster now links View to the matching active quest’s catalog description. The submenu uses the existing per-quest review, PC-local script choices and command endpoint for an exact fresh quest and its personal rule. The phBot plugin API describes the active list and completion flags. Training-area assignment and abandonment remain disabled for the observed reference workflow. [Per-quest rules contract](docs/api.md#per-quest-rules) · [phBot active quest API](https://plugins.phbot.org/phbot-api/quests)

In the final pass, compare right-click, keyboard and touch entry points, the submenu’s disabled states, exact active identity, missing optional rule fields, an active quest that disappears during review, lost gameplay access before claim, and one reviewed native write on the disposable Blade. Confirm View still works for a read-only friend. Use a populated native training-area fixture to qualify any different reference behavior before exposing that edit.

#### Mastery tree and book identity — 2026-12-01

The signed-in Blade showed separate context actions for a mastery, a series and a book. A mastery could toggle its own automation or add or remove its skill names. A series offered bulk add and remove. A skill book offered its own automation toggle. The inspected Mastery Level Up and skill Add controls were disabled. Expanding Bicheon showed ten unnamed series and the first contained seven named books. No automation action or save was submitted. [Reference Masteries](https://sroverseer.com/c/Legion/Rooftrollen/masteries) · [phBot Mastery guide](https://guide.phbot.org/phbot/mastery)

Two read-only Legion Data snapshots confirmed `skills.group_id`, `skills.skillgroup` and exact ranks linked by ID, mastery and code. Some rank variants have `skillgroup=-1`, although other ranks of the same book have a valid series including zero. The sampled `skillgroup` descriptions were empty. The publisher now prefers grouped ranks and scopes each book ID by mastery. Learned observations carry the book ID only for an exact native match. Compare the first Bicheon series against all seven books, one unlearned book, a `-1` variant, another mastery or locale, and an old publisher with no book link. Verify the 64 KiB fallback still keeps learned skills and saved lists usable. [Activity contract](docs/api.md#private-character-activity)

The Sroster mastery tree now expands mastery → series → book alongside the Learned and Catalog tables. Its right-click and Actions menus edit the same draft as the ordered lists. The review shows the resulting order and scope. Axum rechecks the exact reported names at queue and claim before the existing native save. One saved name applies wherever phBot uses that exact name. Unnamed series use their native number, and ambiguous series appear under unassigned books. The direct level-up controls are disabled. [Mastery settings contract](docs/api.md#private-character-activity)

In final verification, run the `test:masteries`, activity and command regressions. Compare order and counts on both Chinese and European fixtures, exact per-book rank, unnamed and unassigned series, and older publishers. Use search while applying a series action and check the review against the whole series. Round-trip an individual mastery, a learned book, an unlearned book, a complete series and one whole-mastery change on the disposable profile. Check order and exact spelling after reload, cancel review, lost-response retry, a removed native choice at claim, profile and friend-grant revocation, and keyboard and touch access.

#### Saved Trade Options — 2026-12-01

Read-only metadata from 25 owned Gorgonzola profiles found the `Trade` section in 21. Their four toggle values were false, their Repeat count was 0, their Attack radius was 25, and only Stay On Transport was true. The signed-in reference showed the same values and both numeric inputs stayed available with their related toggles off. Sroster now shows the seven verified options and uses the existing reviewed profile writer. Schema v69 adds the isolated frame and `set_trade_options` command. [Field catalog](backend/src/trade-option-fields.json) · [Settings API](docs/api.md#saved-trade-options)

Verify the v68 upgrade retains an existing command and account link. Use disposable profiles to check both numeric bounds, independent toggles, all three native transport flag combinations, legacy missing and conflicting flags, stale profile and revoked access, export and native readback. Compare the attack behavior separately with both phBot-supported transport modes. All 21 current `Trade.Loop` arrays and all 20 sampled backup arrays were empty. The Blade’s personal SQLite `trade` table held 29 rows with `id`, `servername`, `name`, `enabled` and `quantity`. The server Data catalog separately held 29 trade transport models in native type `(3,3,2)`. A populated route still needs verification of the saved row fields and encodings. [phBot Trade guide](https://guide.phbot.org/phbot/trade)

#### Saved Trade Items — 2026-12-01

The signed-in reference Items panel showed the search, sortable columns and disabled Change and Refresh above an empty result. Read-only SQLite inspection of the Blade’s personal database verified that `trade.id` is its primary key and that all 29 native rows have names and distinct `ITEM_ETC_TRADE` codes. All saved `enabled` and `quantity` values were integer zero. The table had no triggers. Sroster reads those native items and reviews a shared Buy or Quantity patch for exact selected IDs. Schema v70 adds the private frame and command. [API contract](docs/api.md#saved-trade-items)

Verify the v69 upgrade, current character scope, read and gameplay grants, sort and search, Ctrl or Command and Shift selection, full filtered selection, touch Actions, and an inactive or revoked publisher while review is open. On a disposable native table, check a changed code, unknown flags, no-op and out-of-range requests, zero and a nonzero quantity, and an atomic bulk save and rollback. Verify phBot’s live readback and the native Use quantity purchase mode without changing other route rows. The signed-in reference needs a populated fixture to compare its exact row menu and any native quantity limit. [phBot Trade Items guide](https://guide.phbot.org/phbot/trade#tradeitems)

#### Saved Stall Options — 2026-12-01

Read-only metadata inspection found all seven options in the native `Stall` object in 21 out of 25 owned Gorgonzola profiles. All three switches were false and the item minimum was zero, matching the signed-in reference. In the reference, the minimum was disabled with automatic stalling off. The saved profile supplies `ChatMessage` directly and supplies `Greeting` separately. Sroster shows these options in a private editor, with the minimum tied to the browser’s current switch value. Schema v71 adds `stall_option_frames` and `set_stall_options`. [Field catalog](backend/src/stall-option-fields.json) · [API contract](docs/api.md#saved-stall-options)

Verify the v70 migration, report scoping, stale profile, revoked gameplay grant, read-only values, omission of unsupported fields, empty strings and zero. Use a disposable profile to verify all seven keys after reload, boundary values, and the installed build’s title, greeting and message limits. Sroster currently bounds these fields to 255 UTF-16 code units. Verify open, pre-stall script, refill and greeting behavior independently of the save. The Blade’s native personal `stall` SQLite table contained 18,068 saved filter rows. The sampled profile `Stall.Items` and `Stall.Consignment` objects were empty. Open stock, sales and live consignment have independent opt-ins. [phBot Stall guide](https://guide.phbot.org/phbot/stall)

#### Saved Stall Filter — 2026-12-01

The Blade’s `stall` table had 18,068 native rows. All had a code and an exact `pickfilter` ID and case-sensitive code match. Eighty-two names were empty. Both flag and price columns were integers at zero, every saved quantity was one, and 8,772 rows had the native rare flag. Sroster’s opt-in Filter reports the rows privately and uses their current type IDs and codes for grouping. The view can search unnamed rows by code or ID and sorts full-precision gold amounts before paging. Schema v72 adds `stall_rule_frames`. [API contract and category mapping](docs/api.md#saved-stall-filter)

Schema v73 adds `edit_stall_rules`. The API and publisher gate it on the current revision. The browser supports row actions, multi-select, Shift ranges across pages, and selection of all editable results. Review shows the selection, changed count and a sample of old and new values. The publisher writes only changed rows and confirms their exact stored values in one SQLite transaction. phBot’s guide documents how the quantity is used to combine and split items for automatic stalling. [Stall Filter API](docs/api.md#saved-stall-filter) · [phBot Stall guide](https://guide.phbot.org/phbot/stall)

In final verification, compare the Blade’s row count and lowest and highest IDs, check an unnamed item and a typed match, and verify a publisher without the opt-in, an observed empty table, a missing type match, large prices and stale or revoked access. Compare category membership with a populated reference and an additional game locale. Exercise the v72 upgrade, keyboard and touch selection, cross-page ranges and maximum selection size. On a disposable native table, check both sale flags, nonzero exact prices, quantity, a stale revision, an unobserved field and a failed edit that rolls back across all selected rows. Verify the installed phBot process reads the saved rules after reconnect and qualify its price and stack limits. Inventory-specific prices, live consignment state and the sale feed still need their own fixtures.

#### Stall Inventory — 2026-12-01

Read-only metadata inspection covered 25 current phBot Testing profiles and 20 dated backups. The 21 current profiles with a `Stall` section and all 20 backups had an observed empty `Stall.Items` and `Stall.Consignment` object. No populated map was available to identify how an individual gear piece is keyed or how its price is stored. The producer emits only verified empty-map indications. Native `get_inventory()` supplies carried slots, model IDs and item codes. Sroster matches a slot to a general filter rule by both ID and case-sensitive code and keeps the rule’s flags and decimal prices separate from item-specific settings. The private view supports sorting, search, refresh, item details and a direct link to the exact rule. [Stall Inventory API](docs/api.md#private-stall-inventory) · [phBot inventory reader](https://plugins.phbot.org/phbot-api/inventory)

In final verification, compare multiple bag slots of the same model, a same-name item with another ID, legacy and oversized reports with no code, an unavailable or empty bag, both profile maps, and a current versus stale or mismatched filter revision. Exercise anonymous inventory, a read-only friend and revoked access. Use a disposable profile to save one specific gear price and one consignment assignment. Identify the native deduplication key, field types and safe readback before showing or editing their individual prices. Compare the reference’s icon and category columns on populated stock. [phBot Stall guide](https://guide.phbot.org/phbot/stall)

The private endpoint now applies the same search and all seven sort columns used by the dashboard. It preserves duplicate models by slot and compares saved prices as exact integers. Counted slots distinguish a known empty bag from no search matches. The browser table keeps its column headers and focus while a new query loads. The final pass includes accented native names, prices above the browser’s safe-integer limit, unknown values in both orders, and comparing the API results with the displayed rows. [Stall Inventory API](docs/api.md#private-stall-inventory)

#### Stall sales source — 2026-12-01

A read-only scan of six Legion phBot logs counted 14,212 lines and seven timestamped stall lines. It found zero sale markers. The published phBot event list lacks a dedicated sale callback. The xBot client parser and OpenSRO’s native protocol notes agree on the sold slot and buyer, the remaining listing, and the listing fields for exact quantity and whole-stack gold. Schema v94 adds typed private receipts in Stall → Sales from the opt-in vSRO observer. The publisher resolves names and item record types through phBot. Unknown listing details stay blank. No Gorgonzola configuration or plugin installation changed for this slice. [phBot Stall guide](https://guide.phbot.org/phbot/stall) · [phBot event list](https://plugins.phbot.org/phbot-api/events) · [Stall sale receipts](docs/api.md#stall-sale-receipts)

In final verification, enable only the Blade after checking the local packet layout. Use a disposable buyer, list an ordinary stack, change its total to a value indivisible by the stack count and buy it. Compare game and phBot readback with the 24-hour, seven-day and 30-day API and browser windows. Repeat with a second listing, equipment, an undecodable listing, a removed listing, a visitor purchase, a refilled slot and a relog. Verify that an already-open stall, forced close and another character’s stall cannot seed a false receipt. Check duplicate delivery, old session rejection, an account change, authorized and revoked friends, exports and anonymous reads. Current-stall publishing and consignment behavior still need Legion evidence.

Stall sale is available as an opt-in Progress and loot rule and a per-group mute. It uses the same typed receipt in Recent alerts and the header bell. Discord sends the item, quantity, exact total and buyer after its delivery checks. Browser push uses a generic sale notice that opens Alerts. In the final pass compare the opt-in owner and friend with a muted group, an already queued sale after a grant or account change, and a missing listing. Verify quiet hours, duplicate delivery, no Discord mentions, and the protected link on a disposable device and Discord destination. [Alerts API](docs/api.md#in-app-gameplay-alerts)

Schema v95 binds priced direct sales to the accepted wallet interval for the Gold component. The new switch is available in Preferences → Features and defaults on. Gold History, roster Today, Daily Summary and character Overview use the same selected totals. The receipt UUID deduplicates reports and legacy event retries. Town estimates subtract a priced sale and skip an interval with an unpriced receipt. Older receipts retain their history without a proven wallet interval. Verify the v94 upgrade, then compare a direct sale with simultaneous pickup or spend, a reporting gap and a cross-midnight close. Turn the sale component off in one account and confirm the other account keeps its own choice. Use one read-only friend, remove the grant and compare the same Gold window in the API and browser. [Gold API](docs/api.md#gold-history)

#### Market server selection and empty results — 2026-12-01

Market shows the authorized roster’s server as an initial choice when available. Anonymous visitors start from the public server list. The chosen server remains selected as the live listings change. The API counts all eligible public slots and filtered slots before paging from the same read snapshot. The browser uses these counts to distinguish an empty server, a filtered result with no matches and a later page emptied by changes. The filters and result labels use the saved or browser language. Server, seller and item names stay as reported. [Market API](docs/api.md#stalls-and-the-public-market) · [Market controls](FEATURES.md#contextual-website-settings)

In final acceptance, browse anonymously and as a signed-in player whose roster server has no open listings. Add a consenting fixture on another server, verify search and category compose, and withdraw the final listing while a filtered or later page is open. Confirm that disabled, stale and private stalls contribute zero to both public counts. Check scope, server retention, error and empty states, and usable controls on desktop and phone in each language.

#### Native open stall publishing — 2026-12-01

The documented direct-stall create and update acknowledgments distinguish the owner’s modify state from open-for-sale stock. Schema v96 stores native whole-stack prices, leaves older unit-price frames readable and saves a stock frame atomically with its current character report. A separate plugin opt-in controls stock observation. The existing owner consent controls anonymous Market visibility. The plugin uses phBot’s native model, name and item types and processes stock changes even when sale receipts are disabled. The Market sorts by the exact per-item ratio while showing the whole-stack gold. [Native frame evidence](https://github.com/TheOpenSRO/OpenSRO/blob/3b2bd7207a4b0c00cae328dde9fea5a01c65c5de/docs/protocol/stall.md#2-the-wire) · [Market API](docs/api.md#stalls-and-the-public-market)

Verify the v95 migration and exercise automatic ownership, modifying, open with stock, a sale, an exact reprice, empty, close, stale and unknown after a relog. Compare both authenticated item read paths and the anonymous Market with and without consent. Use a nondivisible stack price and two items with the same whole unit price but different fractions, then compare both sort directions with a populated reference. Check missing game data, older publishers, new account binding, private grants, revoked credentials, and the mobile table. Native Legion validation remains.

#### Private consignment observations — 2026-12-01

The own-list decoder and an independent protocol definition agree on the fixed `0xB50E` listing result. A successful zero-row packet establishes an observed empty list. Schema v97 stores one private snapshot for the exact reporter, game account and session. Stall → Consignment shows native item names, exact prices and listed, sold and expired states, with fallbacks for unknown names and state bytes. Registration can add a row before its price or quantity is known. Settlements and supported returns update the list. phBot continues operating the native NPC. [Consignment API](docs/api.md#private-consignment)

In final verification, opt in only the Blade and use a disposable profile and items to compare an unopened or unavailable view, a native empty response and a populated list. Compare Item, Price and State with SROverseer and phBot. Verify a registration acknowledgment before a full list, sold and expired updates, settlement and retrieval, exact large and zero quotes, a malformed list, an unsupported returned item, a relog and a different game account. Check stale presentation, owner export, read-only and revoked friend access, and anonymous paths. Verify the v96 migration. Item-specific saved consignment pricing still needs its own fixture.

The client registration request contains the source slot, native item model, quantity and exact gold quote. The acknowledgment echoes the slot and model. Sroster fills the new row when the observed single request and successful acknowledgment agree in the current game session. A refused, overlapping, unmatched or unobserved request cannot supply a quote, and the next full list replaces the observed values. Final verification should compare a new stack listing with the next full list, qualify visibility of phBot’s internal and clientless registrations through the packet callback, and confirm that an unavailable quote never appears as zero. [Registration inputs and fallback](docs/api.md#private-consignment)

Buyer-side evidence identifies the `0x750A` request’s listing and item model. The `0xB50A` sources found so far label the opcode or list neutral fields. They do not establish successful purchase correlation or an acquired bag slot. Qualify the result with one successful and one refused native purchase before adding it to acquired-item alerts. [phBot purchase request implementation](https://github.com/Bunker141/Phbot-Plugins/blob/3719f80e901828a0e249655b2788782dee78b9a6/AutoConsignment.py) · [Response field notes](https://github.com/ferdoran/silkroad-docs/blob/01969be5d2d7455ed6c3a1fc4f8fe9922fbbe11c/docs/messages/B50A_CLIENT_RANKING_ENTRY.md)

#### Exchange rejection policy — 2026-12-01

Read-only metadata inspection of 25 owned Gorgonzola profiles found Boolean `Inventory.Reject Exchange Requests` in 21, all false. The signed-in reference had **Reject all requests** unchecked. Its help assigns live requests, offers, confirmation and approval to native phBot. Sroster now reads and reviews a change to the saved switch in Inventory → Exchange. Schema v74 adds `exchange_settings_frames` and `set_exchange`. [Exchange settings API](docs/api.md#exchange-settings) · [phBot Exchange guide](https://guide.phbot.org/phbot/inventory#exchange)

Verify the v73 upgrade preserves the prior Stall Filter receipt, then compare saved values after reload on a disposable profile. Verify an incoming request on both sides of the switch, a missing key, a changed active profile, a read-only friend and revoked access. Check that the save preserves the remaining native Inventory options and the desktop’s request visibility state.

#### Attack Lure, resurrection and healing settings — 2026-12-01

Read-only metadata inspection found the new keys in 21 current phBot Testing profiles and 20 backups. The reference’s Lure dropdown offered None plus 48 names and levels. All 48 matched the Blade’s native skill read from LegionAPI. Four sampled profiles held a nonempty lure skill name. The configured current value matched a learned Warrior skill exactly. Sroster derives candidates from learned rows with positive native mastery IDs, retains exact values and confirms choices again at queue, claim and native save. The live reference also showed group MP at 0 with a 0–100 bound and resurrection retry disabled with a 0–1,000 bound. No reference changes were submitted. [Attack API and mapping](docs/api.md#saved-attack-settings) · [phBot Attack guide](https://guide.phbot.org/phbot/attack)

The 15 added fields cover the Spirit switch, group healing MP, both resurrection retry settings, the Lure skill, party-giant stop switch and count, monster cap, three delays, spawn movement and three script-related switches. The reference showed an attack cap of 999 and a 0–9,999 input, delays of 5,000, 5,000 and 2,000 within 0–600,000 milliseconds, and an empty script path. The native `Lure.AutoLureScript` was empty in all 41 sampled profiles. [Field catalog](backend/src/attack-fields.json)

In final verification, exercise each bound, exact names with spaces, duplicate learned names, multiple masteries and a different locale, and current versus stale learned choices. Check clearing and the independent Cast switch, retaining a legacy unobserved skill during a different edit, friend access and unavailable fields on an older publisher. Save and restore on a disposable profile. Compare lure movement and stop behavior, Spirit, group healing, resurrection retry, and the existing native script path. Verify the reference’s 0–1,000 Lure walk distance against the previous Sroster adapter’s retained distance range.

#### Attack and Buff membership evidence — 2026-12-01

The reference’s default General Attack and Buff lists separate available skills from skills already in order. The Blade’s 48 learned mastery rows matched 23 Attack and 17 Buff suggestions. The Warrior’s 42 rows matched eight Attack, 16 Buff, 12 Healing and three Resurrect suggestions. The Cleric’s 30 rows matched zero learned Attack suggestions, 14 Buff, 14 Healing and four Resurrect. The Warrior’s two non-damaging Attack choices required the debuff attribute in addition to the direct-hit classification. Some skills appear in both Heal and Buff. The reference also showed built-in Normal Attack in Attack. Show all exposed the full learned set in the checked Attack, Buff and Healing views. The display toggles were restored after inspection. [phBot Attack guide](https://guide.phbot.org/phbot/attack) · [phBot learned skills](https://plugins.phbot.org/phbot-api/character#get_skills)

The private Attack response now provides native suggestions and the full eligible learned set, and the reviewed writer supports add, remove, clear and reorder for 32 saved skill lists. The producer matches Data rows by ID, mastery and exact code for classifications. The evidence used exact code and mastery for the Blade and Warrior, and an unambiguous name, level and mastery match for the Cleric's existing snapshot. Verify the match and fallback on another vSRO build and an unsupported locale. Cover duplicate learned names, retained legacy occurrences, unavailable Data, Show all additions, stale or missing observations at claim, native readback for each list type, and friend access. Per-skill party buffs and live casting outcomes remain open. [Skill-list API](docs/api.md#saved-attack-settings)

#### Imbue, targeting and Lure wait list evidence — 2026-12-01

The Blade’s six Imbue choices and levels matched its learned skills joined to the vSRO Data rows by ID, mastery and exact native code. Three distinct saved nonempty Imbue names matched learned names. The verified row traits also appeared in Wizard and general skills. The integration therefore adds the native Chinese and Rogue code families to the eligibility check described in the API. Rogue rows were present in the Data catalog. Live Rogue choices and casting still need a fixture. The reference also showed a 0–100 damage-over-time count and separate switches for switching targets and ignoring the count on Giants and above. Read-only inspection verified the new targeting and buff keys in 21 current profiles and 20 backups. [Attack settings API](docs/api.md#saved-attack-settings) · [phBot Attack guide](https://guide.phbot.org/phbot/attack)

The Lure Script editor exposed a player-name input and a separate stop switch. The native list was empty in 22 inspected profiles and contained one entry in 19. Sroster gates membership edits on the publisher’s separate Lure capability and preserves the saved list behavior for older publishers. Final checks cover the stop switch, retained legacy values, add and remove on a disposable profile, queue and claim after a report change, and rollback. Verify each combat switch with native readback and the expected in-game effect. [Attack field catalog](backend/src/attack-fields.json)

#### Lure script file assignment — 2026-12-01

The signed-in Lure Script group showed a **Path on the phBot PC** textbox beside the separate use and buff-after-command switches. The native profile sample contained `Lure.AutoLureScript` as an empty string. phBot documents walking and casting from a lure script and supports other commands such as pet recall. Sroster offers operator-configured native files through the existing reviewed command and profile writer. An installation can use the assignment without enabling general Attack writes. phBot loads the original file from the PC.

API and publisher regressions cover read-only and gameplay access, empty or removed catalogs, changed revisions and contents, selection and clearing, and unchanged native switches and training scripts. Final verification still needs a populated native assignment from desktop phBot on the Blade’s disposable profile. Check the resulting exact path representation, assignment and clear over Sroster, reload persistence, scripted movement or cast, and restoration of the original profile. [Lure assignment API](docs/api.md#assign-a-pc-local-lure-script) · [phBot Attack guide](https://guide.phbot.org/phbot/attack#lure)

#### Bad Status and party targeting evidence — 2026-12-01

The Blade’s Bad Status picker offered **None** and the same 48 learned names and levels as Lure, including entries outside the Force Cure family. The Cleric offered **None** and 30 learned choices. The guide describes the native Force Cure trigger for Chinese characters. Sroster uses the current learned list for both classes and rechecks the exact name when a change is queued, claimed and saved. All 21 current phBot profiles inspected through pinned SSH stored `Skills.Bad Status` as an empty string. Final checks cover saving and clearing a learned name on a disposable profile, losing the current learned observation, and observing the trigger on a qualified Chinese character. The reference picker was inspected without saving. [phBot Attack guide](https://guide.phbot.org/phbot/attack#buffs) · [Saved Attack API](docs/api.md#saved-attack-settings)

The Blade’s Attack panel displayed a single Player input beside the protection switch. `Skills.ProtectPartyName` was a string in all 21 current profiles, empty in 19 and a literal name also in the protection list in two. Sroster supports setting and clearing this field with the native name, independently of the switch and saved list. Party Options exposed a separate player-name input and Add action for the nearby conditions. `Skills.StartStopPartyBuffList` was an empty array in all 21. Sroster supports membership edits through the dedicated publisher capability. Final checks cover independent round-trips, old publishers, exact case, retaining legacy values, and which party member triggers protection during training. [Attack field catalog](backend/src/attack-fields.json)

#### Per-skill Party Buffs reference and schema — 2026-12-01

All 21 current phBot profiles had the same 26 exact keys under `Skills["Party Buffs"]`. Every value was an array. Eight profiles had one or more assigned rows, with up to five populated rows per profile. The reference’s **Show all 26** count matched that map. The Blade’s default view was empty. The Cleric’s default view showed six rows, including one learned row with no recipients. Use learned rank matches and saved recipients when presenting the default list. Keep the full list available from the current native profile so unused and unavailable entries can be inspected.

Four Cleric rows use native keys that differ from their learned names. The reference shows **Str** with Force Blessing and Force Deity, **Int** with Mental Blessing and Mental Deity, **Physical Buff** with Angel of the body, Body Blessing and Body Deity, and **Magical Buff** with Soul Blessing and Soul Deity. Healing Cycle and Holy Recovery use the learned names directly. The left column shows the selected skill’s recipients and the right offers current party and nearby players plus manual exact-name entry. The active assignment and Show all controls were inspected without submitting edits. Final checks cover distinct recipient lists, unavailable party or nearby observations, adding a manual name, removing saved legacy recipients, a stale nested edit, and native save and reload. [phBot Attack guide](https://guide.phbot.org/phbot/attack#partybuffs) · [phBot Party API](https://plugins.phbot.org/phbot-api/party)

The read-only Legion Data copy confirmed Cleric mastery 518 and the exact `BLESSA` series for all four aliases. It also showed `Nightmare` in Warlock mastery 516 as series B of the Scream Mask family. The adapter associates that native rank family with `Mask of Nightmare`. Live comparison needs a Warlock with a learned rank. The sampled Bard showed no learned rank for `Offer Magical Power`, and the native catalog did not establish an alias. Keep that exact saved row editable and verify the learned mapping if a fixture becomes available. The private Attack API and web editor support per-row edits, learned and assigned defaults, all saved rows, and live suggestions from the existing social feed. Nearby suggestions can be unavailable because some phBot builds disable the Players reader. For final verification, use the Blade’s disposable profile to exercise assigned and empty rows, exact native merge and readback, grant revocation, and an unavailable social source. Observe cast behavior with a qualified learned buff separately. API and publisher regressions are written. [API mapping](docs/api.md#party-buffs-assignments) · [phBot Players API](https://plugins.phbot.org/phbot-api/players)

### Initial enrollment and live connection

| Entry point and behavior | Prerequisite | Reference result | Sroster acceptance check | Evidence |
| --- | --- | --- | --- | --- |
| Characters → first-run onboarding | Signed-in account with no linked character | Shows install, create token, paste in phBot, enter game | Walk a newly provisioned user through connection and replace onboarding with fresh character data | Reference observed. Sroster guide and empty-state link written. |
| Install → plugin library and embedded enable | Marketplace account and compatible phBot | Installed 1.1.9 via library, reloaded the Blade, and enabled its embedded tab | Install the Sroster plugin on the Blade while the existing monitor stays current | Exercised |
| Plugin → Save agent token | An enabled plugin and one PC token | Blade showed Live; Blade and Bard appeared on the dashboard | Save once and verify a second character reports under the same installation | Exercised |
| Connect phBot → installation tokens | Authenticated owner | Token creation per PC and revocation described | Enroll two installations, revoke one, and verify the other can still report | Observed only |
| Connect phBot → chat key | Connected plugin and browser | UI describes an end-to-end chat key shared between plugin and browsers | Verify key setup, independent browsers, forgotten and wrong keys, a locked dashboard, rotation while the inbox is open, live refresh and ciphertext isolation across a login, account change or retry. On a disposable v8 database verify upgrade to v9. On the Blade verify the optional AES-GCM provider. | Reference control observed. Pairing, publisher and browser key handling, local decryption and regressions written. Final verification pending. [Chat contract](docs/api.md#encrypted-game-chat) |
| Characters → live roster | Six live reporters | Six distinct names in SROverseer and PartyStats after enrollment; SROverseer reported 6/6 online and botting | Match identity and up-to-date state for every owned character on both dashboards | Exercised |

After enrollment, walk each sidebar route, nested tab, dialog, filter, bulk action, and plugin control. Include World map, History, Schedules, Notes, Items, Market, Stream overlay, Alerts, notifications, chat, sharing, account, and preferences. Cross-check changelog entries, paid-tier descriptions, reconnect behavior, pet and inventory views, and installation/update guides. Record one row per distinct behavior. Give commercial-only entries an explicit disposition. Keep untested actions or unavailable game states visible in the matrix.

### Roster and account workflows

Prerequisite for this table: Signed-in owner with live reporters.

| Entry point | Reference finding | Sroster acceptance check | Evidence |
| --- | --- | --- | --- |
| Characters / roster | Counts live and botting characters; select one or all rows, reorder characters, create groups, choose columns or show a live panel. A separate PIN locks changes on the open dashboard. | Show all six, move one row and verify layout after reload. | Observed only |
| Roster / create group | Created Sroster audit with only the Blade. Selection is organized by server. The form says a character selected from another group moves here. | Save a group with one character, reload, then transfer that character to a second group. | Exercised in reference and Sroster |
| Roster / group summary | The temporary group showed 1 of 1 online, with independent collapsible sidebar and roster sections. | Show current scoped member/online counts. Collapse the group without losing its membership. | Exercised in Sroster |
| Roster / group selection | The group checkbox selects its characters. Picking every character showed a toolbar for all six. | In an isolated three-character roster, selected all, excluded one, created a group with the other two, cleared selection and picked that group. The fleet checkbox showed mixed state. | Exercised in Sroster |
| Roster / edit group | The actions menu offers Edit group. | Rename a group, add and remove a member, and retain the changes after reload. | Exercised in Sroster |
| Roster / delete group | Deleting the audit group requested confirmation and returned the Blade to the six-character roster. | Delete a group and preserve every member's identity, reports and grants. | Exercised in reference and Sroster |
| Roster / movement | Each character has up and down actions. The first row disables up and the last disables down. | Move a character, reload, restore its position and confirm boundary buttons. | Exercised in Sroster |
| Roster / PIN lock | The Lock dialog asks for a 4–8 digit PIN entered twice. It describes read-only display until unlock for commands, phBot settings and account changes. Closed without configuring the reference account. | Test server-enforced write refusal for a locked session, throttled PIN verification and independent sessions in an isolated account. | Exercised in the isolated Sroster browser and API |
| Layout / default and editing | As it comes was the only default. Edit layout created an editable account layout named Layout 1. | Keep the initial preset available, edit and switch between named layouts. | Exercised in reference and Sroster |
| Layout / Simple | The reference editor resized Today to half width and hid it. Its four blocks have two possible widths. | In Sroster, hid Today, narrowed Characters to 568 px in a 1,152 px dashboard, moved Console up, reloaded and restored the device defaults. | Exercised with buttons. Pointer drag still needs a browser check. |
| Layout / Advanced grid | The reference computer preset uses 12 columns, 24 px rows and 16 px gaps. Today starts at column 1, row 1 (12×4), Characters at 1,5 (8×16), Live at 9,5 (4×18) and Console at 1,23 (12×12). | The local browser matched all four positions and sizes. | Exercised in Sroster |
| Layout / collisions and resize | The reference editor says dragging or resizing a block makes other blocks move aside. | Placed and resized Today and then Live into occupied cells. Axum displaced the other three blocks, returned disjoint rectangles, and retained them across reload. | Exercised by coordinate controls in Sroster. Direct pointer and reference collision trajectories pending. |
| Layout / Clear and Restore default | Clearing the temporary reference board exposed Show Today. Restore default brought its blocks back. | Cleared the phone board, re-added only Today and reloaded. The computer kept all four custom rectangles. Restored both devices and deleted the temporary layout. | Exercised in reference and Sroster |
| Layout / device preview | Computer and Phone have separate editor previews. | A local release build switched to Phone at 390 and 760 px and back to Computer at 761 and 1,040 px. At 390 px the editor opened on Phone. A one-block advanced phone grid and a three-block simple computer layout survived switching widths. | Exercised in a real browser viewport. Physical touch-device gestures remain open. |
| Layout / duplicate | The editor offers Duplicate alongside name and Delete controls. | Renamed the original, duplicated it, restored the copy and reopened the original with its custom widths and order intact. | Exercised in Sroster |
| Layout / delete | Removed the automatically created Layout 1. As it comes was the sole active preset again. | Remove a custom layout and return to a valid preset. | Exercised in reference and Sroster. Both local test layouts were removed. |
| Group actions / Return all to town | A reference group offers Return all to town. | The local toolbar required every selected reporter to advertise return control. Confirming one scroll per character yielded two separate simulated receipts. The native adapter fixture covered phBot accepting and rejecting the scroll. | Exercised with synthetic publishers. Real scroll use pending. |
| Group actions / Change profile | Available on the temporary one-character group. | Use a simulated group with a common named profile and mixed active profiles. Check that only changed characters receive commands. Verify the default profile, unsupported or stale publishers, read-only access, and atomic rollback. On the Blade, select an existing profile and restore the original after a fresh report. | Observed in reference. Sroster controls, API, publisher and regressions written. Final verification pending. |
| Group actions / Change training area | Available on the temporary one-character group. phBot documents switching by saved name, and Legion’s maintained profile generator stores named definitions in `Loop.Script`. [phBot native call](https://plugins.phbot.org/phbot-api/training-area#set_training_area) · [Legion profile generator](../lsro-legion/overnight_profile.py) | Queue one common camp for two fixture reporters with distinct profiles and revisions. Check missing opt-in, older publisher, unsupported active-camp data, no active camp, changed definitions and grant loss. On the Blade, switch between pre-existing reversible choices and restore the original. Compare reported radii and leave the native botting mode intact. | Observed in reference. Sroster controls, API, publisher and regressions written. Final verification pending. |
| Group actions / Pick them for more actions | Available on the temporary one-character group. | Verify the pick them for more actions behavior against an isolated group and current per-character access. | Exercised in Sroster with a two-character group |
| Group actions / Disconnect all | A reference group offers Disconnect all. | The synthetic browser confirmed disconnect for two selected reporters. The plugin fixture acknowledged only the matching native disconnect callback, once, and ignored a callback after a new connection. | Exercised with synthetic publishers. Real disconnect pending. |
| Group actions / Mark all now | Available on the reference group and selection toolbars. | Marked two of three fixture reporters together. A subsequent drop from the third reporter stayed outside their marked history. | Exercised in Sroster |
| Group actions / Share group | Share opened a dialog for all six picked reference characters with common access and duration. Closed it without sending an invitation. | In two isolated browser sessions, an owner shared a picked two-character group for one hour. The friend saw those two, could not reshare them and lost each selected row on revocation without a reload. | Exercised in Sroster |
| Roster / bulk actions | The selection toolbar offers Start, Stop, Return to town, Trace, Stop trace, Reverse, Profile, Training area, Job suit on, Job suit off, Leave party, Mark now, Share and Clear. | Verify exact target scope, per-character gameplay rights and receipt handling for each action. | Toolbar inspected in reference. Selection, Start, Stop, Return to town, Share and Clear exercised in Sroster. |
| Roster and character panels / Job suit and Leave party | Roster exposes Job suit on, Job suit off and Leave party. Overview Controls has a Job suit entry. | Upgrade an isolated v20 database and verify retained Reverse, Trace and schedule receipts. With consenting test party members, verify a mixed selection skips already-satisfied characters and tracks each included receipt. On the Blade, compare party removal or the suit move to phBot readback, then restore the original party or suit. Exercise stale revisions, unavailable reads, a full bag, disconnect before readback and unsupported locales. | API, vSRO publisher, browser controls and regressions written. Native packet layouts were compared with a public phBot plugin implementation. Final verification and qualification of other locales remain. [Command contract](docs/api.md#gameplay-commands) · [xControl implementation](https://github.com/Vette1123/phbot-plugins/blob/main/xControl.py) |
| Roster and Nearby players / Trace and Stop trace | Trace selects a visible player. phBot documents the native calls and describes the general nearby reader as disabled. Its party API exposes a positive player ID on a nearby spawn. [Trace](https://plugins.phbot.org/phbot-api/botting) · [Players](https://plugins.phbot.org/phbot-api/players) · [Party](https://plugins.phbot.org/phbot-api/party) | Exercise mixed access and mixed visibility in a fixture. On the Blade, select a nearby consenting party member, verify the scoped receipt and native tracing and botting state, then stop and restore the preceding state. Confirm whether this build supplies nonparty observations and a boolean tracing signal. | Individual and selected-character controls, API, publisher and regressions written. Nonparty source and final verification pending. |
| Roster / Start and Stop selected | The reference toolbar offers Start and Stop for the current selection. | In an isolated roster, selected two of three synthetic reporters. Each acknowledged Start and Stop independently. The API also verified atomic rollback on a mixed-access or disabled target and stable receipts on retry. Then picked only the live Blade. Its durable Stop and Start receipts both reached done, five seconds apart. SROverseer again reported all six botting. | Exercised in the isolated browser, direct API and Blade canary |
| Group actions / Alerts | Opened the temporary group’s By group rules on Alerts. General rules that were off had disabled group switches. | Verify each delivery channel against a disposable group and current per-character access. | Reference navigation exercised. Sroster group rules and regressions written. [Group alert rules](#group-alert-rules--2026-12-01) |
| Roster / Zone column | Present as an individual column toggle. | Toggle this column, reload, verify its value against scoped telemetry, and restore the preference. | Observed in reference, exercised in Sroster |
| Roster / Status column | Status was checked and could not be disabled. | Keep status visible across layouts. | Observed in reference, exercised in Sroster |
| Roster / Column widths | Desktop headers show a separate resize handle and a double-click reset hint. | Upgrade a v37 database to v38 and confirm visible order and revision survive. Resize a column with mouse, touch and keyboard independently. Verify other groups stay aligned, hiding preserves the override, one reset preserves other widths, and a stale write from a second tab cannot overwrite saved choices. Compare reference reload and device persistence with the Sroster account-wide setting. | Private width preferences, browser controls and regression fixtures written. Reference persistence and Sroster runtime checks remain. [Roster API](docs/api.md#roster-columns-and-progress-estimates) |
| Roster / HP, MP and EXP column | Present as an individual column toggle. | Toggle this column, reload, verify its value against scoped telemetry, and restore the preference. | Observed in reference, exercised in Sroster |
| Roster / EXP per hour column | Present as an individual column toggle. | Toggle this column, reload, verify its value against scoped telemetry, and restore the preference. | Observed in reference, exercised in Sroster |
| Roster / EXP % column | Present as an individual column toggle. | Toggle this column, reload, verify its value against scoped telemetry, and restore the preference. | Exercised in reference and Sroster |
| Roster / Level up in column | Present as an individual column toggle. | Toggle this column, reload, verify its value against scoped telemetry, and restore the preference. | Observed in reference, exercised in Sroster |
| Roster / Gold column | Present as an individual column toggle. | Toggle this column, reload, verify its value against scoped telemetry, and restore the preference. | Observed in reference, exercised in Sroster |
| Roster / Gold / h column | Present as an individual column toggle. | Toggle this column, reload, verify its value against scoped telemetry, and restore the preference. | Observed in reference, exercised in Sroster |
| Roster / Premium column | Already enabled. The Blade showed `2d 0h`. | Compare a countdown and expiration in the roster and character Overview with the native measurement. | Written · native Premium-period countdown and appearance preferences. Live verification remains. |
| Roster / SP per hour column | Present as an individual column toggle. | Toggle this column, reload, verify its value against scoped telemetry, and restore the preference. | Observed in reference, exercised in Sroster |
| Roster / Kills column | Present as an individual column toggle. | Toggle this column, reload, verify its value against scoped telemetry, and restore the preference. | Observed in reference, exercised in Sroster |
| Roster / Kills / h column | Present as an individual column toggle. | Toggle this column, reload, verify its value against scoped telemetry, and restore the preference. | Observed in reference, exercised in Sroster |
| Roster / Deaths column | Enabled the column, found 0 on the Blade's row and restored the prior hidden state. The header did not specify a counting period. | Establish the counter's reset behavior against an observed death, then compare it with scoped telemetry. | Exercised the reference toggle. The Sroster roster counter remains open. |
| Roster / Ping column | Temporarily enabled and observed `66 ms` for the Blade. Restored the hidden state. | Compare the roster and Statistics with the same native game latency measurement across a reconnect. | Optional roster column and vSRO game-host RTT adapter are written. Exact reference source and live comparison remain. [Acceptance cases](#game-host-ping--2026-12-01) |
| Roster / Botting for column | Present as an individual column toggle. | Toggle this column, reload, verify its value against scoped telemetry, and restore the preference. | Observed in reference, exercised in Sroster |
| Roster / VIP column | Temporarily enabled and observed a dash beside the positive Premium timer. Restored the hidden state. | Compare active and absent VIP independently from Premium, including missing data. | The display and iSRO login adapter are written. Positive native VIP and other locale verification remain. [Verification cases](#vip-expiry-and-warnings--2026-12-01) |
| Roster / Job column | Present as an individual column toggle. | Toggle this column, reload, verify its value against scoped telemetry, and restore the preference. | Observed in reference, exercised in Sroster |
| Roster / Job goods column | Temporarily enabled and observed `0` for the Blade. Restored the hidden state. | Verify enabled and disabled across reload, distinguish measured zero from missing data, and compare a multi-stack pouch and trade transport with their native inventories and SROverseer. Check live updates, anonymous links and revocation. | Publisher, API, browser and regressions written. Sroster labels reported pouch and transport units separately. The reference's positive units and native coverage across server variants remain to compare. [Roster API](docs/api.md#roster-columns-and-progress-estimates) |
| Roster / Inventory column | Present as an individual column toggle. | Toggle this column, reload, verify its value against scoped telemetry, and restore the preference. | Observed in reference, exercised in Sroster |
| Character / Overview | Shows the live map, recent drops and deaths, profile, trace and reverse controls. | Compare the Blade's selected profile, position and latest events with its bot. | Observed only |
| Character / Overview / Reverse and selected roster | Last return point and Last death point accept no additional input. A player requires a name and depends on server support. A place opens a searchable list and enables Reverse after a selection. The UI states a one-scroll cost. | On a disposable v19 database, verify the v20 upgrade keeps command row IDs, account associations and schedule links. In the browser, check cancellation, a stale count after preview, a revoked grant and a two-reporter batch with different counts. Compare each phBot-supported destination on the Blade with its reported position and consumed scroll. Keep the receipt separate from arrival. | Reference form exercised on 2026-11-30. Sroster API, browser controls, plugin and regressions written. Publisher lists configured places and documents party-only native targeting. Server-specific variants, the fleet reference workflow, tests, browser and native checks remain open. [Catalog](FEATURES.md#character-page-layout-and-nested-controls) · [Command contract](docs/api.md#gameplay-commands) |
| Blade / Stop bot | The server marked the command done and the character became Stopped. | Send a character-scoped stop and observe the game-side acknowledgement. | Exercised |
| Blade / Start bot | Start completed, the game log confirmed botting, and the Stop control returned. | Resume the same character and verify the previous running state. | Exercised |
| Character / Share | The form names the selected character and focuses the recipient e-mail or share-code field. Its five presets, 12 Custom switches and five durations match the account-wide form. | Test each supported grant and expiry with two provisioned users. Preserve selected-character scope and keep the anonymous link flow distinct. | Opened the presets, custom switches and durations on 2026-11-30. Invite stayed disabled with a blank recipient. Closed the form without creating a grant. [Catalog](FEATURES.md#account-sharing-and-integrations) |
| Public character / edit an issued link | Sroster owners choose sections independently on each anonymous link. A new link starts with the basic profile. | Keep an anonymous profile open while the owner adds location, enables activity, withdraws location and revokes the link. | Exercised on 2026-11-30 in isolated owner and anonymous browsers. The same URL gained Location, then showed Activity with Location removed. Concurrent section edits, full-gameplay friend denial and rejected writes after revocation also passed the direct API test. |
| Character / friend access duration | The reference offers access until ended, or 1 hour, 1 day, 7 days or 30 days. | Expire a whole-account grant while the friend has its roster and a future character detail open. Preserve any narrower grant and cancel queued gameplay without current access. | Reference choices inspected, exercised in the Sroster browser and API |
| Global / console | The reference has Log and Chat, character filters, folding, clearing, SROverseer events, commands and optional native log categories. | Filter to one character, clear visible entries, restore the earlier entries and return to the fleet view. | Exercised in Sroster with six Blade command receipts. Native log categories and encrypted chat remain open. |
| Dashboard / Today | The reference summarizes botting time, gold, EXP, deaths and rare drops. | Show the authenticated daily API totals on the roster for the same local date. | Exercised in Sroster for carried gold and measured daily totals. |
| Dashboard / live panel | The selected running reference character showed Stop, To town and Open alongside the map controls. | Focus the Wizard and zoom to 2×. The local live Blade offered Stop and a link to the Blade. On an isolated reporter the panel sent Start, confirmed Return and Stop. All three acknowledgements appeared on the character reached through Open. | Exercised. Native terrain remains open. |
| Dashboard / live panel access changes | The panel acts on its selected character. Sroster applies the character's current grant and the publisher's action capability. | Switching targets discarded an unconfirmed return. The read-only friend saw the map and Open link, gained command controls under a gameplay grant, then immediately lost the controls and an open confirmation on downgrade. | Exercised in two Sroster browser sessions using synthetic reporters. |
| Account / character admission | Account → New characters offered Join at once (selected) and Ask me first. Its help uses a storage character on the same bot as an example. | Turn on manual review and report two new names from an account already shared with a friend. The friend’s open roster showed neither until approval. A subsequent report from the approved name appeared on that roster. Existing characters continued reporting. | Observed in the reference and exercised in two isolated Sroster browser sessions. |
| Account / ignored characters | The reference explains that ignored characters never sync. Its ignored list was empty. | Ignored a synthetic character, restored automatic admission and confirmed the friend still could not see it. Reconsidering admitted its next report. The API test also rejected a stale approval after a different game account reported the same name. | Exercised in Sroster. The real reference account and the six Gorgonzola reporters retained their original settings. |
| Account / data and identity | Nickname, data and deletion sections coexist with native e-mail/password settings. | Use ZITADEL for sign-in and credential lifecycle; verify local profile, export and deletion boundaries. | Observed only |
| Account / Delete account | The reference provides a separate destructive account action. The signed-in reference account was kept intact during the audit. | Use a disposable provisioned identity. Try stale authentication, a different identity, a different browser session and a missing CSRF token. Confirm correctly and check that owned records, public links, both sessions and the publisher credential disappear while the friend keeps their own notes and character. Sign in again and verify a fresh empty profile. | Sroster code and regressions written. Verify the ZITADEL fresh sign-in, browser confirmation, database purge and recovery retention during the final pass. [ZITADEL OIDC endpoints](https://zitadel.com/docs/apis/openidoauth/endpoints) |
| Account / Download my data | The signed-in reference offers one JSON download under Your data. | Download the archive as an owner and as a gameplay or read-only friend. Check private notes, settings, credentials and the owner boundary. | Both Sroster browser downloads parsed. The synthetic owner exported two owned characters and ten containers. A read-only friend with access to one character exported zero characters and containers. The API fixture covered 1,500 events, an overlapping gameplay grant, older report fields, anonymous and locked sessions. |
| Account / nickname | The reference describes a 2–24 character nickname shown to sharing partners. Empty restores its account identity. | Saved a Unicode nickname on a synthetic friend. After reload the friend saw it in Account and the owner saw it in Granted access. An invalid character produced a validation error. Clearing restored the provisioned display name. The API also retained the nickname across a refreshed issuer display name and rejected a conflicting edit. | Exercised in two Sroster browsers and the API. |
| Account / browser sessions | The reference showed two browser and platform labels, marked This browser, displayed sign-in and latest use, and offered individual and collective sign-out of other sessions. | In an isolated three-session account, removed one by its device label. The second open browser stayed signed in until Sign out all other browsers, then lost its roster and showed ZITADEL sign-in. The initiating browser stayed active. Axum rejected a foreign handle and closed a revoked live socket. The upgrade preserved an older session and backups stripped the management records. | Observed in reference; exercised in Sroster browsers, HTTP, WebSocket and recovery tests. |
| Account / incoming shares | The reference Sharing section describes characters shared by the player and characters shared with them. | In a synthetic friend's open Shared with you list, one whole-account grant grew from one to three characters and picked up the owner's changed nickname. The friend opened a later character, returned and lost all three links on revocation. An unrelated character and owner-only controls were absent throughout. The API also covered an empty shared account and expiry of a broader grant while a narrower grant stayed active. | Exercised in Sroster browsers and the API. |
| Account / invitation code | The reference offers Copy and New code. Its existing code was left in place. | A synthetic friend generated a replacement. The owner kept their original account grant, failed to grant a different character with the retired code and succeeded with the replacement. Copy and paste into the other browser's invitation field matched the issued value. | Exercised in two Sroster browsers and the API. |
| Account / Share every character | The reference dialog includes future accounts and characters. It offers a recipient, permissions and duration. Closed before sending an invitation. | On 2026-11-30 the operator approved an explicit grant to all current and future Silkroad accounts. Verify recipient review, read and gameplay access, a newly enrolled account, expiry, overlapping narrow grants and revocation on an open connection. Keep unrelated and unassigned reporters outside the grant. | Exercised in two Sroster browsers and Axum. Cancelled the review, then confirmed a one-hour read-only grant. A third character appeared on a newly enrolled account in the already-open friend view. Upgrading to full gameplay preserved the deadline and the synthetic publisher acknowledged Start. Revocation removed detail and controls on the open page and retained the separate character grant. The API also denies access to an unassigned reporter and a character shared by an unrelated owner. Expiry prevented dispatch of a queued command. |
| Plan / capacity and billing | Reference displays character capacity, subscription management and code redemption. | Carry over gameplay functionality for all provisioned users. Exclude purchase, renewal and redemption. | Observed only |
| Preferences / appearance | Icon styles, full/simple views, computer and phone layouts, custom overview and resettable tours. | Save a local layout and verify it at both breakpoints. | Observed only |
| Preferences / features | Opened the Features tab; individual feature switches still need a persistence check. | Toggle an optional display feature and restore the original preference. | Observed only |
| World map / character focus | Select a reporting character in the reference sidebar to focus its position. | Open a character from the roster and verify that the map follows the correct reporter and server. | Exercised in Sroster |
| World map / character visibility | Each reporter has a visibility control. Show all restores the group view. | Hide the Bard while leaving the Blade visible, then restore all. | Observed in reference, exercised in Sroster |
| World map / training radius | The reference overlays the active training area. | Draw from the native training center with a game-unit radius and compare with the Blade’s moving position. | Observed in reference, exercised in Sroster |
| Map / remembered layers | The November 4 release describes saving each legend layer’s visibility. | Hide positions, reload, edit labels from a second tab, and restore both over live markers. | Sroster showed six positions with zero labels after the independent edits. Reloading after restoration showed all six names and positions. API tests cover simultaneous edits, read-only dashboard locks and isolation between players. [Reference changelog](https://sroverseer.com/changelog) |
| Map / pan, zoom and recenter | Recenter and zoom are available for a selected character. | Zoom to 2×, pan west, recenter and restore the original scale. | Observed in reference, exercised in Sroster |
| Map / monster sightings | World and character maps offer a monster layer. | Display the Blade’s fresh named sightings and coordinates, then hide the layer. | Observed in reference, exercised in Sroster |
| Character map / NPCs | Character map offers an NPC layer. | Compare a populated NPC or teleporter sighting with the bot and verify unavailable and empty states. | Observed only, live Sroster NPC layer currently empty |
| Character map / ground drops | Character map offers a drops layer. phBot supplies model, blue flag, enhancement and pickup availability for nearby ground items. | Display a known pickable ground item at its reported coordinates and handle empty and unavailable layers. | Layer and native attributes written. Populated live comparison pending. |
| Map / nearby players | Both reference maps offer player sightings. | Verify a nonparty player in the correct instance, respecting private visibility. | Blocked in Sroster, the documented native player reader is disabled |
| World map / events | The reference Events switch showed independent Deaths, Rares and Equipment filters and 1, 6, 12 and 24-hour windows. All categories were checked with 1 hour selected. Closed the layer to restore its earlier state. | Show an event at its sampled position after the reporter moves. Check all filters, expiry, open-view grant revocation, exact region and the distinct visible-empty state. | Reference controls inspected. Publisher, scoped API, browser layer and regressions written. Live markers remain to compare. |
| World map / terrain | Reference shows a terrain map around the selected coordinates. | Match world and instance tiles, coordinate orientation and transitions on a locally authorized asset source. | Observed only |
| Route planner / choose reporter | Plan route opens a character menu. Selecting the Blade opens the planner at its current position. | Select two characters in different regions and check each start. | Exercised |
| Route planner / destination | With the Blade and no teleports, clicking the map produced a read-only 30-unit, six-second preview with zero teleports and zero gold. | Compare native-path waypoints, length, time and cost for a known route, including paid and free links. | Earlier walking case exercised. Calculated teleport fare estimates written. Native comparison pending. |
| Route planner / map destination placement | The reference accepts a click in the map and opens a preview at the selected destination. | On an opted-in synthetic reporter, pick a fixed point after zooming, panning and resizing. Compare the marked location with the X and Y submitted to the API, edit those fields using the keyboard, and switch characters. Check that the marker belongs to the displayed region and choosing a point queues no calculation until submitted. | Sroster UI written. Browser acceptance deferred to the final pass. |
| Route planner / native path from the live position | phBot provides an XY pathfinder and a separate itinerary generator that includes teleports. | Try both modes with a permitted fresh reporter. Verify one calculation per request, unsupported mode, cancellation on grant change, the five-second native cadence, and a cross-region route with wait and teleport legs. Import the resulting script into the map and exercise the library, clipboard and download. | Sroster code and tests written, including walking across outdoor sections. Native verification deferred. Intermediate stops, explicit start, gate costs and job-safe filtering have separate acceptance work. [Outdoor acceptance](#outdoor-section-boundaries-in-native-walking--2026-12-01) · [phBot Paths API](https://plugins.phbot.org/phbot-api/paths) |
| Route planner / stops and editing | The planner offers destination, stop and start placement, marker and segment drag, context controls and fit route. | Insert, reposition, reorder and remove an intermediate stop and fit the resulting bounds. | Reference controls inspected. Sroster's manual waypoint editor and scoped compilation are written. Automatic routing across arbitrary stops remains. |
| Route planner / teleport rules | Any, no teleports and job-safe ferries appear as distinct choices. | Compare a route requiring a gate with the same route under each restriction. | Exercised no-teleport preview, other modes observed only |
| Route planner / scripts | Just walk produced a walk-script preview. Train here offered a 0–1000 radius. Setting 35 in the inspected unsaved draft left the walk output unchanged. | Compare walk and training script output, terminal radius, explicit zero and unavailable default. Exercise cave coordinates and a native training assignment on a disposable profile. | Reference preview inspected. Sroster source and regression coverage are written. |
| Route planner / reverse, undo and clear | Reversed the preview, undid the edit, cleared it and closed the planner. | Verify ordered stops, endpoints and draft validity after each operation. | Exercised in the reference. Manual editing and calculated or saved script reversals are written. Teleport steps require verified reciprocal links. Browser comparison remains. [Reverse acceptance](#reverse-calculated-and-saved-routes--2026-12-01) |
| Route planner / export and reuse | Calculated routes enable Copy, Save script and Download. Load and Paste a script are separate actions. | Round-trip a fixture script through each entry, including invalid input. | Observed only |
| Route planner / pasted walk scripts | SROverseer displays the original text in a read-only map preview. It accepts world and section coordinates, breaks the path at teleports and adds wait time. | Paste the same mixed script into both maps, then compare a 50-unit walk with and without a 5-second wait. | Exercised on 2026-11-30. Both maps showed 17 units, 19 seconds and one teleport for the mixed script. Sroster drew three waypoints in two legs. A 50-unit walk took 10 estimated seconds alone and 15 with the wait. A locked read grantee could preview. Revoking the grant denied the next API request and the test command queue stayed empty. |
| Route planner / script library scope | Load opens an account library for the selected server. The Legion library was empty. | Save a synthetic route, load it from another character on the same server and verify another user and server cannot see it. | Exercised on 2026-11-30 with two isolated browser sessions. The second character loaded the exact original text and reproduced the 50-unit, 15-second preview. Another server and a friend who could read the first character both had empty libraries. Deleting the entry returned the owner’s library to empty. |
| Route planner / grant changes during editing | Each library belongs to its player. Character visibility selects the server context. | Revoke a friend's only character while their map and unsaved script are open. | The map and library disappeared on the open friend's screen. The friend's own unsaved script remained available for recovery. API tests also cover duplicate concurrent saves, stale deletion after name reuse and locked dashboards. |
| History / event type | The filter offers deaths, levels, attacks, GMs, uniques, drops, messages, bot/connection and alchemy. | Replay a labeled event of each supported type and isolate it using the API and browser. Verify message arrival scope and encrypted chat separately. | Grouped filters and individual kinds written for History and Statistics. Live and browser checks remain. [Verification cases](#history-and-statistics-event-filters--2026-12-01) |
| History / date ranges | The event list has 24-hour, seven-day, 30-day and all-time options. | Check inclusion at the lower bound and paginate multiple equal-time events without repeats. | Observed only |
| History / item drops | Drops has All, Rare, Equipment and Party distribution views, an item search and five type filters. | Filter known drops by type, item name and model; preserve unclassified historical events. | Exercised in a Sroster release browser with seven synthetic events, six from equipment callbacks. Each type returned its expected item; a rare bow was also found by model. The live Legion reference had no drops in the selected period. |
| History / party-distributed loot | Reference release notes describe showing the receiving member when a party assigns an item picked up by another character. | Reconcile a genuine distribution across two reporters and show the recipient only within the authorized scope. | The adapter now reads the vSRO party notice after confirming its recipient ID and item fields in protocol sources. The first count-only Blade log check found no distribution marker. Same-notice and same-item fixtures are written, and a populated receipt on Legion remains to be verified. [Reference changelog](https://sroverseer.com/changelog) · [Verification cases](#party-distribution-history--2026-12-01) |
| History / level ups | The table shows when each character attained a level and how long it took, with a missing duration on the first observation. | Level up twice and reconcile level and elapsed time. | The release browser showed two fixture character increases and two job increases, with measured durations of 30 and 25 seconds and unknown initial baselines. All seven character increases collected by Sroster matched the reference by character and level, with timestamps within 90 seconds. The longer-running reference had 18 rows. |
| History / character and job levels | Level ups, Character and Job have 24-hour, seven-day, 30-day and all-time ranges. The initial level period was 30 days. | Isolate each progression and filter to a character without increases. | Exercised both progressions independently in the fixture browser. The live reference had character increases and an empty job list. A natural job increase remains open. |
| History / guild storage | The live reference asks a guild member to open storage in game. Its release notes describe items, gold and the observing character in History and the character’s Guild tab. | Distinguish never observed, unavailable, confirmed empty and populated stock. Compare visible reporters without combining independent owners. | The reference and live Sroster fleet both showed no confirmed store. Two Sroster release-browser fixtures showed separate stock, an unknown balance, a known balance, and retention after an unavailable read. API tests include revocation, independent owners and guild reassignment. A populated native comparison on Gorgonzola remains open. [Reference changelog](https://sroverseer.com/changelog) |
| History / carried gold changes | The reference has a Gold tab. Sroster stores character-scoped balance changes with their prior known balances. | Reconcile the Blade’s latest before/after amounts and filter out other characters. | Observed only in reference; exercised in Sroster |
| History / gold totals | The Gold tab compares daily closing balances, displays today, yesterday, average and the selected period, and describes 30 days of five-minute observations. | Compare fixed positive, negative, zero and missing days. Verify one partial day and exclude today from the completed-day average. | Exercised for carried balances and fixture personal deposits. Signed personal and guild adjustments are written and await live comparison. [Storage transfer evidence](#native-storage-transfer-adjustments--2026-12-01) |
| History / period and day start | The reference offers 7, 14 and 30 days with a local start time to the minute. | Change all three periods and apply a 04:15 boundary. Check spring and autumn clock changes. | Period selection exercised in both dashboards. Shifted day verified in Sroster browser and Axum. |
| History / group gold | The Gold tab describes per-group totals. | Filter to a one-character personal group and restore Every character. Revoke a grant while the character still belongs to the group. | Exercised in Sroster browser and Axum. Reference group figures need a same-period comparison. |
| History / gold transfers | The reference excludes personal and guild storage movements using phBot log evidence. | Compare deposits, withdrawals and a separate purchase across both accounts of storage. | Prior synthetic personal deposit verified. Native direction markers, scoped reconciliation and signed adjustments are written for personal and guild storage. Live fixtures for all four directions remain. [Storage transfer evidence](#native-storage-transfer-adjustments--2026-12-01) |
| History / daily summary | Browsed yesterday’s empty state and today’s populated summary. The day controls disallow future days. | Navigate between two local dates and verify per-character gold, kills, deaths, botting duration and EXP. | Exercised |
| Schedules / target | The reference form defaults to Every character. On the repeat check this was the sole option, despite six reporting characters. | The isolated Sroster browser saved a paused schedule for every owned character, changed it to one named character and retained that target after reload. The API dispatch test excludes characters controlled through a friend's grant. | Exercised in Sroster; individual targeting unavailable in the reference selector on this check. |
| Schedules / actions | The reference offers return to town, stop bot, start bot and disconnect. | In the isolated browser, saved a paused return schedule, switched it to disconnect, reloaded and deleted it. The scheduler fixture dispatched only reporters with the matching action enabled and stopped dispatch after grant revocation. | Exercised in Sroster. Live travel actions remain disabled. |
| Schedules / local time | The reference defaults to Return to town at 00:00 every day and shows a running clock in the browser's timezone. | The Sroster release form opened with those defaults and displayed Europe/Istanbul local time. The scheduler tests cover skipped and repeated wall-clock times. | Exercised in Sroster and observed in the reference. |
| Schedules / days | Weekdays selected Monday–Friday and Weekends selected Saturday–Sunday. An individual click after a reference preset cleared all seven indicators and disabled Add. Restoring Every day reselected all seven. | Saved and reopened Every day, Weekdays and Weekends in a paused fixture. Added Monday to the weekend, switched to a named character and retained Mon, Sat, Sun after reload. Removed the fixture schedule. | Exercised the presets in both. Custom-day persistence passed in Sroster. |
| Schedules / list and removal | The reference shows an empty schedule list on this account. | Create, edit, pause, resume and delete a future Blade schedule without residual commands. | Observed in reference, exercised in Sroster |
| Schedules / per-character dispatch results | The reference list was empty. Sroster needs a receipt for every dispatched action. | A release-browser fixture scheduled all four actions for 09:40 Europe/Istanbul, then enrolled a third publisher before that minute. Start and Stop returned three completed results each. Return to town and Disconnect returned two each, excluding the publisher with travel disabled. Each completed run showed the next day’s occurrence. The API withheld results after an account change or grant downgrade. | Exercised with three synthetic reporters and ten acknowledgements. |
| Notes / create | Adding a title opens the editor. | Create a private note and read its initial revision. | Exercised |
| Notes / edit text | Saving retained the title and body. | Reopen the note, edit its text, and reject a stale concurrent edit. | Exercised |
| Notes / add task | Added a to-do to the note. | Save a named task and read it back with its identifier. | Exercised |
| Notes / complete task | A task has a completion control. | Mark the task complete, reopen and verify its saved state. | Observed only in reference; exercised in Sroster |
| Notes / link character | The note editor retained the Blade selection. | Link the Blade, then verify a revoked character grant removes that link from subsequent reads. | Exercised |
| Notes / privacy | On 2026-11-30 the reference editor offered title, text, tasks, character links, reminders and completion. No recipient or note-sharing action appeared in the editor or list. The audit note was deleted. | Verify the author retains a personal note when the character grant changes and a friend cannot open it by ID. | Reference controls inspected. Axum and two independent Sroster browser sessions verified author isolation and removal of links in an open editor. |
| Notes / mark done | The completed note appeared in Done. | Mark done and filter the list by completion status. | Exercised |
| Notes / reopen | Switching the note back to open restored it to the open list. | Reopen a completed note, repeat both filters and verify task state survives. | Exercised |
| Notes / search | The notes page offers text search. | Search title, body and task text and verify private notes from other users stay hidden. | Observed only |
| Notes / character filter | The notes page offers a per-character filter. | Select one character, then revoke the underlying grant and repeat the same filter. | Observed only |
| Notes / delete | Confirmed deletion removes the note from the list. | Verify obsolete revisions are rejected and deletion removes the note and its links. | Exercised |
| Notes / clock reminder | The time trigger offers a local date and time. Reference help describes one bell notification. | Schedule one reminder across a local timezone boundary, restart and confirm it fires just once. | Observed only |
| Notes / level reminder | Reaches level requires a linked character. An already-reached threshold fires on its next update. | Report just below, at and above the target level, including duplicate reports. | Observed only |
| Notes / gold reminder | Gold above requires a linked character. Reference help describes evaluation on the next update. | Report equal to and above the threshold and verify the exact crossing semantics. | Observed only |
| Notes / death reminder | Dies is offered as a distinct trigger. | Record a live-to-dead transition followed by a second dead report and expect one notification. | Observed only |
| Notes / disconnect reminder | Goes offline is offered as a distinct trigger. | Disconnect the fixture, verify the offline threshold and confirm reconnect does not repeat the reminder. | Observed only |
| Notes / bot-stop reminder | Bot stops is offered separately from disconnection. | Stop a running test bot while telemetry continues and deliver the reminder exactly once. | Observed only |
| Items / cross-character search | Everywhere, Carried, Storage, Guild and Stall filter the same search. Carried results included bag and pet slots. | Search across characters and check each source, including unpublished private stall stock. | Exercised all five reference filters. A Sroster fixture found an item in both a bag and an unpublished stall, and excluded the stall from the anonymous market. |
| Items / multiword matching | Typing two characters starts the search. Words match within the item name in any order. | Type reversed, mixed-case words and reconcile returned item names and slots. | The same two-word search returned 13 matching bag and pickup-pet slots on both live dashboards. |
| Items / quantity and places | The reference summary summed stack quantities and counted matching slots. | Reconcile totals across pages, unknown quantities and grant revocation. | Verified the reference summary against its table. Sroster's release browser showed three fixture items in two places and one in one place after filtering to Stall. The API regression measures totals across pages and reports unknown quantities separately. |
| Market / server and availability | Server selector showed Legion. The market reported that there was no open listed stall on this server. | Switch between servers with different published stalls, including an empty server. | Exercised the empty Legion reference market. In Sroster, published stalls on two synthetic servers, switched between them anonymously and withdrew each stall while the guest view was open. A populated reference comparison and native phBot capture remain open. |
| Market / item and category | Search, All, Weapons, Armor, Shields, Accessories and Other. | Search a known item and verify each category over owner-published stock. | Exercised all six controls in the reference and in the populated Sroster fixture. Each category returned the expected item and mixed-case search returned the bow. The reference server had no stock for a search comparison. |
| Market / ordering | The sort menu offered Cheapest, Dearest and By name. | Publish three priced test items and verify all three orders. | All three reference options exercised and Cheapest restored. Sroster browser ordered five synthetic listings by ascending price, descending price and name; API tests also crossed a 50-row page boundary. Populated reference ordering remains open. |
| Overlay / private selection | The reference offers a checkbox for each of the six characters. | A newly provisioned owner publishes nothing until selecting their own character and issuing a link. | Observed in reference, exercised in Sroster |
| Overlay / OBS source | The reference describes a transparent 460×900 browser source with additional height for multiple characters. | Open the anonymous source and verify transparent document and body backgrounds. | Observed in reference, exercised in Sroster |
| Overlay / separate drops source | A switch separates the drop alert from the character panel. | Open both addresses and verify the drops credential cannot expose panel stats. | Observed in reference, exercised in Sroster |
| Overlay / placement | The four corner choices are top left, top right, bottom left and bottom right. | Save bottom right and check the public source's alignment. | Observed in reference, exercised in Sroster |
| Overlay / hidden names | The character-name toggle is independent of the stats. | Verify the server response and rendered source contain only per-overlay aliases. | Observed in reference, exercised in Sroster |
| Overlay / level and EXP | The reference offers level and EXP on each panel. | Turn the pair on and off and compare against private telemetry. | Observed in reference, exercised in Sroster |
| Overlay / HP and MP | Health and mana are controlled together. | Compare both meters and their maximums with a selected reporter. | Observed in reference, exercised in Sroster |
| Overlay / job | Job level, EXP and nickname are a separate option. | Enable job fields with a consenting character and verify they are withheld when disabled. | Observed in reference, field and hidden-nickname projections tested in Sroster |
| Overlay / session | The reference offers session EXP, gold, kills, deaths and drops with a reset action. | Reset while an event is in flight and verify each total independently. | Observed in reference. Sroster code includes confirmed personal-storage adjustment for session gold. Final fixture and OBS checks remain. |
| Overlay / drop cards | Cards can be shown independently of character panels. There are rare-drop and blue-item test actions. | Verify real and sample card display, attributes, disappearance and source isolation. | Earlier fixture projection and samples exercised. Native counts and scoped art written. [Art acceptance](#native-drop-card-art--2026-12-01) |
| Overlay / sample characters | The preview offers 20-second sample characters. | Verify samples expire automatically without changing live character data. | Exercised in Sroster’s private browser preview and API |
| Overlay / rarity filter | Rares only, rares and blues, or every drop. | Verify each filter with separately identified ordinary, rare and blue items. | Native pickup counts and filtering written for matched vSRO drops. Blade and OBS checks remain. [Overlay evidence](#overlay-drop-filters--2026-12-01) |
| Overlay / lifetime | A card can pop up temporarily or remain among the latest drops. Temporary choices are 5, 8, 12 and 20 seconds. | Check each expiration boundary, persistent stacking and a session reset. | Reference choices observed, both Sroster modes and time windows exercised in fixtures |
| Overlay / look | The panel offers dark and light looks. | Compare the saved choice in the preview and the OBS source. | Exercised in the Sroster preview, public appearance projection verified in fixtures |
| Overlay / scale | The panel offers 75%, 100%, 125% and 150%. | Measure each size and check all four corner placements. | Exercised at all four sizes and four corners in Sroster |
| Overlay / link rotation and revocation | The reference offers a new address that invalidates the old one. | Rotate or revoke while the old sources stay open and confirm their data disappears. | Observed in reference, rotation tested in Axum, open-source revocation exercised in Sroster |
| Overlay / drops and links | Test-drop and sample-character controls, drop rarity, duration, panel theme/scale, new session and link rotation. | Use synthetic drops; verify stacking, expiry, reset and revocation of the previous URL. | Observed only |
| Alerts / delivery | In-app, per-device push and Discord webhook channels, each with delivery controls. | Verify a local test recipient for each transport and disable/revoke it. | Observed only |
| Alerts / rules | Events include bot state, disconnection, death, nearby players and GMs, job enemies, level-ups, uniques, alchemy, stall sales and item watch words. | Replay labeled events and check routing, filtering and duplicate suppression. | Observed only |
| Alerts / In the app | Enabled in the reference. Offers Send test alert. | Send a private in-app test, mark it read, disable the channel and check delivery refusal. | Exercised in Sroster |
| Alerts / Push | Turn on here enrolls a device. Test is disabled until enrollment. | Enroll two devices, test each with its browser backgrounded, confirm OS display and tap-through, remove one, then confirm the remaining device still receives an opted-in alert. Verify quiet hours, Safari Home Screen enrollment, expired providers, explicit sign-out and backup restore. | Web Push protocol, per-device API and UI, service worker and regressions written. Provider and browser checks remain for the final pass. [Web Push encryption](https://www.rfc-editor.org/rfc/rfc8291) |
| Alerts / Discord | Add webhook is available. Delivery is disabled without a webhook. | With an isolated test channel, save a webhook and confirm it sends only after opt-in. Check test receipt, rate limits, quiet hours, revoked sharing, rotation, removal and recovery without replay. | Sroster settings, encrypted destination, background queue and tests written. Verify with a dedicated test channel in the final pass. No live Discord delivery was exercised during implementation. |
| Alerts / Offline | The bot stopped reporting. Help distinguishes this from a game disconnect. | After 90 seconds without a publisher report, send one alert and re-arm on reconnect. | Exercised in isolated Sroster fixtures |
| Alerts / Game disconnect | phBot lost the game-server connection. | Keep the publisher running, simulate a game disconnect, and deduplicate callbacks. | Exercised in Sroster with repeated native callbacks and a delayed publisher retry |
| Alerts / Back in game | The game connection recovered. | Distinguish successful game login from the publisher reconnecting. | Exercised in Sroster fixtures, including a different rejoining account |
| Alerts / Uncommanded stop | Stops from SROverseer are excluded. | Compare a native stop with an acknowledged Sroster stop. | Exercised on the Blade, commanded-stop suppression passed in fixtures |
| Alerts / No progress | While botting, no EXP, SP, gold or kills for 10, 15, 20, 30 or 60 minutes. Tracing and dead characters are excluded. The reference selected 15. | Exercise all five thresholds together. Check progress, level changes, session change, missing evidence, duplicate reports, restart and restore, queued outbound cancellation, quiet hours and shared grant revocation. On the Blade observe native tracing and all four counters through the same reporting window. | Settings, report detector, all three delivery channels and regressions written. Final verification pending. |
| Alerts / Death | Died is enabled. | Deduplicate a native death event in the private inbox. | Observed only |
| Alerts / Repeated deaths | Three deaths within 30 minutes. Enabled. | Receive a separate repeated-death receipt on the third qualifying event. | Observed only |
| Alerts / Transport death | Pet or transport died is enabled. | Compare the native transport death event with the character’s private receipt. | Observed only |
| Alerts / Login queue | Completion after at least one minute in the login queue. | Exercise below, at and above one minute, including ordinary slow joins and server-full refusals. | The documented phBot events supply connection and join milestones. The gateway's successful `0xA102` queue ID is the token for the connection handoff. A phBot fixture with genuine queue entry and completion is still required for timing. [phBot events](https://plugins.phbot.org/phbot-api/events) · [Gateway login protocol](https://github.com/TheOpenSRO/OpenSRO/blob/3b2bd7207a4b0c00cae328dde9fea5a01c65c5de/docs/protocol/opcodes/login.md) |
| Alerts / Nearby GM | GM nearby is enabled. | Receive a scoped native GM sighting. | Observed only |
| Alerts / GM message | GM message is enabled. | Verify the arrival indicator with test message metadata and the account privacy settings. | Observed only |
| Alerts / Private message | Private message is enabled. | Notify the intended owner without disclosing private chat to public shares. | Observed only |
| Alerts / Player attack | Attacked by a player is enabled. | Receive the character-scoped native event. | Observed only |
| Alerts / Nearby hunter | Hunter nearby is disabled by default. | Enable it and check a native hunter sighting. | Exercised with a synthetic native hunter event and saved browser preference |
| Alerts / Nearby thief | Thief nearby is disabled by default. | Enable it and check a native thief sighting. | Exercised with a synthetic native thief event |
| Alerts / Level up | Level up is enabled. | Deliver one receipt for an accepted level increase on the correct character. | Observed only |
| Alerts / Unique | Unique spawned is enabled. | Receive the named unique from a fixture event. | Observed only |
| Alerts / Alchemy | Alchemy finished is disabled by default. | Turn it on, publish a completed alchemy event and check its recipient. | Observed only |
| Alerts / Stall sale | Item, buyer and price come from the bot log. | Verify a synthetic sale at the correct quantity and price. | Written from native stall packets. Live delivery pending. |
| Alerts / Expiring Premium or VIP | Reference describes alerts at under three days and under one day of the in-game entitlement. | Capture both thresholds once per entitlement and compare overlapping Premium and VIP periods. | Independent thresholds and delivery checks are written. Positive VIP source verification and live delivery remain. [Verification cases](#vip-expiry-and-warnings--2026-12-01) |
| Alerts / Rare drops | Equipment drops can be limited to rare seal grades. | Match a native rare equipment drop and its name. | Observed only |
| Alerts / Watch words | The watch list accepts matching names from loot, purchases or trades. | With a fixture inventory, match an added word once and remove it. | Observed only |
| Alerts / Shared characters | Their alerts too is disabled by default. | Enable for a friend, check delivery, revoke access and verify the open inbox loses the entry. | Observed only |
| Alerts / Quiet hours | From and to use the user's timezone. In-app history remains visible while phone and Discord delivery pause. | Exercise a window spanning midnight and a daylight-saving transition. | Observed only |
| Alerts / Weapons drops | Equipment category switch is disabled by default. | Enable and match a fixture item in this category without matching the others. | Observed only |
| Alerts / Armor drops | Equipment category switch is disabled by default. | Enable and match a fixture item in this category without matching the others. | Observed only |
| Alerts / Shields drops | Equipment category switch is disabled by default. | Enable and match a fixture item in this category without matching the others. | Observed only |
| Alerts / Accessories drops | Equipment category switch is disabled by default. | Enable and match a fixture item in this category without matching the others. | Observed only |
| Quiet hours / Died exception | Separate exception switch is disabled while quiet hours are off. | Send this isolated event during quiet hours with the exception off and on. | Observed only |
| Quiet hours / Disconnected from the game exception | Separate exception switch is disabled while quiet hours are off. | Send this isolated event during quiet hours with the exception off and on. | Observed only |
| Quiet hours / GM nearby exception | Separate exception switch is disabled while quiet hours are off. | Send this isolated event during quiet hours with the exception off and on. | Observed only |
| Quiet hours / GM message exception | Separate exception switch is disabled while quiet hours are off. | Send this isolated event during quiet hours with the exception off and on. | Observed only |
| Quiet hours / Attacked by a player exception | Separate exception switch is disabled while quiet hours are off. | Send this isolated event during quiet hours with the exception off and on. | Observed only |
| Quiet hours / Unique spawned exception | Separate exception switch is disabled while quiet hours are off. | Send this isolated event during quiet hours with the exception off and on. | Observed only |
| Quiet hours / Reminders exception | Separate exception switch is disabled while quiet hours are off. | Send this isolated event during quiet hours with the exception off and on. | Observed only |
| Alerts / quiet hours | Quiet hours, per-event exceptions, shared-character alerts and recent alerts are exposed. | Test local time rollover, a daylight-saving repeat, an allowed exception and a revoked share. Confirm muted events do not reappear after the window. | Sroster editor, settings API, Discord and device policy, and regressions written. Channel execution remains for the final pass. |
| Changelog / historical behavior | Releases describe delta uploads with periodic full snapshots, background-tab throttling, guild storage provenance, item-card links, and mobile layouts. | Verify these behaviors independently with a reconnect, hidden tab, mobile viewport and synthetic public link. | Hidden-tab roster throttling written. Final checks are listed under [Background roster updates](#background-roster-updates--2026-12-01). |
| Items / anchored detail card | November 28 describes hovering on a computer and tapping on a phone across inventory, storage, stalls and drop lists. The Blade's reference inventory showed a +10 Dragon Blade in worn slot 6. | Open that weapon in Sroster, then open a synthetic card at phone width and dismiss it by keyboard. | Exercised in Sroster on 2026-11-30. The live weapon showed quantity 1, enhancement +10 and durability 181. At 390 pixels the fixture card fit beside the screen edge and showed model 1601. Enter opened the card and Escape dismissed it. The publisher's optional model field passed the adapter/API test. A live model from that publisher revision still needs a staged update. [Reference changelog](https://sroverseer.com/changelog) |
| Item pictures / themes and download | November 25 describes light and dark pictures of inventory items and drops, optional character name, image download and clipboard copy. | Compare item identity, enhancement and source stats in both themes with the character name visible and hidden. Open the downloaded picture and check clipboard image support. | On 2026-11-30 a 390-pixel release browser rendered the dark anonymous-name and light named versions of a synthetic +7 glaive. Rust decoded the PNG responses at 720 pixels wide and verified a slot change rejected the old fingerprint. The new picture uses reported text stats. Game art, seal styling and blue options still need native evidence. |
| Item pictures / seven-day share | The reference can give an owned item or drop a seven-day picture link. Updating the card keeps its address. The reference associates some sharing actions with a paid plan. | Issue a free link, change appearance and name visibility, then check expiry, revocation, anonymous card projection and Discord preview. | Exercised in two isolated browser origins on 2026-11-30. An anonymous visitor received a 720 × 354 PNG. The owner changed it to the light theme with a character name. The same URL returned a 720 × 410 PNG. Revocation removed the link from management and the next guest request failed. API tests cover the seven-day deadline, an item leaving its slot, concurrent-edit protection and gameplay-friend denial. External Discord rendering remains unverified. |
| Map & 3D / first open | The beta tab explains that opening a previously unseen location can upload local game files from phBot to the reference service. It offers Open and a remember-choice checkbox. | Verify first-use disclosure, dismissal and remembered choice before testing the viewer. | Observed only |
| Map & 3D / inactivity | After 15 minutes idle, the reference paused the live map and 3D view. Continue restored access to the map tabs. | Leave the viewer idle, verify updates stop and resume it against the same character. | Exercised |
| Map & 3D / live scene | With permission for the Blade’s current Mirror Dimension scene, the viewer loaded world assets and rendered terrain, trees, animated party members, guild and character labels, buffs and the local status HUD. | Reproduce this scene after the non-3D milestones. Compare geometry, placement, labels, character appearance and effects separately. | Exercised |

### 3D reference checks — 2026-11-30

The following rows use the Blade’s authorized Mirror Dimension scene. The plugin was live and the account had access to that character. The browser showed asset categories, a ready-file count and loading percentage before rendering the forest and party. The local reference capture contains only the scene. The final renderer milestone depends on all non-3D milestones and on scoped access to scene data through the backend.

In the settings follow-up the same authorized scene rendered again. Effects opened a Settings panel over the scene. The main agent inspected all 37 controls and recorded the exact choices, selected values, groups and dependencies across Video, Names and SROverseer. Cancel closed the panel without a settings change, and the browser returned to Map. The values show the inspected account state. Reset, a changed value’s effect, persistence and access outside the owned scene still need their fixtures. [Detailed viewer settings](FEATURES.md#3d-viewer)

| Viewer entry or behavior | Reference outcome | Sroster acceptance after the non-3D milestones | Evidence |
| --- | --- | --- | --- |
| Asset loading | On first open the images stage showed 134 ready files at 53%, then the terrain appeared. On two later opens of the same authorized Mirror Dimension scene, progress reached 67% and the viewer reported 196 ready files, waiting for the server. The settings follow-up successfully reopened that scene. | Verify first-load progress, reopens and recovery when the asset server stops advancing. | First render and later successful reopen exercised. Stall recovery open. |
| Local character HUD | Name, level, HP, MP and active buff icons appeared over the canvas. | Reconcile the four measurements and buff list with the same live character report. | Exercised |
| Party rendering | Party members had distinct labels and moving models over the terrain. Guild names and animated rings were visible. | Compare same-tick positions, nameplates and effects for two party members. | Exercised |
| Owned and shared appearance | The viewer describes real equipment for owned and shared characters. | Compare worn items for an owned character and an explicitly shared character. | Observed only |
| Unshared players | The viewer describes approximate appearance inferred from race and last skill. | Render an unrelated fixture with the approximation and verify private equipment data stays inaccessible. | Observed only |
| Rotate | Drag rotates the view according to the in-scene help. | Drag over the canvas and compare the camera angle without changing the character position. | Observed only |
| Zoom | The viewer advertises scroll-to-zoom. | Scroll in and out over the canvas and confirm bounds and restoration. | Observed only |
| Ground walking | Help limits click-to-walk to a stopped bot. | Verify rejection while running and an acknowledged route on a stopped test character. | Observed only |
| Teleport interaction | The help distinguishes usable teleports from scenery. | Use a disposable scene with a known portal and verify the destination. | Observed only |
| NPCs and stalls | The viewer identifies NPC and stall interaction as unsupported. | Select a fixture NPC or stall without sending a town or trade command. | Observed only |
| Scene audio | The viewer describes silent rendering. | Verify the default sound behavior against the reference scene. | Observed only |
| Page expansion | Expand covered the page, then Back into the page restored the embedded view. | Round-trip the two layouts while preserving the selected character. | Exercised |
| Browser fullscreen | A separate Full screen button is available. | Enter and exit browser fullscreen without losing camera or scene. | Observed only |
| Detached window | A separate window action is available. | Open the viewer in its own window and enforce permissions on revocation. | Observed only |
| Character inventory overlay | Opening and closing the inventory toggled the toolbar’s pressed state. The button advertises the I shortcut. | Verify pointer and keyboard activation and reconcile displayed slots with the inventory API. | Exercised for pointer, shortcut observed only |
| Pet inventory overlay | Pet inventory independently toggled its pressed state. | Open and close a summoned pet’s bag and compare it with the pet data. | Exercised for pointer |
| Settings defaults | A Default control is present on all three settings tabs. | Change one value and restore defaults without disturbing the character’s phBot settings. | Observed only |
| Video / Graphic Quality | The settings dialog offers a selector for this setting. | Switch between low, middle, high, large-scale battle and custom presets and inspect the resulting values. | Observed only |
| Video / Shadow Detail | The settings dialog offers a selector for this setting. | Compare disabled, circle and detailed shadows around the same character. | Observed only |
| Video / Background Sight Range | The settings dialog offers a selector for this setting. | Compare near and far terrain visibility at the minimum and maximum values. | Observed only |
| Video / Character Sight Range | The settings dialog offers a selector for this setting. | At a fixed camera position, verify the distance at which a fixture character appears. | Observed only |
| Video / Water Reflection | The settings dialog offers a selector for this setting. | Toggle reflections on a water scene and compare its surface. | Observed only |
| Video / Water Detail | The settings dialog offers a selector for this setting. | Compare low and high water detail in the same scene. | Observed only |
| Video / Metallic Sheen | The settings dialog offers a selector for this setting. | Compare the same metallic equipment while changing sheen. | Observed only |
| Video / Light Effect | The settings dialog offers a selector for this setting. | Toggle scene lighting effects and verify the selected setting persists. | Observed only |
| Video / Texture Filtering | The settings dialog offers a selector for this setting. | Compare an angled texture with filtering on and off. | Observed only |
| Video / Texture Detail | The settings dialog offers a selector for this setting. | Compare low and high resolution on the same surface. | Observed only |
| Video / Lens Flare | The settings dialog offers a selector for this setting. | Toggle lens flare while looking toward the scene light. | Observed only |
| Video / Bloom Effect | The settings dialog offers a selector for this setting. | Toggle bloom around a known bright effect. | Observed only |
| Video / Dynamic Animation | The settings dialog offers a selector for this setting. | Compare repeated animation with the setting enabled and disabled. | Observed only |
| Video / Effect Quality | The settings dialog offers a selector for this setting. | Compare the same skill at two effect quality levels. | Observed only |
| Video / Display Friendly/Enemy | The settings dialog offers a selector for this setting. | Check the display of friendly and enemy fixture entities separately. | Observed only |
| Names / Own Name | The settings dialog offers a switch for this setting. | Toggle only the selected character’s nameplate. | Observed only |
| Names / Other Name | The settings dialog offers a switch for this setting. | Toggle a second player’s name independently of the owner’s. | Observed only |
| Names / Monster Name | The settings dialog offers a switch for this setting. | Check a monster label before and after toggling it. | Observed only |
| Names / NPC Name | The settings dialog offers a switch for this setting. | Check a town NPC label before and after toggling it. | Observed only |
| Names / Guild Name | The settings dialog offers a switch for this setting. | Toggle the guild line while preserving the character name. | Observed only |
| Viewer / Character (HP / MP) | The settings dialog offers a switch for this setting. | Toggle only the character HUD and compare its values when restored. | Observed only |
| Viewer / Experience (EXP) | The settings dialog offers a switch for this setting. | Toggle the experience display and match the restored value to telemetry. | Observed only |
| Viewer / Buffs | The settings dialog offers a switch for this setting. | Toggle buff icons independently of particles on the character. | Observed only |
| Viewer / Selected target | The settings dialog offers a switch for this setting. | Select a fixture target and toggle its HUD. | Observed only |
| Viewer / Show FPS | The settings dialog offers a switch for this setting. | Toggle the switch and confirm the overlay reports a frame rate, then restore the original setting. | Exercised switch and restored it; FPS value unverified |
| Viewer / Pause when unused for | The settings dialog offers a selector for this setting. | Set a short idle period and confirm pause and resume at the configured interval. | Observed only |
| Viewer / Hide buff effects | The settings dialog offers a switch for this setting. | Suppress visual auras while retaining active buff icons. | Observed only |
| Viewer / Hide skill effects | The settings dialog offers a switch for this setting. | Suppress projectiles and hit effects while retaining the casting animation. | Observed only |
| Viewer / Hide weapon effects | The settings dialog offers a switch for this setting. | Suppress enhancement glows and rare-item particles on eligible equipment. | Observed only |
| Viewer / Quality | The settings dialog offers a selector for this setting. | Compare two picture presets without changing source game data. | Observed only |
| Viewer / Smooth edges and sharpen | The settings dialog offers a switch for this setting. | Compare a high-contrast edge at the same zoom. | Observed only |
| Viewer / Sharper ground textures | The settings dialog offers a switch for this setting. | Compare a distant road or floor at a fixed camera angle. | Observed only |
| Viewer / Softer glow | The settings dialog offers a switch for this setting. | Verify the relationship with the Video bloom setting. | Observed only |
| Viewer / Mist in the valleys | The settings dialog offers a switch for this setting. | Compare terrain fog at two elevations. | Observed only |
| Viewer / Light that follows the clock | The settings dialog offers a switch for this setting. | Compare a fixed location at two in-game times. | Observed only |
| Viewer / Steadier camera | The settings dialog offers a switch for this setting. | Follow the character on a step or past a wall and compare camera movement. | Observed only |
| Viewer / Finer character lighting | The settings dialog offers a switch for this setting. | Compare a lit model with the option on and off. | Observed only |

### Character subpanels

Prerequisite for this table: Connected Blade; other characters available for comparison.

| Entry point | Reference finding | Sroster acceptance check | Evidence |
| --- | --- | --- | --- |
| Statistics / Live, History, Events, Drops | Current details, graph ranges, marks, event search and item-type filters. A second signed-in pass saw the full Details list and hourly EXP rate points from midnight. | Compare fresh, stale, missing and zero reports. Select a mark and move among History, Events and Drops. Revoke a grant while the view is open, and change characters with different data. | Reference observed. Four Sroster tabs, hourly chart, grouped event choices and owner-only message arrivals written. Native Ping, full Details, Party distribution and final verification remain. [Statistics UI rows](FEATURES.md#character-page-layout-and-nested-controls) |
| Statistics / History → Marks → Mark now | The signed-in reference dialog accepts a name and describes a starting point for charts, events and drops. The Mark save button would persist a reference-account entry. | Save the same name for two selected Sroster characters, reopen its history link and check another player cannot use the link. | Dialog observed. Automatic approval review declined a durable reference-account mark. Creation, reload and isolation exercised in the local browser. |
| Statistics / events and drops since a mark | The reference dialog describes filtering both views. | Created a two-character mark in a three-character fixture. Earlier drops disappeared, two new in-scope drops appeared and an out-of-scope one stayed out. Deletion restored all five underlying drops. | Exercised in Sroster. |
| Statistics / History ranges | The reference offers 6 h, 24 h, 7 days and 30 days. | Switched the live Blade between all four periods. The local API returned 72, 96, 84 and 120 windows, and the table distinguished missing periods from measured zeroes. | Exercised in Sroster |
| Statistics / EXP % and SP per hour | Both rate charts are labeled in the reference. | Compute interval-weighted rates over measured seconds, skipping disconnected gaps and intervals crossing the period start. The API fixture gained 0.05 levels and 10 SP in 60 seconds, yielding 300% and 600 SP per hour. | Exercised in the API and rendered for the live Blade. Reference sampling formula unverified. |
| Statistics / Level, Gold and Kills | The reference includes all three charts. | Plot latest measured level, retained carried gold and observed kill-counter gains with their time coverage. | Exercised in Sroster |
| Statistics / Drops, Rare drops and Deaths | Three event-count charts are labeled. | Compare a chart since a group mark to known event counts. Switching to the other synthetic reporter showed its one later drop. The live Blade rendered all eight supported series. | Exercised in Sroster |
| Statistics / Ping | The Live metric matched the Blade’s roster value at `66 ms`. History has a separate Ping chart. | Verify the source against phBot, then compare the sampled series and a reporting gap. | Live reading and private chart are written. Comparison with the reference remains. [Acceptance cases](#game-host-ping--2026-12-01) |
| Character map / 2D | Recenter, plan route, zoom and toggle players, party, monsters, NPCs and drops. | Zoom and filter the same reported position, then restore the starting view. | Observed only |
| Inventory / carried bag | Rows show slot, item and quantity. | Compare the Blade’s carried slots with the native inventory and with the private character API. | Observed only (Sroster live read passed) |
| Inventory / Sort | The reference carried bag has a Sort action. | On an opted-in disposable character, record slots and quantities, request sorting, wait for the receipt and compare the next changed inventory. Repeat the visibility check on a read-only grant, equipment and an unopted character. | Reference observed only. Sroster exercised with two browsers and a synthetic publisher. Both saw stacks of 4, 23 and 2 change slots after the acceptance receipt. The control appeared only on the opted-in owner’s carried bag. The plugin test covers a missing API, declined request and changed game login. Gorgonzola has zero sort opt-ins. |
| Inventory / Refresh | Used Refresh on the live Blade’s carried bag and empty job pouch. Each returned to the same selected tab. The reference did not show whether phBot sampled again. | Change a fixture item and fetch the latest publisher report without switching containers. Exercise the same read as a friend. | Exercised in both browsers. Sroster refetches the private snapshot, including the guild observation when applicable. Pending publisher updates retain their normal cadence. |
| Inventory / Avatar | Dedicated grid has slot, item and quantity columns. | Verify an equipped avatar item against its native slot and show an empty grid for an empty container. | Reference observed. vSRO adapter, API, grid and fixtures are written. A populated native comparison remains. [Acceptance cases](#avatar-inventory--2026-12-01) |
| Inventory / Job | Dedicated grid has the same three columns. | Verify job equipment is distinct from the job pouch and carried inventory. | Observed only |
| Inventory / Job Pouch | Refreshed the live Blade’s empty pouch and remained on the Job Pouch tab. | Insert one fixture pouch item, check its slot and quantity, then remove it and refresh. | Sroster’s read-only friend saw slot 5 with five units, then an empty pouch on Refresh. |
| Inventory / Pet | Pickup pet items appear in their own tab. | Compare the summoned pickup pet’s bag with the plugin and exercise the unsummoned state. | Observed only |
| Inventory / Transport | Has a separate refreshable container. | Check transport cargo independently of pickup-pet items using a transport fixture. | Reference observed. A Sroster owner saw eight units at transport slot 1. After a new report and Refresh, the transport was unavailable and the pickup pet still held nine units in slot 0. |
| Inventory / storage observation time | The November 25 changelog distinguishes a content change from a periodic full report for personal and guild storage. | Keep the observation time fixed across an unchanged report and input reordering. Advance it when an item quantity, slot, availability, account or installation changes. | Exercised in Axum and the release browser. Repeated reports advanced only the report clock. Changing the fixture quantity advanced the content clock. The live upgrade retained all 36 container records and six reporters. [Reference changelog](https://sroverseer.com/changelog) |
| Inventory / Storage | Personal storage has its own slot grid. | Check never-opened storage, an empty opened store and one populated slot. | Observed only |
| Inventory / Guild | Guild storage is separate from personal storage. | Compare the reporting character and last-known guild contents, checking the time and identity of the observation. | Observed only |
| Inventory / Exchange | Shows a toggle to reject all incoming requests. | Send a disposable incoming request on both sides of the toggle and check the saved policy. | Native settings read and reviewed edit implemented. Incoming-request behavior and saved readback remain unverified. |
| Chat / channels | The earlier visit recorded 15 tabs and mentioned Block. The follow-up independently observed 14 visibility choices in the unpaired Chat Tabs menu and separate tabs for reporter scope. [Exact browser controls](FEATURES.md#shell-roster-and-personalization) | Test encryption using synthetic chat. Confirm readers and public links cannot retrieve conversations. Compare actual native channel types against observed labels and exercise older-page handling during live refresh. | Browser playback, native-type filters and scoped sending written. Named channel mapping, paired reference behavior and final checks remain. |
| Chat / outbound send | phBot documents general, private, party, guild, union, stall, note and global sends for its chat API. [phBot chat API](https://plugins.phbot.org/chat-api) | On a disposable upgrade to v10, check ciphertext storage, shared-view refusal, a locked or revoked browser session, login and key changes, and lost acknowledgements. In the browser test recipient validation, explicit global confirmation and an ambiguous retry. Use a consenting recipient for any eventual Blade send. | Owner-only queue, native dispatch, browser composer and regressions written. Final verification pending. |
| Training area / Training | Area creation, current position, radius and pick radius controls. | On a disposable profile, create the first circular camp and a second disabled camp, then select one through the live selector. Compare a manual cave position and a copied reported position. Edit each radius independently and verify the saved position, activation, script and unrelated values after phBot reloads. Exercise a case-variant duplicate, a changed grant, a stale native edit and a missing or partial saved list. | Scoped reads, reviewed circular camp creation and coordinate and radius edits, publisher readback and regression fixtures written. Schema v35 to v36 and runtime checks are deferred. Polygon geometry, rename and delete remain. [Training API](docs/api.md#saved-training-areas-and-settings) |
| Training area / Radius | The Blade’s active Overnight camp showed a 35-unit radius and a separate 30-unit pickup radius. | Require explicit radius permission for this character. Change 35 to 36, observe a fresh native report, then restore 35. Keep the pickup radius and party controls intact. | Exercised in Sroster and matched in the live reference |
| Training area / Conditions | Level, Time, Not Attacked and Script Finished select a saved area. | Check matching and nonmatching conditions and untouched siblings in a disposable profile. | Saved level rules and reviewed edits written. Three other native formats remain. [Dated evidence](#saved-training-conditions-and-execution-switch--2026-12-01) |
| Training area / Collision | Collision detection, obstacle and drop navigation, and location exclusions. | Compare the profile round-trip with collision detection and obstacle navigation toggled independently. Exercise a missing navmesh and a route using Guide or Advice NPCs. | All eight fields mapped. Native path outcomes remain. |
| Training area / Options | Movement, event objects, equipment and repair options. | Read and round-trip movement flags and both automatic Reverse Return settings on a disposable profile. Verify the draft across tabs and compare before and after a grant downgrade. | All 21 fields mapped. Native effects remain. |
| Training area / Script | Town script continuation, failure behavior, avoidance and walk delay. | Change Skip town script as an eligible user and confirm the same native value appears in Town. Submit the other surface’s prior revision after a native save and verify rejection. Compare the current script definition after each attempt. | All 14 fields mapped, with the shared Town switch and three typed delays. Native effects remain. |
| Training area / Assign walk script | The native API assigns a path to the active camp. The owned Legion profiles contain empty polygon arrays and provide no populated polygon format. | Verify v36 to v37 preserves prior camp frames and receipts. Assign a compatible library entry on the Blade’s disposable profile, compare the native active area and path before and after, then restart phBot and verify the reference still points to the stored file. Test changed camp, deleted route, unsupported commands and the wrong player or server. | Active-camp assignment, scoped API and receipts, Windows file materialization, browser workflow and regressions written. Inactive-area assignment, clearing and native verification remain. [Assignment API](docs/api.md#assign-a-saved-walk-script) |
| Training area / Flowers | Master summon switch, five item and position slots, map placement and explicit clear. | Save, read and restore a populated native configuration and observe a summon. | Written · native encoding, effects and browser checks pending |
| Attack / Attack | Ordered attack list, filters, skill priority and target preferences. | Edit fixture skills by monster group and verify exact strings, duplicate slots and order. Compare native Imbue choices, damage-over-time thresholds and single-player protection. | Reviewed skill lists, learned Imbue, targeting, single-player protection and damage-over-time handling written. Native verification remains. |
| Attack / Buffs | Ordered buffs, attack-time buffing and spirit choices. | Compare reported buff groups, thresholds, Spirit, reflection, recast and Bad Status settings across readback. | Learned buff lists, Bad Status and mapped scalar settings written. Native effects remain. |
| Attack / Party and Party Options | Targeted party buffs and nearby-player rules. | Compare per-player rules and fallback behavior. | Per-skill native rows and recipients, learned ranks, current player suggestions and nearby controls written. Native saves and cast behavior remain to verify. |
| Attack / Resurrect | Ordered skills, party selection, retry limits and name-pattern list. | Verify a saved test rule, exact player and skill order, and retry bound. | Retry settings and reviewed skill membership written. Native readback and live behavior remain. |
| Attack / Healing | Party, group and self HP/MP thresholds with ordered healing skills. | Validate threshold boundaries and skill ordering against fixture data. | Thresholds and reviewed skill membership written. Native readback and live behavior remain. |
| Attack / Lure | Walk/cast steps, stop conditions and a PC-local script path. | Review a saved patch to walk distance, learned skill and stop conditions. Add and remove a required party member and assign and clear a script on a disposable profile. | Learned skill picker, movement, delays, stop conditions, wait-list membership and script assignment written. Populated native path and gameplay verification remain. |
| Protection / Potions and Sockets | HP/MP items, grains, pills, pet healing and socket stone options. | Round-trip distinct HP and MP thresholds and slot choices. | Reference controls observed. Sroster opt-in writes and regressions for mapped fields are written. |
| Protection / Return and Pet Return | Character and pet supply, status and threshold return conditions. Separate daily and Styria UTC clocks, with weekdays for Styria. | Test boundary values and independent switches with simulated events. Qualify the native Styria weekday encoding on a disposable profile. | Written · both clocks and mapped toggles, thresholds and delays. Styria weekdays and live effects remain. |
| Protection / Berserk and Devil’s Spirit | Both sections expose readiness, monster counts and types. Berserk also exposes a script trigger. | Round-trip independent triggers on a disposable profile, then observe qualification in controlled encounters. | Saved projection, reviewed writes and regressions written. [Dated evidence](#saved-berserk-and-devils-spirit-conditions--2026-12-01) |
| Protection / Monster Preferences | Ordered monster ID, name and preference records, plus priority and quest-monster switches. | Change a disposable list ordering and verify priority and the separate quest switch. | Both saved switches written. Populated list fixture remains. |
| Protection / Scrolls, Stat Points and Misc. | Consumable switches, bulk choices, point allocation, death and transport settings. | Verify distinct saved values and effects on a disposable profile. | Catalog, reviewed edits and scroll bulk choices written. Native verification pending. [Dated evidence](#protection-scrolls-miscellaneous-controls-and-targeting-switches--2026-12-01) |
| Town / Buy | Item search, quantity, item level, activation level, once and buy flags. | Compare exact item searches and duplicate names. Edit one disposable rule, then confirm phBot reload and buying behavior. | Saved catalog, reviewed item edits and independent nearby NPC goods view written. Native reload and buying effects remain. [Town Buy API](docs/api.md#saved-town-buy-rules) |
| Town / Options | Guild storage, full bags, script and excess-supply behavior. | Verify saved options against a test profile. Check a reviewed multi-section edit, stale revision denial, saved values after reload and unchanged buy rules or script paths. | All observed Options fields and eight gold settings written. Native effects remain. [Town field catalog](backend/src/town-fields.json) |
| Pick filter / main and EZ | Name or ID search, categories, sortable columns, multi-select, context actions, flags, quantities and sounds. EZ exposes 14 group rows. | Compare a full read, select across pages, then apply an action to disposable item IDs and verify untouched rows and native refresh. | Private catalog, native facets, grid controls, reviewed saves and EZ apply written. Exact membership differences, native refresh and active filter behavior remain. [Category evidence](#pick-filter-native-category-facets--2026-12-01) |
| Pick filter / Options, Store Gold, Dismantle | Pet pickup, ownership filters, gold balances, attributes, item classes, merchants and degrees. | Check independent attribute patches, gold store and withdrawal scopes, degree and merchant eligibility and native threshold boundaries. | All 180 visible settings mapped, with reviewed writes and regressions written. [Dated evidence](#pick-filter-options-gold-storage-and-dismantle--2026-12-01) |
| Conditions / list, builder and options | All-of predicates, ordered actions and execution during scripts. | Construct a fixture condition and evaluate both outcomes. | The saved script switch is written. The standalone list and builder need a populated native fixture. [Dated evidence](#saved-training-conditions-and-execution-switch--2026-12-01) |
| Auto configure | Profile selection, backup restore and four saved switches. | Compare the saved switches and disposable restore outcome, including shared filter scope and unrelated profiles. | Profile selection, reviewed backup restore and four saved switches written. Live restore and native effects remain. [Dated evidence](#profile-backup-restore--2026-12-01) |
| Bot notifications | Per-event notifications, log categories and local logging preferences. | Verify both logging switches, native effects and independent delivery after a disposable profile save. | Saved projection, opt-in edits and regressions written. [Dated evidence](#saved-bot-notification-settings--2026-12-01) |
| Social / Party | Roster with player, guild, level, HP/MP, location and per-member actions. | Compare all six members and their state against the game party. | Observed only |
| Social / Party options and Matching | Invite and accept rules, leader list, matching registration and join filters, and block-list controls. | Upgrade a disposable v33 database and confirm Town frames, command history, and schedule links survive v34. Check the API and browser as read and gameplay friends. Review a draft across Options and Matching, confirm it on a disposable Blade profile, and compare native policy flags and the next reported revision. Replay concurrent native edits and a grant downgrade. | Options and Matching fields written, including spawn selection, blocking, the existing password requirement and read-only display of the known Party type. The other type codes, distribution edits, write-only password entry and native outcomes remain. [Party API](docs/api.md#saved-party-settings) |
| Social / Taxi, Taxi Options and Forgotten World | Taxi panel, expiry behavior, messages and summon acceptance. | Exercise the taxi lifecycle, exact saved readback and summon preference with a test party. | Partial · passenger view, nine Taxi Options fields, and the summon acceptance switch written. Native outcomes remain. [Taxi acceptance](#saved-taxi-options--2026-12-01) · [Summon acceptance](#saved-summon-and-matching-switches--2026-12-01) |
| Social / Union party | Two invitation switches, two independent lists and a distribution selector. | Round-trip both lists and switches while preserving ordinary Party settings. Qualify distribution choices separately against native profiles. | Partial · scoped read and edits written. Live readback and remaining distribution values are open. [Dated evidence](#saved-union-party-policies--2026-12-01) |
| Social / Players | Nearby player gear, trace target, combat, buff and pickup behavior. | Verify visibility and selection of a fixture player. | Observed only |
| Social / Guild | Member level, type, online status and location, member authority dialog, donation and invitation controls. | Compare the roster and current invitation settings to phBot. Verify exact master selection from the current guild, all five authority bits, unknown roles, and scoped write permissions. | Member type, location, read-only member authority, invitation settings, reviewed manual invites and GP donation written. Final comparisons remain. [Guild role evidence](#native-guild-member-roles--2026-12-01) · [Member authority checks](#guild-member-authority-dialog--2026-12-01) · [Manual invitation checks](#guild-invitation-authority-and-manual-invites--2026-12-01) · [Donation fixtures](#guild-point-donations--2026-12-01) |
| Social / Academy | Academy, invite rules and matching settings for apprentices and assistants. | Test the unjoined state and inspect an enrolled fixture. | Observed only |
| Economy / Stall | Listings with slot, quantity, price and opt-in market publication. | Publish and retract a fixture stall; verify public fields. | Reference controls observed. Sroster exercised with an owner and an anonymous browser. API tests verify read/play friends cannot publish, private fields stay absent, and stale or revoked installations disappear. Native stall frames on Gorgonzola remain unverified. |
| Stall / Inventory, Filter and Consignment | Stock selection, item search, consignment price and state. | Reconcile the native filter and fixture inventory and listing state. | Written · scoped Inventory, reviewed Filter edits and read-only Consignment from native own-list data. Live verification and item-specific prices remain. |
| Stall / Sales and Options | Sales view and automation for opening, restocking and greeting. | Round-trip all seven saved options, exercise a test sale, and match its history. | Options implemented from the native profile. Native write verification and Sales remain open. |
| Trade / Loop, Items and Options | Opened the three tabs and added a draft run. The town pickers had six towns, the transport picker had 29 entries, and Star had Use quantity, 1–5 and Fill. Options showed count and radius inputs, four flags and a choice of three transport modes. Cancel returned to the empty run table. | Verify route order, native town and transport identities, safe script selection, item quantities and option writes and readback on an isolated profile. | Partial · verified native Options and Items with reviewed editors. The populated route and scripts still need fixtures. [Dated evidence](#saved-trade-options--2026-12-01) · [Trade Items evidence](#saved-trade-items--2026-12-01) |
| Trade / Start, Stop and private cargo | Loop exposes Start and Stop. Sroster also shows job progress and the two existing private inventory sources beside the current auto-trade state. | Upgrade a disposable v21 database. Compare starting the configured loop and stopping it with previous native state, a changed profile, revoked or read-only access, offline character and unsupported phBot build. Open two accounts and check that cargo matches Inventory and disappears after a grant ends. | API, publisher, character panel and regressions written. Reference commands left untouched. Final browser, migration and live Blade qualification remain. [Gameplay API](docs/api.md#gameplay-commands) |
| Alchemy / Gear and Plus | The reference sends Plus jobs directly to phBot. Its queue shows site additions and separately offers Start, Stop and Clear. The Blade had no eligible gear. | Upgrade disposable v23 data and verify retained commands and new typed receipts. Use disposable gear to exercise both delays, five thresholds, attempt cap, stale slot changes, native failure and distinct queue confirmations. Confirm enabled and disabled threshold encodings, including powder, on the Blade before opting in. | Signed-in controls reinspected on 2026-11-30. Sroster Plus, queue, native commands and regressions written. Unlimited attempts, the all-items picker and live verification remain. [Contract](docs/api.md#private-alchemy) |
| Alchemy / Attribute, Alchemic, Dismantle, Disjoint, Upgrade and Job Blues | Six guidance modes share the Gear item picker, Last 24 h and Queue. Five point to phBot. Dismantle explains the destruction boundary. | Verify each guidance panel at desktop and compact widths, including with carried items. Verify the Plus form only appears in Plus. | Observed only · all six inspected on the live Blade. [Exact mode inventory](FEATURES.md#alchemy-gear-modes-and-layout) |
| Alchemy / History | Gear has a last-24-hour item summary. History has 24-hour, 7-day and 30-day periods. | Use disposable gear to publish successes and failures, compare native timestamps and callback data, deduplicate a retry and distinguish attempts from completion alerts. Check revocation and the summary past one page of attempts. | Reference observed on 2026-11-30. Typed elixir attempt capture, private history and last-24-hour summary written. Stone outcomes and live callback behavior remain open. [Contract](docs/api.md#private-alchemy) |
| Masteries | The reference shows discipline levels, a skill tree, Gap 0–9, two ordered auto-level lists and separate clear actions. Legion profile fixtures contain `Auto Mastery.Gap`, `Mastery` and `Skill`. The local game catalog has stable mastery and skill group IDs. | Upgrade disposable v24 data. Verify both kinds of readers and ordered edits on an isolated profile, including an unlearned book, existing exact labels, stale or revoked writes, corrupt/mismatched catalog, a concurrent phBot save and interrupted handoff. Compare the reselected profile and its backup. | Reference controls and local schemas inspected on 2026-11-30. Native catalog, private API, scoped editor, profile handoff and regressions written. Series context actions and live qualification remain. [Character activity contract](docs/api.md#private-character-activity) · [Legion handoff](../lsro-legion/LegionOvernightSkills.py) |
| Quest / Active, All and Options | The Blade had one active incomplete quest with ID 1044 and a named NPC. All loaded 751 quests and exposed flags and a PC-local script dialog. Options showed the quest level difference of 5 and seven other toggles. | Compare active names and flags against phBot. Match catalog IDs, NPC and monster metadata, and completion policy. Exercise review across pages, stale revisions and grant revocation. | Active telemetry, catalog, saved Options, per-quest flags and PC-local script assignment written. Native outcomes, area assignment and selection parity are open. [Quest scripts](#quest-walk-script-assignment--2026-12-01) |
| Pet / Attack Pet | No attack pet was summoned. The options include revive count and attack radius, each 0–1000, with 0 revives meaning unlimited. | Compare summoned attack pet or wolf status, HP and disappearance. Round-trip dependent summon, revival and fallback settings in a fixture. | Scoped observation and 13 saved fields written. Native behavior and summoned-state actions remain for verification. [Pet settings](#saved-attack-pet-and-fellow-settings--2026-12-01) |
| Pet / Transport, Pick and Fellow | Pick showed an unnamed summoned pet with 0/28 slots. Transport and Fellow had no active pet. Fellow has four controls and a clientless casting note. | Verify private cargo against Inventory, missing or active transport and fellow, mounted state and equivalent item slots. Reject access after revocation, invalid activity and an oversized quest frame while the normal character report still succeeds. Upgrade a disposable v22 receiver and check owner export and account deletion. | Scoped panels, native telemetry and four Fellow settings written. Native behavior and live observations remain for verification. [Character activity API](docs/api.md#private-character-activity) |

### Individual phBot settings observed on the Blade

On 2026-11-30 the subscribed character UI exposed the following 455 named settings. Each row records the observed reference control. The saved protection comparisons below identify controls also verified in Sroster. Native editing and gameplay effects remain open unless a separate round-trip check is recorded. The prerequisite for each reference observation was the connected Blade and its synchronized configuration. The entry point combines the character sidebar section, tab and labeled control.

For each acceptance check, use a disposable phBot profile. Read the original value, change this setting through the Sroster API, confirm it in the frontend and phBot, and reload the profile. Repeat with the other valid state, then restore the original. Verify read-only viewers cannot write and a gameplay grantee cannot target another character. The fixture below supplies the behavior-specific check. Thresholds also need tests immediately below, at and above the configured value. Where a label is abbreviated in the reference UI, read the associated field and unit before implementing the setting.

<details>
<summary>Acceptance fixtures</summary>

| Fixture | Passing result |
| --- | --- |
| Potion use | Vary the resource, percentage and cooldown on a disposable character. Check the chosen item and use time. |
| Socket activation | Equip a fixture socket and vary its trigger. Check that only the configured socket activates. |
| Return condition | Replay telemetry on both sides of the configured condition. Check the resulting return, stop or disconnect decision. |
| Pet return condition | Vary supplies and state for the relevant pet or transport. Check whether the fixture requests a return. |
| Berserk activation | Replay the selected monster type, count or script state and a control encounter. Check the activation decision. |
| Target selection | Offer eligible and ineligible fixture targets and compare the selected target or skill order. |
| Spirit activation | Replay the specified encounter with spirit available and unavailable. Compare the activation decision. |
| Scroll use | Give the fixture the listed scroll and vary botting/tracing state. Verify the exact consumption decision. |
| Point allocation | Feed a fixture unspent stat points and check the allocation policy and remaining balance. |
| Protection decision | Trigger the named condition in a disposable profile and inspect the resulting native action. |
| Buff selection | Vary active buffs and available equipment in a fixture. Check cast order and weapon changes. |
| Party buff | Move a fixture party member into and out of range. Verify casts and subsequent movement. |
| Resurrection | Vary death, party membership, sender and attempt count. Verify the accepted or requested resurrection. |
| Healing | Cross the configured threshold for a fixture member, group or self. Check cast target and skill. |
| Lure decision | Replay the configured encounter and party positions. Verify lure movement, cast or termination. |
| Town purchase | Run a fixture shopping list against a mock shop and compare item, quantity and repeat behavior. |
| Town loop | Run a disposable town route with the named condition present. Compare stops, commands and inventory afterward. |
| Path choice | Use a fixture route crossing the named obstacle, NPC or map. Compare the calculated path. |
| Training decision | Replay the stated training condition in a fixture. Compare the emitted action and selected area. |
| Script progression | Replay the specified movement, delay, death or stuck state. Verify the next script step. |
| Flower summon | Replay a fixture training encounter with summon supplies. Check the summon decision. |
| Pickup decision | Offer controlled ground and bag items. Verify who picks, stores or sells each selected item. |
| Attribute storage | Give two fixture items different blue attributes. Only the item matching the selected storage rule should enter storage. |
| Attribute sale | Give two fixture items different blue attributes. Only the item matching the selected sale rule should be sold. |
| Storage gold | Move fixture gold above and below the configured limit. Reconcile carried, personal and guild balances. |
| Dismantle decision | Offer items of different degree, enhancement and rarity at a fixture NPC. Verify eligibility. |
| Condition during script | Trigger a configured condition while a fixture script is active and inspect whether its action runs. |
| Quest transition | Vary the named level, EXP, location or completion condition. Check quest state and selected training area. |
| Attack pet decision | Vary attack-pet status, inventory and location. Verify summon, recover, recall or combat behavior. |
| Fellow behavior | Vary fixture fellow skills, cooldowns and available growth or recall items. Check the selected action. |
| Trade loop | Run a fixture route with transport, town or thieves as appropriate. Check mount state and next step. |
| Alchemy queue | Supply eligible fixture gear with known outcomes. Compare resource selection, queue progression and stopping. |
| Academy invite | Use fixtures with allowed and unlisted applicants. Verify invitations, graduation or admission decisions. |
| Academy matching | Vary a fixture applicant’s name, title and apprentice/assistant role. Verify the generated match. |
| Party invite | Vary a fixture member’s name, list membership, leadership and position. Inspect the resulting invite or leave decision. |
| Party matching | Vary fixture match title, membership and admission criteria. Verify publication and join results. |
| Taxi expiry | Advance a fixture taxi session over its expiry or admission threshold. Check the passenger and matching state. |
| Summon acceptance | Present a Forgotten World summon to a fixture character and inspect whether it accepts. |
| Stall operation | Vary fixture stock and town state. Check when the stall opens or refills. |

</details>

<details>
<summary>Protection · 128 settings</summary>

| Tab and group | Observed control | Acceptance fixture |
| --- | --- | --- |
| Potions | Auto use HP | Potion use |
| Potions | Prefer HP grains | Potion use |
| Potions | Use HP grains | Potion use |
| Potions | Auto use MP | Potion use |
| Potions | Prefer MP grains | Potion use |
| Potions | Use MP grains | Potion use |
| Potions | Auto sit HP | Potion use |
| Potions | Auto sit MP | Potion use |
| Potions | Auto vigor HP | Potion use |
| Potions | Auto vigor MP | Potion use |
| Potions | Auto use universal pills | Potion use |
| Potions | Auto use purification pills | Potion use |
| Potions | Auto use Invisibility Detection | Potion use |
| Potions | Auto heal attack pet | Potion use |
| Potions | Auto heal transport | Potion use |
| Potions | Auto use cure potions on pet/transport | Potion use |
| Potions | Auto use HGP potions | Potion use |
| Sockets | Socket Stone of Liberation | Socket activation |
| Sockets | Socket Stone of Stamina | Socket activation |
| Sockets | Socket Stone of Recovery | Socket activation |
| Sockets | Socket Stone of Magic Power | Socket activation |
| Sockets | Socket Stone of Block | Socket activation |
| Sockets | Socket Stone of Iron Wall | Socket activation |
| Sockets | Socket Stone of Concentration | Socket activation |
| Sockets | Socket Stone of Rapidity | Socket activation |
| Return / Potions / Inventory | HP potions ≤ | Return condition |
| Return / Potions / Inventory | MP potion count threshold | Return condition |
| Return / Potions / Inventory | Out of universal pills | Return condition |
| Return / Potions / Inventory | Out of vigors | Return condition |
| Return / Potions / Inventory | Out of arrows/bolts | Return condition |
| Return / Potions / Inventory | Out of speed scrolls | Return condition |
| Return / Potions / Inventory | Inventory is full | Return condition |
| Return / Potions / Inventory | Weapon durability | Return condition |
| Return / Potions / Inventory | Shield durability | Return condition |
| Return / Potions / Inventory | Armor durability | Return condition |
| Return / Potions / Inventory | Union Party Tickets | Return condition |
| Return / Potions / Inventory | Energy of Life | Return condition |
| Return / Time | Return before next hour | Return condition |
| Return / Time | Return every | Return condition |
| Return / Time | stop | Return condition |
| Return / Time | Return at | Return condition |
| Return / Time | Return/disconnect | Return condition |
| Return / Time | Styria | Return condition |
| Return / Time | Mo | Return condition |
| Return / Time | Tu | Return condition |
| Return / Time | We | Return condition |
| Return / Time | Th | Return condition |
| Return / Time | Fr | Return condition |
| Return / Time | Sa | Return condition |
| Return / Time | Su | Return condition |
| Return / Time | Return if less than | Return condition |
| Return / Time | Disconnect every | Return condition |
| Return / Time | Reset play time (VTC) | Return condition |
| Return / Training | Dead | Return condition |
| Return / Training | Not resurrected | Return condition |
| Return / Training | Return immediately if dead outside of the training area | Return condition |
| Return / Training | Resurrection scroll | Return condition |
| Return / Training | Not attacked | Return condition |
| Return / Training | Unique spawns near you | Return condition |
| Return / Training | Job transport dies | Return condition |
| Return / Training | Pink status | Return condition |
| Return / Training | Murder status (disconnect) | Return condition |
| Return / Training | Change primary weapon if broken | Return condition |
| Pet Return / Potions / Inventory | Pet recovery kits | Pet return condition |
| Pet Return / Potions / Inventory | Pet revive | Pet return condition |
| Pet Return / Potions / Inventory | Pet feed | Pet return condition |
| Pet Return / Potions / Inventory | Abnormal state | Pet return condition |
| Pet Return / Potions / Inventory | Transport recovery kits | Pet return condition |
| Pet Return / Potions / Inventory | Pick pet full | Pet return condition |
| Berserk | Monsters attacking > | Berserk activation |
| Berserk | even if no monsters are attacking | Berserk activation |
| Berserk | Full | Berserk activation |
| Berserk | Giant | Berserk activation |
| Berserk | Party General | Berserk activation |
| Berserk | Party Champion | Berserk activation |
| Berserk | Party Giant | Berserk activation |
| Berserk | Titan | Berserk activation |
| Berserk | Elite | Berserk activation |
| Berserk | Strong | Berserk activation |
| Berserk | Event | Berserk activation |
| Berserk | Unique | Berserk activation |
| Berserk | Script | Berserk activation |
| Berserk | Pillars | Berserk activation |
| Monster Preferences | Switch monster based on position in the list | Target selection |
| Monster Preferences | Allow attacking quest monsters | Target selection |
| Devil's Spirit / Monsters | Monsters attacking > | Spirit activation |
| Devil's Spirit / Monsters | even if no monsters are attacking | Spirit activation |
| Devil's Spirit / Monsters | Ready | Spirit activation |
| Devil's Spirit / Monsters | Giant | Spirit activation |
| Devil's Spirit / Monsters | Party General | Spirit activation |
| Devil's Spirit / Monsters | Party Champion | Spirit activation |
| Devil's Spirit / Monsters | Party Giant | Spirit activation |
| Devil's Spirit / Monsters | Titan | Spirit activation |
| Devil's Spirit / Monsters | Elite | Spirit activation |
| Devil's Spirit / Monsters | Strong | Spirit activation |
| Devil's Spirit / Monsters | Event | Spirit activation |
| Devil's Spirit / Monsters | Unique | Spirit activation |
| Devil's Spirit / Monsters | Pillars | Spirit activation |
| Scrolls | Accuracy | Scroll use |
| Scrolls | Strength | Scroll use |
| Scrolls | Intelligence | Scroll use |
| Scrolls | Damage Increase | Scroll use |
| Scrolls | Damage Absorption | Scroll use |
| Scrolls | HP Increase | Scroll use |
| Scrolls | MP Increase | Scroll use |
| Scrolls | Subscription Card | Scroll use |
| Scrolls | Skill Point | Scroll use |
| Scrolls | Evasion | Scroll use |
| Scrolls | EXP Increase | Scroll use |
| Scrolls | SP EXP Increase | Scroll use |
| Scrolls | Speed | Scroll use |
| Scrolls | Trigger | Scroll use |
| Scrolls | EXP Tickets | Scroll use |
| Scrolls | SP EXP Tickets | Scroll use |
| Scrolls | Only use while botting | Scroll use |
| Scrolls | Only use while tracing | Scroll use |
| Stat Points | Automatically add stat points | Point allocation |
| Misc. | Stop bot when you die > | Protection decision |
| Misc. | Stop if you die by a Statue of Justice | Protection decision |
| Misc. | Stop bot at 50% EXP (SilkroadR) | Protection decision |
| Misc. | Stop bot at 0% EXP (SilkroadR) | Protection decision |
| Misc. | Remove berserk from the game | Protection decision |
| Misc. | Remove invisible from the game | Protection decision |
| Misc. | Re-spawn the job transport if it dies | Protection decision |
| Misc. | Disconnect if a GM spawns | Protection decision |
| Misc. | Disconnect if a player attacks you while botting | Protection decision |
| Misc. | Stop if a thief player is found in town | Protection decision |
| Misc. | Only repair equipped items | Protection decision |

</details>

<details>
<summary>Attack · 43 settings</summary>

| Tab and group | Observed control | Acceptance fixture |
| --- | --- | --- |
| Attack | Cast skills in order | Target selection |
| Attack | Prioritize top skills | Target selection |
| Attack | Kill steal monsters | Target selection |
| Attack | Don't attack monsters | Target selection |
| Attack | Protect party members | Target selection |
| Attack | Attack lower monsters first | Target selection |
| Attack | Switch monster after DOT | Target selection |
| Attack | Ignore DOT count for Giants+ | Target selection |
| Attack | Use lower skills if skills for a specific monster type do not exist | Target selection |
| Attack | Slower attack mode | Target selection |
| Attack | Lagtastic | Target selection |
| Attack | Auto select nearby uniques (must not be botting) | Target selection |
| Attack | Auto select nearby titans (must not be botting) | Target selection |
| Attack | Auto select attackable players (must not be botting) | Target selection |
| Attack | Use teleport skills | Target selection |
| Buffs | Buff while attacking monsters | Buff selection |
| Buffs | Use Devil's Spirit / Angel's Spirit | Buff selection |
| Buffs | Cast Mirror Reflect / Damage absorb | Buff selection |
| Buffs | Do not switch weapons for buffing | Buff selection |
| Buffs | Recast all buffs when one buff ends if it requires a weapon switch | Buff selection |
| Party Options / Options | Walk back to the center after buffing | Party buff |
| Party Options / Options | Buff all nearby players | Party buff |
| Party Options / Options | Start party buffing if player is nearby | Party buff |
| Party Options / Options | Stop party buffing if player is nearby | Party buff |
| Resurrect | Resurrect all party members | Resurrection |
| Resurrect | Resurrect try limit | Resurrection |
| Resurrect | Accept res from other players | Resurrection |
| Resurrect | Only accept res from party | Resurrection |
| Healing | Heal party member when HP / MP % drops below | Healing |
| Healing | Group heal all party members when average HP / MP % drops below | Healing |
| Healing | Heal self when HP % drops below | Healing |
| Lure | Walk | Lure decision |
| Lure | Cast skill | Lure decision |
| Lure | Buff only after lure script ends | Lure decision |
| Lure | Stop if more than | Lure decision |
| Lure | Stop if less than | Lure decision |
| Lure | Stop if there are more than | Lure decision |
| Lure | Random walk | Lure decision |
| Lure | Walk to spawns | Lure decision |
| Lure | Smart walk | Lure decision |
| Lure / Script | Use lure script | Lure decision |
| Lure / Script | Buff after each script command | Lure decision |
| Lure / Script | Stop luring if party members are not near the training area | Lure decision |

</details>

<details>
<summary>Town · 12 settings</summary>

| Tab and group | Observed control | Acceptance fixture |
| --- | --- | --- |
| Buy | Buy Goldclad Horse once | Town purchase |
| Buy | Buy Goldclad Horse | Town purchase |
| Options | Skip guild storage if a guild member is nearby | Town loop |
| Options | Stop bot if the inventory is full when buying items | Town loop |
| Options | Do not cast speed or noise during the script | Town loop |
| Options | Sell excess potions | Town loop |
| Options | Sell excess arrows/bolts | Town loop |
| Options | Drop items in town | Town loop |
| Options | Randomize walk coordinates | Town loop |
| Options | Do not use low level town scripts | Town loop |
| Options | Ignore slots | Town loop |
| Options | Smart town loop (visit only needed NPCs in optimal order) | Town loop |

</details>

<details>
<summary>Bot · 39 settings</summary>

| Tab and group | Observed control | Acceptance fixture |
| --- | --- | --- |
| Collision | Enable collision detection in the training area | Path choice |
| Collision | Navigate around obstacles | Path choice |
| Collision | Navigate to item drops | Path choice |
| Collision | Disable Samarkand | Path choice |
| Collision | Disable Alexandria | Path choice |
| Collision | Disable Guide/Advice NPCs | Path choice |
| Collision | Disable Taklamakan | Path choice |
| Collision | Ignore teleport level | Path choice |
| Options | Don't walk around | Training decision |
| Options | Use Treasure Boxes | Training decision |
| Options | Use Easter Egg event NPCs | Training decision |
| Options | Equip better items | Training decision |
| Options | Use a repair hammer | Training decision |
| Options | Use berserker regeneration potions | Training decision |
| Options | Use Energy of Life potions | Training decision |
| Options | Use Energy of Life berserk regeneration | Training decision |
| Options | Use a reverse return scroll when you die | Training decision |
| Options | Use a reverse return scroll after returning to town | Training decision |
| Options | Use monster summon scrolls & Pandora's Box in the training area | Training decision |
| Options | Wait for all strong monsters to be killed before summoning | Training decision |
| Options | Use speed drugs | Training decision |
| Options | Only use speed drugs in the script | Training decision |
| Options | Stay in training area | Training decision |
| Options | Attack Statue of Justice | Training decision |
| Options | Don't spawn a horse | Training decision |
| Options | Retreat at low MP | Training decision |
| Options | Maintain Pandora count | Training decision |
| Script | Skip town script entirely | Script progression |
| Script | Continue town scripts | Script progression |
| Script | Return when can't continue script | Script progression |
| Script | Avoid Statue of Justice in script | Script progression |
| Script | Script walk delay | Script progression |
| Script | Go back a coordinate if stuck after | Script progression |
| Script | Return if stuck in script after | Script progression |
| Script | Ride fellow pet to training area | Script progression |
| Script | Remount in caves | Script progression |
| Script | Use town NPC teleporter for last recall | Script progression |
| Script | Use town NPC teleporter for last death | Script progression |
| Flowers | Summon flowers in the training area | Flower summon |

</details>

<details>
<summary>Pick filter · 154 settings</summary>

| Tab and group | Observed control | Acceptance fixture |
| --- | --- | --- |
| Options | Pick items first | Pickup decision |
| Options | Use pick pet | Pickup decision |
| Options | Pick other player's items | Pickup decision |
| Options | Pick party items | Pickup decision |
| Options | Don't pick items | Pickup decision |
| Options | Allow selling of all item types | Pickup decision |
| Options | Only pick rare or blue items | Pickup decision |
| Options | Only store rare or blue items | Pickup decision |
| Options | Only store items with plus >= | Pickup decision |
| Options | Pick even when inventory is full | Pickup decision |
| Options | Pick with character if pet is unsummoned or full | Pickup decision |
| Options | Do not move pet items except for storing/selling | Pickup decision |
| Options | Do not sell items with plus >= | Pickup decision |
| Options | Sell items with selected blues | Pickup decision |
| Options | Sell burned items | Pickup decision |
| Options | Do not pick items on grey bar | Pickup decision |
| Options | Store items with Armor Damage | Attribute storage |
| Options | Sell items with Armor Damage | Attribute sale |
| Options | Store items with Assimilation Prevention | Attribute storage |
| Options | Sell items with Assimilation Prevention | Attribute sale |
| Options | Store items with Astral | Attribute storage |
| Options | Sell items with Astral | Attribute sale |
| Options | Store items with Attack Rate | Attribute storage |
| Options | Sell items with Attack Rate | Attribute sale |
| Options | Store items with Avatar Int | Attribute storage |
| Options | Sell items with Avatar Int | Attribute sale |
| Options | Store items with Avatar Str | Attribute storage |
| Options | Sell items with Avatar Str | Attribute sale |
| Options | Store items with Block | Attribute storage |
| Options | Sell items with Block | Attribute sale |
| Options | Store items with Critical | Attribute storage |
| Options | Sell items with Critical | Attribute sale |
| Options | Store items with CSMP Resist | Attribute storage |
| Options | Sell items with CSMP Resist | Attribute sale |
| Options | Store items with Damage Absorption | Attribute storage |
| Options | Sell items with Damage Absorption | Attribute sale |
| Options | Store items with Damage Increase | Attribute storage |
| Options | Sell items with Damage Increase | Attribute sale |
| Options | Store items with Damage Reduction | Attribute storage |
| Options | Sell items with Damage Reduction | Attribute sale |
| Options | Store items with Damage to HP | Attribute storage |
| Options | Sell items with Damage to HP | Attribute sale |
| Options | Store items with Damage to MP | Attribute storage |
| Options | Sell items with Damage to MP | Attribute sale |
| Options | Store items with Destruction Boss EXP | Attribute storage |
| Options | Sell items with Destruction Boss EXP | Attribute sale |
| Options | Store items with Destruction Monster EXP | Attribute storage |
| Options | Sell items with Destruction Monster EXP | Attribute sale |
| Options | Store items with Disease Resist | Attribute storage |
| Options | Sell items with Disease Resist | Attribute sale |
| Options | Store items with Dodge Fatal Damage | Attribute storage |
| Options | Sell items with Dodge Fatal Damage | Attribute sale |
| Options | Store items with Durability Decrease | Attribute storage |
| Options | Sell items with Durability Decrease | Attribute sale |
| Options | Store items with Durability Increase | Attribute storage |
| Options | Sell items with Durability Increase | Attribute sale |
| Options | Store items with Evade Block | Attribute storage |
| Options | Sell items with Evade Block | Attribute sale |
| Options | Store items with Evade Critical | Attribute storage |
| Options | Sell items with Evade Critical | Attribute sale |
| Options | Store items with Fear Resist | Attribute storage |
| Options | Sell items with Fear Resist | Attribute sale |
| Options | Store items with Fire Resist | Attribute storage |
| Options | Sell items with Fire Resist | Attribute sale |
| Options | Store items with Frostbite Resist | Attribute storage |
| Options | Sell items with Frostbite Resist | Attribute sale |
| Options | Store items with HP | Attribute storage |
| Options | Sell items with HP | Attribute sale |
| Options | Store items with HP Increase | Attribute storage |
| Options | Sell items with HP Increase | Attribute sale |
| Options | Store items with HP per Kill | Attribute storage |
| Options | Sell items with HP per Kill | Attribute sale |
| Options | Store items with HP Recovery | Attribute storage |
| Options | Sell items with HP Recovery | Attribute sale |
| Options | Store items with HP/MP Regeneration | Attribute storage |
| Options | Sell items with HP/MP Regeneration | Attribute sale |
| Options | Store items with Ignore Monster Defense | Attribute storage |
| Options | Sell items with Ignore Monster Defense | Attribute sale |
| Options | Store items with Immortal | Attribute storage |
| Options | Sell items with Immortal | Attribute sale |
| Options | Store items with Int | Attribute storage |
| Options | Sell items with Int | Attribute sale |
| Options | Store items with Item Reinforce | Attribute storage |
| Options | Sell items with Item Reinforce | Attribute sale |
| Options | Store items with Lightning Resist | Attribute storage |
| Options | Sell items with Lightning Resist | Attribute sale |
| Options | Store items with Luck | Attribute storage |
| Options | Sell items with Luck | Attribute sale |
| Options | Store items with Luck Increase | Attribute storage |
| Options | Sell items with Luck Increase | Attribute sale |
| Options | Store items with Max Repair | Attribute storage |
| Options | Sell items with Max Repair | Attribute sale |
| Options | Store items with Movement Speed | Attribute storage |
| Options | Sell items with Movement Speed | Attribute sale |
| Options | Store items with MP | Attribute storage |
| Options | Sell items with MP | Attribute sale |
| Options | Store items with MP Increase | Attribute storage |
| Options | Sell items with MP Increase | Attribute sale |
| Options | Store items with MP per Kill | Attribute storage |
| Options | Sell items with MP per Kill | Attribute sale |
| Options | Store items with MP Recovery | Attribute storage |
| Options | Sell items with MP Recovery | Attribute sale |
| Options | Store items with Nasrun Block Rate | Attribute storage |
| Options | Sell items with Nasrun Block Rate | Attribute sale |
| Options | Store items with Not Repairable | Attribute storage |
| Options | Sell items with Not Repairable | Attribute sale |
| Options | Store items with Parry Ratio Increase | Attribute storage |
| Options | Sell items with Parry Ratio Increase | Attribute sale |
| Options | Store items with Poison Resist | Attribute storage |
| Options | Sell items with Poison Resist | Attribute sale |
| Options | Store items with Resist All | Attribute storage |
| Options | Sell items with Resist All | Attribute sale |
| Options | Store items with Rune Magic Damage | Attribute storage |
| Options | Sell items with Rune Magic Damage | Attribute sale |
| Options | Store items with Rune Max HP | Attribute storage |
| Options | Sell items with Rune Max HP | Attribute sale |
| Options | Store items with Rune Max MP | Attribute storage |
| Options | Sell items with Rune Max MP | Attribute sale |
| Options | Store items with Rune Physical Damage | Attribute storage |
| Options | Sell items with Rune Physical Damage | Attribute sale |
| Options | Store items with Rune Skill Cooldown | Attribute storage |
| Options | Sell items with Rune Skill Cooldown | Attribute sale |
| Options | Store items with Self Party Damage Up | Attribute storage |
| Options | Sell items with Self Party Damage Up | Attribute sale |
| Options | Store items with Share Party Damage Up | Attribute storage |
| Options | Sell items with Share Party Damage Up | Attribute sale |
| Options | Store items with Sky Temple EXP | Attribute storage |
| Options | Sell items with Sky Temple EXP | Attribute sale |
| Options | Store items with Sleep Resist | Attribute storage |
| Options | Sell items with Sleep Resist | Attribute sale |
| Options | Store items with Steady | Attribute storage |
| Options | Sell items with Steady | Attribute sale |
| Options | Store items with Str | Attribute storage |
| Options | Sell items with Str | Attribute sale |
| Options | Store items with Stun Resist | Attribute storage |
| Options | Sell items with Stun Resist | Attribute sale |
| Options | Store items with Weapon Reflect Damage | Attribute storage |
| Options | Sell items with Weapon Reflect Damage | Attribute sale |
| Options | Store items with Zombie Resist | Attribute storage |
| Options | Sell items with Zombie Resist | Attribute sale |
| Store Gold | Gold keep amount | Storage gold |
| Store Gold | Take gold from storage | Storage gold |
| Store Gold | Take gold from guild storage | Storage gold |
| Store Gold | Store gold in storage (maximum amount, 0 = no limit) | Storage gold |
| Store Gold | Store gold in guild storage (maximum amount, 0 = no limit) | Storage gold |
| Dismantle | White items | Dismantle decision |
| Dismantle | Plussed items < | Dismantle decision |
| Dismantle | Blue items | Dismantle decision |
| Dismantle | Rare items | Dismantle decision |
| Dismantle / Auto dismantle before... | Blacksmith | Dismantle decision |
| Dismantle / Auto dismantle before... | Grocery trader | Dismantle decision |
| Dismantle / Auto dismantle before... | Herbalist | Dismantle decision |
| Dismantle / Auto dismantle before... | Storage | Dismantle decision |
| Dismantle / Auto dismantle before... | Guild storage | Dismantle decision |

</details>

<details>
<summary>Conditions · 1 settings</summary>

| Tab and group | Observed control | Acceptance fixture |
| --- | --- | --- |
| Options | Execute conditions during scripts | Condition during script |

</details>

<details>
<summary>Quest · 8 settings</summary>

| Tab and group | Observed control | Acceptance fixture |
| --- | --- | --- |
| Options | Retrieve quests above your level | Quest transition |
| Options | Do not turn in quests if EXP ratio is not 100% | Quest transition |
| Options | Walk back to town from your training area to turn in quests | Quest transition |
| Options | Do not turn in quests until all enabled quests are completed | Quest transition |
| Options | Complete quests on the way to the training area | Quest transition |
| Options | Complete event quests while in town | Quest transition |
| Options | Danger mode | Quest transition |
| Options | Change training area when quest completes | Quest transition |

</details>

<details>
<summary>Pet · 15 settings</summary>

| Tab and group | Observed control | Acceptance fixture |
| --- | --- | --- |
| Attack Pet | Don't attack monsters | Attack pet decision |
| Attack Pet | Use attack pet | Attack pet decision |
| Attack Pet | only in town | Attack pet decision |
| Attack Pet | only at training area | Attack pet decision |
| Attack Pet | Auto summon attack pet | Attack pet decision |
| Attack Pet | only if HP potions are present | Attack pet decision |
| Attack Pet | Auto revive attack pet | Attack pet decision |
| Attack Pet | only if there aren't any revive items | Attack pet decision |
| Attack Pet | Return to town when the attack pet dies | Attack pet decision |
| Attack Pet | Auto-recall stuck attack pet | Attack pet decision |
| Attack Pet | Protect the attack pet | Attack pet decision |
| Fellow | Enable fellow unique skills | Fellow behavior |
| Fellow | Enable fellow readied skills | Fellow behavior |
| Fellow | Use Potion of Growth | Fellow behavior |
| Fellow | Use fellow pet SP recall in town | Fellow behavior |

</details>

<details>
<summary>Trade · 7 settings</summary>

| Tab and group | Observed control | Acceptance fixture |
| --- | --- | --- |
| Options | Repeat trade loop | Trade loop |
| Options | Attack spawned thieves | Trade loop |
| Options | Use return scroll after loop completes | Trade loop |
| Options | Skip town loop | Trade loop |
| Options | Stay on transport | Trade loop |
| Options | Stay off transport | Trade loop |
| Options | Remount transport | Trade loop |

</details>

<details>
<summary>Alchemy · 9 settings</summary>

| Tab and group | Observed control | Acceptance fixture |
| --- | --- | --- |
| Gear | Show every item (like phBot), not only gear that takes elixirs | Alchemy queue |
| Gear | Lucky powder / Proof | Alchemy queue |
| Gear | Astral | Alchemy queue |
| Gear | Steady | Alchemy queue |
| Gear | Immortal | Alchemy queue |
| Gear | Lucky stone | Alchemy queue |
| Gear | Stop after attempt | Alchemy queue |
| Gear | Move on after plus failure | Alchemy queue |
| Gear | Stop all if destroyed | Alchemy queue |

</details>

<details>
<summary>Social · 22 settings</summary>

| Tab and group | Observed control | Acceptance fixture |
| --- | --- | --- |
| Options / Accept / Invite | Accept all party invites | Party invite |
| Options / Accept / Invite | Accept party invites from list | Party invite |
| Options / Accept / Invite | Invite all players | Party invite |
| Options / Accept / Invite | Invite only from the list | Party invite |
| Options / Accept / Invite | Leave if leader is not in the list | Party invite |
| Options / Accept / Invite | Leave if leader is in the training area | Party invite |
| Options / Accept / Invite | Invite other players to the party (enables invite) | Party invite |
| Options / Accept / Invite | Only accept invites at the training area | Party invite |
| Options / Accept / Invite | Select new spawns as a party (bots on this PC) | Party invite |
| Options / Accept / Invite | Accept party invites from other players | Party invite |
| Options / Accept / Invite | Allow other party members to invite players | Party invite |
| Options / Accept / Invite | Refuse invites from players not in the list | Party invite |
| Matching | Auto form party matching | Party matching |
| Matching | Do not automatically remove matching | Party matching |
| Matching | Join by name | Party matching |
| Matching | Join by title | Party matching |
| Matching | Block players that are not in the list (max 20) | Party matching |
| Matching | Password | Party matching |
| Taxi Options / Settings | Kick players from party when time is up | Taxi expiry |
| Taxi Options / Settings | Add party matching joins to taxi | Taxi expiry |
| Taxi Options / Settings | Blacklist after | Taxi expiry |
| Forgotten World | Accept summons | Summon acceptance |

</details>

<details>
<summary>Academy · 14 settings</summary>

| Tab and group | Observed control | Acceptance fixture |
| --- | --- | --- |
| Options / Accept / Invite | Accept all academy invites | Academy invite |
| Options / Accept / Invite | Accept academy invites from list | Academy invite |
| Options / Accept / Invite | Invite all players | Academy invite |
| Options / Accept / Invite | Invite only from the list | Academy invite |
| Options / Accept / Invite | Accept join invitations | Academy invite |
| Options / Accept / Invite | Invite players to the academy | Academy invite |
| Options / Accept / Invite | Auto graduate from academy | Academy invite |
| Options / Accept / Invite | Refuse invites from players not in the list | Academy invite |
| Options / Accept / Invite | Password | Academy invite |
| Matching | Auto form academy matching | Academy matching |
| Matching | Apprentice | Academy matching |
| Matching | Assistant | Academy matching |
| Matching | Join by name | Academy matching |
| Matching | Join by title | Academy matching |

</details>

<details>
<summary>Economy · 3 settings</summary>

| Tab and group | Observed control | Acceptance fixture |
| --- | --- | --- |
| Options | Automatically stall items when at least | Stall operation |
| Options | Execute town script before opening the stall | Stall operation |
| Options | Do not refill stall until it is empty | Stall operation |

</details>

### Saved protection comparisons on 2026-11-30

The Blade’s private Sroster character view matched SROverseer on all 92 fields below. After the Blade-first rollout all six publishers reported all 92 fields. The oldest report was 19 seconds old, all six were botting, and only the Blade advertised gameplay commands. These checks compared saved readings. Native editing, restoration and gameplay effects remain open.

<details>
<summary>32 potion and 13 socket-stone comparisons</summary>

| Section | Field | Read comparison | Remaining acceptance check |
| --- | --- | --- | --- |
| Potions | Auto use HP | Matched | Edit and restore on a disposable profile. |
| Potions | HP potion threshold | Matched | Edit and restore on a disposable profile. |
| Potions | HP potion delay | Matched | Edit and restore on a disposable profile. |
| Potions | Use HP grains | Matched | Edit and restore on a disposable profile. |
| Potions | Prefer HP grains | Matched | Edit and restore on a disposable profile. |
| Potions | Auto sit HP | Matched | Edit and restore on a disposable profile. |
| Potions | HP sit threshold | Matched | Edit and restore on a disposable profile. |
| Potions | Auto vigor HP | Matched | Edit and restore on a disposable profile. |
| Potions | HP vigor threshold | Matched | Edit and restore on a disposable profile. |
| Potions | HP vigor delay | Matched | Edit and restore on a disposable profile. |
| Potions | Auto use MP | Matched | Edit and restore on a disposable profile. |
| Potions | MP potion threshold | Matched | Edit and restore on a disposable profile. |
| Potions | MP potion delay | Matched | Edit and restore on a disposable profile. |
| Potions | Use MP grains | Matched | Edit and restore on a disposable profile. |
| Potions | Prefer MP grains | Matched | Edit and restore on a disposable profile. |
| Potions | Auto sit MP | Matched | Edit and restore on a disposable profile. |
| Potions | MP sit threshold | Matched | Edit and restore on a disposable profile. |
| Potions | Auto vigor MP | Matched | Edit and restore on a disposable profile. |
| Potions | MP vigor threshold | Matched | Edit and restore on a disposable profile. |
| Potions | MP vigor delay | Matched | Edit and restore on a disposable profile. |
| Potions | Auto use universal pills | Matched | Edit and restore on a disposable profile. |
| Potions | Universal pill delay | Matched | Edit and restore on a disposable profile. |
| Potions | Auto use purification pills | Matched | Edit and restore on a disposable profile. |
| Potions | Purification pill delay | Matched | Edit and restore on a disposable profile. |
| Potions | Auto use Invisibility Detection | Matched | Edit and restore on a disposable profile. |
| Potions | Auto heal attack pet | Matched | Edit and restore on a disposable profile. |
| Potions | Attack pet heal threshold | Matched | Edit and restore on a disposable profile. |
| Potions | Auto heal transport | Matched | Edit and restore on a disposable profile. |
| Potions | Transport heal threshold | Matched | Edit and restore on a disposable profile. |
| Potions | Auto use cure potions on pet/transport | Matched | Edit and restore on a disposable profile. |
| Potions | Auto use HGP potions | Matched | Edit and restore on a disposable profile. |
| Potions | HGP threshold | Matched | Edit and restore on a disposable profile. |
| Sockets | Socket Stone of Liberation | Matched | Edit and restore on a disposable profile. |
| Sockets | Socket Stone of Stamina | Matched | Edit and restore on a disposable profile. |
| Sockets | Stamina threshold | Matched | Edit and restore on a disposable profile. |
| Sockets | Socket Stone of Recovery | Matched | Edit and restore on a disposable profile. |
| Sockets | Recovery threshold | Matched | Edit and restore on a disposable profile. |
| Sockets | Socket Stone of Magic Power | Matched | Edit and restore on a disposable profile. |
| Sockets | Magic Power threshold | Matched | Edit and restore on a disposable profile. |
| Sockets | Socket Stone of Block | Matched | Edit and restore on a disposable profile. |
| Sockets | Block threshold | Matched | Edit and restore on a disposable profile. |
| Sockets | Socket Stone of Iron Wall | Matched | Edit and restore on a disposable profile. |
| Sockets | Iron Wall threshold | Matched | Edit and restore on a disposable profile. |
| Sockets | Socket Stone of Concentration | Matched | Edit and restore on a disposable profile. |
| Sockets | Socket Stone of Rapidity | Matched | Edit and restore on a disposable profile. |

</details>

<details>
<summary>47 return, pet and stat allocation comparisons</summary>

| Protection tab and group | Field | Read comparison | Remaining acceptance check |
| --- | --- | --- | --- |
| Return · Potions and inventory | Return at HP potion threshold | Matched | Edit and restore on a disposable profile. |
| Return · Potions and inventory | HP potion threshold | Matched | Edit and restore on a disposable profile. |
| Return · Potions and inventory | 5 or fewer MP potions left | Matched | Edit and restore on a disposable profile. |
| Return · Potions and inventory | Out of universal pills | Matched | Edit and restore on a disposable profile. |
| Return · Potions and inventory | Out of vigors | Matched | Edit and restore on a disposable profile. |
| Return · Potions and inventory | Out of arrows/bolts | Matched | Edit and restore on a disposable profile. |
| Return · Potions and inventory | Out of speed scrolls | Matched | Edit and restore on a disposable profile. |
| Return · Potions and inventory | Inventory is full | Matched | Edit and restore on a disposable profile. |
| Return · Potions and inventory | Weapon durability | Matched | Edit and restore on a disposable profile. |
| Return · Potions and inventory | Shield durability | Matched | Edit and restore on a disposable profile. |
| Return · Potions and inventory | Armor durability | Matched | Edit and restore on a disposable profile. |
| Return · Potions and inventory | Union Party Tickets | Matched | Edit and restore on a disposable profile. |
| Return · Potions and inventory | Energy of Life | Matched | Edit and restore on a disposable profile. |
| Return · Time | Return before next hour | Matched | Edit and restore on a disposable profile. |
| Return · Time | Minutes before next hour | Matched | Edit and restore on a disposable profile. |
| Return · Time | Return every interval | Matched | Edit and restore on a disposable profile. |
| Return · Time | Return interval | Matched | Edit and restore on a disposable profile. |
| Return · Time | Return at a set time | Matched | Edit and restore on a disposable profile. |
| Return · Time | Stop after scheduled return | Matched | Edit and restore on a disposable profile. |
| Return · Time | Return and disconnect | Matched | Edit and restore on a disposable profile. |
| Return · Time | Return and disconnect interval | Matched | Edit and restore on a disposable profile. |
| Return · Time | Return for Styria | Matched | Edit and restore on a disposable profile. |
| Return · Time | Stop for Styria | Matched | Edit and restore on a disposable profile. |
| Return · Time | Return below party size | Matched | Edit and restore on a disposable profile. |
| Return · Time | Party size threshold | Matched | Edit and restore on a disposable profile. |
| Return · Time | Disconnect every interval | Matched | Edit and restore on a disposable profile. |
| Return · Time | Disconnect interval | Matched | Edit and restore on a disposable profile. |
| Return · Time | Reset play time (VTC) | Matched | Edit and restore on a disposable profile. |
| Return · Time | Reset play time EXP ratio | Matched | Edit and restore on a disposable profile. |
| Return · Training | Return when dead | Matched | Edit and restore on a disposable profile. |
| Return · Training | Return immediately if dead outside the training area | Matched | Edit and restore on a disposable profile. |
| Return · Training | Return if not attacked | Matched | Edit and restore on a disposable profile. |
| Return · Training | Time without an attack | Matched | Edit and restore on a disposable profile. |
| Return · Training | Unique spawns near you | Matched | Edit and restore on a disposable profile. |
| Return · Training | Job transport dies | Matched | Edit and restore on a disposable profile. |
| Return · Training | Pink status | Matched | Edit and restore on a disposable profile. |
| Return · Training | Murder status (disconnect) | Matched | Edit and restore on a disposable profile. |
| Return · Training | Teleport wait | Matched | Edit and restore on a disposable profile. |
| Pet return | Pet recovery kits | Matched | Edit and restore on a disposable profile. |
| Pet return | Pet revive | Matched | Edit and restore on a disposable profile. |
| Pet return | Pet feed | Matched | Edit and restore on a disposable profile. |
| Pet return | Abnormal state | Matched | Edit and restore on a disposable profile. |
| Pet return | Transport recovery kits | Matched | Edit and restore on a disposable profile. |
| Pet return | Pick pet full | Matched | Edit and restore on a disposable profile. |
| Stat points | Automatically add stat points | Matched | Edit and restore on a disposable profile. |
| Stat points | Strength | Matched | Edit and restore on a disposable profile. |
| Stat points | Intelligence | Matched | Edit and restore on a disposable profile. |

</details>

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

## Frontend and backend separation

Use a Vite/React/TypeScript frontend with shadcn/ui (Base UI), TanStack Router for navigation and TanStack Query for server state. Use a Rust/Axum backend with HTTP operations and WebSocket updates. Reuse the existing SQLite development data, phBot report contract and provisioned ZITADEL client during the migration. Run the standalone frontend and backend locally, with independent build and deployment entry points. A same-origin route can serve both through infra’s gateway while sending API, authentication and plugin requests to the backend. Keep the dedicated OIDC callback exact and sessions server-managed.

| Deliverable | Completion test |
| --- | --- |
| Establish independently buildable components under `frontend/`, `backend/` and `plugin/` | Each has a clear entry point and can be checked without starting the others. Follow SOLID, KISS and YAGNI, with abstractions tied to existing behavior. |
| Migrate the initial Django-rendered roster, character details and installation/sharing forms | Start each process separately. The frontend requests structured data and renders all screens itself. The backend returns JSON or protocol responses and serves no application templates. |
| Document and test the API for every gameplay and sharing feature | Each parity row identifies its API operation or event and a direct acceptance check. A client can perform the same operation without loading the frontend. |
| Verify the web client against that contract | Repeat the same use case in the browser with matching results, including errors, stale data, revocation and live updates. |
| Preserve access boundaries across independently deployed components | Verify session, CSRF, role and scope behavior at the API. Repeat owner, friend, unrelated-user and anonymous cases through the frontend. |

On 2026-11-30 the standalone Vite frontend completed a live ZITADEL sign-in through Axum and showed six online characters over its authenticated WebSocket. The Blade detail view displayed current statistics, equipment and skills, camp, supplies and bag inventory. A real loopback WebSocket test removed a character after grant revocation and closed the connection after session invalidation. Axum then took over the TLS listener at the same endpoint. All six publishers sent fresh account-linked reports within 19 seconds. React’s installation page read the existing Gorgonzola credential metadata. A local browser test created a basic-only Blade link, opened its anonymous profile, revoked it and observed the already-open page remove the character. Automated Axum integration tests cover private fields, inherited account grants, wrong-owner writes, report ordering, XP rollover and credential revocation.

On 2026-11-30 the inventory update was tested on the Blade and then reloaded on the other five instances. All six published six container states, with reports 1–16 seconds old. The Blade’s live private inventory showed 12 of 13 equipment slots, 7 of 28 pickup-pet slots, 22 of 150 personal storage slots and empty guild storage (121 slots). The native job pouch and transport were unavailable. In React, a cross-character potion search returned carried stacks with their slot and owner, the personal-storage filter gave no matches, and pagination worked in both directions. Source filtering and revocation also passed API tests. Avatar and job equipment, stall listings and item sorting remain open.

Item level, maximum stack and cash-item classification are now written across model-backed slots, drop events, private search, item cards and generated pictures. Schema v40 adds optional facts to drop events while retaining the source and category of earlier records. In the final pass verify the v39 upgrade, replay of the same event, the maximum-size drop batch, inaccessible and replaced items, and both picture themes. Compare the Blade’s exact worn item, a stack and a natural drop with phBot. Check the state after relog and the standalone picture preview. Dedicated Avatar and Job equipment readers, individual white and blue attributes, and native artwork still need qualification. [Item API](docs/api.md#private-inventory-containers) · [phBot game data](https://plugins.phbot.org/phbot-api/game-data)

On 2026-11-30 a private note linked to the Blade completed the React and Axum create, edit, task-completion, done, reopen and delete cycle. The temporary note was removed on both systems. API tests verify owner boundaries, revision conflicts, Unicode-aware text search, and hidden character links after access revocation. The local API also supports six durable once-only reminder types and a private notification list. A real Blade report fired a level-100 reminder exactly once, the owner marked it read, and deleting the temporary note removed its notification. Restart, duplicate acknowledgement, clock, level, gold, death, offline and revoked-access boundaries passed isolated tests. A later Blade-only check exercised an external stop and its once-only notification.

On 2026-11-30 all six live publishers reported balance changes to persistent history. The owner selected the Blade, Gold and the 24-hour period in React and read before/after balances. The event reader was reloaded on all six, with the Blade first. Synthetic tests verify native drop ingestion, retries, cursor pagination with tied timestamps, character scope, reconnects, levels and revocation. A natural drop from the new plugin has yet to be independently matched with the live source.

On 2026-11-30 the local online-backup drill recovered six characters and accounts, one installation, 36 container records, four completed commands and 82 history events. The isolated loopback API served the restored roster, Blade containers and history to a disposable session and rejected an anonymous roster read. Browser sessions and pending logins were absent from the snapshot. A separate fixture verified cancellation of queued commands and reconciliation of previously dispatched commands. The live service continued receiving all six reports, the oldest 16 seconds old at the end of the drill. Production encrypted storage, off-site retrieval and rollback still need verification through infra.

On 2026-11-30 the map collector was reloaded on the Blade first, then the five other reporters. All six published region 25038, with 35-unit training radii and three to six nearby monsters when checked. The React map plotted their Mirror Dimension positions. The Blade moved independently of its fixed camp center. Zoom, pan, recenter, fit, character visibility, monster visibility, radius visibility and the character-detail entry passed in the owner’s browser. NPCs and pickable drops reported known empty arrays. The plot uses a game-coordinate grid. Terrain, adjacent region stitching, route planning, event positions and nonparty player sightings remain open. [phBot player-reader availability](https://plugins.phbot.org/phbot-api/players)

On 2026-11-30 the owner staged a replacement Gorgonzola credential through the installation page. The pinned SSH transfer validated the existing credential fingerprint and private Windows ACL before the atomic file replacement. The first fresh report activated it at 04:32:51 Europe/Istanbul. All six characters sent new reports against the original installation ID, with the oldest 15 seconds old when checked. PartyStats independently retained all six names. Axum fixtures verified rejection of the previous credential, continued acceptance for a separate installation, cancellation, expiry and revocation.

The Blade naturally reached level 115 on 2026-11-30. SROverseer recorded it at 04:33:07 Europe/Istanbul and displayed 1h 44m for level 114. Sroster recorded the 114 → 115 transition at 04:33:11. Sroster did not observe this character entering level 114 with the event collector and has no verified duration for that level.

On 2026-11-30 a future Blade Start schedule was created at 17:41 Europe/Istanbul in React, paused, edited from weekends to Saturday, resumed and removed. The next occurrence showed Saturday, December 5 at 17:41. The drill left zero schedules and zero scheduled commands. Isolated tests covered one dispatch per occurrence, current gameplay grants, skipping missed minutes after downtime, the all-owned boundary and clock changes in New York. Return to town and disconnect remain open.

On 2026-11-30 the local owner selected only the Blade for a transparent, bottom-right OBS panel. The browser showed level, EXP, HP and MP under Character 1. The independently opened drops source exposed no panel. Resetting the session, revoking both addresses and observing both open sources become unavailable passed. The temporary selection was cleared. No OBS address appears in the repository. Native OBS capture, sample playback and detailed blue-item cards remain open. Subsequent progress reports supply job fields, kills and session EXP.

On 2026-11-30 all six publishers supplied job levels and kill counters after the Blade-first rollout. The Blade's current job type was none, nickname unavailable, job level 1 and job EXP 0 of 70,875. The authenticated character page displayed these values. The owner filtered History to character level-ups and saw 114 → 115 with the duration left unknown. Two observed adjacent progression events, job changes, level losses and reconnects have independent duration checks in the Rust suite.

The local daily summary showed all six characters in Europe/Istanbul, an empty previous day, and a disabled next-day control on today. After the first full reporting cycle its fleet totals included five observed kills and two minutes of combined botting. Individual cards expose their actual sampling window. SROverseer started observing earlier in the day, so its longer daily totals cannot provide a same-period reconciliation yet. The private API computes per-character and fleet EXP, fractional levels, SP, kills, deaths, rare drops, carried-gold change and botting duration. Clock changes, a reporting gap, a native kill counter reset and account-scoped reads passed fixture checks.

On 2026-11-30 the owner changed the Blade’s active Overnight camp radius from 35 to 36 and back to 35 in the React character view. phBot acknowledged the changes in two seconds and one second. The reference training tab independently showed both values and retained its 30-unit pickup radius. All six reported botting with a restored 35-unit radius after the update. Only the Blade advertised command and radius permission. The SQLite upgrade preserved the four earlier command receipts and passed foreign-key checks. A separate migrated recovery copy served all six characters, 36 inventory containers and 741 history events.

On 2026-11-30 the local owner grouped the Blade and Bard, moved the Blade below the Bard, and reloaded. The order and collapsed state persisted. Renaming the group, moving the Blade to a second group, and removing both groups preserved all six characters. Restoring default order cleared the custom ordering. A read-only friend can organize their personal roster. The API rejected an inaccessible character, duplicate membership and a stale revision, and removed revoked character IDs from later reads.

The Blade-first pickup-radius update reported 30 units for the Blade and Warrior and 12 for the other four characters. After the fleet reload all six were botting, and all six names were still present in the separate PartyStats monitor. An end-to-end adapter test covers the empty name phBot uses for its default profile. [Native profile and training area](https://plugins.phbot.org/phbot-api/misc)

On 2026-11-30 the owner enabled all thirteen additional Sroster roster columns and reloaded. The Blade showed Mirror Dimension, 29.03% EXP, a 1h 16m level estimate, 67 native kills, 34 measured kills/h and ten free slots. The 21-column table retained all six reporters. Restoring defaults returned the original eight columns. EXP % also persisted across reload in SROverseer and was returned to its initial state. Sroster’s hourly rates use measured intervals, and its uninterrupted botting clock starts at its first observed baseline. Reference Premium, VIP, Ping, Job goods and Deaths columns still need matching data and live verification.

On 2026-11-30 two loopback browser origins and independent server-managed sessions exercised account inheritance and revocation using a temporary database with synthetic identities and publishers. The owner saw two accounts. The friend’s already-open roster started empty, showed one character after a read-only account grant, then showed a newly reported second character on the same account. The other account stayed hidden. After revocation the same open roster became empty and a separate already-open character detail displayed “Resource unavailable.” Both views retained their Live indicator without a manual reload. The fixture database and listeners were removed. These session and access checks used the release build of the web app and the real Axum API. End-to-end ZITADEL sign-in was previously exercised with dedicated identities. Combined real-issuer, cross-browser checks over production HTTPS remain in the cutover procedure.

On 2026-11-30 the local owner received a test alert, marked it read, disabled in-app delivery and verified the test button became unavailable. The alchemy rule survived a reload. The original event and channel defaults were restored with the test receipt read. The native event retry fixture delivered 55 distinct rare drops once each, plus one reported level gain. Other fixtures cover the three-death rule, private recipient boundaries and loss of access after revocation. Natural game events for each rule, device push and Discord remain separate checks.

The owner armed a temporary Blade bot-stop note and the in-app stop rule on 2026-11-30. Stopping the Blade from SROverseer produced the next native stopped report, one gameplay alert and one note notification in Sroster. After the report arrived the Blade was restarted in SROverseer. Both dashboards showed six online and six botting. Both receipts were marked read, the temporary note removed and the owner's original rule selection restored. An isolated test also checks the 90-second offline boundary, one alert per gap, re-arming, suppression after an intentional Sroster stop and suppression for a revoked installation.

On 2026-11-30 the native connection and job-sighting collector was reloaded on the Blade first and then the five telemetry-only characters. All six continued reporting, the oldest Sroster report was 20 seconds old, and SROverseer showed six botting. A disposable publisher drove duplicate disconnect callbacks, character re-entry, hunter and thief sightings through Axum and received exactly one private alert of each type. A second fixture verified a delayed disconnect against the last accepted report, unchanged roster timestamps and rejection after credential revocation. In the signed-in browser the hunter rule persisted through reload and was restored to its original setting. Natural disconnects and job sightings on Gorgonzola remain unverified. [phBot event callbacks](https://plugins.phbot.org/phbot-api/events)

On 2026-11-30 the private React preview showed two sample characters, a Seal of Star sample and a second card with two blue attributes. All four disappeared from the open page after their 20-second timers. The API fixture checked owner isolation, split OBS sources and unchanged character-event counts. The reference describes its preview as live with the newest drop held in view. Whether its sample buttons also affect an active stream remains unverified.

The owner’s light-theme sample panel measured 54, 72, 89 and 108 pixels tall at 75%, 100%, 125% and 150% in the private preview. Each stayed within the canvas at its selected corner. Persistent drops survived a reload, then the original top-left, dark, 100%, drop-card-off settings were restored. The backend tested all four reference durations and the existing 15-second setting, latest-drop retention in the private preview, and session reset boundaries.

A disposable Sroster owner set a PIN in the browser, kept reading live data and received a write refusal on its test alert. Entering the correct PIN enabled the write. The fixture received exactly one alert and removed its PIN. API tests also covered new sign-ins, independent existing sessions, account-wide attempt throttling, locked commands and installation management, and sign-out while locked. The real operator and SROverseer accounts were left without a newly configured PIN.

A disposable owner selected one hour for an account grant in React. The friend’s open roster gained the first character and a later publisher on that account. The unrelated account remained private. For the expiry check only, the harness advanced the same synthetic grant to six seconds before its deadline. Without a manual reload both characters disappeared from the open roster and the open detail reported “Resource unavailable.” Both kept their live connection. Axum also verified an unexpired individual read grant survived the end of an account gameplay grant and canceled a queued command at dispatch.

The local Gold history rendered 7, 14 and 30 days for all six reporters. At a 04:15 day start, the seven-day table distinguished dates without observations from measured changes. A temporary one-character roster group showed only the Blade, and removing the group restored the ordinary roster. A disposable upgrade and restore independently recovered historical observations for all six. The Axum fixtures covered missing days, spending, a measured zero, account changes, grant revocation, sampling deduplication, retention and daylight-saving transitions. The local and reference collection windows differ, and phBot storage movements still need reconciliation before net gold can pass parity.

The Blade’s native log contained six earlier personal-storage deposit messages. The publisher starts at the current end of the log and sends only new deposit candidates. A candidate becomes a receipt after the same character’s bank rises by the reported amount and its carried balance falls. A disposable release-browser check showed a 120-gold wallet decrease, a 100-gold deposit receipt and a 20-gold adjusted loss. After the Blade-first rollout all six were botting, the oldest report was 17 seconds old and only the Blade advertised gameplay commands. A naturally occurring post-rollout deposit and native withdrawal and guild-storage evidence remain outstanding.

Gold aggregation and exclusion preferences are written in the API and React. Today and Daily summary use the same deposit-adjusted local-day balances as Gold History. By group uses the viewer’s present roster groups, with individual rows for ungrouped characters. Exclusions filter fleet and group gold reads. Character View links to separate scoped gold history and retains the character’s wallet balance. The final pass must exercise save and reload on two browsers, group changes, returning to All summed, excluded character history, and revocation on an open view. The API regression covers shared-character exclusions, separate viewer settings, stale writes and matching daily and history amounts. Component attribution, other storage movements and overlay accounting remain pending. [Gold API contract](docs/api.md#gold-preferences)

The signed-in reference named `Picked 1234 gold` and described differences when Hide Gold Logs is enabled. The Sroster publisher extracts only exact complete lines and sends accepted-report evidence. Preferences shows observed Picked up and Other values, and saved switches drive Today, History, Daily summary and the character’s own Gold today value. The final pass must compare the Blade’s current log and wallet across a tagged pickup, an untagged gain, a reconnect and the local day boundary. Preserve separate carried and deposit-adjusted sampled modes for comparison. [Reference Preferences](https://sroverseer.com/preferences) · [Gold API contract](docs/api.md#gold-history)

The town-estimate path is written. It uses matching nearby merchant observations from two continuous reports, with separate positive and negative residuals after confirmed pickup and deposit accounting. The reference describes its town controls as estimates and explains that hidden pickups can land in sales. Sroster’s first implementation needs the merchant evidence, so an untagged change away from merchants stays in Other. Final acceptance must compare a natural sale, purchase and repair near a merchant, an unverified personal storage movement, the transition after teleport, and the same combined and component-only numbers in Today, History and Overview. Exact stall receipts and full personal and guild transfer reconciliation remain open. [phBot NPC API](https://plugins.phbot.org/phbot-api/npc) · [Reference Preferences](https://sroverseer.com/preferences)

#### Native storage transfer adjustments — 2026-12-01

A read-only scan of 42,624 lines from five owned Gorgonzola phBot logs found 14 personal deposit markers and no personal withdrawal or guild movement markers in the matched native formats. The published inventory acknowledgement reader identifies successful personal and guild deposits and withdrawals by direction. Sroster observes only that header under vSRO and uses paired balance reads for the amount. Personal transfers use the exact personal bank change. Guild transfers need the same guild and a matched opposite wallet change. A shared guild or mixed interval that cannot be matched keeps its observed wallet change in Other. The signed correction feeds adjusted and component-based history, Today, Daily summary and session gold in the OBS overlay. [Storage API contract](docs/api.md#gold-history) · [phBot inventory readers](https://plugins.phbot.org/phbot-api/inventory) · [phBot events](https://plugins.phbot.org/phbot-api/events)

In final verification, use disposable wallet amounts to qualify all four acknowledgement directions in the installed phBot build. Compare a deposit reported through both sources, zero balances, a personal transfer during a purchase, another member changing the guild balance, ambiguous direction, delayed reads, reconnect and guild reassignment. Verify the adjusted and carried rows at a local day boundary and at an OBS session reset. Check individual History event filters, current-grant enforcement, and omission of native packet data from projections. The live guild balance and mixed-window limitation still need a populated fixture.

Appearance now saves Full or Simple character navigation per player. Named panel links keep the current character and panel across a layout change. Full groups the implemented views under Monitor, Bot, Social and Economy. Simple keeps the common panels directly visible and opens More for an eligible secondary deep link. The final pass must use two sessions for the same player, then a read friend, a gameplay friend and an owner. Check panel URLs across refresh and browser Back, revoke an already-open character grant, and verify a narrow keyboard and touch layout. Configurable Overview cards, tours and remaining native panels have separate parity rows. [Appearance API](docs/api.md#appearance-preferences) · [Character layout audit](FEATURES.md#character-page-layout-and-nested-controls)

Sroster’s Appearance form previews Standard, Soft color and Color badge. Save appearance applies the selected icons to the main navigation and both character navigation modes. The v30 migration preserves the saved Full or Simple mode and revision, using Standard for existing rows. The final pass must check that upgrading a populated v29 database succeeds, that a legacy write preserves the icon choice, and that two sessions of the same account see a saved update while unrelated accounts and their exports stay independent. Compare hover, focus and active treatment and navigation wrapping at phone width, then open shared characters in each layout mode. [Appearance API](docs/api.md#appearance-preferences) · [Reference controls](FEATURES.md#shell-roster-and-personalization)

Fifteen distinct page guides are written, including one shared by all authorized character pages. They appear inline on an eligible first visit. Finishing or skipping saves account progress. Leaving before finishing or skipping lets the player resume from the first step on a later visit. Show the tours again resets the completed set and invalidates unfinished visits that used the old generation. The roster’s empty state links to Installations while awaiting its first report. In the final pass, verify the v30 to v31 upgrade, concurrent completions and reset, reloads and revisits, lock and grant boundaries, account export, anonymous browsing, and focus after dismissal on computer and phone. [Guided tours API](docs/api.md#guided-tours)

Character Overview layouts and 13 card slots are written. The same reorder and width editor serves the dashboard and Overview. Each Overview layout has separate computer and phone boards and settings hold device defaults and character-specific overrides. Verify two named layouts, an explicit preset override, inherited selection, all cards hidden and restored, duplication, deletion, stale revisions and cross-account scope. Compare the map, recent drops and deaths, stall, console and container counts against the matching reporter, and verify a Console card cannot read another character’s activity. Party shows the reported party size pending native membership detail. [Overview layouts API](docs/api.md#character-overview-layouts)

Overview supports eight metric card slots and independent Now and Pace tile order and visibility on each device. Older 13-card boards keep their prior card settings. Each extra metric stays hidden as a standalone card until placed. The browser and API share one measured value for each placement. The v27 migration adds a nullable job EXP interval. Check it against a populated v26 database, then compare refetch, earlier layouts and the eight live values on two device sizes. Confirm the reference’s measurement windows, job transitions, drop totals and elapsed time against the Blade. Check reconnects, stale samples, tracked level rollovers, inaccessible reporters and lagging event uploads. Sroster measures in-game elapsed time from the first accepted report of the current login or reconnect. [Overview measurements](docs/api.md#private-overview-measurements)

The Now and Pace presets follow the five and seven observed reference tiles respectively. On older saved layouts, verify the added tiles are available and hidden while existing order and visibility survive reload. Check layout use and publication for both devices, including missing HP or MP maxima, EXP and job on Now. Gold today uses the character’s scoped local-day Gold API. Compare the rolling EXP percentage across a level-up and reporting gap, and compare a native equipment drop, rare drop and death in Live, Pace and the roster. Sroster’s publisher counts keep the same observation across a relog and reset on publisher reload or when the character, game account, credential or endpoint changes. The reference reset window remains unverified. Regression cases cover known zero, rejected counts, omitted fields, account changes, grant loss and hourly chart boundaries. Execute these and the browser comparisons in the final pass. [Overview tile contract](docs/api.md#character-overview-layouts) · [Session counts](docs/api.md#roster-columns-and-progress-estimates)

#### Overview tiles in published layouts — 2026-12-01

The original gallery release stored a copy of each device board at publication. That release predates additions to Now and Pace, so older copies could bypass the compatibility rules used by the author's personal layout. Gallery lists, individual previews and active adoptions now use the same tile normalization as the personal editor. The author’s saved order and visibility survive. Newly introduced tiles are appended hidden to existing custom tile lists. Saving an equivalent board keeps the publication revision. A real edit updates the affected device publication and active adopters without another adoption. [Layout gallery contract](docs/api.md#layout-gallery) · [Reference layout audit](FEATURES.md#layout-gallery-and-publication)

During final verification, run the direct API case with a saved older publication and confirm anonymous browse and detail and an authorized adopter observe the same arrangement. In two browsers, reorder and hide different tiles in Now and Pace, then check the adopter’s read-only board after the next refresh. Verify a no-op save, an independent phone publication, an explicit character override and stop-using fallback. Confirm gallery responses expose layout choices without character measurements or private source IDs.

#### Advanced Overview layouts — 2026-12-01

The signed-in audit recorded a 12-column Advanced Computer grid with 24-pixel rows and 16-pixel gaps, with handles for movement and resizing. Sroster uses the Characters dashboard’s grid controls and collision rules for Overview. Older boards seed their grid from the device’s saved order and card widths, with full-width initial Phone cells. Simple and Advanced retain their own positions and use the same card visibility and metric choices. The effective device board drives the character view, gallery schematic and adoption. Only an Advanced Overview publication needs to include grid geometry. [Reference editor audit](FEATURES.md#character-page-layout-and-nested-controls) · [Overview layout contract](docs/api.md#character-overview-layouts)

During final verification, run the API case for anchored collision resolution, a rejected overlapping write, older clients omitting geometry, and an adopter receiving the saved grid. In the browser move a card by its handle, resize from its corner, enter coordinates by keyboard and cancel a touch gesture. Compare mode switches, showing a previously hidden card, standalone and nested metric placement, an independent phone layout, device restore, and an explicit per-character override. Publish the Advanced board and verify the public schematic and read-only adoption without private measurements.

#### Overview layout controls on the character page — 2026-12-01

The signed-in audit observed **New layout** create Layout 1 and select it as the Computer Overview default. The Phone selection and the Characters dashboard library stayed separate. The character page now has distinct selectors for the active device default and the current character override. **New layout** adds and activates the board in one Overview settings write. With an explicit character override, creation stays in that override. The shared editor opens on the character page for personal layouts and remains available in Preferences. [Reference layout menu](FEATURES.md#character-page-layout-and-nested-controls) · [Overview layout contract](docs/api.md#character-overview-layouts)

During final verification create an account-default layout from an inheriting character, then create a new layout for a character with an explicit override. Check the current device, the other device, another character, and the roster. Open Preferences from a second browser and confirm the same selection. Edit Simple and Advanced inline, switch the preview device, use Done with keyboard focus, and verify duplicate and delete behavior. Repeat with an adopted board, a locked session, an outdated settings revision, and an already-open friend view whose character access is revoked.

#### Previewing layouts before publication — 2026-12-01

The signed-in audit observed a device schematic in the Share form, with a prefilled title, Public selected and Escape dismissal. Sroster uses the gallery’s schematic in both sharing dialogs. Axum prepares the preview from the owned source’s selected device and sends a version of that exact board. Publishing through the form checks the version inside the write transaction. A changed board requires a refreshed preview. Existing labels and visibility still use the publication’s separate revision. Public gallery is the initial choice for new publications, and the device selector keeps the two drafts independent. [Publication audit](FEATURES.md#layout-gallery-and-publication) · [Preview contract](docs/api.md#layout-gallery)

In final verification preview Simple and Advanced Computer and Phone boards from a personal Overview and roster layout. Switch devices with typed labels, compare the submitted schematic with the public detail, and check keyboard focus and Escape on both screen sizes. Use another browser to edit one device while the first has the preview open. Verify 409 for its outdated board and successful publication after review. Check that a guest and a friend cannot preview private sources, compare public and link-only visibility, and withdraw a disposable publication. Verify the private layout and device selection remain intact.

Statistics Details and Overview extra metrics now use the same private observation span for percentage EXP and Job EXP gains, Job EXP pace, SP gains and elapsed in-game time where applicable. Schema v39 stores job level fractions alongside unchanged raw intervals. Verify v38 to v39 with a populated database, and verify earlier upgrades reach the current schema. Compare the Blade’s native EXP ratio and status with fresh and stale reports and match each accumulator’s reset window. Cover changing level caps, continuous job time, job changes, gaps, missing maxima, zero ratio, carried-gold gains and losses and another game session. VIP, Premium, Fatigue, Ping and Traffic counter still need qualified readings. [Private measurements](docs/api.md#private-overview-measurements) · [phBot character data](https://plugins.phbot.org/phbot-api/character)

#### Native Gold per loop — 2026-12-01

The audited Live Details table has a Gold per loop row between Position and In game time. The phBot character-data documentation confirms the reader, and a published plugin type declaration lists `gold_per_loop` as an integer from that reader. Sroster projects the field when phBot supplies an exact safe integer. Old reports and invalid readings leave the row unavailable, while a reported zero stays visible. The measurement stays in private character data. [Reference details](FEATURES.md#character-page-layout-and-nested-controls) · [Private projection](docs/api.md#roster-columns-and-progress-estimates) · [Plugin type declaration](https://github.com/MohamedElmdary/phbot-plugin-template/blob/master/phBot.py)

During final acceptance, compare the Blade's reading with phBot Statistics and SROverseer in the same loop, after a town run and across a game reconnect. Check whether the installed build reports the field before the first full loop. Verify positive, zero and unavailable values, and a negative reading if phBot supplies one. Check private detail and roster access for an owner and read-only friend, older publisher omission, stale reports and revoked access. Confirm that a public link with all sections enabled omits this value.

#### Native skill point readings — 2026-12-01

The signed-in Statistics Details table includes SP per minute, SP per hour, and SP gained. A published phBot plugin declaration identifies `sp_minute`, `sp_hour`, and `sp_gained` as separate numeric fields from `get_character_data()`. The publisher and receiver now project independently valid values, including a measured zero. The Details view labels the native source on each row and falls back to report-derived measurements when available. No units or reset behavior for the template’s EXP fields were established in this pass. [Reference Details](FEATURES.md#character-page-layout-and-nested-controls) · [Integration type declaration](https://github.com/MohamedElmdary/phbot-plugin-template/blob/master/phBot.py) · [Private projection](docs/api.md#roster-columns-and-progress-estimates)

In the final pass, compare all three Blade readings with phBot and SROverseer before and after a stop, a game reconnect, and a disposable SP spend. Observe the native reset window and compare fractional and zero rates. Check an older publisher, a partial reading, stale display, native versus report-based source labels in each supported language, friend access revocation and a public link with every section enabled.

#### History and Statistics event filters — 2026-12-01

Both signed-in Events views showed the same ten What happened choices. Sroster now offers them in the audited order and keeps its finer individual-event choices in the same menu. The server’s `deaths` group combines the separate native character and transport events. Messages uses the existing owner-only arrival metadata and leaves message bodies in encrypted chat. [Global History audit](FEATURES.md#navigation-and-evidence-index) · [phBot event kinds](https://plugins.phbot.org/phbot-api/events) · [History API](docs/api.md#character-history)

During the final pass, compare both views on an owned reporter and a read grant. Combine type, period, search, character and an existing mark with enough events to page. Include one death of each kind, a level decrease, an alchemy result, an ordinary and rare drop and a private or GM message arrival. Verify the individual kinds remain selectable, filters stay independent across views, and the Messages group has the same privacy as Everything. Confirm group membership against the reference when populated fixtures are available.

The gallery now has public browsing and direct previews, separate computer and phone publications, explicit public labels, visibility changes, likes and read-only adoption. Only the selected board's arrangement leaves private settings. Source updates and withdrawal are transactional. An adopter uses the publication for one page and device, and can still override a particular character. Stopping or withdrawing returns that slot to the preset. Final checks cover a v27 to v28 upgrade, an anonymous visitor and two signed-in accounts at computer and phone widths, both visibility choices, sorted pagination, keyboard navigation, source updates while the adopter is open, and fallback after withdrawal. Verify that previews include zero live character data and exported likes and adoptions belong to the requesting account. [Layout gallery API](docs/api.md#layout-gallery)

Roster dashboard layouts now have independent computer and phone defaults and use the same editor on the roster and in Appearance. Older saved selections initialize both defaults. Preferences previews the structure without mounting the roster’s live data panels. The final pass must select different layouts on two devices, reload and resize across the breakpoint, edit each board from both entry points, and delete a layout used by one device. Confirm that the remaining default, Overview layouts and another player’s layouts are unaffected. [Dashboard layouts API](docs/api.md#dashboard-layouts)

The roster’s Hide/Show live panel control is written as a per-device setting. It leaves card visibility and geometry in named layouts intact and keeps editor previews faithful to the saved board. The focused reporter and personal route drafts stay in the open roster while its map is hidden. The final pass must hide and show on the preset and a named advanced layout, verify the device choice after reload, exercise an intentionally hidden card, and revoke a grant while Live is hidden. Reopening Live may recover the viewer’s draft text and must withhold the revoked reporter and its actions. [Dashboard layouts API](docs/api.md#dashboard-layouts)

Sroster’s four equipment-category alert rules and private watch terms are written for the in-app inbox, Push and Discord. Schema v41 leaves earlier preferences and revisions intact and initializes an empty list. The first watch source is named accepted drop events. Case and whitespace normalization applies to the private search phrase. Independent category and rarity switches can produce separate receipts. Multiple matching watch terms produce one receipt per event. The final pass must exercise each category with a natural drop, rare overlap, unknown category, nonmatching and duplicate terms, older client saves, quiet hours, current grants, term removal before dispatch and two disposable external recipients. Confirm pickup, purchase and trade watches separately when the native sources are qualified. [Alert rule contract](docs/api.md#in-app-gameplay-alerts)

Private and GM message arrivals now have owner-only History and alert rules for telemetry-opted-in vSRO characters. The callback mapping comes from two phBot plugin implementations. Schema v42 records the owner at acceptance while preserving ordinary event visibility. The final pass must qualify the two codes on Gorgonzola with consent, distinguish a GM message from a Notice, check a sender-side echo, disabled publisher or alert rule, missing or expired session, older events, and receipt privacy after account changes. Exercise both independent external deliveries and the GM quiet-hours exception without chat text or sender data entering any alert. Other locales still need native mapping evidence. [Message arrival contract](docs/api.md#message-arrivals)

Console Chat has a grant-scoped Unique feed in both All and per-character views. Match the six reporters’ next natural announcement and verify two servers, multiple spawns under the same name, duplicate reporter sightings, revocation with the view open and the unpaired browser. The callback supplies a name and no spawn identifier. Two indistinguishable spawns inside the correlation window can still appear together. [Console API](docs/api.md#dashboard-layouts)

Console and character chat now use the fourteen cataloged category choices through account-scoped API preferences. Schema v43 adds the settings without changing existing ciphertext. Search runs in the browser on loaded decrypted messages and on visible Unique announcements. Verify category writes in two browser sessions, lock behavior, the Other fallback, Unicode search, pagination, and that the search text and decrypted rows do not enter API requests. Qualify Party Union and Note and verify the known labels on Gorgonzola. [Chat display preferences](docs/api.md#chat-display-preferences)

The Console’s All view now adds a merged encrypted timeline for current owned pairings alongside the Unique announcements. Each browser key is loaded by its binding and fingerprint and the browser discards loaded rows after pairing, installed publisher, ownership or retention changes. The server caps reads at 100 packets per page, and receiving a complete new page between refreshes restarts paging from the new head. Check owner, friend and locked sessions, source labels, duplicate packet IDs from independent publishers, a missing key and rotation with two tabs, receipt-order and time-window boundaries, large bursts and absent plaintext in requests. Use the reference paired-chat fixture to compare the scope and the individual composer. [Console inbox API](docs/api.md#console-inbox)

Console Log combines independent game events, command receipts and an opt-in phBot log feed. Schema v44 adds the bounded private log store. The initial Gold and Walking formats reuse the file cursor and send typed amounts and coordinates. The final pass must compare both categories against a disposable reporter and verify off/on filter choices, complete-line and file-rotation behavior, v43 upgrade, merged chronology, repeated reports, the clear boundary, older publishers, and a revoked friend or installation. [Console log API](docs/api.md#phbot-console-log) · [phBot log directory](https://plugins.phbot.org/phbot-api/config)

#### Native Console progression and town — 2026-12-01

A read-only scan of 26,623 lines across the six Gorgonzola Legion logs found 13,866 exact EXP and SP messages, 11 character level-ups, 22 mastery level-ups, 10 bracketed skill level-up messages, 12 plugin-requested town returns and seven town load notices. Counts and redacted grammar were collected. Schema v79 preserves older Gold and Walking rows and adds structured SP and skill or mastery labels. The publisher confirms a display name against the character’s current phBot mastery or learned-skill data. Unresolved names remain empty. Notifications, arbitrary plugin output and additional town return reasons still need source qualification. [Console log API](docs/api.md#phbot-console-log) · [phBot character API](https://plugins.phbot.org/phbot-api/character)

Verify the v78 upgrade, native grouping separators and byte encoding, zero SP, simultaneous level-up messages, scheduled and non-plugin town returns, and a known skill and mastery with the original name locally. Verify each category independently of the other Console sources. Include an unsupported line containing private text, a name missing from the current catalog, a duplicate report, a high-volume EXP interval, an account or installation change, a revoked friend, and a native log that rotates mid-entry. Confirm the browser shows the actual EXP and SP values and distinguishes the request to return from arriving in town.

#### Native Console blacksmith and storage activity — 2026-12-01

A read-only scan of 26,059 log lines on Gorgonzola found 60 bracketed blacksmith repair attempts. Follow-up format counts found eight blacksmith entries, nine personal-storage entries, 52 item-storage attempts and nine numeric gold-storage lines. The publisher captures the four qualified maintenance formats under Everything else. It includes an item label only when the current equipment, bag or personal-storage observation confirms the name. The existing gold measurement continues to use the separate numeric gold line. [Console log API](docs/api.md#phbot-console-log)

In the final pass, enable Console capture on the Blade before an ordinary repair and storage visit. Compare named and unavailable items, filter Everything else independently from Gold and Return to town, and exercise report retries, reconnect and grant revocation. Keep completion of a repair or item transfer a separate result to verify with native state. Purchase completion, withdrawals, guild transactions and queue completion still need qualified native sources.

#### Native Console plugin lifecycle — 2026-12-01

A read-only scan of 27,095 phBot log lines from the six Legion reporters found 54 plugin-prefixed records. Five used the numeric module and Python load format. The six connection lines matched their own reporter with case-insensitive server and character comparisons. The 43 other lines require separate qualification. Sroster parses the load and connection events. Schema v80 adds optional version strings and preserves the existing native rows. Verified on-disk names and explicitly configured embedded display names can appear as labels. Connection payloads omit the text of the server and character fields from the log and use the existing reporter scope. [Console log API](docs/api.md#phbot-console-log) · [phBot log API](https://plugins.phbot.org/phbot-api/log)

All six native `notifications` tables had the same `id`, `date`, `text` and `item` columns and zero rows. No `Notification:` or `Notifications:` lines were present in the same log scan. The official plugin API documents creating text and item notifications, and its guide describes the separate desktop tab. Qualify one disposable native entry to determine whether the installed phBot emits a log line and when it writes the table. Compare an ordinary event and a notification containing private text before adding a Console producer. [phBot Notifications API](https://plugins.phbot.org/phbot-api/notifications) · [phBot Notifications guide](https://guide.phbot.org/phbot/notifications)

In the final pass, verify the v79 upgrade, a local and an embedded module, supported version formats, two simultaneous reporters, a mismatched connection line and an unrelated plugin message. Check that the Plugins filter works independently across manual refresh, a repeat report, re-enrollment and revoked access. Capture one eligible lifecycle record after the opt-in baseline and compare the browser entry with the native console.

The header Notifications bell now shows recent gameplay alerts, the full unread count and source-event position when available. The bell and Alerts page share single and bulk read actions. Note reminders have their own link. In the final pass, cover open and dismiss on keyboard and touch, focus restoration, an empty inbox, a new alert during a read, bulk read across more than 100 rows, dashboard lock and a grant revoked with the popover open. Compare the coordinates and any location label with the reference. [Gameplay alerts API](docs/api.md#in-app-gameplay-alerts)

Private party, guild, guild union and academy observations are written across the publisher, API and Social panels. The Overview Party card reads the same scoped frame as the full Party panel. Compare the six native members, decile health and mana, nearby positions, guild members and an academy fixture in the final pass. Exercise a recent unchanged frame, an absent read, an observed empty roster, a different guild or game session, and grant revocation on an open view. Guild authority and academy type remain labeled as native codes. Guild union lists allied guilds, while union-party gameplay and social write workflows remain open. [Social API](docs/api.md#private-social-observations)

Players now shows the seven saved Trace options mapped from the Legion phBot profiles. Schema v45 adds the frame and command while retaining existing command row IDs and links. The editor shows legacy fractional distances and accepts whole units from 0 through 1000 for new edits. In the final pass, verify the v44 upgrade with console entries and an outstanding script receipt. Use a disposable profile to compare each option, a no-op, stale revision, disabled opt-in, lost gameplay grant, active trace behavior, and native backup and readback. [Trace settings API](docs/api.md#saved-trace-settings) · [Legion profile](../lsro-legion/Legion_CHARACTER.PartyCleric.json)

The Players table now uses the private social frame. It identifies general observations and nearby party fallback, displays reported gear and coordinates in the player detail, and distinguishes unavailable, empty and stale reports. Final verification must cover both sources, unsupported readers, scope changes while the details are open, older publishers, a large gear payload, friend and installation revocation, and keyboard and phone navigation. Match the reference’s Refresh and Clear outcomes with a disposable observation. Sroster Refresh reads the latest snapshot and Clear hides the current frame locally. The phBot documentation marks the general read disabled, so qualify gear availability in the installed version. [Players API](docs/api.md#nearby-players) · [phBot Players API](https://plugins.phbot.org/phbot-api/players)

The Party roster now offers seven saved-list shortcuts with a review naming the active profile, character and exact resulting list. Invite removal is limited to the exact anchored rule. Clear protect is scoped to `Skills.ProtectPartyMembersList`. Confirm the reference’s numbered clear action and the effect of each list against disposable phBot settings. Also check a listed and unlisted member, a stale roster and profile, existing regex rules, duplicate and full lists, role revocation during review, and the legacy Attack publisher’s reorder-only behavior. [Party member lists API](docs/api.md#party-member-list-shortcuts)

The Party Taxi tab consumes the documented `get_taxi()` passenger observation. The browser distinguishes missing, empty and stale readings, and labels its countdown estimates. In the final pass, compare unsupported and populated reads on the installed phBot build, a newly added passenger, an exchange, an out-of-party timer, zero and negative native values, the 90-second freshness boundary, session and grant changes, and another viewer’s read. Qualify saved Taxi Options and Forgotten World separately. [Taxi API](docs/api.md#taxi-observations) · [Taxi Options evidence](#saved-taxi-options--2026-12-01) · [phBot Taxi API](https://plugins.phbot.org/phbot-api/taxi)

The Quest All catalog now uses the native phBot Data schema, checked read-only against two saved Legion snapshots. One snapshot had 751 entries including ID 0, start and end NPC codes with names in `monsters`, and separate comma-delimited entries in `quest_monsters`. Active labels join by current character scope, exact ID and exact code. Schema v46 adds only the catalog frame. Verify the v45 upgrade, full live catalog count, valid zero values, lookup and ordering, stale and revoked scopes, mismatched live codes, a changed Data file, and search, Clear and Update in browser. Confirm the reference’s populated row menu and qualify the native automation state before exposing Enabled, Return and Script edits. [Quest catalog API](docs/api.md#quest-catalog)

On 2026-12-01, Bot → Auto configure gained the active profile selector and the saved per-town-loop option. The Legion profile generator sets `Auto Configure` as a top-level Boolean. Saved role profiles use that shape. Treat empty objects in the friend-kit fixtures as unavailable. Schema v47 adds the settings frame and command. Verify the v46 upgrade with an outstanding Trace receipt, two profiles with opposite values, unsupported profile shapes, a read-only friend and a gameplay friend, stale profile and permission checks, and native reread after a reversible change. Qualify the three remaining switches and the native backup catalog and restore workflow independently. [Auto configure API](docs/api.md#saved-auto-configure-settings) · [Reference controls](FEATURES.md#character-page-layout-and-nested-controls)

A read-only check of Gorgonzola’s owned profiles mapped the three remaining switches to the root `Shared Pick Filter` Boolean and `Auto Configure Options.Attacks And Buffs Only` and `Script Buffs`. All four switches now use the existing revision-checked editor. In the final pass, change the flags independently and together, compare exact native readback, and verify switching between personal and shared rules selects the intended database. Check a legacy profile with missing flags and both attack/buff choices on a disposable profile. [Auto configure API](docs/api.md#saved-auto-configure-settings)

Two disposable browser sessions checked an older character outside the 24-hour roster. A friend linked it to a personal note and began an unsaved edit. The character owner saw an empty note list. Revoking the read grant removed the character from the open friend editor. The friend saved and reopened the edited text with the character absent. A real WebSocket integration test also verified the access-change signal when the roster itself was already empty.

#### Watched items from completed player exchanges — 2026-12-01

The vSRO exchange observer uses the current partner ID, that partner’s latest valid offer and the native completion event. It resolves item names through phBot and stores one event per distinct named model received. Private History and the watch list use the same scoped event. The request and receipt use the existing character, linked account and session boundaries. Push and Discord use the existing delivery rules and link to Alerts.

During final verification, opt in only the Blade with a disposable trading partner. Compare successful incoming gear and stackable trades, empty and gold-only trades, an outgoing-only trade, cancellation, an offer replacement, duplicate completion and a relog. Exercise both sides of the accept handshake and a supported and unsupported item record. Confirm deduplication per model and character grant loss, two terms matching one event, removal before outbound dispatch, and no activity on an anonymous profile. Verify the existing equipment drop counts stay correct. [Exchange API and native sources](docs/api.md#items-received-in-player-exchanges)

#### Watched items from inventory pickups — 2026-12-01

The publisher uses the successful vSRO inventory-operation result for direct pickups, pickups into the character’s summoned pick pet, and party pickups that reach the character’s bag. Native models and names come from the item record and phBot. Confirmed companion and stackable pickups feed private History and the watch list. Gear continues through the existing equipment callbacks so its watch alert is produced once across those input paths. [Pickup API and sources](docs/api.md#inventory-pickups)

In the final pass, compare an ordinary stack, a merge into an existing stack, gear, a pet item, a gold-only packet and a party distribution to someone else. Exercise the Blade’s own pick pet and a later move into the bag. Check that both a repeated publisher batch and an unknown item stay within the documented behavior. Confirm that the watch terms, group access, account changes and external delivery follow the same authorization as trades, and ensure event and drop counts stay distinct in History and Statistics.

#### Watched items from stall purchases — 2026-12-01

The visitor’s listing supplies the bought slot’s native model and name. Only the buyer’s success acknowledgment can produce the receipt. The observer updates stock after another visitor’s sale, consumes a purchased slot and can use a refreshed listing when the slot is refilled. The new History filter and watch alerts use the existing acquisition scope and retry contract. [Stall purchase API and sources](docs/api.md#items-purchased-from-player-stalls)

With a disposable seller stall and the Blade opted in, verify opening with a populated stall, a gear and stack purchase, a refusal, another visitor’s purchase, owner close, an explicit leave and a relog. Match fresh and refilled slots and confirm the native acknowledgment order on Legion. Exercise one buyer watch alert per receipt through the enabled delivery channels and verify the seller’s Sales list and Gold attribution independently.

#### Watched items from NPC purchases and buybacks — 2026-12-01

Native vSRO purchase and buyback results supply the bag destinations and the confirmed quantity. Sroster checks those slots through phBot after the acknowledgment to determine the item model and name. The readback expires after two seconds and is cancelled by intervening bag changes that could replace the item. Both sources share the existing purchase journal, account scope and watch alert delivery. [NPC purchase API and sources](docs/api.md#items-purchased-from-npc-shops)

In the final pass, compare manual and automatic restocking on the Blade with one ordinary stack, a merge, a purchase using several destination slots, and a buyback. Confirm the callback and bag readback order on the installed phBot version. Exercise a refused buy, a purchase followed immediately by a move, two quick purchases, a relog, and an unavailable native name. Compare the exact items in History and watch alerts.

The same readback now handles token-shop and item-mall results. The vSRO reader resolves token-shop results with a separate spent-token slot and item-mall results with one rental record per destination. Sroster observes the acquired model and name. Verify the token count reaching zero and the currency slot remaining distinct, as well as ordinary and rented item-mall acquisitions using captured or disposable fixtures. Compare multi-slot receipts, unknown rental layouts and delayed reads with the expected journal and watch alerts. Consignment purchases still need a supported result source. [Native shop result formats](docs/api.md#items-purchased-from-npc-shops)

#### Background roster updates — 2026-12-01

The private dashboard reports document visibility after the Axum socket advertises support. Axum skips telemetry-only roster snapshots in hidden tabs and still checks the session and grants on every update and expiry tick. It sends a fresh snapshot when the tab returns and starts each reconnected stream with an access reset. In the final pass compare visible and hidden frame counts with a changing reporter, revoke an open friend view while hidden, reconnect, and check that the returning tab and its character views show the latest authorized state. Verify a passive client and a stand-alone OBS overlay alongside the dashboard. [Live API](docs/api.md#development-api)

#### Reverse Return destination picker — 2026-12-01

The character and roster Reverse controls now offer a searchable place dialog with separate states for an unavailable report, an empty shared list and an unmatched search. The browser uses the exact intersection of the selected characters’ `reverse_places`. Opening, searching or choosing a place leaves the scroll count alone. The command has a separate review that shows the destination, characters and one-scroll cost per character. A changed reporter or server closes the dialog and resets the form.

The picker initially consumed a per-character list of verified phBot names. The documented `reverse_return(type, name)` call accepts a location name for type 3. The ordinary `get_teleport_data()` lookup describes teleporter routes. The follow-up below records the source used to discover scroll destinations. [Reverse API contract](docs/api.md#gameplay-commands) · [phBot Reverse Return](https://plugins.phbot.org/phbot-api/inventory#reverse_return-type-name) · [phBot Teleport](https://plugins.phbot.org/phbot-api/teleport)

In the final pass, run `npm --prefix frontend run test:reverse`. On the Blade and a two-character fixture, verify initial Search focus, keyboard and touch selection, Escape and Cancel, restored trigger focus, a fresh search on reopen and no queued command before confirmation. Compare two disjoint lists, a missing list and a nonmatching search. Change the reporter, server, eligibility, grant and scroll count while the picker or review is open. Verify the exact request and receipt with one permitted target and check the resulting scroll count and live position on the Blade. Verify all four modes and a server where the party option is unavailable.

#### Native Reverse Return destinations — 2026-12-01

Three local read-only copies of the Legion phBot `Data` database exposed `reverseteleport(id, zone, name)` with the same 40 IDs and names. The names matched all 40 places in the signed-in reference picker in native ID order. The existing Legion client export contained 106 `refoptionalteleport.txt` rows. All 40 phBot IDs matched the client zone code. Of those, 36 rows were enabled and four Snake Cave rows were disabled. Four enabled cave destinations had a lower level bound of 50 or 70. Four other enabled rows had an upper bound of 999. Extra client rows lacked a confirmed phBot name and are excluded. Native order now survives API validation and reaches the picker.

The opted-in vSRO publisher now joins those sources and checks the reporter’s current level both when reporting and before it calls phBot. It excludes disabled rows, unsupported parameter codes and ambiguous command names. Explicit per-character names remain available for operator-verified overrides and unsupported locales. [Native source and setup](docs/api.md#gameplay-commands) · [phBot Reverse Return API](https://plugins.phbot.org/phbot-api/inventory#reverse_return-type-name)

During final verification, configure the exact Gorgonzola copies on the Blade and compare the produced choices with phBot and the reference. Confirm the four disabled entries, the effect of native region-group and map flags, inclusive level limits, catalog replacement or disappearance between report and dispatch, and one allowed travel result. Compare against a second server or locale, ambiguous names and the override. Qualify server-side behavior for the four disabled rows separately if the reference offers them.

#### Reverse Return inventory variants — 2026-12-01

The read-only Legion `items` catalog contains standard model 3795, event model 24449 and rented event model 36772 under the same display name. The reverse-return quest certificate model 9230 shares their `(3, 3, 3)` type triplet. The documented `get_item(model)` and `get_item_string(code)` readers expose native item identity without relying on the client language. The publisher now resolves missing bag codes using the native model. It includes an extra code only after the operator has verified phBot can consume it on the exact server and the current native catalog confirms the code and triplet. [phBot game data](https://plugins.phbot.org/phbot-api/game-data) · [API contract](docs/api.md#gameplay-commands)

In the final pass, compare the Blade’s standard stack, a fully identified bag without a scroll, a temporarily unresolved model, and a changed quantity before dispatch. Isolate the two event variants in disposable inventory and confirm what the installed phBot build accepts when each is the sole available scroll. Verify expired and eligible rental states, a mixed stack count, a matching display name on a normal scroll and the quest certificate. Keep any unverified variant outside the operator’s list.

For a native named-place receipt, FControl documents a client item-use request with a carried slot and destination ID followed by an item-use result for the same slot. Qualify whether the installed build exposes Sroster’s own native call through that request callback. phBot describes the callback as client-originated. The item-use response and the later `teleported()` scene observation are separate checks. The latter also fires after login, so bind it to the already joined reporter and distinguish a matching arrival from an unrelated teleport. [FControl native observation](https://github.com/fascinate78/phbot-plugins/blob/main/plugins/FControl/FControl.py#L2791) · [phBot callbacks](https://plugins.phbot.org/phbot-api/events)

#### Reverse Return arrival receipts — 2026-12-01

The Legion `RefOptionalTeleport` source includes each destination's region and X, height and Y in native tenths. For example, Hotan is in region 23687 and the Donwhang floor uses signed region `-32767`. Sroster uses the same region projection as its route and map readers. The matched native position stays on the publisher. A private named-place receipt distinguishes phBot's acknowledgment from observed arrival using a single teleport callback, a matching destination position and one fewer eligible scroll in the same login. Version 110 adds the observation to command receipts, Console and export. Older rows retain their existing statuses and do not infer arrival. The readback uses documented position and teleport callbacks. FControl's client item-use observation remains additional evidence to qualify. [Reverse command and receipt contract](docs/api.md#gameplay-commands) · [phBot events](https://plugins.phbot.org/phbot-api/events#teleported) · [phBot position](https://plugins.phbot.org/phbot-api/character#get_position)

In the final pass, rehearse the v109 upgrade. On the Blade, compare a named outdoor place and a cave floor against the served coordinates. Cover the prior position already at the destination, a missing or repeated callback, high latency or delayed inventory, a mismatched region or height, a refused call, reconnect during readback, an expired command, older publisher, revoked friend grant and acknowledgment retry. Verify the individual and bulk receipts, Console in all five languages, and owner export. Confirm the paired `Media` coordinates and readback tolerances against actual arrival on Gorgonzola.

## Release verification — 2026-12-01

| Gate | Evidence from this pass | Remaining acceptance |
| --- | --- | --- |
| `RELEASE-SOURCE` | 298 Axum tests, 146 phBot publisher tests against the built API contract, 74 frontend tests, 57 importer tests and four PartyStats tests passed. The frontend production build and both OCI image builds passed. Local non-root containers with read-only root filesystems passed API startup and unauthenticated roster denial, frontend deep links, cache headers and reserved-path isolation. [Deployment handoff](docs/deployment.md) | Publish verified image digests and repeat pod, Service and gateway checks in infra. The frontend build reports an initial bundle chunk above Vite’s warning threshold. |
| `RELEASE-DB-UPGRADE`, `RELEASE-BACKUP`, `RELEASE-RESTORE-REPLAY` | An online snapshot of the local six-character database restored into an isolated copy and upgraded from schema 4 to 110. Two isolated API startups passed. SQLite integrity and foreign-key checks passed. Four players, six characters, six accounts, one installation and eight old command receipts were preserved. The restored state had no sessions, queued commands or enabled schedules. | Retrieve a production-format backup from the off-site recovery target, restore it to an isolated volume and rehearse rollback. Repeat with representative active grants, delivery state and schedules. |
| `RELEASE-CANARY` | Native observations and the legacy PartyStats readout matched all six server-and-character identities, levels and maximum HP values. At the comparison, all six were online and PartyStats report ages ranged from zero to about 18 seconds. Gorgonzola still had the previous Sroster publisher installed. | Verify the current publisher on Rooftrollen first, then the other five. A separate rehearsal receiver could not bind the existing development publisher address while its current receiver was serving the fleet. Use an isolated endpoint or a controlled canary window. Confirm a scoped reversible action and restore the Blade’s original state. |
| `RELEASE-NON3D` | The isolated browser rendered 15 top-level destinations and all 26 screens under the character’s Monitor, Bot, Social and Economy sections. The owner saw six synthetic reporters. The read-only and gameplay friends each saw the one shared character, with Reverse available to the gameplay friend. The unrelated user saw zero characters. An anonymous browser showed only the fixture’s basic profile and removed it on revocation while the page stayed open. Direct tests covered live-stream access changes. A synthetic Reverse command exercised the native place picker, one-scroll review and observed-arrival receipt. | Verify remaining native populated states, saves and live outcomes against the catalog. The fixtures establish UI rendering, access boundaries and the exercised command path. Verify phBot callback timing and actual arrival with the current adapter. |
| `RELEASE-3D`, `RELEASE-PUBLIC-HTTPS`, `RELEASE-TRANSITION` | The handoff maps the independent images to Services, the public same-origin API and UI routes, the private publisher route, the production ZITADEL callback and recovery steps. | Finish applicable non-3D acceptance, implement and verify 3D, and exercise recovery and ingress in infra. Verify external HTTPS and provisioned sign-in, then compare all six production reporters with PartyStats before cutover. |

## Implementation milestones and dependencies

The operator requested a code-first implementation pass on 2026-11-30. Continue writing features and regression tests. The final verification pass will run the suites, exercise browser and native flows, and fix failures before parity and deployment are assessed. Earlier dated test results remain evidence for the revisions they covered.

A milestone closes when its Sroster API, browser and corresponding fixture or live checks pass. The reference settings register above supplies the individual native configuration controls. Its observed status records reference evidence only.

| Milestone | Depends on | Completion evidence still required |
| --- | --- | --- |
| Identity, installation and access | Local issuer client and receiver | Independent browser sessions passed inheritance and open-stream revocation using fixture accounts. Repeat on the production HTTPS deployment with real provisioned users. The Gorgonzola rotation passed with all six. The independent second-installation case passed in Axum. |
| Roster and private inventory | Identity and reports | Groups, ordering, device-specific layouts and the roster columns marked exercised above passed. Verify width persistence, pointer and keyboard reset, stale revision handling and the schema v38 upgrade from v37. Check remaining telemetry columns, touch layout interactions, avatar and job equipment, sorting and remaining nonempty containers against phBot. |
| Layout gallery and Overview metrics | Personal layouts, scoped Overview metrics and provisioned identity | Verify both gallery surfaces, each device, public and link-only previews, publication changes, likes, live updates for adopters, and fallback after stopping or withdrawal. Check all eight extra metrics and reversible tile changes in Now and Pace. |
| Events and progress | Character identity and ordered reports | Verify drops against a natural event, level durations, job progression, daily XP and botting time, storage observations and transfer-adjusted gold history. |
| Gameplay and schedules | Current grants and exact publisher targeting | All three day presets, custom days and per-character receipts for start, stop, town and disconnect passed on synthetic reporters. Clock changes and grant loss passed in the API. Verify the native adapter on the Blade and finish the outstanding character configuration actions. |
| Character configuration | Gameplay and a disposable profile with a known restore path | 92 saved Protection fields matched the reference. Edits are written for 161 Protection, 77 Attack, 23 Town, 172 Pick filter, 13 Party, 23 Notifications and 44 Training fields, along with circular camp creation and edits, active-camp script assignment and saved level conditions. Verify the version 25, 31, 32, 33, 34, 35 and 36 upgrade fixtures through schema v37 with existing frames, command receipts and schedule links. Compare browser, API and phBot after a multi-section edit, revoked gameplay access, a stale local save and handoff interruption. Check native save, backup, readback and restoration. Round-trip remaining settings, including polygon controls, inactive script assignment, Town buy rules, dependent thresholds, Styria weekdays, list membership and ordering. [Attack API](docs/api.md#saved-attack-settings) · [Party API](docs/api.md#saved-party-settings) · [Training API](docs/api.md#saved-training-areas-and-settings) |
| Maps and routes | Scoped live spatial observations | Pasted walk scripts, section coordinates, wait times, teleport breaks and the private server-specific script library passed. Verify the v28 to v29 upgrade, then compare Deaths, Rares and Equipment pins to callback positions, boundaries of all four windows, revocation and location pruning with retained History. Exercise manual waypoints in the world map, character map and dashboard, including pointer and keyboard placement, dragging a segment to insert a stop, fit, reverse, undo, region change and open-view revocation. Confirm cave rendering and native script format, Train here radius and exact copy/download/library text. Terrain, automatic routing between arbitrary stops, nearby actors and job-safe teleports with costs remain. |
| Notes, alert delivery and chat | Access control, native events and durable delivery | Personal note privacy passed the two-session revocation check. Exercise multi-device push, quiet hours, Discord and encrypted chat with test recipients and channel filters. |
| Market and public features | Private inventory, current grants and public field projections | Two synthetic public markets, section changes on an open anonymous character link and seven-day item-picture updates and revocation passed. Check native stall stock, populated reference results, item art and native attributes, OS image copy/download and capture in OBS. |
| Readiness and 3D | All non-3D checks above, legacy parity and recoverability | Complete the dedicated 3D reference rows on the same game area. Verify rotation, off-site recovery, rollback and every access role before publishing. |
| Production cutover | Completed parity and acceptance | Use the infra gateway, certificate, secret and Flux paths. Compare all six production reporters and public views before retiring the old monitor. |

On 2026-11-30 the local receiver upgraded to command schema version 2 after a verified backup and a disposable upgrade rehearsal. The live database retained all eight earlier receipts and had no foreign-key errors. All six characters were still botting with reports at most 19 seconds old and zero travel opt-ins. The new adapter passed isolated tests. Its Gorgonzola reload remains pending after the earlier PiKVM target-verification rejection.

On 2026-11-30 the receiver upgraded to schema version 3 for single-character inventory sorting. A private backup and disposable restore preserved command row IDs, account associations and schedule links. After the local restart, the database had eight original receipts and passed its foreign-key check. All six characters were botting, their oldest report was 17 seconds old, and none advertised sorting.

On 2026-11-30 the local receiver upgraded to schema v4 for the all-accounts grant. A verified private backup and a disposable restore preserved historical grant IDs and expiry references, existing command rows and schedule links. The release checks included a retired grant ID to ensure migration preserves the next ID. After restart, there were no foreign-key errors, all six reporters were botting with the oldest report 19 seconds old, and all eight prior command receipts remained. The live database contained zero all-accounts grants.

## Delivery order

**Prototype history, 2026-11-30.** The initial Django prototype used database-backed sessions and identified players by ZITADEL issuer and subject. The [historical tree](https://github.com/funforgiven/sroster/tree/1375dfb/sroster) preserves that implementation. Axum and Vite now own every active workflow. The Rust suite verifies signed tokens, OIDC request binding, item authorization, command authorization, live revocation and legacy roster boundaries. Standalone Python plugin tests also send native-format reports to a temporary Axum service. The authorization-code callback verifies signed ID tokens and the operator's organization claim. Three tests exercised the PKCE redirect, callback, rejected identities, session lifecycle, and CSRF protection using a local signing key. A subsequent browser sign-in against the dedicated localhost client succeeded and created the owner’s local profile. The encrypted infra identity state was round-trip verified after applying the two Sroster additions; the operator deferred the Backblaze download check.

The local receiver now stores reports and XP samples in SQLite. An owner can issue and revoke hashed installation credentials, and read their own recent roster. Four additional integration tests cover cross-owner isolation, duplicate and out-of-order reports, XP rollover, stale and expired entries, invalid payloads and revocation. The [Sroster phBot publisher](plugin/Sroster.py) collects the legacy measurements, supports a staged server/name allowlist and posts with its own bearer credential over verified TLS. Three publisher tests cover delivery through the receiver, field selection, the reporting interval, allowlist updates and invalid configuration. The owner authenticated against ZITADEL and enrolled the Gorgonzola installation. The local development receiver accepts TLS from Gorgonzola on the trusted LAN. The Blade reported first with its account linkage, level, bag inventory and XP rate. After the other five instances reloaded the publisher through PiKVM, Sroster, SROverseer and PartyStats agreed on all six online names. Sroster’s six reports were 4–19 seconds old, each with an account association. The workstation firewall rule is temporary and will need restoring after a firewall restart. The owner dashboard now refreshes the 24-hour roster every ten seconds and shows stale status, XP/min, a fleet average once all online characters have a rate, and per-character statistics, skills, equipment, camp and supplies. The owner and unrelated-user access paths have passed fixture tests.

Anonymous character links now support separate grants for equipment, location, bag inventory and activity. Two integration tests verify the basic-only default, independent section choices, private field exclusion, owner-only changes and rejected reads after revocation. The public page rechecks access every ten seconds. The open local browser removed the character after revocation. Repeat that check over external production HTTPS at cutover.

Friend grants support provisioned recipients, whole game accounts and individually selected characters. Three integration tests cover role changes, future characters, different owners and servers, revocation during repeated reads, and owner-only sharing. The plugin uses the [documented native account ID](https://plugins.phbot.org/phbot-api/character) only on its authenticated report. New reports without an account ID lose account-level grants. Axum now checks the gameplay grant at enqueue and again when the exact installation claims a command. With only the Blade enabled for control, the React client sent Stop and Start. The plugin acknowledged in two and three seconds respectively, and SROverseer independently showed six botting again. The other five remained telemetry-only and all six reported within 16 seconds. Three temporary ZITADEL identities received no infrastructure roles. In the in-app browser the reader saw the Blade without gameplay or sharing controls and received an unavailable response for the Bard. The account-wide gameplay friend acknowledged Blade Stop and Start in four and five seconds, with no sharing controls. The unrelated user could not open the Blade by its direct URL. After the owner revoked both grants the former recipients also lost direct access. All three temporary ZITADEL identities were removed and the owner’s browser session restored. Account inheritance for future characters and revocation of an already-open WebSocket have passed the direct Axum tests. Both cases subsequently passed with two independent, isolated browser sessions. Real ZITADEL sign-ins and six-character command authorization were checked separately.

1. **Establish the reference.** Complete the Blade connection, roll out to the five remaining instances, and inventory the live product. Compare against the legacy monitor independently. Use the completed evidence rows to order implementation milestones and link each to its acceptance tests.
2. **Build and run locally.** Run the standalone frontend and API backend on the development machine. Implement Sroster plugin enrollment, identity, telemetry, roster and freshness, then the audited gameplay features. Exercise plugin updates on real phBot instances in the staged order above. Keep Sroster and PartyStats credentials independent.
3. **Identity and collaboration.** Register a dedicated client with the provisioned ZITADEL issuer and separate exact development and production callbacks. Validate issuer, audience, state, nonce and PKCE using a maintained OIDC implementation. Use secure server-managed sessions and server-side grants for whole accounts or selected characters. Test owner, reader, gameplay writer, unrelated user, and anonymous viewer. The operator authorized dedicated ZITADEL test identities through infra with no infrastructure roles; clean them up after the live checks. Test new characters under existing grants, wrong-target commands, revocation during an open stream, and owner-selected public sections. [Infra identity configuration](../infra/components/homelab/providers/identity/main.tf) · [OAuth security best practice](https://www.rfc-editor.org/rfc/rfc9700.html) · [Session handling](https://cheatsheetseries.owasp.org/cheatsheets/Session_Management_Cheat_Sheet.html)
4. **Verify all non-3D behavior.** Require a passing Sroster check for each applicable non-3D reference behavior and each legacy monitor regression. Verify reconnects, service restarts, credential rotation, database backup and restore, and rollback. Verify six current reporters on both dashboards and document discrepancies.
5. **Implement 3D last.** Include the reference 3D entry points, inputs, controls and visible outcomes in the live audit. Begin 3D implementation only after the previous milestone passes. Verify every observed 3D behavior against the same game context and recheck non-3D regressions before release.
6. **Cut over.** Deploy through infra's public HTTPS gateway, DNS, certificates, secrets, and Flux. Verify anonymous links from outside the LAN and sign-in using a provisioned account. Keep the existing monitor and its publishers available until production checks pass; restore the previous route/publishers if verification fails. Then retire the legacy deployment through infra.
