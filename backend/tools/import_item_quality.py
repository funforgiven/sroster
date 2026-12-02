"""Prepare private equipment quality, seal and requirement data from matching vSRO files."""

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
LEGACY_SEAL_SYMBOLS = ("PARAM_RARE_FIRST", "PARAM_RARE_SECOND", "PARAM_RARE_THIRD")
AWAKENED_GRADE_SYMBOLS = ("UIIT_CTL_WARENETWORK_DETAIL_MAGIC", "UIIT_CTL_WARENETWORK_DETAIL_RARE")
NOVA_SYMBOL = "PARAM_RARE_FIRST2"
AWAKENED_CODE = re.compile(r"_(?P<degree>1[2-5])_(?:[A-Z]{2}_)?(?P<tier>[ABC])_RARE$", re.ASCII)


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


def seal_labels(archive):
    try:
        lines = archive_text(archive, "textuisystem.txt")
    except ValueError:
        return {}
    symbols = {*LEGACY_SEAL_SYMBOLS, *AWAKENED_GRADE_SYMBOLS, NOVA_SYMBOL}
    labels = {}
    for line in lines:
        fields = line.split("\t")
        if len(fields) <= 9 or fields[0] != "1" or fields[1] not in symbols:
            continue
        label = fields[9].strip()
        if 1 <= len(label) <= 48 and label.isprintable() and label not in ("0", "xxx"):
            keep_observation(labels, fields[1], label)
    return labels


def seal_grade(code, item_class, rarity, labels):
    if rarity != "2":
        return None
    tier = (item_class - 1) % 3
    if item_class <= 30:
        return labels.get(LEGACY_SEAL_SYMBOLS[tier])
    if item_class == 31:
        return labels.get(NOVA_SYMBOL)
    if ((match := AWAKENED_CODE.search(code)) is not None
            and (item_class + 2) // 3 == int(match["degree"]) and match["tier"] == "ABC"[tier]):
        # The signed-in reference shows the native C grade as Legend for the class-36 Legion equipment.
        return "Legend" if tier == 2 else labels.get(AWAKENED_GRADE_SYMBOLS[tier])


def equipment_requirements(fields, masteries):
    values = {}
    if race := {"0": "chinese", "1": "european"}.get(fields[14]):
        values["race"] = race
    if gender := {"0": "female", "1": "male"}.get(fields[58]):
        values["gender"] = gender
    levels = {}
    for column in range(32, 40, 2):
        try:
            kind, level = map(int, fields[column:column + 2])
        except ValueError:
            continue
        if 1 <= level <= 255:
            keep_observation(levels, kind, level)
    if level := levels.get(1):
        values["level"] = level
    native_masteries = [{"id": kind, "name": masteries[kind], "level": level}
                        for kind, level in levels.items() if kind in masteries and level is not None]
    if native_masteries:
        values["masteries"] = native_masteries
    return values


def native_items(archive, items, masteries):
    labels = seal_labels(archive)
    degrees, hit_rates, seals, requirements = {}, {}, {}, {}
    for filename in archive_text(archive, "itemdata.txt"):
        filename = filename.strip().lower()
        if not ITEMDATA_FILE.fullmatch(filename):
            continue
        for line in archive_text(archive, filename):
            fields = line.split("\t")
            if len(fields) < 62 or fields[0] != "1" or not fields[1].isascii() or not fields[1].isdecimal():
                continue
            model, code = int(fields[1]), fields[2]
            native = items.get(model)
            if native is None or native[0] != code or not fields[61].isascii() or not fields[61].isdecimal():
                continue
            # vSRO itemdata's ItemClass field groups three classes per degree.
            item_class = int(fields[61])
            if 1 <= item_class <= 90:
                keep_observation(degrees, model, (code, (item_class + 2) // 3))
                if native[2] == 1:
                    keep_observation(seals, model, seal_grade(code, item_class, fields[15], labels))
                keep_observation(requirements, model, equipment_requirements(fields, masteries))
                if native[1] == 6 and len(fields) > 115:
                    try:
                        increment = float(fields[115])  # Weapon HRInc, absent from phBot items.combat.
                    except ValueError:
                        increment = None
                    keep_observation(hit_rates, model, increment if increment is not None and 0 <= increment <= 10**9 else None)
    return ([[model, *row] for model, row in sorted(degrees.items()) if row is not None],
            [[model, degrees[model][0], increment] for model, increment in sorted(hit_rates.items())
             if increment is not None and degrees.get(model) is not None],
            [[model, degrees[model][0], grade] for model, grade in sorted(seals.items())
             if grade is not None and degrees.get(model) is not None],
            [[model, degrees[model][0], values] for model, values in sorted(requirements.items())
             if values and degrees.get(model) is not None])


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
        items = {model: (code, family, rare) for model, code, family, rare in db.execute(
            f"SELECT id,servername,tid2,rare FROM items WHERE tid1=1 AND tid2 IN ({placeholders})", QUALITY_FAMILIES
        )}
        options = {option: (name, degree) for option, name, degree in db.execute(
            "SELECT id,name,degree FROM magicoption WHERE inc_dec=1"
        )}
        masteries = {}
        if {"id", "name"} <= {row[1] for row in db.execute("PRAGMA table_info(mastery)")}:
            for kind, label in db.execute("SELECT id,name FROM mastery"):
                if type(kind) is int and 1 < kind <= 65535 and isinstance(label, str):
                    name = label.strip()
                    if 1 <= len(name) <= 120 and name.isprintable():
                        keep_observation(masteries, kind, name)
            masteries = {kind: name for kind, name in masteries.items() if name is not None}
    item_rows, hit_rates, seals, requirements = native_items(archive, items, masteries)
    option_rows = magic_ranges(archive, options)
    if not item_rows or not option_rows:
        raise ValueError("No matched item classes or magic options in these files")
    return {"version": 1, "catalog_sha256": signature, "items": item_rows, "options": option_rows,
            "hit_rate_increments": hit_rates, "seal_grades": seals, "requirements": requirements}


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
