# Sroster

Sroster is a local-first development project for a free Silkroad Online dashboard. The product rules are in [AGENTS.md](AGENTS.md), the reference features and website layouts are in [FEATURES.md](FEATURES.md), and the release criteria and dated evidence are in [PLAN.md](PLAN.md).

## Repository layout

| Path | Responsibility |
| --- | --- |
| `frontend/` | Browser application. Vite builds React and TypeScript, TanStack Router handles navigation, TanStack Query manages server data, and shadcn/ui uses Base UI primitives. |
| `backend/` | Rust service. Axum owns the HTTP API and WebSocket subscriptions, including identity, access checks, persistence and plugin operations. |
| `plugin/` | phBot's Python publisher and game-side integration. |
| `docs/` | Shared HTTP, WebSocket and publisher contracts and the [deployment handoff](docs/deployment.md). |
| [AGENTS.md](AGENTS.md) | Standing product, security, development and engineering rules. |
| [FEATURES.md](FEATURES.md) | Parity catalog with signed-in desktop and phone layouts, exact setting choices and acceptance checks. |
| [PLAN.md](PLAN.md) | Live reference audit, verified development status, migration milestones and production acceptance. |

Keep each feature’s business rules in the backend and expose its full behavior through a documented API. Tests at the API boundary and in the browser establish parity. Apply SOLID, KISS and YAGNI when choosing module boundaries and adding dependencies. Keep local development and live plugin testing separate from the production rollout.

## Run the frontend

From `frontend/`, run `npm ci` and `npm run dev`. Vite serves `http://localhost:8000` and proxies the HTTP API, sign-in redirects and WebSocket to Axum on port 8001. `npm run build` type-checks TypeScript and produces the independently deployable static assets in `dist/`. Set `SROSTER_API_ORIGIN` to use another development API origin.

## Run the Axum API

From the repository root, run `cargo run --manifest-path backend/Cargo.toml`. It listens on `127.0.0.1:8001` and creates or opens the local SQLite database. Override `SROSTER_BIND`, `SROSTER_DB` or `SROSTER_ORIGIN` for other development setups. Axum also accepts `SROSTER_OIDC_PROJECT_ID` for the dedicated project audience that ZITADEL includes alongside the client ID. Run `cargo test --manifest-path backend/Cargo.toml` to check HTTP and WebSocket access. See the [HTTP and WebSocket contract](docs/api.md).

### Advertise empty public markets

