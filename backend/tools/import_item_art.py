"""Prepare item PNG assets from a phBot Data catalog and exported client textures."""

import argparse
import hashlib
import json
from pathlib import Path
import sqlite3

from client_textures import atomic_write, png_from_ddj


def texture_paths(source):
    paths = {}
    ambiguous = set()
    for path in source.rglob("*"):
        if path.suffix.lower() != ".ddj" or not path.is_file():
            continue
        name = path.relative_to(source).as_posix().casefold()
        if name in paths:
            del paths[name]
            ambiguous.add(name)
        elif name not in ambiguous and path.resolve().is_relative_to(source):
            paths[name] = path
    return paths


def label(text):
    return isinstance(text, str) and len(text) <= 120 and bool(text.strip()) and text.isprintable()


def import_item_art(server, catalog, source, destination, *, public=False):
    if not label(server) or not server.strip():
        raise ValueError("Use the exact server name reported by phBot")
    source = source.resolve(strict=True)
    if not source.is_dir():
        raise ValueError("The exported texture source must be a directory")
    paths = texture_paths(source)
    destination.mkdir(parents=True, exist_ok=True)
    manifest_path = destination / "manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8")) if manifest_path.exists() else {
        "version": 1, "sets": [],
    }
    if manifest.get("version") != 1 or not isinstance(manifest.get("sets"), list):
        raise ValueError("Unsupported item art manifest")
    prior = [entry for entry in manifest["sets"] if entry["server"] != server]
    destination_images = {}
    items = []
    with sqlite3.connect(catalog.resolve(strict=True).as_uri() + "?mode=ro", uri=True) as db:
        for model, code, name, path in db.execute("SELECT id,servername,name,icon FROM items ORDER BY id"):
            if type(model) is not int or not 1 <= model <= 2**32 - 1 or not label(code) or not label(name):
                continue
            texture = paths.get(path.replace("\\", "/").casefold()) if isinstance(path, str) else None
            if texture is None:
                continue
            if texture not in destination_images:
                try:
                    png = png_from_ddj(texture, max_edge=128, max_bytes=64 * 1024)
                except (OSError, ValueError):
                    destination_images[texture] = None
                else:
                    file = hashlib.sha256(png).hexdigest()
                    atomic_write(destination / f"{file}.png", png)
                    destination_images[texture] = file
            if (file := destination_images[texture]) is not None:
                items.append({"model": model, "code": code, "name": name.strip(), "file": file})
    if not items:
        raise ValueError("No catalog models matched supported exported textures")
    manifest["sets"] = prior + [{"server": server, "public": public, "items": items}]
    atomic_write(manifest_path, (json.dumps(manifest, ensure_ascii=False) + "\n").encode("utf-8"))
    return len(items)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--server", required=True, help="Exact server name reported by phBot")
    parser.add_argument("--catalog", required=True, type=Path, help="Matching phBot Data .db3 file")
    parser.add_argument("--source", required=True, type=Path, help="Exported texture root, relative to items.icon")
    parser.add_argument("--destination", required=True, type=Path, help="SROSTER_ITEM_ART directory")
    parser.add_argument("--public", action="store_true", help="Permit inclusion in published item pictures")
    args = parser.parse_args()
    try:
        count = import_item_art(args.server, args.catalog, args.source, args.destination, public=args.public)
    except (OSError, ValueError, KeyError, TypeError, sqlite3.Error) as error:
        parser.exit(1, f"{error}\n")
    print(f"Prepared native art for {count} item models on {args.server}.")


if __name__ == "__main__":
    main()
