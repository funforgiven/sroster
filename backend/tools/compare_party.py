"""Compare saved PartyStats and Sroster roster readings or full-report cadence."""

import argparse
from collections import Counter
import json
import math
from pathlib import Path
import sys


FRESH_SECONDS = 90
MAX_CADENCE_CAPTURE_GAP = 5
MIN_CADENCE_INTERVALS = 3
PARTYSTATS_REPORT_RANGE = (18, 22)
SROSTER_UPDATE_RANGE = (1, 4)
NUMBER_FIELDS = (
    "level", "hp", "hp_max", "mp", "mp_max", "xp", "max_xp", "xp_rate", "sp",
    "radius", "x", "y", "party_size", "free_slots", "durability", "gold", "bank_gold",
)
LABEL_FIELDS = ("weapon", "shield", "profile", "zone", "camp", "role")
REQUIRED_FIELDS = ("level", "hp", "hp_max", "mp", "mp_max")


def number(value):
    return type(value) in (int, float) and abs(value) <= 10**18


def timestamp(value, field):
    if not number(value) or value < 0:
        raise ValueError(f"Expected Unix seconds for {field}.")
    return value


def index_roster(snapshot, source):
    if not isinstance(snapshot, dict) or not isinstance(snapshot.get("members"), list):
        raise ValueError(f"Expected a {source} roster response with members.")
    now = timestamp(snapshot.get("now"), f"{source} now")
    roster = {}
    for row in snapshot["members"]:
        if not isinstance(row, dict):
            raise ValueError(f"Invalid {source} roster row.")
        key = (row.get("server"), row.get("name"))
        if not all(isinstance(value, str) and value.strip() for value in key):
            raise ValueError(f"Missing server or character name in the {source} roster.")
        if key in roster:
            raise ValueError(f"Duplicate server and character in the {source} roster.")
        timestamp(row.get("received_at"), f"{source} received_at")
        timestamp(row.get("at" if source == "PartyStats" else "reported_at"), f"{source} report time")
        if type(row.get("online")) is not bool:
            raise ValueError(f"Missing online status in the {source} roster.")
        roster[key] = row
    return now, roster


def measurements(row):
    fields = {key: row.get(key) for key in (*NUMBER_FIELDS, *LABEL_FIELDS, "dead", "buffs", "mobs", "masteries")}
    potions = row.get("potions")
    if potions is not None and not isinstance(potions, dict):
        raise ValueError("Expected a potion count object.")
    for kind in ("hp", "mp"):
        fields[f"potions.{kind}"] = potions.get(kind) if potions else None
    for key in (*NUMBER_FIELDS, "potions.hp", "potions.mp"):
        if fields[key] is not None and not number(fields[key]):
            raise ValueError(f"Expected a numeric reading for {key}.")
    for key in LABEL_FIELDS:
        if fields[key] is not None and not isinstance(fields[key], str):
            raise ValueError(f"Expected a label for {key}.")
    if fields["dead"] is not None and type(fields["dead"]) is not bool:
        raise ValueError("Expected a Boolean death reading.")
    for key in ("buffs", "mobs"):
        values = fields[key]
        if values is not None and (not isinstance(values, list) or not all(isinstance(v, str) for v in values)):
            raise ValueError(f"Expected a list of labels for {key}.")
    if fields["buffs"] is not None:
        fields["buffs"] = sorted(fields["buffs"])
    masteries = fields["masteries"]
    if masteries is not None and (not isinstance(masteries, dict) or not all(number(v) for v in masteries.values())):
        raise ValueError("Expected a mastery level object.")
    return fields


def availability(row, now, *, sroster):
    age = now - row["received_at"]
    fresh = 0 <= age <= FRESH_SECONDS
    disconnected = sroster and row.get("game_disconnected_at") is not None
    return {
        "age_seconds": age,
        "received_at": row["received_at"],
        "reported_at": row["reported_at" if sroster else "at"],
        "online": row["online"],
        "game_disconnected": disconnected,
        "consistent": age >= 0 and row["online"] == (fresh and not disconnected)
            and (not sroster or row.get("publisher_fresh") is fresh),
    }


def equal(field, legacy, current):
    if field == "online" and type(current) is not int:
        return False
    if field in {"xp_rate", "mean_rate"} and number(legacy) and number(current):
        return math.isclose(legacy, current, rel_tol=1e-9, abs_tol=1e-9)
    if field == "mean_rate" and current is not None and not number(current):
        return False
    return legacy == current