Set `SROSTER_PUBLIC_MARKET_SERVERS` to an optional JSON array of exact phBot server names that should appear publicly even without a current listing. Leave it unset to discover servers through fresh, opted-in stalls alone. Add only names approved for public display. [Market API](docs/api.md#stalls-and-the-public-market)

## Install the dashboard

Choose **Install Sroster** in the header when your browser offers it. On iPhone or iPad, open the home page in Safari, use **Share → Add to Home Screen**, enable **Open as Web App** if shown, and tap **Add**. Browsers can also offer installation in their own menu. The launcher opens the Sroster home page. To receive push alerts on that device, enroll it from **Alerts**. [Browser installation guidance](https://developer.chrome.com/docs/modern-web-guidance/guides/pwa/install-web-app) · [Apple’s Safari guide](https://support.apple.com/en-ie/guide/iphone/iphea86e5236/27/ios/27)

## Configure private 2D terrain

With Pillow installed in your local Python environment, import the outdoor tiles from an authorized client’s exported `Media/minimap` directory. Use the exact server name shown on the roster.

```sh
python backend/tools/import_minimap.py --server Legion --source /path/to/Media/minimap --destination .local/terrain
SROSTER_MAP_ASSETS="$PWD/.local/terrain" cargo run --manifest-path backend/Cargo.toml
```

To add cave tiles, also export `Media/minimap_d`, `server_dep/silkroad/textdata/regioninfo.txt`, and the matching Data dungeon definitions and room collision resources.

```sh
python backend/tools/import_cave_minimap.py --server Legion --source /path/to/Media/minimap_d \
  --client-assets /path/to/exported-Data --region-info /path/to/exported-textdata/regioninfo.txt \
  --destination .local/terrain
```

Keep the tiles in the private backend directory. The World, character and dashboard Live maps choose terrain from the reporter’s server, position, native region and floor height. A prepared asset set is shared by every character on its matching server. Each importer refreshes that server’s verified terrain. Cave regions without a verified native mapping can still be added as calibrated manifest entries. Restart the API after changing the manifest. [Terrain API and manifest](docs/api.md#private-2d-terrain) · [Pillow DDS support](https://pillow.readthedocs.io/en/stable/handbook/image-file-formats.html#dds)

## Configure private 3D world assets

To serve prepared outdoor terrain, scenery and cave walk surfaces, use the extracted `Map` and `Data` directories from an authorized client. Keep `Map/tile2d.ifo`, `Map/Tile2D`, and the sector’s `.m` and `.t` files together for the ground surface. Keep the cave’s enabled `dungeoninfo.txt` entry, DOF, room BSRs and their collision meshes together. Use the server name shown on the roster.

```sh
python backend/tools/import_3d_assets.py --server Legion \
  --map /path/to/exported-Map --data /path/to/exported-Data \
  --destination .local/world3d
SROSTER_3D_ASSETS="$PWD/.local/world3d" cargo run --manifest-path backend/Cargo.toml
```

For regions absent from the prepared pack, Axum can cache on-demand bundles from phBot's local `native_asset_worker.py` in `SROSTER_3D_DISCOVERED_ASSETS` (or `SROSTER_DISCOVERED_ASSETS`). Both sources require the viewer's per-region consent. Reimport older region packs and update the packaged `SrosterAssets` worker for native outdoor ground, scenery and cave walk surfaces. Without a region bundle, the viewer uses fallback terrain and continues to show live actors, teleports, effects and HUD controls. [Private 3D viewer API](docs/api.md#private-3d-viewer)

### Configure monster spawn locations

The training-area picker can use an authorized vSRO spawn export prepared for the exact server and matching phBot Data database. Import each server into its own JSON file in a private directory. For an export with cave rows, pass the matching `--caves` manifest from the cave route importer. Start or restart the API with `SROSTER_MONSTER_SPAWNS` pointing to the output directory. Servers without a matching catalog use observed phBot sightings. [Native export and picker contract](docs/api.md#native-monster-spawn-catalog)

```sh
python backend/tools/import_monster_spawns.py --server Legion --catalog /path/to/Legion.db3 \
  --source /path/to/authorized-nests.csv --destination .local/monster-spawns/legion.json
```

## Prepare the Job route ferry catalog

Use the exact roster server name, a read-only copy of its phBot `Data` catalog, and the authorized client export that contains `teleportdata.txt` and `teleportlink.txt`.

```sh
python backend/tools/import_job_ferries.py --server Legion --catalog /path/to/Legion.db3 --source /path/to/exported-textdata --destination .local/routes/Legion-ferries.json
```

Keep the generated manifest in local storage and regenerate it from matching inputs after a native catalog change. The Job planner uses the manifest for ferry crossings and the matching native terrain export for walking between them. [Ferry catalog schema](docs/api.md#job-route-ferry-source)

To inspect the underlying walking data, export the matching client's `Data.pk2/navmesh` to a private directory and pass hexadecimal section IDs to the terrain reader. It reports open cells, object references, and directed connections inside and between sections. A missing neighbor is reported as `null`, and a present neighbor with no usable connection is reported as zero.

```sh
python backend/tools/route_terrain.py /path/to/exported-navmesh 61a8 61a1 64a1
```

Add `--client-assets /path/to/exported-Data` to inspect the placed collision meshes. Keep `object.ifo` in the navmesh directory and preserve the export’s `res`, `compound` and `prim` paths under the supplied asset root. The inspection reports missing or unsupported assets separately from objects whose native collision reference is empty.

Use the walking probe to inspect two positions inside one exported section. The arguments are the section ID and local X, Y and height in native tenths. The result identifies each point’s candidate surfaces and checks any direct segment on a shared surface. It also reports counts of candidate handoffs for later route search.

```sh
python backend/tools/route_walk.py /path/to/exported-Data 61a8 --start 920 1360 0 --end 960 1400 0
```

Calculate a Job preview with the matching ferry manifest and two phBot world positions. The start includes its observed height. Omit the destination height to let the solver choose a reachable surface. The result is JSON with phBot script text and directed fares when a route is available.

```sh
python backend/tools/plan_job_route.py --client-assets /path/to/exported-Data --ferries .local/routes/Legion-ferries.json --server Legion --start 6432 1097 0 --end 5182 1671 16
```

To enable Job mode in the local API and map, save a private configuration file with absolute paths. Point `python` to a Python 3.10 or newer interpreter and keep the route worker beside its helper modules in `backend/tools`.

```json
{
  "python": "/usr/bin/python3",
  "planner": "/path/to/sroster/backend/tools/plan_job_route.py",
  "datasets": [
    {
      "server": "Legion",
      "client_assets": "/path/to/exported-Data",
      "ferries": "/path/to/sroster/.local/routes/Legion-ferries.json"
    }
  ]
}
```

Set `SROSTER_JOB_ROUTE_CONFIG` to the configuration file when starting the API. Restart the API after updating the configuration or a route catalog. The optional `ferries` field enables **Job (ferries, no town gates)** for a fresh outdoor character backed by a matching dataset. [Job route API](docs/api.md#outdoor-job-route-search)

The waypoint editor offers calculated Walking and Job routes for configured outdoor characters. Edit the start, add or reorder stops, and leave the height blank to use a reachable surface. **Follow waypoints directly** builds a script from the entered points. The CLI takes ordered `--stop X Y [Z]` arguments and a `--walking-only` switch. [Waypoint calculation API](docs/api.md#outdoor-waypoint-calculations)

To offer **Allow teleports** in the waypoint editor, prepare the outdoor teleport catalog from the same client export and phBot database. Add its absolute path as the optional `teleports` field in the matching dataset and restart the API.

```sh
python backend/tools/import_outdoor_teleports.py --server Legion --catalog /path/to/Legion.db3 --source /path/to/exported-textdata --destination .local/routes/Legion-teleports.json
```

The API applies the character’s latest level and transport observations to link eligibility. For offline CLI previews, use `--teleports` with the generated file, supply `--level` if known, and pass `--without-job-transport` only when absence is confirmed. [Outdoor teleport catalog](docs/api.md#native-outdoor-teleport-catalog)

To inspect the cave source, keep `dungeon/dungeoninfo.txt` and the referenced dungeon files in the same private Data export. The inspector resolves an enabled region and summarizes its rooms, directed connections and collision objects.

```sh
python backend/tools/route_dungeon.py /path/to/exported-Data 0x8001
```

Preserve the native paths and use the export for the exact server. The inspector requires the selected file’s authored region to agree with the enabled table entry. [Cave definition source](docs/api.md#native-cave-definition-source)

To enable **Walking** in the cave waypoint editor, import the matching cave catalog and add its absolute path as `caves` in the server’s route dataset. Keep its `client_assets` pointed at the same export. A cave-only dataset can omit the outdoor object index and ferry catalog. [Cave waypoint API](docs/api.md#cave-waypoint-calculations)

```sh
python backend/tools/import_cave_routes.py --server Legion --source /path/to/exported-Data --catalog /path/to/Legion.db3 --destination .local/routes/Legion-caves.json
```

The optional `--catalog` reads area names from the matching server’s phBot Data database. Reimport to add names to an existing geometry manifest. Regions with unavailable names display their numeric ID in the waypoint picker.

With the room assets exported at their original paths, use the cave walking probe to inspect height-qualified point candidates and direct legs. Supply the dungeon’s local X, Y and height in native tenths, before applying the phBot region offset. The result reports rooms with unresolved geometry or links.

```sh
python backend/tools/route_cave_walk.py /path/to/exported-Data 0x8001 --start 900 -340 0 --end 1000 -340 0
```

For a one-cave itinerary preview, pass `--cave` to the route worker with the matching server and exact region. These start, stop and destination arguments use the **phBot coordinates** shown in the map. Include the height when choosing a particular floor. A missing height lets the route choose a reachable surface.

```sh
python backend/tools/plan_job_route.py --client-assets /path/to/exported-Data --server Legion --cave 0x8001 --start -24294 -34 0 --stop -24289 -34 --end -24284 -34 0
```

To prepare the native geometry evidence for walk-on cave portals, use the matching Data and Media exports. Keep the resulting catalog private. The importer records an approach point and a point across the event rim for each qualified trigger. [Walk-on event source](docs/api.md#native-walk-on-teleport-events)

```sh
python backend/tools/import_teleport_events.py --server Legion --client-assets /path/to/exported-Data --source /path/to/exported-textdata --destination .local/routes/Legion-teleport-events.json
```

Join the cave and walk-on event catalogs with the matching phBot database to prepare directed teleport links. Omit `--events` to prepare only links with independently observed object boarding. The output preserves both boarding mechanisms and is separate from the outdoor and Job catalogs. [Cave teleport catalog](docs/api.md#native-cave-teleport-catalog)

```sh
python backend/tools/import_cave_teleports.py --server Legion --catalog /path/to/Legion.db3 --source /path/to/exported-textdata --caves .local/routes/Legion-caves.json --events .local/routes/Legion-teleport-events.json --destination .local/routes/Legion-cave-teleports.json
```

Add the result’s absolute path as `cave_teleports` beside `caves` and restart the API. Choose **Allow teleports** in the waypoint editor to select the area for each point. Use the phBot coordinates for that area and enter the height when choosing a specific floor. The editor offers the current area and cave regions from the installed links. A walk-on route can be shown on the map with its portal and fare details. Copy, Download and Save are available when each walk-on crossing has a matching recorded traversal. [Regional waypoint API](docs/api.md#regional-waypoint-calculations)

Pass that file as `--regional` to the route worker for an offline itinerary across named gates. Each `--start`, `--stop` and `--end` takes a decimal region followed by `X Y [Z]`, using the phBot coordinates for that region. Add `--outdoor-network` with the outdoor teleport catalog to include its eligible links. The existing level and transport options apply to both catalogs. [Regional route worker](docs/api.md#private-regional-route-worker)

For offline comparison with a saved and verified phBot walk-on crossing, attach its recording using the native source and destination codes.

```sh
python backend/tools/import_cave_replays.py --server Legion --catalog .local/routes/Legion-cave-teleports.json \
  --recording GATE_SOURCE GATE_DESTINATION /path/to/recorded-crossing.txt \
  --destination .local/routes/Legion-recorded-crossings.json
```

Use the resulting catalog with `--regional` and `--replay-walk-on`, or set its absolute path as `cave_teleports` for browser calculations. Keep the recording and resulting catalog private. [Walk-on recording contract](docs/api.md#native-walk-on-recordings)

## Configure native item art

With Pillow installed, import locally exported client textures using the matching phBot `Data` catalog and exact roster server name. Point `--source` to the texture directory relative to the catalog’s `items.icon` paths.

```sh
python backend/tools/import_item_art.py --server Legion --catalog /path/to/Legion.db3 --source /path/to/exported-icons --destination .local/item-art
SROSTER_ITEM_ART="$PWD/.local/item-art" cargo run --manifest-path backend/Cargo.toml
```

The API reads the prepared art on restart. Characters automatically resolve icons against their reported server, native model and item identity. A catalog-backed rare item gets a gold accent on its icon. Matched icons appear in private item rows, cards, downloaded pictures and the stream overlay preview. Add `--public` when importing an art set authorized for public use to include its icons in newly published item pictures and live OBS drop cards. The importer updates the chosen server and preserves other configured servers. [Item art API](docs/api.md#native-item-art) · [phBot inventory guide](https://guide.phbot.org/phbot/inventory)

### Discover missing 2D assets from phBot

Configured icons and terrain serve immediately. For a supported vSRO client, a private inventory or map view can ask the publisher for a missing item or visible tile. Once the installation includes the optional asset worker, this requires no player action beyond connecting phBot and opening the view. The current worker reads a matching local client with the default PK2 key. It supports clientless mode using phBot’s saved private-server profile and leaves unrecognized sources unavailable.

Set `SROSTER_DISCOVERED_ASSETS` to a SQLite cache filename in a writable private directory separate from the app database. Build the optional Windows worker with Python and `uv` on the development machine. Use the x64 Windows embeddable CPython 3.14 archive from python.org and verify its published SHA-256. Copy the resulting `SrosterAssets` directory to phBot’s `Config` alongside `Sroster.json` and install the current `Sroster.py`. For a native Unix rehearsal, omit `--windows-python`. [CPython embeddable distribution](https://www.python.org/downloads/windows/)

```sh
python plugin/package_asset_worker.py .local/SrosterAssets \
  --windows-python /path/to/python-3.14-embed-amd64.zip
SROSTER_DISCOVERED_ASSETS="$PWD/.local/discovered-assets.sqlite3" \
  cargo run --manifest-path backend/Cargo.toml
```

The worker keeps game archives, catalog files and local paths on the bot PC. Sroster stores only the rendered 2D images in the private cache. Reconnecting or opening a cached view reuses them. [On-demand asset API](docs/api.md#on-demand-private-2d-assets)

## Browse and share layouts

Open **Layouts** to browse published Characters and Overview layouts by screen and sort order. Signed-in players can like a layout or use it as the read-only default for its screen and page. **Stop using** restores the preset. To publish a personal layout, open **Share this layout** from the roster or Overview layout controls and choose a screen to preview its board. Choose a public author name and **Public gallery** or **Link only** before sharing. Later edits to the board reach adopters automatically. [Gallery API](docs/api.md#layout-gallery)

## Browse and publish stalls

Visit `/market` to search open stalls by server, item and category, compare unit prices, and see the exact stack total. It works without signing in. To share a character’s sale items, its owner opens **Stall** on the character page and selects **Publish stall to market**. **Stop publishing stall** withdraws the listings. On supported vSRO layouts, the collector updates the private Stall view after observing the owner open a fresh stall. Use `stall_stock_characters` to limit this source. Native verification on Gorgonzola is pending. [Market API](docs/api.md#stalls-and-the-public-market)

## Configure sign-in

Register a confidential web client with the existing ZITADEL organization and enable authorization code flow. The exact development callback is `http://localhost:8000/auth/callback`. Provide `SROSTER_OIDC_CLIENT_ID`, `SROSTER_OIDC_CLIENT_SECRET`, `SROSTER_OIDC_PROJECT_ID` and `SROSTER_OIDC_ORG_ID` to the backend. The issuer is configured in the service. A verified sign-in from the provisioned organization creates the player's profile.

## Check the components

```sh
cargo test --manifest-path backend/Cargo.toml
npm --prefix frontend run build
npm --prefix frontend run test:chat
npm --prefix frontend run test:character-navigation
npm --prefix frontend run test:install
npm --prefix frontend run test:locale
npm --prefix frontend run test:reverse
python3 -m unittest discover -s plugin/tests
```

For the plugin-to-API integration test, build the service and supply the path to its binary. The test starts a disposable loopback service and reports a fixture character, equipment and containers.

```sh
cargo build --manifest-path backend/Cargo.toml
SROSTER_TEST_API=backend/target/debug/sroster-api python3 -m unittest discover -s plugin/tests
```

## Plugin reports

An owner creates a per-PC credential after signing in. The plugin posts JSON version 1 to `/v1/report` using `Authorization: Bearer <installation credential>`. Each report includes the Unix timestamp in `at`, server name, character name and level. Optional measurements use the [existing monitor's field names](../infra/deployments/homelab/cluster/apps/legion-party/README.md). The plugin sends a full report every 20 seconds by default, matching PartyStats. Set `report_interval_seconds` in `Sroster.json` to an integer between 5 and 60 to tune that interval. Each phBot instance waits for the previous report worker before starting another. A successful or duplicate report returns HTTP 204. An older report returns 409.

Install the dependency in [plugin/requirements.txt](plugin/requirements.txt) into `Config/SrosterPublisher` alongside `Sroster.json` to enable one persistent WSS connection per phBot instance for live measurements, inventory, and native Console lines. The plugin uses the configured CA and selected network adapter. Its log confirms the first successful upload on the socket. The publisher uses the corresponding HTTPS routes when the dependency is missing or the socket is unavailable. With the dependency installed, it retries the socket periodically. Set `"publisher_websocket": false` in `Sroster.json` to use HTTPS uploads for these feeds. The regular report still establishes the current report and supplies the baseline for history. [Publisher and browser live protocol](docs/api.md#publisher-websocket) · [websocket-client connection API](https://websocket-client.readthedocs.io/en/latest/core.html)

The owner's authenticated `GET /api/party` returns the recent roster and server time. Reports become stale after 90 seconds. The current roster includes characters seen during the last 24 hours. Revoking a credential stops further reports from that installation.

### Install on phBot

Copy [Sroster.py](plugin/Sroster.py) to the phBot `Plugins` directory. Create a plugin credential for that PC in the dashboard and save the value in an owner-readable file on the PC. Set `token_file` in `Config/Sroster.json` to its path. Relative paths resolve from `Config`. Supply the local development receiver's CA certificate when using private TLS.

```json
{
  "endpoint": "https://your-dev-host.example/v1/report",
  "token_file": "C:/path/to/private/sroster.token",
  "ca_file": "C:/path/to/dev-ca.pem",
  "characters": [{"server": "Legion", "name": "Rooftrollen"}]
}
```

Reload the plugin list in the Blade's phBot and enable Sroster. Check that its first report appears in the signed-in roster and changes the PC's status under **Installations** to **Reporting**. Use **Copy credential** when you create or rotate a credential and save it to the private `token_file` on that PC. Add the remaining five server/name pairs after verifying the Blade. An empty list pauses reporting. Omitting `characters` enrolls all characters on that installation. The plugin rereads this file before its scheduled full reports.

### Choose what enrolled characters report

Enrolling a character enables supported private gameplay reporting and reviewed settings edits. Sroster discovers available phBot APIs and a matching `Data/<exact-server>.db3` for item, mastery, quest and teleport catalogs. The native data must match the feature’s schema, locale and session. The operator can specify a catalog mapping for layouts with a different filename.

- To pause all settings edits and bot commands for the installation, set `"gameplay_writes": false`. To pause writes for selected characters, add their exact server/name pairs to `read_only_characters`. Both keep private reporting active. The plugin rereads the policy before executing a command.
- To stop reporting a character, remove it from the `characters` list. Use `[]` to pause the whole installation. To limit one optional source, set its `*_characters` key to the allowed server/name pairs or to `[]` to disable that source. An existing explicit list keeps its scope.
- An explicit `command_characters` list still limits bot commands and reviewed profile settings. Additional native actions, such as disconnect or spending a return scroll, use that list’s explicit `actions` entries.
- Chat text uses a separate encrypted pairing. Party distribution requires the same ordered witnesses on every participating installation. Shared Pick Filter and PC-local script and sound choices require a verified local source. All friend grants, public links, and Market publication remain explicitly controlled by the owner.

### Choose the publisher network

On the phBot PC, open the Sroster plugin tab. Pick **Automatic** or a Windows adapter and address under **Send from**, then choose **Save network**. **Refresh networks** rereads Windows adapters. phBots using the same `Config` directory share the selection through `SrosterNetwork.json`. New HTTPS connections read it immediately. The tab shows the saved choice and the latest report status.

Set `"interface_language": "tr"` in `Config/Sroster.json` to change the language of the Sroster tab and its phBot log messages, then reload the plugin. The available values are `en`, `tr`, `de`, `es`, and `pt-BR`. English is the default. This PC-local setting applies to each phBot instance using that configuration folder. The web dashboard uses the signed-in player’s Appearance language. Adapter names, addresses and diagnostic codes come from the original source. [phBot GUI API](https://plugins.phbot.org/gui-api)

An explicit selection binds the Sroster HTTPS connection to the adapter and address. If the address or adapter becomes unavailable, reporting pauses and resumes on the next attempt that can use the same selection. After a network address change, refresh and select the new address or choose **Automatic**. The game keeps its own connection. [Publisher transport](docs/api.md#publisher-network)

### View phBot Console logs

In **Console → Log → Show**, enable **phBot log**. The publisher sends recognized gold, walking, progression, town, and plugin lifecycle entries from new lines. Use `native_log_characters` to limit this source. The Console honors the character’s current friend grants. To show an embedded plugin’s name in its lifecycle entries, add its display name to the optional `native_log_plugin_names` array in `Config/Sroster.json`. Names matching a `.py` file in phBot’s `Plugins` folder are discovered locally. Raw log text stays on the machine. [Console log contract](docs/api.md#phbot-console-log)

### View private stall sale receipts

On supported vSRO layouts, open a fresh in-game stall after the publisher starts observing. **Stall → Sales** shows recorded buyer names and slots. The publisher adds the item, quantity and total gold when it recognized the listing and sale. Use `stall_sale_characters` to limit this source. Character access controls who can read receipts. Market publication has its own consent switch. [Stall sale receipts](docs/api.md#stall-sale-receipts)

### Enable party distribution history

For a vSRO server with a verified loot notice, put the party’s telemetry-selected witnesses in the ordered `party_loot_characters` array in `Config/Sroster.json`. Use each witness’s exact `server` and `name`, and keep the same order on every participating publisher. Configure at least two witnesses to cover loot assigned to the first one. **History → Drops → Party distribution** shows the item, its recipient, and the character whose publisher observed the notice. The witness’s character access controls who can read its receipts. [Party loot contract](docs/api.md#party-distribution-journal)

### View watched item acquisitions

On supported vSRO inventory, stall and exchange layouts, **Alerts → Items on my list** matches pickups, shop and stall purchases, buybacks and completed player trades. Use `item_watch_characters` to limit this source. **History → Events** offers separate pickup, purchase and trade filters to viewers with current character access. The same observation supplies the blue-attribute count for matched equipment drops in **Stream Overlay**. [Pickup contract](docs/api.md#inventory-pickups) · [Shop contract](docs/api.md#items-purchased-from-npc-shops) · [Stall purchase contract](docs/api.md#items-purchased-from-player-stalls) · [Player exchange contract](docs/api.md#items-received-in-player-exchanges) · [Overlay contract](docs/api.md#stream-overlays)

### View avatar inventory

On supported vSRO layouts, **Character → Inventory → Avatar** shows the native slots after the publisher observes the character entering the game. Use `avatar_characters` to limit this source. The same private items are available in search and item cards. A plugin loaded after login shows unavailable until it sees a fresh login. [Avatar inventory contract](docs/api.md#avatar-inventory)

### View game-host Ping

On Windows with a direct IPv4 vSRO connection, **Statistics → Live** shows the round-trip time to the connected game host after a fresh login. **Statistics → History** graphs the measured samples. Use `game_ping_characters` to limit this source. Enable the optional **Ping** column to see it in the roster. Servers that block ICMP echo show an unavailable reading. [Ping contract](docs/api.md#game-host-ping)

### Enable encrypted incoming chat

On Windows phBot, chat uses the operating system's AES-GCM provider through Python's standard library. Hosts without that provider can use a compatible build of Python `cryptography`. Telemetry remains available when chat encryption is unavailable. Open **Installations → Chat keys**, select an owned character and choose **Create chat key**. Copy the generated line to an owner-readable file on the phBot PC before you activate it. The file contains one ASCII line in the `sroster-chat-v1.<key>` format, where `<key>` is the unpadded base64url representation of 32 random bytes. The browser registers the SHA-256 key ID.

Add a `chat_characters` array to `Config/Sroster.json` and specify exactly one entry per enabled character. The character must also be selected for telemetry. Relative key paths resolve from the config directory.

```json
"chat_characters": [
  {"server": "Legion", "name": "Rooftrollen", "key_file": "C:/path/to/private/blade.chat"}
]
```

Capture begins after the character's next accepted report and successful pairing check. Open **Game chat** on the character page or **Chat** in the dashboard console. To open the same inbox in another browser, sign in as the owner and import the same key. **Remember key in this browser** saves a non-extractable key locally. **Forget browser key** removes that copy. Remove the character's config entry to pause capture, or remove the pairing to clear the retained encrypted inbox. [Chat protocol](docs/api.md#encrypted-game-chat)

To enable outgoing chat for a paired character, add a `send_channels` list to its `chat_characters` entry, for example `["private", "party"]`. Capture works without a send list. The publisher only advertises channels it can call in phBot. Use a disposable pairing and consenting recipients for the final outbound checks, and verify the native behavior of global chat before opting into it.

In the unlocked chat view, choose an available channel and enter the message. Private messages and notes also need a recipient. Global sends require a separate confirmation. **Recent sends** shows whether phBot accepted a send. **Retry same send** reuses the sealed request after a lost response. A send that reached phBot without an acknowledgement stays unconfirmed.

The vSRO publisher reports the event type and time for the owner’s Messages history. Use `message_alert_characters` to limit this source. The GM message and Private message switches in Alerts control notification delivery separately. Message text and sender names stay in the encrypted chat path, which has its own pairing. [Message arrival contract](docs/api.md#message-arrivals)

### Rotate a publisher credential

On **Installations**, choose **Rotate credential** for the PC. Replace its private token file with the one-time replacement. The first fresh report activates it for the same installation, invalidates the previous credential and updates **Last rotated**. If the replacement was lost before installation, choose **Cancel rotation** and issue a new one. A pending replacement expires after 15 minutes.

### Review newly reporting characters

Under **Installations → New characters**, the default **Join at once** adds a character on its first report. Choose **Ask me first** to review new server and character names before their measurements enter Sroster. **Approve** admits the next matching report. **Ignore** keeps a name out of the roster across both modes. Choose **Reconsider** to apply your current policy on its next report. An admitted character inherits any friend grant covering its Silkroad account.

On a character’s **Economy** tab, **Quest** shows the active quest flags and available NPC names. **Pet** shows summoned companions and the reported pickup pet and transport inventories, with a summary on Overview. These private views require character access and accept observations from the existing publisher report. [Character activity API](docs/api.md#private-character-activity)

For native rarity and base equipment ranges in vSRO item cards and pictures, the publisher discovers the server’s phBot Data file and joins each record by exact model ID and game code. Use `item_catalogs` to specify a verified alternate file. For observed gear pickups, the same catalog supplies native blue-attribute lines in History, item pictures and Stream Overlay. [Item card API](docs/api.md#private-inventory-containers) · [Drop metadata](docs/api.md#equipment-drop-journal)

To include native seal labels, equipment degrees and requirements, and blue-option quality percentages, use the installed vSRO client’s `Media.pk2` and the matching phBot Data file. Run the importer with Python 3.11 or later and the pinned `pk2api` dependency from `plugin/asset-worker-requirements.txt`.

```sh
python backend/tools/import_item_quality.py --media /path/to/Media.pk2 --catalog /path/to/Legion.db3
```

Keep the generated `Legion.item-quality.json` beside `Legion.db3` in phBot’s `Data` directory. Regenerate it after a catalog update. Regenerating older files adds equipment requirements, the corrected seal lookup, and enhanced weapon hit-rate increments. The publisher keeps available option magnitudes and generic rarity if the companion file is missing or built for a different catalog. [Equipment requirements](docs/api.md#native-item-degree-and-equipment-requirements) · [Native seal labels](docs/api.md#native-equipment-seal-labels) · [Native range and version checks](docs/api.md#native-blue-attribute-quality) · [Equipment instance values](docs/api.md#native-equipment-instance-values)

**Economy → Pet → Attack pet and Fellow** also show saved behavior from the active phBot profile, including summoning, revival and fellow skill options. Add `"pet"` to the character's `command_characters` entry under `settings` to enable reviewed saves. [Pet settings API](docs/api.md#saved-pet-settings)

**Economy → Masteries** shows live levels, learned skills and the active profile's saved auto-leveling settings. Unlearned books and series come from the server’s discovered Data catalog. Use `mastery_catalogs` for a verified alternate filename. A reviewed save briefly selects a temporary profile, retains a backup, restores the original selection and rereads its settings. [Masteries API](docs/api.md#masteries-and-skills)

**Bot → Protection** shows saved potions, sockets, return settings, Berserk, Devil’s Spirit, Scrolls, stat allocation, miscellaneous options and monster-targeting switches. Add `"protection"` to the character's `command_characters` entry under `settings` to edit observed fields. Scrolls can be toggled in bulk before review. The save receipt and next saved snapshot show the result. [Protection API](docs/api.md#saved-protection-settings)

**Bot → Attack** shows saved targeting, skill and buff order, party options, resurrection, healing and lure settings. Add `"attack"` to a character's `command_characters` entry under `settings` to enable reviewed changes. Attack, Buffs, Healing and Resurrect support adding learned skills, removing entries and changing their order. Configure the server’s native Data file under `mastery_catalogs` for vSRO suggestions and current learned Imbue and Resurrect choices. [Attack API](docs/api.md#saved-attack-settings)

**Attack → Party** shows learned and assigned buff rows first and can show every row in the native profile. Select a buff to edit its recipients. Use the latest party or nearby suggestions, or enter a player name. [Party Buffs API](docs/api.md#party-buffs-assignments)

**Attack → Lure** offers learned skills, movement and buff settings, and editing for the party wait list. To assign or clear a script file, add `"lure_script"` to that character’s `settings` in `Config/Sroster.json` and add a label-to-file map such as `"lure_script_files": {"Camp patrol": "C:/Walk Scripts/patrol.txt"}` to the same command entry. The picker displays eligible labels and keeps native paths and script text on the phBot PC. The script use and party wait switches are separate. [Lure script API](docs/api.md#assign-a-pc-local-lure-script)

**Bot → Town → Buy** shows saved buy rules by name, code and exact item ID, plus a separate view of nearby NPC goods. Use `town_buy_characters` to limit the saved catalog source. **Options** covers saved town-loop, guild storage, inventory, repair and gold settings. An explicit `command_characters` settings list limits these editors with the `town_buy` and `town` keys. [Town API](docs/api.md#town-settings-and-nearby-goods)

**Bot → Pick filter** shows the active profile’s pickup, sale and storage options, separate attribute switches for sale and storage, and dismantle rules and degrees. Enable `"pick_filter"` for reviewed changes to those sections. **Store Gold** uses the same `"town"` opt-in and settings as Town. [Pick filter API](docs/api.md#saved-pick-filter-settings)

**Pick Filter** and **EZ Filter** publish and enable edits for enrolled characters with a confirmed personal filter by default. Owners and friends with the Pick Filter permission can review and save changes. To pause editing, add `"pick_rule_access": [{"server":"Legion","name":"Blade","mode":"read_only"}]` to `Config/Sroster.json`. Use `"off"` to stop publishing this character’s catalog too. The plugin checks the setting before every save and updates the dashboard on the next report. Existing `pick_rule_characters` allowlists keep their previous access until removed or overridden. Search by name, code or ID, then filter by category or enabled rule. A receipt confirms the database save. Verify the active filter in phBot after a change. [Per-item rules API](docs/api.md#saved-per-item-pick-rules)

If the active phBot profile uses the locale-wide filter, configure the verified native database path under `shared_pick_rules`. The owner of both the reporter and installation can view it. An additional `edit` opt-in permits reviewed saves to that shared source. The shared database path stays on the bot PC. [Shared filter configuration](docs/api.md#locale-wide-pick-filter)

For pickup sounds, add a map such as `"pick_rule_sound_files": {"Rare pickup": "C:/phBot Sounds/rare.wav"}` to the same command entry. The editor lists eligible file labels and can remove a saved sound. The WAV and path stay on the phBot PC. [Pickup sound API](docs/api.md#per-item-pickup-sounds)

**Bot → Auto configure** shows the active profile and its four saved switches. Under `settings` in the character’s `command_characters` entry, `"profile"` enables switching, `"auto_configure"` enables edits to the switches, and `"profile_restore"` enables reviewed restoration from phBot’s dated backups for that character. The review names the backup and the active destination profile. [Auto configure API](docs/api.md#saved-auto-configure-settings)

**Bot → Training area → Conditions** shows saved level-to-area rules. Enable `"training_conditions"` for reviewed add, replace, remove and clear operations. [Training conditions API](docs/api.md#saved-training-conditions)

**Bot → Conditions** shows the active profile’s separate standalone rules. Enable `"standalone_conditions"` for reviewed writes. **Builder** supports the qualified weekday, time and activity predicates and ordered script, local Python function and Disable all actions. Configure approved local script paths with `condition_script_files` or `condition_script_directories` in that character’s command entry. Use `condition_python_functions` to map display labels to exact function names from plugins you have installed and approved in phBot. **Options** contains **Execute conditions during scripts**, editable with `"training"`. [Standalone conditions API](docs/api.md#saved-standalone-phbot-conditions)

**Bot → Training area → Flowers** shows the summon switch and five saved flower slots. Enable `"training_flowers"` for reviewed edits. Set a spot with coordinates, the current character position or the map, or clear it with **No spot**. [Training flowers API](docs/api.md#saved-training-flowers)

**Bot → Notifications** shows native event switches, log visibility and local logging options for the active profile. Add `"bot_notifications"` to the character’s `command_characters` entry under `settings` for reviewed changes. Configure Sroster’s own delivery in **Alerts**. [Bot notifications API](docs/api.md#saved-bot-notification-settings)

**Social → Party** has separate Party, Options and Matching views. Options contains the invitation policies, accept delay, leave policy and saved player lists. Matching includes the listing title and level range, whether to keep the listing, and the player or title to join. Enable `"party"` in the character’s `command_characters` entry under `settings` to let gameplay users review and save these settings. [Party API](docs/api.md#saved-party-settings)

On a fresh Party roster, open **Lists** beside a member to review the exact invite, leader, resurrection or protect list change. Invite and leader shortcuts use the `"party"` opt-in. Resurrection and protect shortcuts use `"attack"` and a publisher that supports member-list edits. [Party member lists API](docs/api.md#party-member-list-shortcuts)

**Social → Party → Taxi** shows passenger time remaining, party membership and exchange status from the publisher’s private social observation. Fresh in-party observations can show an estimate that counts down between reports. Older publishers and unsupported reads display an unavailable state. [Taxi API](docs/api.md#taxi-observations)

**Social → Party → Taxi Options** shows the hourly rate, expiry and blacklist policies, both message templates, and blocked players from the active phBot profile. The `"party"` opt-in enables reviewed saves. [Taxi Options API](docs/api.md#taxi-options)

**Social → Party → Forgotten World** shows the saved summon acceptance switch. **Matching** can require the locally configured matching password. Set the password itself in phBot. [Party settings API](docs/api.md#saved-party-settings)

**Social → Union party** shows the active profile's two invitation switches and separate invite and accept lists. The `"party"` opt-in enables reviewed saves. The observed distribution is read-only. [Union party API](docs/api.md#union-party)

**Social → Academy** has separate roster, Options and Matching views. Add `"academy"` under the exact character’s publisher `settings` to let gameplay users review and save invitation policies, graduation and matching options. Set the password and manage the invite list in phBot. Sroster displays their saved status. [Academy settings API](docs/api.md#saved-academy-settings)

On vSRO, the Academy roster names its native roles and **View notice** shows the current notice when the publisher has observed it for the reporter’s academy. [Academy roster API](docs/api.md#academy-roster-and-notice)

**Social → Guild** shows guild members, native locations and saved invitation policies. Add `"guild"` to the character’s publisher `settings` to enable reviewed changes to the automatic invitation and acceptance settings. [Guild API](docs/api.md#guild-roster-and-invitations)

Open a vSRO guild member’s name or row menu and choose **View authority** to read its five native permission flags. Each character viewer sees the latest scoped observation and its freshness. [Guild API](docs/api.md#guild-roster-and-invitations)

On vSRO, Guild shows the current character’s invitation authority from phBot’s roster. Add `"invite_guild_member"` to the character’s publisher `actions` and turn off **Invite All** in the saved phBot profile to review a manual invitation in **Guild** or **Players**. The picker comes from nearby native players and refreshes with the current login. Sroster confirms the selected player’s appearance in the guild roster. [Guild invitation API](docs/api.md#invite-a-guild-member)

For a vSRO server with a verified donation protocol, add `"donate_guild_gp"` to the character’s publisher `actions` to expose **Donate GP**. A player with Social and Use items access reviews the exact SP amount and current guild before sending. A donation spends SP in the game. The receipt distinguishes a confirmed donation from a request whose result is unknown. [Guild donation API](docs/api.md#donate-guild-points)

**Social → Players → Trace options** shows how the active phBot profile handles movement distance, monsters, buffs and pickups during a trace. Enable `"trace"` in the character’s `command_characters` entry under `settings` for reviewed edits. The live Start trace and Stop trace controls use their own permissions and target checks. [Trace settings API](docs/api.md#saved-trace-settings)

The Players table shows names, levels and guilds from the current reporter’s nearby observations. Opening a name shows available coordinates and gear. On supported vSRO builds where phBot’s general Players reader is unavailable, add exact server and character pairs under `nearby_spawn_characters` to include decoded native sightings in Players and the map. Configure the same server’s `mastery_catalogs` entry with its native phBot Data file to read sightings with inline buffs and continue through groups containing supported NPCs and monsters. The Players table labels the spawn source as partial. Outdoor destination movement uses a marked estimate until the next native observation. Nearby party members provide a separate fallback. [Players API](docs/api.md#nearby-players)

**Bot → Training area** lists the active profile’s saved areas, including their state, coordinates, attack and pickup radii, and whether a script is assigned. Add `"training_area_edit"` to the character’s `command_characters` entry under `settings` to create disabled circular camps, edit their geometry, rename areas or delete inactive areas. The area actions also copy saved coordinates. Renaming retargets linked level rules. Deleting a linked area requires confirming removal of those rules. The Collision, Options and Script views share a separate draft enabled by `"training"`. The live area selector and live radius editor use `"training_area"` and `"training_radius"`. [Training API](docs/api.md#saved-training-areas-and-settings)

Select a saved area to show its center, radii and recent monster sightings. **Get current** opens a reviewed draft at the latest reported character position for the active circular area, or for a new area if none is active or marked enabled. **Use my position** opens the same draft for a specific saved circular area. [Area map API](docs/api.md#saved-training-area-map)

Under a saved area’s actions, use **Enable** to review a switch to that area, or **Set coordinates and radii** to paste an outdoor pair or explicit region coordinates into a draft. Cave coordinates require the region. [Training area controls](docs/api.md#saved-training-area-map)

**Economy → Quest → All** reads the discovered quest catalog from the server’s phBot `Data` file. Use `quest_catalogs` to specify a verified alternate file. The publisher opens the file read-only and sends catalog rows. In **Active**, the catalog can supply NPC and monster labels for matching quest IDs and codes. [Quest catalog API](docs/api.md#quest-catalog)

Saved Enabled, Return and Script status come from the character's native database. Use `quest_rule_characters` to limit the source. Open **Actions** on a row to view its details or review an edit. With a current publisher, use **Select all results** for the whole filtered list, or Shift-select a range across pages. [Per-quest rules API](docs/api.md#per-quest-rules)

With `"quest_rules"` in that character’s `settings`, use `"quest_script_directories": {"Quest returns": "../Scripts/Quests"}` to discover compatible files or use `quest_script_files` to name individual files. Players with the Quest permission can assign or clear files in the quest catalog. Paths and contents stay on the PC. [Quest walk scripts API](docs/api.md#quest-walk-scripts)

**Economy → Quest → Options** shows the active profile’s quest retrieval, turn-in, event, danger, and training-area behavior. Add `"quest_options"` to the character's `command_characters` entry under `settings` to enable reviewed saves. [Quest Options API](docs/api.md#saved-quest-options)

**Training area → Script** and **Change script** in a saved area’s actions assign a compatible walk script from your library for the character’s server. Enable `"training_script"` under that character’s publisher `settings`. Choose an active or inactive area, or choose **No script** to clear an existing assignment. Review the area, character and profile before saving. Keep `Config/SrosterTrainingScripts` when migrating an installation made with the older active-area assignment. [Script assignment API](docs/api.md#assign-a-saved-walk-script)

To offer files already on the phBot PC, add `"training_script_directories": {"Walk scripts": "../Scripts"}` to the same `command_characters` entry in `Config/Sroster.json`. Add a separate directory entry for any subfolder you want to offer. Use `"training_script_files": {"North passage": "C:/Walk Scripts/north.txt"}` to name individual files. A relative path starts in phBot’s `Config` directory. Compatible entries appear under **On the phBot PC**, with their label and opaque ID sent to Sroster. [PC-local script contract](docs/api.md#discover-pc-local-walk-scripts)

On the **Characters** roster, drag a column heading’s handle to resize it. Focus a handle and use the left and right arrows for keyboard adjustments. Double-click or press Enter on a handle to reset that column. **Columns → Reset column widths** resets all widths. Widths follow the signed-in player across groups and devices. [Roster API](docs/api.md#roster-columns-and-progress-estimates)

## Character sharing

Open your display name in the header to set an **Account** nickname. People sharing characters with you see it in their grant list. Clearing the nickname restores the display name supplied by ZITADEL.

**Account → Browser sessions** shows which browsers are signed into Sroster, when they signed in and their last activity. You can sign out one other browser or all of them. An open roster in a signed-out browser returns to the sign-in screen. Use the header’s **Sign out** for your current session.

Under **Account → Characters**, choose **Delete** to erase a character’s Sroster history and allow it to rejoin under your admission policy after a new phBot game session. Select characters and choose **Delete and ignore** to keep them out until you reconsider them in **Installations → New characters**. Both actions list the selected characters for confirmation. [Owned characters API](docs/api.md#owned-characters)

Under **Sharing → Shared with you**, recipients can see who shared each game account or character, their access level and any expiry. Open a character directly from its grant. Whole-account grants list later characters as they join.

Choose **Copy code** to give someone your invitation code. **Generate new code** retires it for future invitations and preserves already-granted access.

Open an owned character from the roster to issue a read-only link. Give the link a name and select the sections to include. Each link starts with character name, game server, level and role. Equipment, location, bag inventory and activity are individually opt-in. Copy the link when it is created. Revocation stops the next read, and an already-open public page rechecks access every ten seconds.

Provisioned players find their friend code under **Sharing**. An owner can use that code to grant read-only or full gameplay access to individual characters or whole game accounts. Whole-account access follows new characters on the same server and account. The server checks the grant again on each roster and character refresh. Owners manage public links, plugin credentials and grants.

### Connect the local receiver over the LAN

Axum can serve a TLS listener restricted to the game PC. Use a development certificate valid for the workstation’s LAN address. Set these variables in the backend environment before starting it:

| Variable | Value |
| --- | --- |
| `SROSTER_PUBLISHER_BIND` | Workstation LAN address and development port |
| `SROSTER_PUBLISHER_PEER` | Address of the authorized phBot PC |
| `SROSTER_TLS_CERT` | Path to the workstation's PEM certificate |
| `SROSTER_TLS_KEY` | Path to its private key |

Copy the public CA certificate to phBot and reference it in the plugin configuration. Set the endpoint to the workstation’s HTTPS origin and `/v1/report`. Restrict the workstation firewall rule to the authorized PC. The extra listener exposes only the plugin API. Keep site-specific network settings in the sibling infra repository.

### Enable gameplay controls for a character

Bot start/stop and supported settings edits are enabled for enrolled characters by default. Use `command_characters` in `Config/Sroster.json` to limit these controls by character and setting. Feature examples that name a setting show how to preserve it in an explicit list. For example, add `"settings": ["training_radius"]` to a listed character to allow an authorized user to change its active training radius. The plugin checks the active profile, camp, center and previous radius immediately before calling phBot. For a telemetry-only character, add it to `read_only_characters`.

Add optional actions to the `actions` list in a character’s `command_characters` entry. Use `return_to_town` to spend a return scroll, `disconnect` to leave the current game session with phBot’s relog configuration intact, or `sort_inventory` to sort the carried bag. The dashboard offers each action when a fresh report advertises it. phBot acknowledges the sort before its worker finishes. Check the reported slots to see the result. Gorgonzola has all three actions disabled.

**Inventory → Exchange** shows the active phBot profile’s **Reject all requests** switch. Add `"exchange"` under the character’s publisher `settings` to enable reviewed changes. [Exchange settings API](docs/api.md#exchange-settings)

Add `"profile"` to the character’s `settings` list to allow native profile selection. The publisher advertises the names of matching local profiles, including the default when present, after verifying the active character’s config path. A group selector offers profiles shared by all selected publishers.

Add `"training_area"` to the same list to allow selecting a saved camp in the active profile. Each publisher reads the list from its current local phBot profile and advertises names and an opaque revision. The roster offers camps shared by the selected characters. Switching camps leaves the saved settings and the bot’s start/stop state alone. Check the next report for the active camp, training radius and pickup radius.

Add `"start_trace"` and `"stop_trace"` to a character’s `actions` list to enable the controls independently. Trace offers player names from the native nearby reader when available and spawned party members close to that character. The roster only offers targets shared by every selected character. Stop trace is available without a target. The publisher keeps phBot’s reported tracing and botting flags separate when both are available. [phBot botting and trace API](https://plugins.phbot.org/phbot-api/botting)

Add `"reverse_return"` to a character’s `actions` to enable Reverse from its Overview or the roster selection. The publisher counts the standard scroll by native item code, looking up a missing code by model. After verifying an additional exact item code is accepted by phBot’s Reverse Return call on that server, add it to the optional `reverse_scroll_codes` list on the character entry. Set `"reverse_party": true` when the server's scroll supports traveling to a party member. The two remembered points are available with the action itself. Every command previews the destination and one-scroll cost per character. A successful receipt records phBot's response, and the map shows the observed position. [phBot Reverse Return API](https://plugins.phbot.org/phbot-api/inventory#reverse_return-type-name)

For the vSRO **Pick a place** dialog, map the exact server in `teleport_catalogs` to its phBot `Data` database filename. Map the same server in `reverse_place_files` to the absolute local path of `server_dep/silkroad/textdata/refoptionalteleport.txt` exported from its authorized `Media.pk2`. Omit `reverse_places` from the character entry to use the matched native destinations and their arrival coordinates. A receipt shows **Arrival observed** when teleport, position and scroll count agree. An explicit `reverse_places` list overrides the native source for that character. Use exact phBot names verified on the server, or an empty list to turn off named places. [Reverse command and native source](docs/api.md#gameplay-commands)

On vSRO, opt in separately to `"leave_party"`, `"job_suit_on"` and `"job_suit_off"` under `actions`. Leave party appears on a character's Party panel and in the selected roster. The Job suit actions are in Overview and the roster. Equipping chooses the first native job suit in the bag when the job slot is empty. Removing the suit requires an empty bag slot. The publisher verifies the resulting membership or inventory before confirming a command. These options use the vSRO layout identified by phBot locale 22. [phBot locale API](https://plugins.phbot.org/phbot-api/locale) · [xControl vSRO command implementation](https://github.com/Vette1123/phbot-plugins/blob/main/xControl.py)

Add `"start_trade"` and `"stop_trade"` independently to a character's `actions` list. Configure the loop in phBot, then open Economy → Trade. The start confirmation identifies the active profile. The publisher checks that profile before starting. Stop applies to auto trade on the selected character regardless of the current profile. Owners and friends with read access see the scoped job pouch, transport cargo, and job progress that the native reporter supplies. [phBot Trade guide](https://guide.phbot.org/phbot/trade) · [phBot botting API](https://plugins.phbot.org/phbot-api/botting)

**Economy → Trade → Options** shows the active profile’s loop, return, town, thief and transport settings. Add `"trade_options"` under `settings` to enable reviewed changes for gameplay users. [Trade Options API](docs/api.md#saved-trade-options)

**Economy → Trade → Items** shows saved Buy and Quantity values from the character’s phBot database. List the character in `trade_item_characters` to publish its items and add `"trade_items"` under `settings` to enable reviewed changes to a selection. [Trade Items API](docs/api.md#saved-trade-items)

**Economy → Stall → Options** shows how the active phBot profile opens and refills a stall, plus its title, greeting and chat message. Add `"stall_options"` under the character’s publisher `settings` to enable reviewed changes. Public market consent remains separate under **Stall**. [Stall Options API](docs/api.md#saved-stall-options)

**Economy → Stall → Filter** shows the saved stall and consignment flags, prices and stack quantity for items from the character’s native filter. Add the character to `stall_rule_characters` to publish the private catalog. Add `"stall_rules"` under its publisher `settings` to enable reviewed edits for gameplay users. Select individual rows, Shift-select a range across pages or select every editable result under the current filters. [Stall Filter API](docs/api.md#saved-stall-filter)

**Economy → Stall → Consignment** shows the character’s observed listing prices and states. On a vSRO server with a verified layout, add the telemetry-selected character’s exact `server` and `name` to `consignment_characters`. The panel begins waiting until phBot receives the character’s own list. phBot’s `DoConsignment` script command handles registration, expiry retrieval and settlement in the game. [Consignment API](docs/api.md#private-consignment) · [phBot Stall guide](https://guide.phbot.org/phbot/stall)

To show native Premium Gold Time on a vSRO server with a verified layout, add the telemetry-selected character’s exact `server` and `name` to `premium_characters`. The countdown appears in the optional Premium roster column, Overview and Live Statistics. [Premium Gold Time API](docs/api.md#native-premium-gold-time)

For an iSRO server whose login VIP field has been checked against a known native expiry and confirmed to use Unix seconds, add the exact server and character pairs to `vip_login_unix_characters`. The publisher needs to see a fresh login. Enable the optional VIP roster column or open Overview or Live Statistics. **Preferences → Features** controls the display warning for both entitlements. **Premium / VIP ending** in Alerts enables their independent 3-day and 1-day notifications. [VIP API](docs/api.md#native-vip-expiry)

**Economy → Stall → Inventory** shows carried slots, known empty item-specific settings and matching general filter rules. Open a matching rule directly from its carried slot. Item-specific prices require a populated native profile fixture. [Stall Inventory API](docs/api.md#private-stall-inventory)

Economy → Alchemy shares a carried-item picker, 24-hour summary and Sroster queue across all seven Gear modes. **Show every item** saves a personal display preference across sessions. Plus still requires an eligible item from the current publisher. Enable the four native operations independently with `"add_alchemy_plus"`, `"start_alchemy"`, `"stop_alchemy"` and `"clear_alchemy_queue"` under `actions`. The six other modes direct players to phBot. Starting and clearing require separate confirmation because both affect phBot's entire native queue. [Alchemy API contract](docs/api.md#private-alchemy) · [phBot Alchemy API](https://plugins.phbot.org/phbot-api/alchemy)

On vSRO builds with supported stone results, manual magic, bless and attribute stone attempts appear in **Alchemy → History**. Use `alchemy_stone_characters` to limit this source. The material and target come from the publisher’s native inventory and item catalog. [Alchemy API contract](docs/api.md#private-alchemy)

Use [plugin/update.py](plugin/update.py) with the pinned SSH configuration, Windows phBot directory and previously installed SHA-256 to stage updates. Reload the Blade first and verify its reports before reloading other instances.

Set `route_characters` to an explicit array of server/name pairs to offer native route calculations. This is independent of bot controls. The dashboard can request a walking-only path across verified outdoor sections or within the current cave, or request an itinerary that allows teleports. It opens the result as a map preview and script. The publisher calls phBot's pathfinding functions while the selected character is in game. [phBot Paths API](https://plugins.phbot.org/phbot-api/paths)

Enrolled characters can answer extra native map sample requests. Set `radar_characters` to an explicit array of server/name pairs to limit which reporters answer. In World map, choose the focus or a saved group and enable **Request live radar**. A visible browser asks once every ten seconds. [Radar API](docs/api.md#private-2d-map)

Use **Pause when unused for** on a map to change the account’s inactivity interval. **Continue** resumes an idle map and its selected radar source. [Map preferences API](docs/api.md#private-2d-map)

For calculated teleport fares on vSRO, add an exact server-to-file mapping under `teleport_catalogs` in `Config/Sroster.json`. Use the verified filename in that installation’s phBot `Data` directory. The preview shows known fares per step and displays a total when every fare is known. **Reverse route** works for walking scripts and for calculated or saved scripts whose teleport steps all have verified return links. **Undo reverse** restores the original draft. [Route API](docs/api.md#reverse-a-route-preview)

## Configure Discord alert delivery

Discord delivery is available when the backend has `SROSTER_ALERT_KEY`, a secret 32-byte key encoded as unpadded base64url. Configure it independently for local and production environments. Players add a webhook from an intended channel in Alerts, enable Discord, and can send a test from there. Even encrypted webhook credentials are excluded from snapshots, so a restored instance needs a new webhook to resume delivery.

## Configure device push

Set `SROSTER_PUSH_VAPID_KEY` to an unpadded base64url P-256 PKCS#8 signing key and `SROSTER_PUSH_SUBJECT` to an operator HTTPS or mailto contact URI. Device push uses the separate `SROSTER_ALERT_KEY` to encrypt subscription data. Keep the VAPID key stable for the deployment so enrolled browsers can continue receiving alerts. From a secure browser, enable push under Alerts and send a device test. On iOS, open Sroster from the Home Screen to enroll. Each browser opts in separately. Restored databases require devices to enroll again. [Apple Web Push requirements](https://developer.apple.com/documentation/usernotifications/sending-web-push-notifications-in-web-apps-and-browsers)

Enable **Stuck: no progress** in Alerts and choose a wait of 10, 15, 20, 30 or 60 minutes. It uses continuous EXP, SP, carried gold and kill reports from a living, botting character with a known inactive trace state. Each selected delivery channel uses the same detection and your own threshold.

## Configure Telegram alerts

Register a dedicated bot for the deployment with [BotFather](https://core.telegram.org/bots/features#botfather). Give the API `SROSTER_TELEGRAM_BOT_USERNAME` (without `@`), `SROSTER_TELEGRAM_BOT_TOKEN` and `SROSTER_TELEGRAM_WEBHOOK_SECRET`. Use a random secret of 32–256 URL-safe characters and keep both secrets in the deployment secret store. The API also needs the existing `SROSTER_ALERT_KEY` to encrypt Telegram chat identifiers. Leaving the three Telegram variables unset disables the channel. Use separate bots for staging and production.

After the API is up at its public HTTPS `SROSTER_ORIGIN`, run `python3 backend/tools/configure_telegram.py` with those environment variables. In the API container the script is at `/opt/sroster/tools/configure_telegram.py`. It checks the username against Telegram, registers the secret-authenticated `/api/alerts/telegram/webhook` for message updates and verifies its registration. The bot must be dedicated to this origin because Telegram delivers its updates to one webhook. [Telegram Bot API](https://core.telegram.org/bots/api#setwebhook)

In **Alerts → Where to send alerts → Telegram**, choose **Connect Telegram**, then tap **Start** in the private bot chat within five minutes. Return to Alerts to choose which enabled rules to receive, **Send test**, or **Disconnect**. Players use their own Telegram account without supplying bot credentials or a chat ID. A database restore requires players to link again. [Telegram alerts API](docs/api.md#telegram-alerts)

## Review feedback

Signed-in players can send feedback from the footer. Set `SROSTER_FEEDBACK_REVIEWERS` to the comma-separated ZITADEL subject IDs of the people who should see **Feedback inbox**. Set `SROSTER_FEEDBACK_WEBHOOK` to an operator-managed Discord webhook when the team wants notices linking to the private inbox. Keep the webhook in the deployment secret configuration. Set `SROSTER_FEEDBACK_LOCALE` to `en`, `tr`, `de`, `es`, or `pt-BR` to choose the notice language for the shared channel. The default is English. Each notice requires the usual reviewer sign-in to read the submission. With the webhook unset, submissions are saved to the inbox. [Feedback API](docs/api.md#feedback)

## Back up and restore the local database

Use SQLite’s online backup while the API is running. Choose a private destination directory on a protected volume. The tool checks database integrity and foreign keys, strips browser sessions and pending sign-ins, and writes a new owner-readable file. The example paths below refer to a private directory you control.

```sh
python3 backend/tools/snapshot.py backup sroster.sqlite3 /private/backup/sroster.sqlite3
python3 backend/tools/snapshot.py restore /private/backup/sroster.sqlite3 /private/recovery/sroster.sqlite3
```

Start a separate API with `SROSTER_DB` pointing at the restored file, a free loopback `SROSTER_BIND`, and the LAN publisher listener unset. Check health, character and inventory counts, history, private notes and access boundaries there. Review the restored recurring schedules before enabling them. Issue new OBS addresses and seven-day item-picture links after recovery. Restoration invalidates stream addresses, pauses enabled schedules, and cancels queued gameplay and claims awaiting native authorization. Authorized commands and legacy dispatches with no recorded outcome become unconfirmed and need reconciliation against the newer state or phBot history. Verify grants, public links, installation revocations and character admission decisions made since the snapshot before reconnecting real publishers or admitting visitors. Production backup encryption, retention and off-site retrieval belong to infra.

When a separate, newer copy of the same deployment is available, compare its access state with the isolated restore before switching traffic.

```sh
python3 backend/tools/snapshot.py check-access /private/recovery/sroster.sqlite3 /private/current/sroster.sqlite3
```

The check opens both databases read-only. It compares restored sign-in profiles, friend codes and PINs, owned game accounts and character bindings, active installation credentials, current friend grants and expiration, anonymous character links, published layout visibility, and approved character admissions. It also detects weakened character admission review, ignored-character lists, and deletion boundaries for owners in the restored database. A difference exits with status 1 and prints category counts. Use the newest authoritative copy you have and review any differences on the isolated restore. If no authoritative copy survives, use the deployment’s access records to review changes made after the snapshot. This check covers stored access state. Keep the existing sign-in and rollout verification for the deployed services.
