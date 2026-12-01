"""Calculate a private outdoor phBot preview using the selected route policy."""

import argparse
from dataclasses import dataclass
import json
from pathlib import Path

from import_cave_replays import validate_replay
from import_cave_teleports import KIND as CAVE_TELEPORTS, read_crossing
from import_job_ferries import FERRY_CODE, MAX_NATIVE_ID, native_id
from import_outdoor_teleports import GATE_CODE
from route_cave_search import CaveRouteSearch
from route_cave_walk import WalkingDungeon
from route_dungeon import CAVE_BIT, read_dungeon
from route_events import GATE_CODE as REGIONAL_GATE_CODE
from route_objects import ObjectCatalog
from route_regions import RegionalRouteSearch
from route_search import TELEPORT_WAIT_MS, PortalReplay, RouteSearch, Teleport, WorldPoint, manifest_point, walk_seconds
from route_terrain import read_section


def ferry_network(raw, server):
    return native_network(raw, server, False, None, None)


def teleport_network(raw, server, level, without_transport):
    return native_network(raw, server, True, level, without_transport)


def manifest_rows(raw, server, kind):
    if (not isinstance(raw, dict) or type(raw.get("version")) is not int or raw["version"] != 1
            or raw.get("kind") != kind or raw.get("locale") != "vSRO" or raw.get("server") != server):
        raise ValueError("Use a matching vSRO teleport catalog for the exact server")
    stations, links = raw.get("stations"), raw.get("links")
    if not isinstance(stations, list) or not isinstance(links, list) or len(stations) > 256 or not links or len(links) > 256:
        raise ValueError("Invalid directed teleport network")
    return stations, links


def station_identity(station, known, codes, code_format):
    if not isinstance(station, dict):
        raise ValueError("Invalid teleport station")
    native, code, name = (station.get(field) for field in ("id", "code", "name"))
    if (not native_id(native) or native in known or not isinstance(code, str) or len(code) > 120
            or not code_format.fullmatch(code) or code in codes
            or not isinstance(name, str) or len(name) > 120 or not name.strip() or not name.isprintable()):
        station_kind = "ferry" if code_format is FERRY_CODE else "teleport"
        raise ValueError(f"Invalid or duplicate native {station_kind} station")
    codes.add(code)
    return native, code, name


def directed_link(link, known, seen):
    if not isinstance(link, dict):
        raise ValueError("Invalid teleport link")
    source, target, gold = (link.get(field) for field in ("source", "destination", "gold"))
    if (not native_id(source) or not native_id(target) or source not in known or target not in known
            or source == target or (source, target) in seen or type(gold) is not int or not 0 <= gold <= MAX_NATIVE_ID):
        raise ValueError("Invalid or duplicate directed teleport link")
    seen.add((source, target))
    return source, target, gold


def native_network(raw, server, outdoor, level, without_transport):
    stations, links = manifest_rows(raw, server, "outdoor_teleports" if outdoor else None)
    code_format = GATE_CODE if outdoor else FERRY_CODE
    known, codes = {}, set()
    for station in stations:
        native, code, name = station_identity(station, known, codes, code_format)
        board = manifest_point(station.get("boarding")) if "boarding" in station or not outdoor else None
        arrival = manifest_point(station.get("arrival"))
        known[native] = (board, arrival, code, name)
    fares, seen = {}, set()
    for link in links:
        source, target, gold = directed_link(link, known, seen)
        if known[source][0] is None:
            raise ValueError("Native teleport link lacks a boarding point")
        if not outdoor or link_allowed(link, level, without_transport):
            fares[source, target] = gold
    return tuple(
        Teleport(known[source][0], known[target][1], known[source][2], known[target][2],
                 known[source][3], known[target][3], gold, fares.get((target, source)))
        for (source, target), gold in fares.items()
    )


@dataclass(frozen=True, slots=True)
class RegionalStation:
    code: str
    name: str
    boarding: WorldPoint | None
    arrival: WorldPoint | None
    crossings: tuple[tuple[WorldPoint, WorldPoint], ...]
    events: tuple[dict, ...]


