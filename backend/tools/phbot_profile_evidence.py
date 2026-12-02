"""Extract one native phBot setting from two disposable profile saves."""

import argparse
from itertools import islice
import json
from pathlib import Path
import re
import sys


FIELDS = {
    "monster-preferences": ("Monster Preferences",),
    "training-conditions": ("Loop", "Conditions"),
    "standalone-conditions": ("Conditions",),
    "styria-weekdays": ("Town", "Return", "ReturnStyriaDaysUTC"),
    "union-distribution": ("Union Party", "UnionPartyType"),
    "training-polygon": ("Loop", "Script"),
    "trade-loop": ("Trade", "Loop"),
    "stall-item-settings": ("Stall", "Items"),
    "consignment-item-settings": ("Stall", "Consignment"),
}
ITEM_MAP_FIELDS = {"stall-item-settings", "consignment-item-settings"}
MAX_PROFILE_BYTES = 4_194_304
MAX_SHAPE_DEPTH = 8
MAX_SHAPE_ENTRIES = 32
VERSION = re.compile(r"[0-9]{1,6}(?:\.[0-9]{1,6}){1,3}")
SCHEMA_KEY = re.compile(r"[A-Za-z][A-Za-z0-9_ -]{0,39}")
SENSITIVE_KEY_PARTS = (
    "account", "apikey", "authorization", "chatkey", "credential", "email",
    "logincode", "passcode", "password", "secret", "token", "username",
)
MISSING = object()


def unique_members(pairs):
    document = {}
    for key, value in pairs:
        if key in document:
            raise ValueError("Duplicate JSON property.")
        document[key] = value
    return document


def reject_constant(_value):
    raise ValueError("Non-finite JSON number.")


def read_profile(path):
    with path.open("rb") as stream:
        raw = stream.read(MAX_PROFILE_BYTES + 1)
    if len(raw) > MAX_PROFILE_BYTES:
        raise ValueError("Profile exceeds the supported size.")
    profile = json.loads(raw.decode("utf-8-sig"), object_pairs_hook=unique_members, parse_constant=reject_constant)
    if not isinstance(profile, dict):
        raise ValueError("Expected a JSON profile object.")
    return profile


def split_field(document, path):
    remainder = document.copy()
    parent = remainder
    for key in path[:-1]:
        child = parent.get(key)
        if not isinstance(child, dict):
            return MISSING, remainder
        parent[key] = child.copy()
        parent = parent[key]
    return parent.pop(path[-1], MISSING), remainder


def split_polygon(document, path):
    geometry = {}
    for key in ("Type", "Polygon"):
        value, document = split_field(document, (*path, key))
        if value is not MISSING:
            geometry[key] = value
    return geometry or MISSING, document


def same_value(before, after):
    if before is MISSING or after is MISSING:
        return before is after
    # Preserve the distinction between true, 1 and 1.0. Compare array order.
    return json.dumps(before, sort_keys=True) == json.dumps(after, sort_keys=True)


def sensitive(key):
    normalized = re.sub(r"[^a-z]", "", key.lower())
    return any(part in normalized for part in SENSITIVE_KEY_PARTS)


def project(value, examples, depth=0):
    if value is MISSING:
        return {"kind": "missing"}
    if isinstance(value, str):
        example = examples.get(value)
        return {"example": example} if example is not None else {"kind": "text", "length": len(value)}
    if isinstance(value, list):
        items = [
            project(item, examples, depth + 1)
            for item in value[:MAX_SHAPE_ENTRIES]
        ] if depth < MAX_SHAPE_DEPTH else []
        return {"kind": "array", "count": len(value), "items": items}
    if isinstance(value, dict):
        fields = []
        if depth < MAX_SHAPE_DEPTH:
            for key in list(value)[:MAX_SHAPE_ENTRIES]:
                if SCHEMA_KEY.fullmatch(key) and not sensitive(key) and key not in examples:
                    fields.append({"key": key, "value": project(value[key], examples, depth + 1)})
                else:
                    fields.append({"key": None})
        return {"kind": "object", "count": len(value), "fields": fields}
    return value


def project_item_map(value, examples):
    if not isinstance(value, dict):
        return project(value, examples)
    return {
        "kind": "object", "count": len(value),
        "fields": [
            {"key": project(key, examples), "value": project(entry, examples, depth=1)}
            for key, entry in islice(value.items(), MAX_SHAPE_ENTRIES)
        ],
    }


def compare_profiles(before, after, field, version, locale, samples, *, area=None):
    path = FIELDS[field]
    if field == "training-polygon":
        if not area or not area.strip():
            raise ValueError("Select the synthetic training area.")
        baseline, baseline_rest = split_polygon(before, (*path, area))
        saved, saved_rest = split_polygon(after, (*path, area))
        path = (*path, "<selected area>")
    else:
        baseline, baseline_rest = split_field(before, path)
        saved, saved_rest = split_field(after, path)
    examples = {value: index for index, value in enumerate(samples, start=1)}
    projection = project_item_map if field in ITEM_MAP_FIELDS else project
    return {
        "phbot_version": version,
        "game_locale": locale,
        "field": list(path),
        "changed": not same_value(baseline, saved),
        "other_fields_changed": not same_value(baseline_rest, saved_rest),
        "before": projection(baseline, examples),
        "after": projection(saved, examples),
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("field", choices=FIELDS)
    parser.add_argument("before", type=Path)
    parser.add_argument("after", type=Path)
    parser.add_argument("--phbot-version", required=True)
    parser.add_argument("--game-locale", required=True, type=int)
    parser.add_argument("--area", help="Exact synthetic area name, required for training-polygon.")
    parser.add_argument("--example", action="append", default=[],
                        help="Mark an exact synthetic text value by its argument order, starting at 1.")
    args = parser.parse_args()
    if VERSION.fullmatch(args.phbot_version) is None or not 0 <= args.game_locale <= 255:
        parser.error("Provide a dotted numeric phBot version and an unsigned byte game locale.")
    if len(set(args.example)) != len(args.example):
        parser.error("Each example value must be distinct.")
    if (args.field == "training-polygon") != (args.area is not None):
        parser.error("Provide --area only for training-polygon, using the exact synthetic area name.")
    try:
        result = compare_profiles(
            read_profile(args.before), read_profile(args.after), args.field,
            args.phbot_version, args.game_locale, args.example, area=args.area,
        )
        print(json.dumps(result, indent=2, allow_nan=False))
    except (OSError, ValueError, RecursionError):
        print("Could not compare the disposable phBot profiles.", file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
