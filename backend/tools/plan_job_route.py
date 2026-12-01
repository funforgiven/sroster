"""Calculate a private outdoor phBot preview for walking or native ferry routes."""

import argparse
import json
from pathlib import Path

from import_job_ferries import FERRY_CODE, MAX_NATIVE_ID, native_id
from route_objects import ObjectCatalog
from route_search import FERRY_WAIT_MS, Ferry, RouteSearch, WorldPoint
from route_terrain import read_section


def manifest_point(raw):
    if not isinstance(raw, dict) or set(raw) != {"region", "x", "y", "z"}:
        raise ValueError("Invalid ferry position")
    if raw["z"] is None:
        raise ValueError("Ferry positions require native heights")
    point = WorldPoint.from_world(raw["x"], raw["y"], raw["z"])
    if type(raw["region"]) is not int or point.region != raw["region"]:
        raise ValueError("Ferry position is outside its native region")
    return point


def ferry_network(raw, server):
    if (not isinstance(raw, dict) or type(raw.get("version")) is not int or raw["version"] != 1
            or raw.get("locale") != "vSRO" or raw.get("server") != server):
        raise ValueError("Use a matching vSRO ferry catalog for the exact server")
    stations, links = raw.get("stations"), raw.get("links")
    if not isinstance(stations, list) or not isinstance(links, list) or len(stations) > 256 or not links or len(links) > 256:
        raise ValueError("Invalid directed ferry network")
    known, codes = {}, set()
    for station in stations:
        if not isinstance(station, dict):
            raise ValueError("Invalid ferry station")
        native, code, name = (station.get(field) for field in ("id", "code", "name"))
        if (not native_id(native) or native in known or not isinstance(code, str) or len(code) > 120
                or not FERRY_CODE.fullmatch(code) or code in codes
                or not isinstance(name, str) or len(name) > 120 or not name.strip() or not name.isprintable()):
            raise ValueError("Invalid or duplicate native ferry station")
        board, arrival = (manifest_point(station.get(field)) for field in ("boarding", "arrival"))
        known[native] = (board, arrival, code, name)
        codes.add(code)
    fares = {}
    for link in links:
        if not isinstance(link, dict):
            raise ValueError("Invalid ferry link")
        source, target, gold = (link.get(field) for field in ("source", "destination", "gold"))
        if (not native_id(source) or not native_id(target) or source not in known or target not in known
                or source == target or (source, target) in fares
                or type(gold) is not int or not 0 <= gold <= MAX_NATIVE_ID):
            raise ValueError("Invalid or duplicate directed ferry link")
        fares[source, target] = gold
    return tuple(
        Ferry(known[source][0], known[target][1], known[source][2], known[target][2],
              known[source][3], known[target][3], gold, fares.get((target, source)))
        for (source, target), gold in fares.items()
    )


def walk_line(site):
    return "walk," + ",".join(f"{value:.4f}" for value in site.point.world())


def preview(route):
    if route.status != "ready":
        return {"status": route.status, "script": None}
    lines = [walk_line(route.start)]
    fares = []
    for site, ferry in route.steps:
        if ferry is not None:
            lines.extend([f"wait,{FERRY_WAIT_MS}", f"teleport,{ferry.source_code},{ferry.destination_code}", f"wait,{FERRY_WAIT_MS}"])
            fare = {"gold": ferry.gold, "source_name": ferry.source_name, "destination_name": ferry.destination_name}
            if ferry.reverse_gold is not None:
                fare["reverse_gold"] = ferry.reverse_gold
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
    parser.add_argument("--server", required=True, help="Exact server name in the ferry manifest")
    parser.add_argument("--ferries", required=True, type=Path, help="Private output from import_job_ferries.py")
    parser.add_argument("--walking-only", action="store_true", help="Exclude ferry crossings")
    parser.add_argument("--start", required=True, type=float, nargs="+", metavar="COORD", help="Start X Y and optional Z")
    parser.add_argument("--stop", action="append", default=[], type=float, nargs="+", metavar="COORD",
                        help="An ordered intermediate point with X Y and optional Z")
    parser.add_argument("--end", required=True, type=float, nargs="+", metavar="COORD", help="Destination X Y and optional Z")
    args = parser.parse_args()
    if len(args.stop) > 30 or any(len(p) not in (2, 3) for p in (args.start, *args.stop, args.end)):
        parser.error("Use X Y and an optional height for the start, destination and up to 30 ordered stops")
    try:
        with args.ferries.open("rb") as stream:
            raw = stream.read(1024 * 1024 + 1)
        if len(raw) > 1024 * 1024:
            raise ValueError("Ferry manifest exceeds its maximum size")
        ferries = () if args.walking_only else ferry_network(json.loads(raw), args.server)
        navmesh = args.client_assets / "navmesh"
        catalog = ObjectCatalog(args.client_assets, navmesh / "object.ifo")
        search = RouteSearch(lambda region: read_section(navmesh, region), catalog, ferries)
        start, end = (WorldPoint.from_world(*point) for point in (args.start, args.end))
        stops = tuple(WorldPoint.from_world(*point) for point in args.stop)
        result = preview(search.find(start, end, stops=stops))
    except (OSError, ValueError) as error:
        parser.exit(1, f"{error}\n")
    print(json.dumps(result, ensure_ascii=False, allow_nan=False))


if __name__ == "__main__":
    main()
