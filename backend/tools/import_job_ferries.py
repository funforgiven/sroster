"""Prepare a server-scoped vSRO ferry network from matching local game data."""

import argparse
from contextlib import closing
import json
import math
from pathlib import Path
import re
import sqlite3

from client_textures import atomic_write


FERRY_CODE = re.compile(r"GATE_NPC_(?:[A-Z0-9]+_)+FERRY[0-9]*")
MAX_NATIVE_ID = 2**32 - 1
OVERWORLD = 1


def native_rows(path, width):
    # The Legion client exports UTF-16 TSV with an optional final tab.
    with path.open(encoding="utf-16") as stream:
        for number, line in enumerate(stream, start=1):
            if not line.strip() or line.lstrip().startswith("//"):
                continue
            fields = line.rstrip("\r\n").removesuffix("\t").split("\t")
            if len(fields) != width:
                raise ValueError(f"{path.name}:{number}: unsupported vSRO row width")
            yield [field.strip() for field in fields]


def native_id(value):
    return type(value) is int and 1 <= value <= MAX_NATIVE_ID


def world_point(region, x, z, y):
    if (type(region) is not int or not 1 <= region < 0x8000
            or not all(math.isfinite(value) and 0 <= value < 1920 for value in (x, y))
            or not math.isfinite(z) or abs(z) > 1_000_000):
        raise ValueError("Ferry point is outside its native outdoor section")
    # Client records and npcpos use section-local X, height, Y in tenths.
    return {
        "region": region,
        "x": ((region & 255) - 135) * 192 + x / 10,
        "y": ((region >> 8) - 92) * 192 + y / 10,
        "z": z / 10,
    }


def ferry_destinations(path):
    destinations = {}
    for fields in native_rows(path, 13):
        service, raw_id, code, raw_model, _zone, region, x, z, y, _radius, _resurrect, _return, world = fields
        if int(service) != 1 or not FERRY_CODE.fullmatch(code) or int(world) != OVERWORLD:
            continue
        gate, model = int(raw_id), int(raw_model)
        if not native_id(gate) or not native_id(model) or gate in destinations:
            raise ValueError(f"{path.name}: invalid or duplicate ferry ID {gate}")
        destinations[gate] = {
            "id": gate, "model": model, "code": code,
            "arrival": world_point(int(region), float(x), float(z), float(y)),
        }
    return destinations


def ferry_links(path, stations):
    links = {}
    for service, raw_source, raw_target, raw_gold, *conditions in native_rows(path, 22):
        if int(service) != 1:
            continue
        pair = (int(raw_source), int(raw_target))
        if pair[0] not in stations or pair[1] not in stations or pair[0] == pair[1]:
            continue
        if pair in links:
            raise ValueError(f"{path.name}: duplicate directed ferry {pair}")
        gold = int(raw_gold)
        if not 0 <= gold <= MAX_NATIVE_ID:
            raise ValueError(f"{path.name}: invalid fare for ferry {pair}")
        # Bind, runtime, check result, and five restriction/operand triples.
        # The observed Legion ferries have zero in every field.
        links[pair] = gold if all(value == "0" for value in conditions) else None
    return {pair: gold for pair, gold in links.items() if gold is not None}


def equal_xy(point, x, y):
    return all(type(value) in (int, float) and math.isclose(point[axis], value, rel_tol=0, abs_tol=0.01)
               for axis, value in (("x", x), ("y", y)))


def catalog_station(db, station):
    gate = station["id"]
    rows = db.execute(
        "SELECT DISTINCT t.model,t.servername,t.name,t.region,t.spawn_x,t.spawn_y,"
        "t.pos_x,t.pos_y,n.region,n.x,n.z,n.y FROM teleport t "
        "LEFT JOIN npcpos n ON n.id=t.model AND n.region=t.region "
        "WHERE t.id=? LIMIT 2",
        (gate,),
    ).fetchall()
    error = f"Client and phBot catalog disagree on ferry station {gate}"
    if len(rows) != 1:
        raise ValueError(error)
    model, code, name, region, sx, sy, px, py, npc_region, nx, nz, ny = rows[0]
    arrival = station["arrival"]
    if (model != station["model"] or code != station["code"] or region != arrival["region"]
            or not equal_xy(arrival, sx, sy)
            or not isinstance(name, str) or not name.strip() or len(name) > 120 or not name.isprintable()
            or not all(type(value) in (int, float) for value in (nx, nz, ny))):
        raise ValueError(error)
    boarding = world_point(npc_region, nx, nz, ny)
    if not equal_xy(boarding, px, py):
        raise ValueError(error)
    return {**station, "name": name, "boarding": boarding}


def import_job_ferries(server, catalog, source, destination):
    if not server or server != server.strip() or len(server) > 120 or not server.isprintable():
        raise ValueError("Use the exact server name reported by phBot")
    native = ferry_destinations(source / "teleportdata.txt")
    links = ferry_links(source / "teleportlink.txt", native)
    if not links:
        raise ValueError("No supported ferry links were found")
    ids = sorted({gate for pair in links for gate in pair})
    with closing(sqlite3.connect(catalog.resolve(strict=True).as_uri() + "?mode=ro", uri=True)) as db:
        db.execute("BEGIN")
        stations = [catalog_station(db, native[gate]) for gate in ids]
        for (gate, target), gold in sorted(links.items()):
            fares = db.execute(
                "SELECT DISTINCT gold,level FROM teleport WHERE id=? AND destination=? LIMIT 2", (gate, target),
            ).fetchall()
            if fares != [(gold, 0)]:
                raise ValueError(f"Client and phBot catalog disagree on directed ferry {gate} → {target}")
    manifest = {
        "version": 1,
        "server": server,
        "locale": "vSRO",
        "stations": stations,
        "links": [
            {"source": gate, "destination": target, "gold": gold}
            for (gate, target), gold in sorted(links.items())
        ],
    }
    destination.parent.mkdir(parents=True, exist_ok=True)
    atomic_write(destination, (json.dumps(manifest, ensure_ascii=False, allow_nan=False) + "\n").encode("utf-8"))
    return len(stations), len(links)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--server", required=True, help="Exact server name reported by phBot")
    parser.add_argument("--catalog", required=True, type=Path, help="Matching phBot Data .db3 file")
    parser.add_argument("--source", required=True, type=Path, help="Exported Media server_dep/silkroad/textdata directory")
    parser.add_argument("--destination", required=True, type=Path, help="Private output JSON file")
    args = parser.parse_args()
    try:
        stations, links = import_job_ferries(args.server, args.catalog, args.source, args.destination)
    except (OSError, ValueError, sqlite3.Error) as error:
        parser.exit(1, f"{error}\n")
    print(f"Prepared {stations} ferry stations and {links} directed links for {args.server}.")


if __name__ == "__main__":
    main()