def recorded_boardings(link, origin, target):
    records = link.get("replays", [])
    if not isinstance(records, list) or len(records) > 256:
        raise ValueError("Invalid walk-on replay list")
    for record in records:
        clip = validate_replay(record, origin.events, target.arrival)
        _, trigger = read_crossing(record["crossing"])
        duration = 15 + sum(clip.waits) / 1000 + walk_seconds(clip.start, clip.enter)
        yield clip.start, clip.arrival, trigger, PortalReplay(clip.enter, clip.waits, duration)


def cave_network(raw, server, level, without_transport, *, inspect_walk_on=False, replay_walk_on=False):
    stations, links = manifest_rows(raw, server, CAVE_TELEPORTS)
    known, codes = {}, set()
    for station in stations:
        key, code, name = station_identity(station, known, codes, REGIONAL_GATE_CODE)
        board = manifest_point(station["boarding"], cave=True) if "boarding" in station else None
        arrival = manifest_point(station["arrival"], cave=True) if "arrival" in station else None
        events = station.get("crossings", [])
        if not isinstance(events, list) or len(events) > 4096 or (board is not None and events):
            raise ValueError("Invalid cave teleport boarding")
        crossings = tuple(read_crossing(entry) for entry in events)
        if any(entry is None for entry in crossings):
            raise ValueError("Invalid cave event region")
        known[key] = RegionalStation(code, name, board, arrival, crossings, tuple(events))
    fares, boardings, seen, event_sources = {}, {}, set(), set()
    unresolved = False
    for link in links:
        source, destination, gold = directed_link(link, known, seen)
        origin, target = known[source], known[destination]
        if target.arrival is None or (origin.boarding is None and not origin.crossings):
            raise ValueError("Cave teleport link lacks boarding or arrival evidence")
        if origin.crossings:
            if source in event_sources:
                raise ValueError("A walk-on teleport needs one directed destination")
            event_sources.add(source)
        departure_regions = [entry[0].region for entry in origin.crossings]
        if origin.boarding is not None:
            departure_regions.append(origin.boarding.region)
        if target.arrival.region < CAVE_BIT and max(departure_regions) < CAVE_BIT:
            raise ValueError("Cave teleport needs at least one cave endpoint")
        if not link_allowed(link, level, without_transport):
            continue
        if origin.boarding is not None:
            choices = ((origin.boarding, target.arrival, None, None),)
        elif inspect_walk_on:
            choices = tuple((board, target.arrival, trigger, None) for board, trigger in origin.crossings)
        elif replay_walk_on:
            choices = tuple(recorded_boardings(link, origin, target))
        else:
            choices = ()
        if not choices:
            unresolved = True
            continue
        pair = source, destination
        fares[pair] = gold
        boardings[pair] = choices
    if (inspect_walk_on or replay_walk_on) and sum(map(len, boardings.values())) > 256:
        raise ValueError("The regional walk-on network exceeds the boarding limit")
    return tuple(
        Teleport(board, arrival, known[source].code, known[target].code,
                 known[source].name, known[target].name, gold,
                 fares.get((target, source)) if not replay_walk_on or (trigger is None and known[target].boarding is not None) else None,
                 trigger=trigger, replay=replay)
        for (source, target), gold in fares.items()
        for board, arrival, trigger, replay in boardings[source, target]
    ), unresolved


def read_catalog(path):
    with path.open("rb") as stream:
        raw = stream.read(1024 * 1024 + 1)
    if len(raw) > 1024 * 1024:
        raise ValueError("Teleport manifest exceeds its maximum size")
    return json.loads(raw)


def regional_position(point):
    region, *world = point
    if not 0 < region <= 65535 or region != int(region):
        raise ValueError("Use an exact native region on each regional waypoint")
    region = int(region)
    result = WorldPoint.from_cave(region, *world) if region >= CAVE_BIT else WorldPoint.from_world(*world)
    if result.region != region:
        raise ValueError("Outdoor waypoint region disagrees with its coordinates")
    return result


