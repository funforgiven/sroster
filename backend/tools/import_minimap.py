"""Prepare outdoor tiles from a locally exported client minimap directory."""

import argparse
import hashlib
import json
import re
from pathlib import Path

from client_textures import atomic_write, png_from_ddj


TILE_NAME = re.compile(r"([0-9]{1,3})x([0-9]{1,3})\.ddj", re.IGNORECASE)
MAX_PNG_BYTES = 512 * 1024


def tile_bounds(column, row, *, origin=(135, 92), offset=(0, 0)):
    # The filename row identifies the north edge of the image.
    left = offset[0] + (column - origin[0]) * 192
    top = offset[1] + (row - origin[1] + 1) * 192
    return {"left": left, "bottom": top - 192, "right": left + 192, "top": top}


def manifest_for(server, destination):
    if not server.strip() or len(server) > 120 or not server.isprintable():
        raise ValueError("Use the exact server name reported by phBot")
    destination.mkdir(parents=True, exist_ok=True)
    manifest_path = destination / "manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8")) if manifest_path.exists() else {
        "version": 1, "tiles": [],
    }
    if manifest.get("version") != 1 or not isinstance(manifest.get("tiles"), list):
        raise ValueError("Unsupported terrain manifest")
    return manifest_path, manifest


def publish_tile(source, destination, prefix):
    png = png_from_ddj(source, max_edge=1024, max_bytes=MAX_PNG_BYTES, square=True)
    digest = hashlib.sha256(png).hexdigest()[:24]
    tile_id = f"{prefix}-{digest}"
    atomic_write(destination / f"{tile_id}.png", png)
    return tile_id


def publish_manifest(path, manifest):
    atomic_write(path, (json.dumps(manifest, ensure_ascii=False) + "\n").encode("utf-8"))


def import_outdoor(server, source, destination):
    if not source.is_dir():
        raise ValueError("The extracted minimap source must be a directory")
    manifest_path, manifest = manifest_for(server, destination)
    retained = [tile for tile in manifest["tiles"]
                if tile["server"] != server or tile.get("region") is not None]
    tiles = []
    seen = set()
    for source_file in sorted(source.iterdir()):
        match = TILE_NAME.fullmatch(source_file.name)
        if not match or not source_file.is_file():
            continue
        column, row = map(int, match.groups())
        if column > 255 or row > 127 or (column, row) == (0, 0):
            continue
        if (column, row) in seen:
            raise ValueError(f"{source_file.name}: duplicate outdoor section")
        seen.add((column, row))
        tile_id = publish_tile(source_file, destination, f"outdoor-{column}x{row}")
        tiles.append({"server": server, "id": tile_id, "bounds": tile_bounds(column, row)})
    if not tiles:
        raise ValueError("No supported outdoor sections were found")
    manifest["tiles"] = retained + tiles
    publish_manifest(manifest_path, manifest)
    return len(tiles)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--server", required=True, help="Exact server name reported by phBot")
    parser.add_argument("--source", required=True, type=Path, help="Local export of Media/minimap")
    parser.add_argument("--destination", required=True, type=Path, help="SROSTER_MAP_ASSETS directory")
    args = parser.parse_args()
    try:
        count = import_outdoor(args.server, args.source, args.destination)
    except (OSError, ValueError, KeyError, TypeError) as error:
        parser.exit(1, f"{error}\n")
    print(f"Prepared {count} outdoor minimap tiles for {args.server}.")


if __name__ == "__main__":
    main()
