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

### Roster and account workflows

Prerequisite for this table: Signed-in owner with live reporters.

| Entry point | Reference finding | Sroster acceptance check | Evidence |
| --- | --- | --- | --- |
| Characters / roster | Counts live and botting characters; select one or all rows, reorder characters, create groups, choose columns, lock the layout or show a live panel. | Show all six, move one row and verify layout after reload. | Observed only |
| Character / Overview | Shows the live map, recent drops and deaths, profile, trace and reverse controls. | Compare the Blade's selected profile, position and latest events with its bot. | Observed only |
| Blade / Stop bot | The server marked the command done and the character became Stopped. | Send a character-scoped stop and observe the game-side acknowledgement. | Exercised |
| Blade / Start bot | Start completed, the game log confirmed botting, and the Stop control returned. | Resume the same character and verify the previous running state. | Exercised |
| Character / Share | Dialog offers view, operator, settings, full and custom permissions. Invitations take an e-mail or share code and may expire. | Test each supported grant and expiry with two provisioned users. Add account-wide and selected-character grants from the project rules. | Observed only |
| Global / console | Log and chat tabs, per-character filters and show, clear and collapse controls. | Filter events to one character and restore the fleet view. | Observed only |
| Account / character admission | Account settings expose automatic admission and approval of new characters. | Verify a newly seen character follows the owner's configured admission policy. | Observed only |
| Account / data and identity | Nickname, data and deletion sections coexist with native e-mail/password settings. | Use ZITADEL for sign-in and credential lifecycle; verify local profile, export and deletion boundaries. | Observed only |
| Plan / capacity and billing | Reference displays character capacity, subscription management and code redemption. | Carry over gameplay functionality for all provisioned users. Exclude purchase, renewal and redemption. | Observed only |
| Preferences / appearance | Icon styles, full/simple views, computer and phone layouts, custom overview and resettable tours. | Save a local layout and verify it at both breakpoints. | Observed only |
| Preferences / features | Opened the Features tab; individual feature switches still need a persistence check. | Toggle an optional display feature and restore the original preference. | Observed only |
| World map / character focus | Select a reporting character in the reference sidebar to focus its position. | Open a character from the roster and verify that the map follows the correct reporter and server. | Exercised in Sroster |
| World map / character visibility | Each reporter has a visibility control. Show all restores the group view. | Hide the Bard while leaving the Blade visible, then restore all. | Observed in reference, exercised in Sroster |
| World map / training radius | The reference overlays the active training area. | Draw from the native training center with a game-unit radius and compare with the Blade’s moving position. | Observed in reference, exercised in Sroster |
| Map / pan, zoom and recenter | Recenter and zoom are available for a selected character. | Zoom to 2×, pan west, recenter and restore the original scale. | Observed in reference, exercised in Sroster |
| Map / monster sightings | World and character maps offer a monster layer. | Display the Blade’s fresh named sightings and coordinates, then hide the layer. | Observed in reference, exercised in Sroster |
| Character map / NPCs | Character map offers an NPC layer. | Compare a populated NPC or teleporter sighting with the bot and verify unavailable and empty states. | Observed only, live Sroster NPC layer currently empty |
| Character map / ground drops | Character map offers a drops layer. | Display a known pickable ground item at its reported coordinates and handle an empty area. | Observed only, live Sroster drops layer currently empty |
| Map / nearby players | Both reference maps offer player sightings. | Verify a nonparty player in the correct instance, respecting private visibility. | Blocked in Sroster, the documented native player reader is disabled |
| World map / events | Reference offers an Events layer. | Show and expire a fixture event at its own position. | Observed only |
| World map / terrain | Reference shows a terrain map around the selected coordinates. | Match world and instance tiles, coordinate orientation and transitions on a locally authorized asset source. | Observed only |
| Route planner / choose reporter | Plan route opens a character menu. Selecting the Blade opens the planner at its current position. | Select two characters in different regions and check each start. | Exercised |
| Route planner / destination | With the Blade and no teleports, clicking the map produced a read-only 30-unit, six-second preview with zero teleports and zero gold. | Compare native-path waypoints, length, estimated time, teleports and cost against a known route. | Exercised |
| Route planner / stops and editing | The planner offers destination, stop and start placement, drag, context controls and fit route. | Insert, reposition and remove an intermediate stop and fit the resulting bounds. | Observed only |
| Route planner / teleport rules | Any, no teleports and job-safe ferries appear as distinct choices. | Compare a route requiring a gate with the same route under each restriction. | Exercised no-teleport preview, other modes observed only |
| Route planner / scripts | Just walk produced a walk-script preview. Train here enabled a training-radius control. | Compare walk and training script output, including terminal position and radius. | Exercised |
| Route planner / reverse, undo and clear | Reversed the preview, undid the edit, cleared it and closed the planner. | Verify ordered stops and start and end values after each operation. | Exercised |
| Route planner / export and reuse | Calculated routes enable Copy, Save script and Download. Load and Paste a script are separate actions. | Round-trip a fixture script through each entry, including invalid input. | Observed only |
| History / event type | The filter offers deaths, levels, attacks, GMs, uniques, drops, messages, bot/connection and alchemy. | Replay a labeled event of each supported type and isolate it using the API and browser; private chat requires its own encrypted path. | Observed only |
| History / date ranges | The event list has 24-hour, seven-day, 30-day and all-time options. | Check inclusion at the lower bound and paginate multiple equal-time events without repeats. | Observed only |
| History / item drops | Drops have a separate tab and a type/item search. | Filter type and item name over known drops, preserving native model identity. | Observed only |
| History / level ups | Today’s list contains time, character, attained level and time taken. | Level up twice on a fixture; reconcile level and elapsed time. | Observed only |
| History / character and job levels | Character and Job tabs appear alongside Level ups. | Keep job progression independent of character-level history. | Observed only |
| History / guild storage | The empty state explains that a character must open its guild storage in game. | Distinguish no known observation from an empty known store and record the observing character. | Observed only |
| History / carried gold changes | The reference has a Gold tab. Sroster stores character-scoped balance changes with their prior known balances. | Reconcile the Blade’s latest before/after amounts and filter out other characters. | Observed only in reference; exercised in Sroster |
| History / start of gold day | Gold offers a user-selected local day start, initially midnight. | Test a non-midnight boundary across two dates and a timezone transition. | Observed only |
| History / gold totals | The reference compares end-of-day balances and reports today, yesterday, average per day and the 30-day total per character. It describes five-minute observations kept for 30 days. | Compare fixed data with a missing day and a spend or trade. | Observed only |
| History / gold transfers | Reference help explains that moving gold into or out of storage or guild storage is excluded from net gain or loss using phBot log evidence. | Record a deposit, withdrawal and purchase separately; only the purchase reduces net gold. | Observed only |
| History / daily summary | Browsed yesterday’s empty state and today’s populated summary. The day controls disallow future days. | Navigate between two local dates and verify per-character gold, kills, deaths, botting duration and EXP. | Exercised |
| Schedules / target | The reference form defaults to Every character. | Verify an explicit character and every eligible owned character independently. Exclude friend-owned targets from the latter. | Observed only |
| Schedules / actions | The reference offers return to town, stop bot, start bot and disconnect. | Test each action on an isolated installation, then a reversible Blade-only start/stop. | Observed only, Sroster implements recurring start and stop |
| Schedules / local time | The reference displays the browser timezone next to the 24-hour time. | Keep the chosen local time on selected days, covering skipped and repeated clock times. | Observed in reference, automated Sroster DST tests passed |
| Schedules / days | Every day, weekdays, weekends and seven individual day toggles appear in the form. | Round-trip the three presets and a custom weekly selection. | Observed in reference, weekend and custom days exercised in Sroster |
| Schedules / list and removal | The reference shows an empty schedule list on this account. | Create, edit, pause, resume and delete a future Blade schedule without residual commands. | Observed in reference, exercised in Sroster |
| Notes / create | Adding a title opens the editor. | Create a private note and read its initial revision. | Exercised |
| Notes / edit text | Saving retained the title and body. | Reopen the note, edit its text, and reject a stale concurrent edit. | Exercised |
| Notes / add task | Added a to-do to the note. | Save a named task and read it back with its identifier. | Exercised |
| Notes / complete task | A task has a completion control. | Mark the task complete, reopen and verify its saved state. | Observed only in reference; exercised in Sroster |
| Notes / link character | The note editor retained the Blade selection. | Link the Blade, then verify a revoked character grant removes that link from subsequent reads. | Exercised |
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
| Items / cross-character search | Search and tabs for carried items, storage, guild and stalls. | Search a known item across two characters and check each location filter. | Observed only |
| Market / browsing | Search and weapon, armor, shield, accessory and other filters; cheapest sort. | Seed listings at different prices and verify filtering, order and opt-in visibility. | Observed only |
| Overlay / OBS sources | One or two sources, corner placement, name hiding, individual level, HP/MP and job fields, session totals, and a preview. | Open an anonymous overlay and verify only the selected sections are delivered. | Observed only |
| Overlay / drops and links | Test-drop and sample-character controls, drop rarity, duration, panel theme/scale, new session and link rotation. | Use synthetic drops; verify stacking, expiry, reset and revocation of the previous URL. | Observed only |
| Alerts / delivery | In-app, per-device push and Discord webhook channels, each with delivery controls. | Verify a local test recipient for each transport and disable/revoke it. | Observed only |
| Alerts / rules | Events include bot state, disconnection, death, nearby players and GMs, job enemies, level-ups, uniques, alchemy, stall sales and item watch words. | Replay labeled events and check routing, filtering and duplicate suppression. | Observed only |
| Alerts / quiet hours | Quiet hours, per-event exceptions, shared-character alerts and recent alerts are exposed. | Test local time rollover, an allowed exception and a revoked share. | Observed only |
| Changelog / historical behavior | Releases describe delta uploads with periodic full snapshots, background-tab throttling, guild storage provenance, item-card links, and mobile layouts. | Verify these behaviors independently with a reconnect, hidden tab, mobile viewport and synthetic public link. | Observed only |
| Map & 3D / first open | The beta tab explains that opening a previously unseen location can upload local game files from phBot to the reference service. It offers Open and a remember-choice checkbox. | Verify first-use disclosure, dismissal and remembered choice before testing the viewer. | Observed only |
| Map & 3D / inactivity | After 15 minutes idle, the reference paused the live map and 3D view. Continue restored access to the map tabs. | Leave the viewer idle, verify updates stop and resume it against the same character. | Exercised |
| Map & 3D / live scene | With permission for the Blade’s current Mirror Dimension scene, the viewer loaded world assets and rendered terrain, trees, animated party members, guild and character labels, buffs and the local status HUD. | Reproduce this scene after the non-3D milestones. Compare geometry, placement, labels, character appearance and effects separately. | Exercised |