def link_allowed(link, level, without_transport):
    needs_no_transport = link.get("without_job_transport")
    if type(needs_no_transport) is not bool:
        raise ValueError("Native teleport link lacks a known transport restriction")
    required_level = link.get("level")
    if required_level is not None:
        if not isinstance(required_level, dict) or set(required_level) != {"minimum", "maximum"}:
            raise ValueError("Invalid native teleport level range")
        low, high = required_level["minimum"], required_level["maximum"]
        if type(low) is not int or type(high) is not int or not 0 <= low <= high <= 65535:
            raise ValueError("Invalid native teleport level range")
        if level is None or not low <= level <= high:
            return False
    return not needs_no_transport or without_transport is True


def walk_line(point):
    prefix = f"walk,{point.region}," if point.region >= CAVE_BIT else "walk,"
    return prefix + ",".join(f"{value:.4f}" for value in point.world())


def preview(route):
    if route.status != "ready":
        return {"status": route.status, "script": None}
    lines = [walk_line(route.start.point)]
    fares, crossings = [], []
    for site, link in route.steps:
        waypoint = walk_line(site.point)
        if link is not None:
            if link.replay is not None:
                approach = walk_line(link.departure)
                if approach != lines[-1]:
                    lines.append(approach)
                before = len(lines)
                lines.append(walk_line(link.replay.enter))
                lines.extend(f"wait,{wait}" for wait in link.replay.waits)
                waypoint = walk_line(link.arrival)
                crossings.append({"approach_line": before, "entry_line": before + 1, "arrival_line": len(lines) + 1,
                                  "source": link.source_code, "destination": link.destination_code})
            elif link.trigger is not None:
                return {"status": "unavailable", "script": None}
            else:
                lines.extend([f"wait,{TELEPORT_WAIT_MS}", f"teleport,{link.source_code},{link.destination_code}", f"wait,{TELEPORT_WAIT_MS}"])
            fare = {"gold": link.gold, "source_name": link.source_name, "destination_name": link.destination_name}
            if link.reverse_gold is not None:
                fare["reverse_gold"] = link.reverse_gold
            fares.append(fare)
        if waypoint != lines[-1] or link is not None and link.replay is not None:
            lines.append(waypoint)
    script = "\n".join(lines)
    if len(lines) > 1024 or len(script.encode("utf-8")) > 64 * 1024:
        return {"status": "unavailable", "script": None}
    result = {"status": "ready", "script": script, "teleport_fares": fares}
    if crossings:
        result["walk_on_steps"] = crossings
    return result


def point_details(point):
    x, y, z = point.world()
    return {"region": point.region, "x": x, "y": y, "z": z}


def inspect_itinerary(route):
    if route.status != "ready":
        return {"status": route.status, "start": None, "steps": []}
    steps = []
    for site, link in route.steps:
        if link is None:
            steps.append({"kind": "walk", "point": point_details(site.point)})
            continue
        step = {
            "kind": "walk_on" if link.trigger is not None else "teleport",
            "source": {"code": link.source_code, "name": link.source_name},
            "destination": {"code": link.destination_code, "name": link.destination_name},
            "arrival": point_details(site.point),
            "gold": link.gold,
        }
        if link.trigger is not None:
            step["approach"] = point_details(link.departure)
            step["trigger"] = point_details(link.trigger)
        steps.append(step)
    return {"status": "ready", "start": point_details(route.start.point), "steps": steps}


