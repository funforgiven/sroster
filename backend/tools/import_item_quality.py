"""Prepare private blue-option quality data from a matching vSRO Media.pk2 and phBot catalog."""

import argparse
import hashlib
import json
import re
import sqlite3
from pathlib import Path
from struct import unpack_from

from client_textures import atomic_write


TEXTDATA = "server_dep/silkroad/textdata/"
ITEMDATA_FILE = re.compile(r"itemdata_[a-z0-9_]+\.txt", re.ASCII)
QUALITY_FAMILIES = (1, 2, 3, 4, 5, 6, 9, 10, 11, 12)


def client_version(archive):
    from pk2api.security.blowfish import Blowfish

    entry = archive.get_file("sv.t")
    if entry is None or not 12 <= entry.size <= 1024:
        return None
    raw = entry.get_content()
    if unpack_from("<I", raw)[0] != 8:
        return None
    cipher = Blowfish()
    cipher.initialize_raw(b"SILKROAD")
    version = cipher.decode(raw[4:12]).rstrip(b"\0")
    return int(version) if version.isdigit() else None


def archive_text(archive, filename):
    file = archive.get_file(TEXTDATA + filename)
    if file is None or not 0 < file.size <= 32 * 1024 * 1024:
        raise ValueError(f"Missing or oversized text table {filename}")
    body = file.get_content()
    return body.decode("utf-16" if body.startswith((b"\xff\xfe", b"\xfe\xff")) else "utf-8-sig").splitlines()


def keep_observation(records, key, value):
    if records.setdefault(key, value) != value:
        records[key] = None


def item_degrees(archive, items):
    degrees = {}
    for filename in archive_text(archive, "itemdata.txt"):
        filename = filename.strip().lower()
        if not ITEMDATA_FILE.fullmatch(filename):
            continue
        for line in archive_text(archive, filename):
            fields = line.split("\t")
            if len(fields) < 62 or fields[0] != "1" or not fields[1].isascii() or not fields[1].isdecimal():
                continue
            model, code = int(fields[1]), fields[2]
            if items.get(model) != code or not fields[61].isascii() or not fields[61].isdecimal():
                continue
            # vSRO itemdata's ItemClass field groups three classes per degree.
            item_class = int(fields[61])
            if 1 <= item_class <= 90:
                keep_observation(degrees, model, (code, (item_class + 2) // 3))
    return [[model, *row] for model, row in sorted(degrees.items()) if row is not None]


def option_bounds(words):
    if any(not 0 <= word <= 2**32 - 1 for word in words):
        return None
    values = []
    for word in words:
        high_bits, low_bits = word >> 16, word & 65535
        if not high_bits:
            break
        values.append(high_bits)
        if not low_bits:
            break
        values.append(low_bits)
    if values and values[0] <= values[-1]:
        return values[0], values[-1]


def magic_ranges(archive, options):
    ranges = {}
    for line in archive_text(archive, "magicoption.txt"):
        fields = line.split("\t")
        if len(fields) < 11 or fields[0] != "1" or fields[3] != "+":
            continue
        try:
            option, degree = int(fields[1]), int(fields[4])
            bounds = option_bounds([int(value) for value in fields[8:11]])
        except ValueError:
            continue
        name = fields[2]
        if bounds is not None and options.get(option) == (name, degree) and 1 <= degree <= 30:
            keep_observation(ranges, option, (name, degree, *bounds))
    return [[option, *row] for option, row in sorted(ranges.items()) if row is not None]


def prepare(archive, catalog):
    with catalog.open("rb") as stream:
        signature = hashlib.file_digest(stream, "sha256").hexdigest()
    with sqlite3.connect(catalog.as_uri() + "?mode=ro", uri=True) as db:
        versions = db.execute("SELECT v FROM data WHERE k='version' LIMIT 2").fetchall()
        if len(versions) != 1 or not str(versions[0][0]).isascii() or not str(versions[0][0]).isdecimal():
            raise ValueError("Missing phBot catalog version")
        if int(versions[0][0]) != client_version(archive):
            raise ValueError("Media.pk2 and the phBot catalog have different versions")
        placeholders = ",".join("?" for _ in QUALITY_FAMILIES)
        items = dict(db.execute(f"SELECT id,servername FROM items WHERE tid1=1 AND tid2 IN ({placeholders})",
                                QUALITY_FAMILIES))
        options = {option: (name, degree) for option, name, degree in db.execute(
            "SELECT id,name,degree FROM magicoption WHERE inc_dec=1"
        )}
    item_rows, option_rows = item_degrees(archive, items), magic_ranges(archive, options)
    if not item_rows or not option_rows:
        raise ValueError("No matched item classes or magic options in these files")
    return {"version": 1, "catalog_sha256": signature, "items": item_rows, "options": option_rows}


def main():
    from pk2api import Pk2Stream

    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--media", type=Path, required=True, help="Matching vSRO Media.pk2")
    parser.add_argument("--catalog", type=Path, required=True, help="Matching phBot Data .db3")
    parser.add_argument("--output", type=Path, help="Defaults to the catalog basename with .item-quality.json")
    args = parser.parse_args()
    try:
        catalog = args.catalog.resolve(strict=True)
        output = args.output or catalog.with_suffix(".item-quality.json")
        if output.resolve() in (catalog, args.media.resolve(strict=True)):
            raise ValueError("Use a separate output file")
        with Pk2Stream(args.media.resolve(), "169841", read_only=True) as archive:
            data = prepare(archive, catalog)
        atomic_write(output, (json.dumps(data, separators=(",", ":")) + "\n").encode("utf-8"))
    except (OSError, ValueError, sqlite3.Error) as error:
        parser.exit(1, f"{error}\n")
    print(f"Prepared {len(data['items'])} item classes and {len(data['options'])} option ranges.")


if __name__ == "__main__":
    main()
