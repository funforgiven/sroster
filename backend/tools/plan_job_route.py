"""Calculate a private outdoor phBot preview using the selected route policy."""

import argparse
import json
from pathlib import Path

from import_job_ferries import FERRY_CODE, MAX_NATIVE_ID, native_id
from import_outdoor_teleports import GATE_CODE
from route_cave_search import CaveRouteSearch
from route_cave_walk import WalkingDungeon
from route_dungeon import CAVE_BIT, read_dungeon
from route_objects import ObjectCatalog
from route_search import TELEPORT_WAIT_MS, RouteSearch, Teleport, WorldPoint
from route_terrain import read_section


def manifest_point(raw):
    if not isinstance(raw, dict) or set(raw) != {"region", "x", "y", "z"}:
        raise ValueError("Invalid teleport position")
    if raw["z"] is None:
        raise ValueError("Teleport positions require native heights")
    point = WorldPoint.from_world(raw["x"], raw["y"], raw["z"])
    if type(raw["region"]) is not int or point.region != raw["region"]:
        raise ValueError("Teleport position is outside its native region")
    return point


def ferry_network(raw, server):
    return native_network(raw, server, False, None, None)


def teleport_network(raw, server, level, without_transport):
    return native_network(raw, server, True, level, without_transport)


def native_network(raw, server, outdoor, level, without_transport):
    kind = "outdoor_teleports" if outdoor else None
    if (not isinstance(raw, dict) or type(raw.get("version")) is not int or raw["version"] != 1
            or raw.get("kind") != kind or raw.get("locale") != "vSRO" or raw.get("server") != server):
        raise ValueError("Use a matching vSRO teleport catalog for the exact server")
    stations, links = raw.get("stations"), raw.get("links")
    if not isinstance(stations, list) or not isinstance(links, list) or len(stations) > 256 or not links or len(links) > 256:
        raise ValueError("Invalid directed teleport network")
    code_format = GATE_CODE if outdoor else FERRY_CODE
    known, codes = {}, set()
    for station in stations:
        if not isinstance(station, dict):
            raise ValueError("Invalid teleport station")
        native, code, name = (station.get(field) for field in ("id", "code", "name"))
        if (not native_id(native) or native in known or not isinstance(code, str) or len(code) > 120
                or not code_format.fullmatch(code) or code in codes
                or not isinstance(name, str) or len(name) > 120 or not name.strip() or not name.isprintable()):
            raise ValueError("Invalid or duplicate native teleport station")
        board = manifest_point(station.get("boarding")) if "boarding" in station or not outdoor else None
        arrival = manifest_point(station.get("arrival"))
        known[native] = (board, arrival, code, name)
        codes.add(code)
    fares, seen = {}, set()
    for link in links:
        if not isinstance(link, dict):
            raise ValueError("Invalid teleport link")
        source, target, gold = (link.get(field) for field in ("source", "destination", "gold"))
        if (not native_id(source) or not native_id(target) or source not in known or target not in known
                or source == target or (source, target) in seen or known[source][0] is None
                or type(gold) is not int or not 0 <= gold <= MAX_NATIVE_ID):
            raise ValueError("Invalid or duplicate directed teleport link")
        seen.add((source, target))
        if not outdoor or link_allowed(link, level, without_transport):
            fares[source, target] = gold
    return tuple(
        Teleport(known[source][0], known[target][1], known[source][2], known[target][2],
                 known[source][3], known[target][3], gold, fares.get((target, source)))
        for (source, target), gold in fares.items()
    )


def link_allowed(link, level, without_transport):
    needs_no_transport = link.get("without_job_transport")
    if type(needs_no_transport) is not bool:
        raise ValueError("Outdoor link lacks a known transport restriction")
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


def walk_line(site):
    point = site.point
    prefix = f"walk,{point.region}," if point.region >= CAVE_BIT else "walk,"
    return prefix + ",".join(f"{value:.4f}" for value in point.world())


