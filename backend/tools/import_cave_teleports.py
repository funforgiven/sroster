"""Join qualified cave regions and boarding geometry with native directed teleports."""

import argparse
from collections import defaultdict
from contextlib import closing
from functools import partial
import json
import math
from pathlib import Path
import sqlite3

from client_textures import atomic_write
from import_job_ferries import native_rows
from import_outdoor_teleports import catalog_stations, client_buildings, client_destinations, outdoor_point, qualified_links
from import_teleport_events import ENTRY_INSET
from route_dungeon import CAVE_BIT
from route_events import GATE_CODE
from route_objects import bounded_read
from route_search import WorldPoint, manifest_point
from route_walk import MAX_STEP_HEIGHT, interpolate, segment_crossing


KIND = "cave_teleports"
MAX_MANIFEST_BYTES = 1024 * 1024
MAX_LINKS = 256
MAX_RIM_DISTANCE = 2 * ENTRY_INSET / 10 + 0.001


def native_region(value):
    if type(value) not in (int, str):
        return None
    try:
        region = int(value)
    except (TypeError, ValueError):
        return None
    if -CAVE_BIT <= region < 0:
        region += 2 * CAVE_BIT
    return region if 0 < region < 2 * CAVE_BIT else None


def regional_point(region, x, z, y, *, caves):
    region = native_region(region)
    if region is None:
        return None
    if region < CAVE_BIT:
        return outdoor_point(region, x, z, y)
    if region not in caves:
        return None
    try:
        x, y, z = WorldPoint(region, (float(x), float(y), float(z))).world()
    except (TypeError, ValueError):
        return None
    if not all(math.isfinite(value) and abs(value) <= 1_000_000 for value in (x, y, z)):
        return None
    return {"region": region, "x": x, "y": y, "z": z}


def read_manifest(path, server):
    data = json.loads(bounded_read(path, MAX_MANIFEST_BYTES))
    if (not isinstance(data, dict) or type(data.get("version")) is not int or data["version"] != 1
            or data.get("server") != server or data.get("locale") != "vSRO"):
        raise ValueError(f"{path.name}: use a matching vSRO manifest for the exact server")
    return data


def read_caves(path, server):
    regions = read_manifest(path, server).get("regions")
    if (not isinstance(regions, list) or not regions
            or any(type(region) is not int or not CAVE_BIT <= region < 2 * CAVE_BIT for region in regions)):
        raise ValueError("Invalid cave regions")
    if len(regions) != len(set(regions)):
        raise ValueError("Duplicate cave region")
    return set(regions)


def read_crossing(row, caves=None):
    if not isinstance(row, dict) or set(row) not in ({"approach", "trigger"}, {"approach", "trigger", "rim"}):
        raise ValueError("Invalid walk-on event crossing")
    points = tuple(manifest_point(row[key], cave=True) for key in ("approach", "trigger"))
    origin, trigger = points
    cave = origin.region >= CAVE_BIT or trigger.region >= CAVE_BIT
    if cave and (origin.region != trigger.region or caves is not None and origin.region not in caves):
        return None
    if not 0 < math.dist(origin.world(), trigger.world()) <= MAX_RIM_DISTANCE:
        raise ValueError("Walk-on event points must be on opposite sides of a nearby rim")
    if "rim" in row:
        rim = row["rim"]
        if not isinstance(rim, list) or len(rim) != 2:
            raise ValueError("Invalid walk-on event rim")
        endpoints = tuple(manifest_point(point, cave=True) for point in rim)
        if any((p.region if p.region >= CAVE_BIT else None) != (origin.region if cave else None) for p in endpoints):
            raise ValueError("Walk-on event rim must be in the departure area")
        start, end = origin.world(), trigger.world()
        a, b = (point.world() for point in endpoints)
        crossing = segment_crossing(start, end, a, b)
        if crossing is None or abs(interpolate(start, end, crossing[0])[2] - interpolate(a, b, crossing[1])[2]) > MAX_STEP_HEIGHT / 10:
            raise ValueError("Walk-on samples do not cross their native rim")
    return points