def worker_result(route, with_walk_on):
    if with_walk_on and any(link is not None and link.trigger is not None for _, link in route.steps):
        if len(route.steps) >= 1024:
            return {"status": "unavailable", "script": None}
        return {"status": "ready", "script": None, "inspection": inspect_itinerary(route)}
    return preview(route)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--client-assets", required=True, type=Path, help="Authorized Data.pk2 export root")
    parser.add_argument("--server", required=True, help="Exact server name in the teleport manifest")
    topology = parser.add_mutually_exclusive_group()
    topology.add_argument("--ferries", type=Path, help="Private output from import_job_ferries.py")
    topology.add_argument("--teleports", type=Path, help="Private output from import_outdoor_teleports.py")
    topology.add_argument("--cave", type=lambda value: int(value, 0), help="Exact native cave region")
    topology.add_argument("--regional", type=Path, help="Private output from import_cave_teleports.py")
    parser.add_argument("--outdoor-network", type=Path, help="Include the outdoor teleport manifest in a regional route")
    walk_on = parser.add_mutually_exclusive_group()
    walk_on.add_argument("--inspect-walk-on", action="store_true",
                         help="Include qualified walk-on crossings and print inspection data instead of a script")
    walk_on.add_argument("--preview-walk-on", action="store_true",
                         help="Return inspection data when the selected route crosses a walk-on portal")
    walk_on.add_argument("--replay-walk-on", action="store_true",
                         help="Include walk-on portals with a matching recorded phBot traversal")
    parser.add_argument("--walking-only", action="store_true", help="Exclude teleport crossings")
    parser.add_argument("--level", type=int)
    parser.add_argument("--without-job-transport", action="store_true")
    parser.add_argument("--start", required=True, type=float, nargs="+", metavar="COORD", help="Start X Y and optional Z")
    parser.add_argument("--stop", action="append", default=[], type=float, nargs="+", metavar="COORD",
                        help="An ordered intermediate point with X Y and optional Z")
    parser.add_argument("--end", required=True, type=float, nargs="+", metavar="COORD", help="Destination X Y and optional Z")
    args = parser.parse_args()
    include_walk_on = args.inspect_walk_on or args.preview_walk_on
    if (not (args.walking_only or args.ferries or args.teleports or args.cave is not None or args.regional)
            or args.walking_only and (args.teleports or args.cave is not None or args.regional)
            or (args.outdoor_network or include_walk_on or args.replay_walk_on) and not args.regional):
        parser.error("Choose one route policy. The additional outdoor network and walk-on inspection require regional mode.")
    points = args.start, args.end, *args.stop
    widths = (3, 4) if args.regional else (2, 3)
    if len(args.stop) > 30 or any(len(point) not in widths for point in points):
        parser.error("Use REGION X Y [Z] in regional mode, or X Y [Z] for a single coordinate system. Use up to 30 stops.")
    if args.level is not None and not 1 <= args.level <= 65535:
        parser.error("Use a valid character level")
    try:
        if args.regional:
            links, unresolved = cave_network(read_catalog(args.regional), args.server, args.level,
                                             args.without_job_transport, inspect_walk_on=include_walk_on,
                                             replay_walk_on=args.replay_walk_on)
            if args.outdoor_network:
                links += teleport_network(read_catalog(args.outdoor_network), args.server, args.level, args.without_job_transport)
            navmesh = args.client_assets / "navmesh"
            index = navmesh / "object.ifo"
            catalog = ObjectCatalog(args.client_assets, index if index.is_file() else None)
            outdoor = RouteSearch(lambda region: read_section(navmesh, region), catalog, ())
            search = RegionalRouteSearch(outdoor, catalog, lambda region: read_dungeon(catalog, region),
                                         links, incomplete=unresolved)
            start, end, *stops = map(regional_position, points)
        elif args.cave is None:
            links = ()
            if path := args.teleports or args.ferries:
                manifest = read_catalog(path)
                loaded = (teleport_network(manifest, args.server, args.level, args.without_job_transport)
                          if args.teleports else ferry_network(manifest, args.server))
                if not args.walking_only:
                    links = loaded
            navmesh = args.client_assets / "navmesh"
            catalog = ObjectCatalog(args.client_assets, navmesh / "object.ifo")
            search = RouteSearch(lambda region: read_section(navmesh, region), catalog, links)
            start, end, *stops = (WorldPoint.from_world(*point) for point in points)
        else:
            catalog = ObjectCatalog(args.client_assets)
            dungeon = read_dungeon(catalog, args.cave)
            search = CaveRouteSearch(WalkingDungeon(dungeon, catalog))
            start, end, *stops = (WorldPoint.from_cave(dungeon.region, *point) for point in points)
        route = search.find(start, end, stops=stops)
        result = inspect_itinerary(route) if args.inspect_walk_on else worker_result(route, args.preview_walk_on)
    except (OSError, ValueError) as error:
        parser.exit(1, f"{error}\n")
    print(json.dumps(result, ensure_ascii=False, allow_nan=False))


if __name__ == "__main__":
    main()
