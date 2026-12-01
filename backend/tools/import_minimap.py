"""Prepare outdoor tiles from a locally exported client minimap directory."""

import argparse
import hashlib
import io
import json
import re
from pathlib import Path
from tempfile import NamedTemporaryFile

from PIL import Image


TILE_NAME = re.compile(r"([0-9]{1,3})x([0-9]{1,3})\.ddj", re.IGNORECASE)
DDJ_HEADER = b"JMXVDDJ 1000"
MAX_DDJ_BYTES = 2 * 1024 * 1024
MAX_PNG_BYTES = 512 * 1024


def tile_bounds(column, row):
    # The filename row identifies the north edge of the image.
    left = (column - 135) * 192
    top = (row - 91) * 192
    return {"left": left, "bottom": top - 192, "right": left + 192, "top": top}


def png_from_ddj(source):
    with source.open("rb") as stream:
        raw = stream.read(MAX_DDJ_BYTES + 1)
    if len(raw) > MAX_DDJ_BYTES or not raw.startswith(DDJ_HEADER) or raw[20:24] != b"DDS ":
        raise ValueError(f"{source.name}: unsupported minimap texture")
    with Image.open(io.BytesIO(raw[20:]), formats=["DDS"]) as image:
        if image.width != image.height or not 1 <= image.width <= 1024:
            raise ValueError(f"{source.name}: unsupported tile dimensions")
        output = io.BytesIO()
        image.convert("RGBA").save(output, format="PNG", optimize=True)
        png = output.getvalue()
    if len(png) > MAX_PNG_BYTES:
        raise ValueError(f"{source.name}: converted tile exceeds 512 KiB")
    return png


def atomic_write(path, data):
    with NamedTemporaryFile(dir=path.parent, delete=False) as stream:
        temp = Path(stream.name)
        try:
            stream.write(data)
            stream.close()
            temp.replace(path)
        finally:
            temp.unlink(missing_ok=True)


def import_outdoor(server, source, destination):
    if not server.strip() or len(server) > 120 or not server.isprintable():
        raise ValueError("Use the exact server name reported by phBot")
    if not source.is_dir():
        raise ValueError("The extracted minimap source must be a directory")
    destination.mkdir(parents=True, exist_ok=True)
    manifest_path = destination / "manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8")) if manifest_path.exists() else {
        "version": 1, "tiles": [],
    }
    if manifest.get("version") != 1 or not isinstance(manifest.get("tiles"), list):
        raise ValueError("Unsupported terrain manifest")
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
        png = png_from_ddj(source_file)
        digest = hashlib.sha256(png).hexdigest()[:24]
        tile_id = f"outdoor-{column}x{row}-{digest}"
        atomic_write(destination / f"{tile_id}.png", png)
        tiles.append({"server": server, "id": tile_id, "bounds": tile_bounds(column, row)})
    if not tiles:
        raise ValueError("No supported outdoor sections were found")
    manifest["tiles"] = retained + tiles
    atomic_write(manifest_path, (json.dumps(manifest, ensure_ascii=False) + "\n").encode("utf-8"))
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