def read_events(path, server, caves):
    events = read_manifest(path, server).get("events")
    if not isinstance(events, list) or len(events) > 4096:
        raise ValueError("Invalid walk-on event manifest")
    result = defaultdict(list)
    for item in events:
        if not isinstance(item, dict) or "code" not in item:
            raise ValueError("Invalid walk-on event record")
        code = item["code"]
        if not isinstance(code, str) or len(code) > 120 or not GATE_CODE.fullmatch(code):
            raise ValueError("Invalid walk-on event code")
        row = {key: value for key, value in item.items() if key != "code"}
        if read_crossing(row, caves) is not None and row not in result[code]:
            result[code].append(row)
    return result


def starts_in_cave(station):
    if "boarding" in station:
        return station["boarding"]["region"] >= CAVE_BIT
    return any(entry["approach"]["region"] >= CAVE_BIT for entry in station.get("crossings", ()))


def involving_cave(origin, destination):
    return starts_in_cave(origin) or destination["arrival"]["region"] >= CAVE_BIT


def qualify_boardings(stations, links_path, events):
    targets = defaultdict(set)
    for service, source, target, *_ in native_rows(links_path, 22):
        if service == "1":
            targets[int(source)].add(int(target))
    for gate, station in stations.items():
        arrival = manifest_point(station["arrival"], cave=True)
        if arrival.region >= CAVE_BIT and arrival.position == (0., 0., 0.):
            # These cave records can still board a directed link. Their
            # all-zero native arrival has no independent position evidence.
            station.pop("arrival")
        if station["model"] == 0:
            station.pop("boarding", None)
            if len(targets[gate]) == 1 and station["code"] in events:
                station["crossings"] = events[station["code"]]


def import_cave_teleports(server, catalog, source, cave_manifest, event_manifest, destination):
    if not server or server != server.strip() or len(server) > 120 or not server.isprintable():
        raise ValueError("Use the exact server name reported by phBot")
    caves = read_caves(cave_manifest, server)
    events = read_events(event_manifest, server, caves) if event_manifest else {}
    point_at = partial(regional_point, caves=caves)
    native = client_destinations(source / "teleportdata.txt", point_at)
    buildings = client_buildings(source / "teleportbuilding.txt", point_at)
    links_path = source / "teleportlink.txt"
    with closing(sqlite3.connect(catalog.resolve(strict=True).as_uri() + "?mode=ro", uri=True)) as db:
        db.execute("BEGIN")
        stations = catalog_stations(db, native, buildings, point_at=point_at, code_pattern=GATE_CODE, region_id=native_region)
        qualify_boardings(stations, links_path, events)
        links = qualified_links(db, links_path, stations, involving_cave)
    if not links:
        raise ValueError("No supported cave teleport links were found")
    used = sorted({link[key] for link in links for key in ("source", "destination")})
    if len(used) > MAX_LINKS or len(links) > MAX_LINKS:
        raise ValueError("Cave teleport network exceeds the supported size")
    manifest = {
        "version": 1, "locale": "vSRO", "server": server, "kind": KIND,
        "stations": [stations[gate] for gate in used], "links": links,
    }
    encoded = (json.dumps(manifest, ensure_ascii=False, allow_nan=False) + "\n").encode("utf-8")
    if len(encoded) > MAX_MANIFEST_BYTES:
        raise ValueError("Cave teleport manifest exceeds its maximum size")
    destination.parent.mkdir(parents=True, exist_ok=True)
    atomic_write(destination, encoded)
    return len(used), len(links)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--server", required=True)
    parser.add_argument("--catalog", required=True, type=Path, help="Matching phBot Data .db3 file")
    parser.add_argument("--source", required=True, type=Path, help="Matching Media server_dep/silkroad/textdata export")
    parser.add_argument("--caves", required=True, type=Path, help="Private output from import_cave_routes.py")
    parser.add_argument("--events", type=Path, help="Private output from import_teleport_events.py")
    parser.add_argument("--destination", required=True, type=Path, help="Private output JSON file")
    args = parser.parse_args()
    try:
        nodes, links = import_cave_teleports(args.server, args.catalog, args.source, args.caves, args.events, args.destination)
    except (OSError, ValueError, sqlite3.Error) as error:
        parser.exit(1, f"{error}\n")
    print(f"Prepared {nodes} cave-linked teleport stations and {links} directed links for {args.server}.")


if __name__ == "__main__":
    main()