### 3D reference checks — 2026-11-30

The following rows use the Blade’s authorized Mirror Dimension scene. The plugin was live and the account had access to that character. The browser showed asset categories, a ready-file count and loading percentage before rendering the forest and party. The local reference capture contains only the scene. The final renderer milestone depends on all non-3D milestones and on scoped access to scene data through the backend.

| Viewer entry or behavior | Reference outcome | Sroster acceptance after the non-3D milestones | Evidence |
| --- | --- | --- | --- |
| Asset loading | The images stage showed 134 ready files and 53% progress, then the terrain appeared. | Load a new test area, verify progress, reopen a cached area and compare the two paths. | Exercised |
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
| Statistics / Live, History, Events, Drops | Current details, graph ranges, marks, event search and item-type filters. | Reconcile values and filtered history with known telemetry. | Observed only |
| Character map / 2D | Recenter, plan route, zoom and toggle players, party, monsters, NPCs and drops. | Zoom and filter the same reported position, then restore the starting view. | Observed only |
| Inventory / carried bag | Rows show slot, item and quantity. | Compare the Blade’s carried slots with the native inventory and with the private character API. | Observed only (Sroster live read passed) |
| Inventory / Sort | The carried bag has a Sort action. | Sort a disposable inventory, wait for the native change and verify quantities are preserved. | Observed only |
| Inventory / Refresh | Refresh is available on each container view. | Change a fixture item and refresh the selected container without switching it. | Observed only |
| Inventory / Avatar | Dedicated grid has slot, item and quantity columns. | Verify an equipped avatar item against its native slot and show an empty grid for an empty container. | Observed only |
| Inventory / Job | Dedicated grid has the same three columns. | Verify job equipment is distinct from the job pouch and carried inventory. | Observed only |
| Inventory / Job Pouch | Has its own slot grid and refresh control. | Insert one fixture pouch item, check its slot and quantity, then remove it and refresh. | Observed only |
| Inventory / Pet | Pickup pet items appear in their own tab. | Compare the summoned pickup pet’s bag with the plugin and exercise the unsummoned state. | Observed only |
| Inventory / Transport | Has a separate refreshable container. | Check transport cargo independently of pickup-pet items using a transport fixture. | Observed only |
| Inventory / Storage | Personal storage has its own slot grid. | Check never-opened storage, an empty opened store and one populated slot. | Observed only |
| Inventory / Guild | Guild storage is separate from personal storage. | Compare the reporting character and last-known guild contents, checking the time and identity of the observation. | Observed only |
| Inventory / Exchange | Shows a toggle to reject all incoming requests. | Send a synthetic incoming request on both sides of the toggle and check the saved policy. | Observed only |
| Chat / channels | Opened all 15 tabs, including private, party, guild, union, academy, GM, stall, unique-spawn, notes and block. Sending and decryption are unverified. | Test encryption using synthetic chat, then confirm readers and public links cannot retrieve private conversations. | Observed only |
| Training area / Training | Area creation, current position, radius and pick radius controls. | Round-trip a temporary area on an isolated profile. | Observed only |
| Training area / Conditions | Add-condition control for an area. | Check a matching and nonmatching area condition. | Observed only |
| Training area / Collision | Collision detection, obstacle and drop navigation, and location exclusions. | Compare configuration round-trip with the native profile. | Observed only |
| Training area / Options | Movement, event objects, equipment and repair options. | Read and round-trip one reversible option per group. | Observed only |
| Training area / Script | Town script continuation, failure behavior, avoidance and walk delay. | Verify a harmless script setting using an isolated profile. | Observed only |
| Training area / Flowers | Summon setting and editor. | Save, read and restore a sample configuration. | Observed only |
| Attack / Attack | Ordered attack list, filters, skill priority and target preferences. | Reorder fixture skills and verify the persisted order. | Observed only |
| Attack / Buffs | Ordered buffs, attack-time buffing and spirit choices. | Verify a test buff configuration and its ordering. | Observed only |
| Attack / Party and Party Options | Targeted party buffs and nearby-player rules. | Compare per-player rules and fallback behavior. | Observed only |
| Attack / Resurrect | Ordered skills, party selection, retry limits and name-pattern list. | Verify a saved test rule and retry bound. | Observed only |
| Attack / Healing | Party, group and self HP/MP thresholds with ordered healing skills. | Validate threshold boundaries and skill ordering against fixture data. | Observed only |
| Attack / Lure | Walk/cast steps and stop conditions. | Read and save a harmless test sequence. | Observed only |
| Protection / Potions and Sockets | HP/MP items, grains, pills, pet healing and socket stone options. | Round-trip distinct HP and MP thresholds and slot choices. | Observed only |
| Protection / Return and Pet Return | Character and pet supply, status and threshold return conditions. | Test boundary values with simulated events. | Observed only |
| Protection / Berserk and Devil’s Spirit | Trigger conditions include readiness, monster counts and types. | Check independent trigger configuration without consuming live items. | Observed only |
| Protection / Monster Preferences | Ordered monster ID, name and preference records. | Change a test ordering and inspect the resulting list. | Observed only |
| Protection / Scrolls, Stat Points and Misc. | Consumable mappings, point allocation, death and transport settings. | Verify distinct saved values and never consume live resources in a settings test. | Observed only |
| Town / Buy | Item search, quantity, item level, activation level, once and buy flags. | Create and reload a test shopping rule. | Observed only |
| Town / Options | Guild storage, full bags, script and excess-supply behavior. | Verify saved options against a test profile. | Observed only |
| Pick filter / main and EZ | Name or ID search, categories, multi-select, context actions and pick/pet/sell/store flags. | Apply an action to two fixture item IDs and verify untouched rows. | Observed only |
| Pick filter / Options, Store Gold, Dismantle | Pet pickup, ownership filters, gold balances and item classes. | Test independent configuration storage and threshold boundaries. | Observed only |
| Conditions / list, builder and options | All-of predicates, ordered actions and execution during scripts. | Construct a fixture condition and evaluate both outcomes. | Observed only |
| Auto configure | Profile selection, restore, per-town-loop configuration and shared locale filter. | Restore a disposable profile and verify other profiles are unaffected. | Observed only |
| Bot notifications | Per-event notifications, log categories and chat/log preferences. | Replay each fixture type and confirm its selected output. | Observed only |
| Social / Party | Roster with player, guild, level, HP/MP, location and per-member actions. | Compare all six members and their state against the game party. | Observed only |
| Social / Party options and Matching | Invite/accept lists, matching title and name filters, and block-list controls. | Use fixture invite/matching events to verify list rules. | Observed only |
| Social / Taxi, Taxi Options and Forgotten World | Taxi panel, expiry behavior, messages and summon acceptance. | Exercise the taxi lifecycle and summon preference with a test party. | Observed only |
| Social / Union party | Union invites, roster rules and party mode. | Round-trip the invite list and distribution setting. | Observed only |
| Social / Players | Nearby player gear, trace target, combat, buff and pickup behavior. | Verify visibility and selection of a fixture player. | Observed only |
| Social / Guild | Member level, type, online status and location, donation and invitation controls. | Validate the roster and simulator-only write permissions. | Observed only |
| Social / Academy | Academy, invite rules and matching settings for apprentices and assistants. | Test the unjoined state and inspect an enrolled fixture. | Observed only |
| Economy / Stall | Listings with slot, quantity, price and opt-in market publication. | Publish and retract a fixture stall; verify public fields. | Observed only |
| Stall / Inventory, Filter and Consignment | Stock selection, item search, consignment price and state. | Reconcile fixture inventory and listing state. | Observed only |
| Stall / Sales and Options | Sales view and automation for opening, restocking and greeting. | Exercise a test sale and match its history. | Observed only |
| Trade / Loop, Items and Options | Routes, transport, script, purchase quantities and loop behavior. | Verify route order and item quantities on an isolated fixture. | Observed only |
| Alchemy / Gear and Plus | Item selection, stop level, delay, powders and fail/stop behavior. No eligible unequipped gear was shown on the Blade. | Use eligible fixture gear and verify queue and stop boundaries. | Observed only |
| Alchemy / Attribute, Alchemic, Dismantle, Disjoint, Upgrade and Job Blues | Opened six distinct modes. Execution needs mode-specific items. | Reproduce each mode with suitable fixture items; verify failure and history paths. | Observed only |
| Alchemy / History | The history view is accessible separately from gear operations. | Compare outcomes of successful and failed fixture attempts. | Observed only |
| Masteries | Mastery gap and management of mastery and skill selections. | Test order, add/remove and gap with a disposable profile. | Observed only |
| Quest / Active, All and Options | Quest states, NPC/monster/level catalog and retrieval/completion policy. | Match quest IDs between the catalog and active list and test completion policy. | Observed only |
| Pet / Attack Pet | Summon, revival, HP and fallback behavior. | Use a pet fixture to verify settings and state transitions. | Observed only |
| Pet / Transport, Pick and Fellow | Transport status, pick-pet inventory and fellow skills/growth settings. | Verify the Blade's pick-pet inventory and cover absent transport/fellow states. | Observed only |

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