def preview(route):
    if route.status != "ready":
        return {"status": route.status, "script": None}
    lines = [walk_line(route.start)]
    fares = []
    for site, link in route.steps:
        if link is not None:
            lines.extend([f"wait,{TELEPORT_WAIT_MS}", f"teleport,{link.source_code},{link.destination_code}", f"wait,{TELEPORT_WAIT_MS}"])
            fare = {"gold": link.gold, "source_name": link.source_name, "destination_name": link.destination_name}
            if link.reverse_gold is not None:
                fare["reverse_gold"] = link.reverse_gold
            fares.append(fare)
        waypoint = walk_line(site)
        if waypoint != lines[-1]:
            lines.append(waypoint)
    script = "\n".join(lines)
    if len(lines) > 1024 or len(script.encode("utf-8")) > 64 * 1024:
        return {"status": "unavailable", "script": None}
    return {"status": "ready", "script": script, "teleport_fares": fares}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--client-assets", required=True, type=Path, help="Authorized Data.pk2 export root")
    parser.add_argument("--server", required=True, help="Exact server name in the teleport manifest")
    topology = parser.add_mutually_exclusive_group()
    topology.add_argument("--ferries", type=Path, help="Private output from import_job_ferries.py")
    topology.add_argument("--teleports", type=Path, help="Private output from import_outdoor_teleports.py")
    topology.add_argument("--cave", type=lambda value: int(value, 0), help="Exact native cave region")
    parser.add_argument("--walking-only", action="store_true", help="Exclude teleport crossings")
    parser.add_argument("--level", type=int)
    parser.add_argument("--without-job-transport", action="store_true")
    parser.add_argument("--start", required=True, type=float, nargs="+", metavar="COORD", help="Start X Y and optional Z")
    parser.add_argument("--stop", action="append", default=[], type=float, nargs="+", metavar="COORD",
                        help="An ordered intermediate point with X Y and optional Z")
    parser.add_argument("--end", required=True, type=float, nargs="+", metavar="COORD", help="Destination X Y and optional Z")
    args = parser.parse_args()
    if (not (args.walking_only or args.ferries or args.teleports or args.cave is not None)
            or args.walking_only and (args.teleports or args.cave is not None)):
        parser.error("Choose walking, ferries, outdoor teleports or a cave region")
    if len(args.stop) > 30 or any(len(p) not in (2, 3) for p in (args.start, *args.stop, args.end)):
        parser.error("Use X Y and an optional height for the start, destination and up to 30 ordered stops")
    if args.level is not None and not 1 <= args.level <= 65535:
        parser.error("Use a valid character level")
    try:
        links = ()
        if path := args.teleports or args.ferries:
            with path.open("rb") as stream:
                raw = stream.read(1024 * 1024 + 1)
            if len(raw) > 1024 * 1024:
                raise ValueError("Teleport manifest exceeds its maximum size")
            parsed = json.loads(raw)
            loaded = (teleport_network(parsed, args.server, args.level, args.without_job_transport)
                      if args.teleports else ferry_network(parsed, args.server))
            if not args.walking_only:
                links = loaded
        if args.cave is None:
            navmesh = args.client_assets / "navmesh"
            catalog = ObjectCatalog(args.client_assets, navmesh / "object.ifo")
            search = RouteSearch(lambda region: read_section(navmesh, region), catalog, links)
            start, end, *stops = (WorldPoint.from_world(*point) for point in (args.start, args.end, *args.stop))
        else:
            catalog = ObjectCatalog(args.client_assets)
            dungeon = read_dungeon(catalog, args.cave)
            search = CaveRouteSearch(WalkingDungeon(dungeon, catalog))
            start, end, *stops = (WorldPoint.from_cave(dungeon.region, *point)
                                  for point in (args.start, args.end, *args.stop))
        result = preview(search.find(start, end, stops=stops))
    except (OSError, ValueError) as error:
        parser.exit(1, f"{error}\n")
    print(json.dumps(result, ensure_ascii=False, allow_nan=False))


if __name__ == "__main__":
    main()
