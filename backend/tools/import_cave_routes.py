"""Qualify route-capable cave regions from a matching private Data.pk2 export."""

import argparse
import json
from pathlib import Path, PurePosixPath

from client_textures import atomic_write
from route_cave_walk import WalkingDungeon
from route_dungeon import MAX_DUNGEON_BYTES, decode_dungeon, dungeon_paths
from route_objects import ObjectCatalog, bounded_read


def import_cave_routes(server, source, destination):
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
    destination.parent.mkdir(parents=True, exist_ok=True)
    atomic_write(destination, (json.dumps(manifest, ensure_ascii=False) + "\n").encode("utf-8"))
    return len(regions), len(paths) - len(regions)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--server", required=True)
    parser.add_argument("--source", required=True, type=Path, help="Matching private Data.pk2 export")
    parser.add_argument("--destination", required=True, type=Path, help="Private output JSON file")
    args = parser.parse_args()
    try:
        ready, skipped = import_cave_routes(args.server, args.source, args.destination)
    except (OSError, ValueError) as error:
        parser.exit(1, f"{error}\n")
    print(f"Prepared {ready} cave regions for {args.server}. Skipped {skipped} enabled slots without matched geometry.")


if __name__ == "__main__":
    main()