On 2026-11-30 a private note linked to the Blade completed the React and Axum create, edit, task-completion, done, reopen and delete cycle. The temporary note was removed on both systems. API tests verify owner boundaries, revision conflicts, Unicode-aware text search, and hidden character links after access revocation. The local API also supports six durable once-only reminder types and a private notification list. A real Blade report fired a level-100 reminder exactly once, the owner marked it read, and deleting the temporary note removed its notification. Restart, duplicate acknowledgement, clock, level, gold, death, offline and revoked-access boundaries passed isolated tests. Native stops initiated outside Sroster still need plugin evidence.

On 2026-11-30 all six live publishers reported balance changes to persistent history. The owner selected the Blade, Gold and the 24-hour period in React and read before/after balances. The event reader was reloaded on all six, with the Blade first. Synthetic tests verify native drop ingestion, retries, cursor pagination with tied timestamps, character scope, reconnects, levels and revocation. A natural drop from the new plugin has yet to be independently matched with the live source.

On 2026-11-30 the local online-backup drill recovered six characters and accounts, one installation, 36 container records, four completed commands and 82 history events. The isolated loopback API served the restored roster, Blade containers and history to a disposable session and rejected an anonymous roster read. Browser sessions and pending logins were absent from the snapshot. A separate fixture verified cancellation of queued commands and reconciliation of previously dispatched commands. The live service continued receiving all six reports, the oldest 16 seconds old at the end of the drill. Production encrypted storage, off-site retrieval and rollback still need verification through infra.