def compare_measurements(legacy, current, report_skew):
    left, right = measurements(legacy), measurements(current)
    differences = {}
    unobserved = []
    for key, before in left.items():
        after = right[key]
        if before is None and after is None and key not in REQUIRED_FIELDS:
            unobserved.append(key)
        elif (before is None and key in REQUIRED_FIELDS) or not equal(key, before, after):
            if before is None or after is None:
                kind = "missing_reading"
            elif report_skew or key == "xp_rate":
                kind = "review_observation_window"
            else:
                kind = "different_reading"
            differences[key] = kind
    return differences, unobserved


def fleet_summary(roster):
    online = [row for row in roster.values() if row["online"]]
    areas = list(dict.fromkeys(
        area for row in online if (area := row.get("zone") or row.get("camp"))
    ))
    mobs = Counter(name for row in online for name in row.get("mobs") or [])
    rates = [row.get("xp_rate") for row in online]
    mean = sum(rates) / len(rates) if rates and all(number(rate) for rate in rates) else None
    return {
        "online": len(online), "mean_rate": mean,
        "training": {"areas": areas, "nearby_monsters": [name for name, _ in mobs.most_common(3)]},
    }


def compare(legacy, current, expected, max_capture_skew, max_report_skew):
    legacy_now, before = index_roster(legacy, "PartyStats")
    current_now, after = index_roster(current, "Sroster")
    if not expected:
        raise ValueError("Supply the expected server and character pairs.")
    capture_skew = abs(legacy_now - current_now)
    membership = {
        source: {"missing": sorted(expected - roster.keys()), "unexpected": sorted(roster.keys() - expected)}
        for source, roster in (("partystats", before), ("sroster", after))
    }
    entries = []
    for server, name in sorted(expected & before.keys() & after.keys()):
        legacy_row, current_row = before[(server, name)], after[(server, name)]
        skew = abs(legacy_row["at"] - current_row["reported_at"])
        legacy_status = availability(legacy_row, legacy_now, sroster=False)
        current_status = availability(current_row, current_now, sroster=True)
        differences, unobserved = compare_measurements(legacy_row, current_row, skew)
        botting = current_row.get("botting")
        entries.append({
            "server": server, "name": name, "report_skew_seconds": skew,
            "within_report_window": skew <= max_report_skew,
            "partystats": legacy_status, "sroster": current_status,
            "owner": current_row.get("access") == "owner",
            "sroster_botting": botting if type(botting) is bool else None,
            "differences": differences, "unobserved": unobserved,
        })
    old_summary = fleet_summary(before)
    summary_changes = [key for key, value in old_summary.items() if key not in current or not equal(key, value, current[key])]
    no_differences = (
        capture_skew <= max_capture_skew and not summary_changes
        and all(not group["missing"] and not group["unexpected"] for group in membership.values())
        and all(entry["owner"] and entry["within_report_window"] and not entry["differences"]
                and all(entry[source]["online"] and entry[source]["consistent"] for source in ("partystats", "sroster"))
                for entry in entries)
    )
    return {
        "comparable_readings_agree": no_differences,
        "captured_at": {"partystats": legacy_now, "sroster": current_now},
        "capture_skew_seconds": capture_skew, "within_capture_window": capture_skew <= max_capture_skew,
        "membership": membership, "characters": entries, "fleet_differences": summary_changes,
    }


def index_cadence_captures(snapshots, source):
    if not isinstance(snapshots, list) or not snapshots:
        raise ValueError(f"Expected a nonempty array of {source} captures.")
    captures = [index_roster(snapshot, source) for snapshot in snapshots]
    if any(current[0] <= previous[0] for previous, current in zip(captures, captures[1:])):
        raise ValueError(f"Expected strictly increasing {source} capture times.")
    return captures


