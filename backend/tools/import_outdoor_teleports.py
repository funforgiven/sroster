"""Import the supported vSRO outdoor teleport graph from matching client and phBot data."""

import argparse
from collections import defaultdict
from contextlib import closing
import json
from pathlib import Path
import re
import sqlite3

from client_textures import atomic_write
from import_job_ferries import MAX_NATIVE_ID, OVERWORLD, equal_xy, native_id, native_rows, world_point


GATE_CODE = re.compile(r"GATE_[A-Z0-9]+(?:_[A-Z0-9]+)*")


def outdoor_point(region, x, z, y):
    try:
        return world_point(int(region), float(x), float(z), float(y))
    except (TypeError, ValueError):
        return None


def client_destinations(path, point_at=outdoor_point):
    destinations = {}
    for row in native_rows(path, 13):
        service, raw_id, code, raw_model, _zone, region, x, z, y, _radius, _resurrect, _return, world = row
        if int(service) != 1 or int(world) != OVERWORLD:
            continue
        gate, model = int(raw_id), int(raw_model)
        if not native_id(gate) or gate in destinations:
            raise ValueError(f"{path.name}: invalid or duplicate teleport ID {gate}")
        point = point_at(region, x, z, y)
        destinations[gate] = (model, code, point)
    return destinations


def client_buildings(path, point_at=outdoor_point):
    result = defaultdict(list)
    for row in native_rows(path, 58):
        if int(row[0]) != 1:
            continue
        # Native _RefObjCommon placement. Offsets X, height, Y are in columns
        # 43–45, and column 41 is the placement region.
        point = point_at(row[41], *row[43:46])
        if point is not None:
            result[int(row[1])].append(point)
    return result


def native_requirements(raw):
    # The three leading fields are bind, runtime and result flags. Then come
    # five triples of restriction code and two operands.
    if raw[:3] != ["0", "0", "0"]:
        return None
    try:
        conditions = list(map(int, raw[3:]))
    except ValueError:
        return None
    requires = {"without_job_transport": False}
    for code, first, second in zip(conditions[::3], conditions[1::3], conditions[2::3]):
        if (code, first, second) == (0, 0, 0):
            continue
        if code == 1 and "level" not in requires and 0 <= first <= second <= 65535:
            requires["level"] = {"minimum": first, "maximum": second}
        elif (code, first, second) == (2, 0, 0) and not requires["without_job_transport"]:
            requires["without_job_transport"] = True
        else:
            return None
    return requires


def catalog_stations(db, native, buildings, *, point_at=outdoor_point, code_pattern=GATE_CODE, region_id=lambda value: value):
    npcs = defaultdict(list)
    for model, region, x, z, y in db.execute("SELECT id,region,x,z,y FROM npcpos"):
        if (point := point_at(region, x, z, y)) is not None:
            npcs[model].append(point)
    result = {}
    for gate, (model, code, arrival) in native.items():
        if arrival is None or len(code) > 120 or not code_pattern.fullmatch(code):
            continue
        rows = db.execute(
            "SELECT DISTINCT model,servername,name,region,spawn_x,spawn_y,pos_x,pos_y "
            "FROM teleport WHERE id=? LIMIT 2", (gate,),
        ).fetchall()
        if len(rows) != 1:
            continue
        observed_model, observed_code, name, region, sx, sy, bx, by = rows[0]
        if (observed_model != model or observed_code != code or region_id(region) != arrival["region"]
                or not equal_xy(arrival, sx, sy)
                or not isinstance(name, str) or not name.strip() or not name.isprintable() or len(name) > 120):
            continue
        # Boarding can be in a different region than arrival. phBot's
        # teleport.region describes its arrival, so match boarding by XY.
        exact = {
            (point["region"], point["x"], point["y"], point["z"]): point
            for point in (*buildings.get(model, ()), *npcs.get(model, ())) if equal_xy(point, bx, by)
        }
        result[gate] = {"id": gate, "model": model, "code": code, "name": name, "arrival": arrival}
        if len(exact) == 1:
            result[gate]["boarding"] = next(iter(exact.values()))
    return result


def qualified_links(db, path, stations, include=None):
    links = []
    seen = set()
    for service, raw_source, raw_target, raw_gold, *conditions in native_rows(path, 22):
        if int(service) != 1:
            continue
        gate, target = int(raw_source), int(raw_target)
        origin, destination = stations.get(gate), stations.get(target)
        if (not origin or not destination or not origin.keys() & {"boarding", "crossings"}
                or "arrival" not in destination or target == gate):
            continue
        if include is not None and not include(origin, destination):
            continue
        if (gate, target) in seen:
            raise ValueError(f"{path.name}: duplicate enabled teleport link {gate} → {target}")
        seen.add((gate, target))
        requirements = native_requirements(conditions)
        if requirements is None:
            continue
        gold = int(raw_gold)
        quotes = db.execute(
            "SELECT DISTINCT gold FROM teleport WHERE id=? AND destination=? LIMIT 2", (gate, target),
        ).fetchall()
        if not 0 <= gold <= MAX_NATIVE_ID or quotes != [(gold,)]:
            raise ValueError(f"Client and phBot disagree on the fare for teleport {gate} → {target}")
        links.append({"source": gate, "destination": target, "gold": gold, **requirements})
    return sorted(links, key=lambda row: (row["source"], row["destination"]))


def import_outdoor_teleports(server, catalog, source, destination):
    if not server or server != server.strip() or len(server) > 120 or not server.isprintable():
        raise ValueError("Use the exact server name reported by phBot")
    native = client_destinations(source / "teleportdata.txt")
    buildings = client_buildings(source / "teleportbuilding.txt")
    with closing(sqlite3.connect(catalog.resolve(strict=True).as_uri() + "?mode=ro", uri=True)) as db:
        db.execute("BEGIN")
        stations = catalog_stations(db, native, buildings)
        links = qualified_links(db, source / "teleportlink.txt", stations)
    if not links:
        raise ValueError("No supported outdoor teleport links were found")
    used = sorted({link[key] for link in links for key in ("source", "destination")})
    if len(used) > 256 or len(links) > 256:
        raise ValueError("Native teleport network exceeds the supported size")
    manifest = {
        "version": 1, "locale": "vSRO", "server": server, "kind": "outdoor_teleports",
        "stations": [stations[gate] for gate in used], "links": links,
    }
    destination.parent.mkdir(parents=True, exist_ok=True)
    atomic_write(destination, (json.dumps(manifest, ensure_ascii=False, allow_nan=False) + "\n").encode("utf-8"))
    return len(used), len(links)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--server", required=True)
    parser.add_argument("--catalog", required=True, type=Path, help="Matching phBot Data .db3 file")
    parser.add_argument("--source", required=True, type=Path, help="Client export of Media server_dep/silkroad/textdata")
    parser.add_argument("--destination", required=True, type=Path, help="Private output JSON file")
    args = parser.parse_args()
    try:
        nodes, links = import_outdoor_teleports(args.server, args.catalog, args.source, args.destination)
    except (OSError, ValueError, sqlite3.Error) as error:
        parser.exit(1, f"{error}\n")
    print(f"Prepared {nodes} outdoor teleport stations and {links} directed links for {args.server}.")


if __name__ == "__main__":
    main()