On 2026-11-30 the map collector was reloaded on the Blade first, then the five other reporters. All six published region 25038, with 35-unit training radii and three to six nearby monsters when checked. The React map plotted their Mirror Dimension positions. The Blade moved independently of its fixed camp center. Zoom, pan, recenter, fit, character visibility, monster visibility, radius visibility and the character-detail entry passed in the owner’s browser. NPCs and pickable drops reported known empty arrays. The plot uses a game-coordinate grid. Terrain, adjacent region stitching, route planning, event positions and nonparty player sightings remain open. [phBot player-reader availability](https://plugins.phbot.org/phbot-api/players)

On 2026-11-30 a future Blade Start schedule was created at 17:41 Europe/Istanbul in React, paused, edited from weekends to Saturday, resumed and removed. The next occurrence showed Saturday, December 5 at 17:41. The drill left zero schedules and zero scheduled commands. Isolated tests covered one dispatch per occurrence, current gameplay grants, skipping missed minutes after downtime, the all-owned boundary and clock changes in New York. Return to town and disconnect remain open.

## Delivery order

**Prototype history, 2026-11-30.** The initial Django prototype used database-backed sessions and identified players by ZITADEL issuer and subject. The [historical tree](https://github.com/funforgiven/sroster/tree/1375dfb/sroster) preserves that implementation. Axum and Vite now own every active workflow. The Rust suite verifies signed tokens, OIDC request binding, item authorization, command authorization, live revocation and legacy roster boundaries. Standalone Python plugin tests also send native-format reports to a temporary Axum service. The authorization-code callback verifies signed ID tokens and the operator's organization claim. Three tests exercised the PKCE redirect, callback, rejected identities, session lifecycle, and CSRF protection using a local signing key. A subsequent browser sign-in against the dedicated localhost client succeeded and created the owner’s local profile. The encrypted infra identity state was round-trip verified after applying the two Sroster additions; the operator deferred the Backblaze download check.

The local receiver now stores reports and XP samples in SQLite. An owner can issue and revoke hashed installation credentials, and read their own recent roster. Four additional integration tests cover cross-owner isolation, duplicate and out-of-order reports, XP rollover, stale and expired entries, invalid payloads and revocation. The [Sroster phBot publisher](plugin/Sroster.py) collects the legacy measurements, supports a staged server/name allowlist and posts with its own bearer credential over verified TLS. Three publisher tests cover delivery through the receiver, field selection, the reporting interval, allowlist updates and invalid configuration. The owner authenticated against ZITADEL and enrolled the Gorgonzola installation. The local development receiver accepts TLS from Gorgonzola on the trusted LAN. The Blade reported first with its account linkage, level, bag inventory and XP rate. After the other five instances reloaded the publisher through PiKVM, Sroster, SROverseer and PartyStats agreed on all six online names. Sroster’s six reports were 4–19 seconds old, each with an account association. The workstation firewall rule is temporary and will need restoring after a firewall restart. The owner dashboard now refreshes the 24-hour roster every ten seconds and shows stale status, XP/min, a fleet average once all online characters have a rate, and per-character statistics, skills, equipment, camp and supplies. The owner and unrelated-user access paths have passed fixture tests.

Anonymous character links now support separate grants for equipment, location, bag inventory and activity. Two integration tests verify the basic-only default, independent section choices, private field exclusion, owner-only changes and rejected reads after revocation. The public page rechecks access every ten seconds. External HTTPS and live-browser revocation remain release checks.

Friend grants support provisioned recipients, whole game accounts and individually selected characters. Three integration tests cover role changes, future characters, different owners and servers, revocation during repeated reads, and owner-only sharing. The plugin uses the [documented native account ID](https://plugins.phbot.org/phbot-api/character) only on its authenticated report. New reports without an account ID lose account-level grants. Axum now checks the gameplay grant at enqueue and again when the exact installation claims a command. With only the Blade enabled for control, the React client sent Stop and Start. The plugin acknowledged in two and three seconds respectively, and SROverseer independently showed six botting again. The other five remained telemetry-only and all six reported within 16 seconds. Three temporary ZITADEL identities received no infrastructure roles. In the in-app browser the reader saw the Blade without gameplay or sharing controls and received an unavailable response for the Bard. The account-wide gameplay friend acknowledged Blade Stop and Start in four and five seconds, with no sharing controls. The unrelated user could not open the Blade by its direct URL. After the owner revoked both grants the former recipients also lost direct access. All three temporary ZITADEL identities were removed and the owner’s browser session restored. Account inheritance for future characters and revocation of an already-open WebSocket have passed the direct Axum tests. Those two cases still need multi-session browser acceptance.

1. **Establish the reference.** Complete the Blade connection, roll out to the five remaining instances, and inventory the live product. Compare against the legacy monitor independently. Use the completed evidence rows to order implementation milestones and link each to its acceptance tests.
2. **Build and run locally.** Run the standalone frontend and API backend on the development machine. Implement Sroster plugin enrollment, identity, telemetry, roster and freshness, then the audited gameplay features. Exercise plugin updates on real phBot instances in the staged order above. Keep Sroster and PartyStats credentials independent.
3. **Identity and collaboration.** Register a dedicated client with the provisioned ZITADEL issuer and separate exact development and production callbacks. Validate issuer, audience, state, nonce and PKCE using a maintained OIDC implementation. Use secure server-managed sessions and server-side grants for whole accounts or selected characters. Test owner, reader, gameplay writer, unrelated user, and anonymous viewer. The operator authorized dedicated ZITADEL test identities through infra with no infrastructure roles; clean them up after the live checks. Test new characters under existing grants, wrong-target commands, revocation during an open stream, and owner-selected public sections. [Infra identity configuration](../infra/components/homelab/providers/identity/main.tf) · [OAuth security best practice](https://www.rfc-editor.org/rfc/rfc9700.html) · [Session handling](https://cheatsheetseries.owasp.org/cheatsheets/Session_Management_Cheat_Sheet.html)
4. **Verify all non-3D behavior.** Require a passing Sroster check for each applicable non-3D reference behavior and each legacy monitor regression. Verify reconnects, service restarts, credential rotation, database backup and restore, and rollback. Verify six current reporters on both dashboards and document discrepancies.
5. **Implement 3D last.** Include the reference 3D entry points, inputs, controls and visible outcomes in the live audit. Begin 3D implementation only after the previous milestone passes. Verify every observed 3D behavior against the same game context and recheck non-3D regressions before release.
6. **Cut over.** Deploy through infra's public HTTPS gateway, DNS, certificates, secrets, and Flux. Verify anonymous links from outside the LAN and sign-in using a provisioned account. Keep the existing monitor and its publishers available until production checks pass; restore the previous route/publishers if verification fails. Then retire the legacy deployment through infra.