def cadence(captures, source, expected, common_window):
    sroster = source == "Sroster"
    minimum, maximum = SROSTER_UPDATE_RANGE if sroster else PARTYSTATS_REPORT_RANGE
    max_capture_gap = 1 if sroster else MAX_CADENCE_CAPTURE_GAP
    members = {
        key: {"report_times": [], "unavailable_at": []}
        for key in sorted(expected)
    }
    unexpected = set()
    capture_gaps = []
    covered = []
    if common_window is not None:
        start, end = common_window
        covered = [(now, roster) for now, roster in captures if start <= now <= end]
        times = [start, *(now for now, _ in covered), end]
        capture_gaps = [
            {"from": before, "to": after}
            for before, after in zip(times, times[1:]) if after - before > max_capture_gap
        ]
    for now, roster in covered:
        unexpected.update(roster.keys() - expected)
        for key, member in members.items():
            row = roster.get(key)
            if row is None:
                member["unavailable_at"].append(now)
                continue
            status = availability(row, now, sroster=sroster)
            accessible = not sroster or row.get("access") == "owner"
            if not (status["consistent"] and status["online"] and accessible):
                member["unavailable_at"].append(now)
            times = member["report_times"]
            if not times or status["reported_at"] != times[-1]:
                times.append(status["reported_at"])

    characters = []
    for (server, name), member in members.items():
        times = member["report_times"]
        intervals = [later - earlier for earlier, later in zip(times, times[1:])]
        in_window = (
            len(intervals) >= MIN_CADENCE_INTERVALS and not member["unavailable_at"]
            and all(minimum <= interval <= maximum for interval in intervals)
        )
        characters.append({
            "server": server, "name": name, **member,
            "intervals_seconds": intervals, "within_report_cadence": in_window,
        })

    return {
        "capture_window": {"from": captures[0][0], "to": captures[-1][0]},
        "captures_in_common_window": len(covered),
        "capture_gaps": capture_gaps, "unexpected": sorted(unexpected), "characters": characters,
        "interval_range_seconds": [minimum, maximum], "max_capture_gap_seconds": max_capture_gap,
        "matches": bool(covered) and not capture_gaps and not unexpected
            and all(row["within_report_cadence"] for row in characters),
    }


def compare_cadence(legacy, current, expected):
    if not expected:
        raise ValueError("Supply the expected server and character pairs.")
    legacy_captures = index_cadence_captures(legacy, "PartyStats")
    current_captures = index_cadence_captures(current, "Sroster")
    start = max(legacy_captures[0][0], current_captures[0][0])
    end = min(legacy_captures[-1][0], current_captures[-1][0])
    common_window = (start, end) if start < end else None
    before = cadence(legacy_captures, "PartyStats", expected, common_window)
    after = cadence(current_captures, "Sroster", expected, common_window)
    return {
        "cadence_agrees": before["matches"] and after["matches"],
        "common_capture_window": {"from": start, "to": end} if common_window else None,
        "minimum_intervals_per_character": MIN_CADENCE_INTERVALS,
        "partystats": before, "sroster": after,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("partystats", type=Path)
    parser.add_argument("sroster", type=Path)
    parser.add_argument("--expect", metavar=("SERVER", "NAME"), nargs=2, action="append", required=True)
    parser.add_argument("--cadence", action="store_true",
                        help="Read an array of ordered roster captures from each file and compare the report intervals.")
    parser.add_argument("--max-capture-skew", type=int, default=5, metavar="SECONDS", help="Snapshot comparison only.")
    parser.add_argument("--max-report-skew", type=int, default=20, metavar="SECONDS", help="Snapshot comparison only.")
    args = parser.parse_args()
    if min(args.max_capture_skew, args.max_report_skew) < 0:
        parser.error("Maximum skews must be nonnegative.")
    expected = {tuple(identity) for identity in args.expect}
    if len(expected) != len(args.expect):
        parser.error("Each expected server and character pair must be unique.")
    if any(not server.strip() or not name.strip() for server, name in expected):
        parser.error("Expected server and character names must be nonempty.")
    try:
        first = json.loads(args.partystats.read_text(encoding="utf-8"))
        second = json.loads(args.sroster.read_text(encoding="utf-8"))
        if args.cadence:
            result = compare_cadence(first, second, expected)
            matches = result["cadence_agrees"]
        else:
            result = compare(first, second, expected, args.max_capture_skew, args.max_report_skew)
            matches = result["comparable_readings_agree"]
    except (OSError, ValueError, TypeError) as error:
        print(f"Could not compare the roster captures. {error}", file=sys.stderr)
        return 2
    print(json.dumps(result, ensure_ascii=False, indent=2))
    return 0 if matches else 1


if __name__ == "__main__":
    sys.exit(main())
