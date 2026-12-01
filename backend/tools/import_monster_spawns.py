"""Prepare a server-qualified spawn catalog from an authorized vSRO nest export."""

import argparse
from contextlib import closing
import csv
import json
from pathlib import Path
import sqlite3

from client_textures import atomic_write
from import_cave_teleports import read_caves, regional_point
from import_job_ferries import native_id


FIELDS = ("dwNestID", "dwObjID", "CodeName128", "nRegionDBID", "fLocalPosX", "fLocalPosY", "fLocalPosZ")
MAX_ROWS = 100_000
MAX_MANIFEST_BYTES = 32 * 1024 * 1024


def import_monster_spawns(server, catalog, source, destination, cave_manifest=None):
    if not server or server != server.strip() or len(server) > 120 or not server.isprintable():
        raise ValueError("Use the exact server name reported by phBot")
    if source.stat().st_size > MAX_MANIFEST_BYTES:
        raise ValueError("Spawn export exceeds 32 MiB")
    caves = read_caves(cave_manifest, server) if cave_manifest is not None else {}
    models = {}
    spawns = {}
    with closing(sqlite3.connect(catalog.resolve(strict=True).as_uri() + "?mode=ro", uri=True)) as db, \
            source.open(encoding="utf-8-sig", newline="") as stream:
        db.execute("BEGIN")
        rows = csv.reader(stream, strict=True)
        if tuple(next(rows, [])) != FIELDS:
            raise ValueError("Use the documented vSRO nest export columns")
        for number, row in enumerate(rows, start=2):
            if number > MAX_ROWS + 1 or len(row) != len(FIELDS):
                raise ValueError(f"Invalid spawn export row {number}")
            nest, model = int(row[0]), int(row[1])
            code = row[2]
            if not native_id(nest) or not native_id(model) or nest in spawns or not code.startswith("MOB_"):
                raise ValueError(f"Invalid monster or duplicate nest in row {number}")
            if model not in models:
                matches = db.execute("SELECT servername,name,level FROM monsters WHERE id=? LIMIT 2", (model,)).fetchall()
                if len(matches) != 1:
                    raise ValueError(f"Model {model} is unavailable in the matching phBot catalog")
                models[model] = matches[0]
            phbot_code, name, level = models[model]
            if (phbot_code != code or not isinstance(name, str) or not name.strip()
                    or len(name) > 120 or not name.isprintable() or type(level) is not int or not 1 <= level <= 255):
                raise ValueError(f"Native model {model} disagrees with the matching phBot catalog")
            point = regional_point(*row[3:], caves=caves)
            if point is None:
                raise ValueError(f"Invalid position or unqualified cave in spawn row {number}")
            spawns[nest] = {"id": nest, "model": model, "name": name, "level": level, **point}
    manifest = {"version": 1, "locale": "vSRO", "server": server, "spawns": [spawns[nest] for nest in sorted(spawns)]}
    encoded = (json.dumps(manifest, ensure_ascii=False, allow_nan=False) + "\n").encode("utf-8")
    if len(encoded) > MAX_MANIFEST_BYTES:
        raise ValueError("Spawn catalog exceeds 32 MiB")
    destination.parent.mkdir(parents=True, exist_ok=True)
    atomic_write(destination, encoded)
    return len(spawns)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--server", required=True)
    parser.add_argument("--catalog", type=Path, required=True, help="Matching phBot Data .db3 file")
    parser.add_argument("--source", type=Path, required=True, help="UTF-8 CSV of qualified native spawn rows")
    parser.add_argument("--caves", type=Path, help="Matching cave manifest for any indoor spawns")
    parser.add_argument("--destination", type=Path, required=True, help="Private output JSON file")
    args = parser.parse_args()
    try:
        count = import_monster_spawns(args.server, args.catalog, args.source, args.destination, args.caves)
    except (OSError, ValueError, sqlite3.Error, csv.Error) as error:
        parser.exit(1, f"{error}\n")
    print(f"Prepared {count} native spawn locations for {args.server}.")


if __name__ == "__main__":
    main()
