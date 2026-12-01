"""Qualify route-capable cave regions from a matching private Data.pk2 export."""

import argparse
from collections import defaultdict
from contextlib import closing
import json
from pathlib import Path, PurePosixPath
import sqlite3

from client_textures import atomic_write
from route_cave_walk import WalkingDungeon
from route_dungeon import CAVE_BIT, MAX_DUNGEON_BYTES, cave_region, decode_dungeon, dungeon_paths
from route_objects import ObjectCatalog, bounded_read


def cave_labels(path, regions):
    names = defaultdict(set)
    with closing(sqlite3.connect(path.resolve(strict=True).as_uri() + "?mode=ro", uri=True)) as db:
        if not {"id", "name"}.issubset(column[1] for column in db.execute("PRAGMA table_info(zones)")):
            return []
        rows = db.execute(
            """SELECT id,name FROM zones WHERE typeof(id)='integer'
            AND (id BETWEEN ?1 AND -1 OR id BETWEEN ?2 AND ?3)""",
            (-CAVE_BIT, CAVE_BIT, 2 * CAVE_BIT - 1),
        )
        for native, raw_name in rows:
            region = cave_region(native)
            if region not in regions or not isinstance(raw_name, str):
                continue
            name = raw_name.strip()
            if 0 < len(name) <= 120 and name.isprintable():
                names[region].add(name)
    return [{"region": region, "name": next(iter(choices))}
            for region, choices in sorted(names.items()) if len(choices) == 1]


def import_cave_routes(server, source, destination, *, phbot_catalog=None):
    if not server or server != server.strip() or len(server) > 120 or not server.isprintable():
        raise ValueError("Use the exact server name reported by phBot")
    catalog = ObjectCatalog(source)
    paths = dungeon_paths(catalog.asset_path(PurePosixPath("dungeon/dungeoninfo.txt")))
    regions = []
    for region, resource in sorted(paths.items()):
        try:
            definition = decode_dungeon(bounded_read(catalog.asset_path(resource), MAX_DUNGEON_BYTES), region)
            if WalkingDungeon(definition, catalog).objects:
                regions.append(region)
        except (OSError, ValueError):
            # An incomplete export may qualify other dungeons independently.
            continue
    if not regions:
        raise ValueError("No enabled cave has matching walkable geometry")
    manifest = {"version": 1, "server": server, "locale": "vSRO", "regions": regions}
    if phbot_catalog is not None:
        manifest["labels"] = cave_labels(phbot_catalog, set(regions))
    destination.parent.mkdir(parents=True, exist_ok=True)
    atomic_write(destination, (json.dumps(manifest, ensure_ascii=False) + "\n").encode("utf-8"))
    return len(regions), len(paths) - len(regions)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--server", required=True)
    parser.add_argument("--source", required=True, type=Path, help="Matching private Data.pk2 export")
    parser.add_argument("--catalog", type=Path, help="Matching private phBot Data database for cave names")
    parser.add_argument("--destination", required=True, type=Path, help="Private output JSON file")
    args = parser.parse_args()
    try:
        ready, skipped = import_cave_routes(args.server, args.source, args.destination, phbot_catalog=args.catalog)
    except (OSError, ValueError, sqlite3.Error) as error:
        parser.exit(1, f"{error}\n")
    print(f"Prepared {ready} cave regions for {args.server}. Skipped {skipped} enabled slots without matched geometry.")


if __name__ == "__main__":
    main()
