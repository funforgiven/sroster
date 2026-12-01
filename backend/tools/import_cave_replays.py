"""Bind a phBot recording to one directed native walk-on portal."""

import argparse
from dataclasses import dataclass
import json
from pathlib import Path

from client_textures import atomic_write
from import_cave_teleports import KIND, MAX_MANIFEST_BYTES, native_region, read_crossing, read_manifest
from route_dungeon import CAVE_BIT
from route_objects import bounded_read
from route_search import WorldPoint, manifest_point, region_origin
from route_walk import STANDING_HEIGHT, cross, interpolate, segment_crossing


MAX_RECORDING_BYTES = 64 * 1024
MAX_WAIT = (1 << 32) - 1
ARRIVAL_ROUNDING = 1.001


def native_integer(value):
    if not value.isascii() or not value.lstrip("-").isdecimal() or len(value) > 11:
        raise ValueError("Expected an integer in the recording")
    return int(value)


def recorded_walk(fields):
    if len(fields) == 3:
        return WorldPoint.from_world(*map(float, fields))
    if len(fields) == 4:
        region = native_region(native_integer(fields[0]))
        if region is not None and region >= CAVE_BIT:
            return WorldPoint.from_cave(region, *map(float, fields[1:]))
    if len(fields) == 5:
        column, row = map(native_integer, fields[:2])
        if 0 <= column <= 255 and 0 <= row <= 127:
            ox, oy = region_origin(row * 256 + column)
            x, y, z = map(float, fields[2:])
            return WorldPoint.from_world(ox + x / 10, oy + y / 10, z)
    raise ValueError("Unsupported phBot walk in the recording")


def command(line):
    op, *args = (part.strip() for part in line.split(","))
    try:
        if op == "walk":
            return recorded_walk(args)
        if op == "wait" and len(args) == 1:
            value = native_integer(args[0])
            return value if 0 <= value <= MAX_WAIT else None
    except ValueError:
        pass
    return None


@dataclass(frozen=True, slots=True)
class Clip:
    start: WorldPoint
    enter: WorldPoint
    waits: tuple[int, ...]
    arrival: WorldPoint


def extract_clips(raw):
    text = raw.decode("utf-8-sig")
    lines = [line.strip() for line in text.splitlines() if line.strip()]
    if len(lines) > 1024:
        raise ValueError("Use a recording of up to 1024 lines")
    commands = [command(line) for line in lines]
    for index in range(2, len(commands)):
        start, enter = commands[index - 2:index]
        if not isinstance(start, WorldPoint) or not isinstance(enter, WorldPoint):
            continue
        after = index
        while after < len(commands) and type(commands[after]) is int:
            after += 1
        waits = tuple(commands[index:after])
        if waits and sum(waits) > 0 and after < len(commands) and isinstance(commands[after], WorldPoint):
            yield Clip(start, enter, waits, commands[after])


def cave_area(point):
    return point.region if point.region >= CAVE_BIT else None


def matches_arrival(clip, expected):
    return clip.arrival.region == expected.region and all(
        abs(actual - wanted) <= tolerance
        for actual, wanted, tolerance in zip(clip.arrival.world(), expected.world(),
                                             (ARRIVAL_ROUNDING, ARRIVAL_ROUNDING, STANDING_HEIGHT / 10))
    )


def entry_crossing(clip, event):
    points = read_crossing(event)
    if points is None or "rim" not in event:
        return None
    outside, _inside = points
    if any(cave_area(point) != cave_area(outside) for point in (clip.start, clip.enter)):
        return None
    a, b = (manifest_point(point, cave=True).world() for point in event["rim"])
    start, enter = clip.start.world(), clip.enter.world()
    crossing = segment_crossing(start, enter, a, b)
    if crossing is None:
        return None
    motion_at, rim_at, side = crossing
    if side * cross(a, b, outside.world()) <= 0:
        return None
    if abs(interpolate(start, enter, motion_at)[2] - interpolate(a, b, rim_at)[2]) > STANDING_HEIGHT / 10:
        return None
    return motion_at


def recorded_point(point):
    x, y, z = point.world()
    return {"region": point.region, "x": x, "y": y, "z": z}


def validate_replay(raw, crossings, expected):
    fields = {"crossing", "start", "enter", "waits", "arrival"}
    if not isinstance(raw, dict) or set(raw) != fields or raw["crossing"] not in crossings:
        raise ValueError("Replay must refer to an exact crossing in the native catalog")
    waits = raw["waits"]
    if (not isinstance(waits, list) or not 1 <= len(waits) <= 1021
            or any(type(wait) is not int or not 0 <= wait <= MAX_WAIT for wait in waits) or sum(waits) == 0):
        raise ValueError("Replay must have a recorded wait sequence")
    start, enter, arrival = (manifest_point(raw[key], cave=True) for key in ("start", "enter", "arrival"))
    clip = Clip(start, enter, tuple(waits), arrival)
    if not matches_arrival(clip, expected) or entry_crossing(clip, raw["crossing"]) is None:
        raise ValueError("Recorded walks no longer match the native portal")
    return clip


def attach_recording(manifest, source, destination, raw):
    stations = {station["code"]: station for station in manifest["stations"]}
    origin, target = stations.get(source), stations.get(destination)
    if origin is None or target is None or not origin.get("crossings") or target.get("arrival") is None:
        raise ValueError("Use a cataloged walk-on source and destination with known geometry")
    link = next((row for row in manifest["links"] if (row["source"], row["destination"]) == (origin["id"], target["id"])), None)
    if link is None:
        raise ValueError("The catalog has no directed link for that recording")
    expected = manifest_point(target["arrival"], cave=True)
    matches = {}
    for clip in extract_clips(raw):
        if not matches_arrival(clip, expected):
            continue
        crossings = [(at, index) for index, event in enumerate(origin["crossings"])
                     if (at := entry_crossing(clip, event)) is not None]
        if crossings:
            # A walk can cross a corner or enter more than one rim. The first
            # valid entry is where phBot can be transferred.
            matches[clip] = min(crossings)[1]
    if len(matches) != 1:
        raise ValueError("Expected one recorded entry and arrival matching the native portal")
    (clip, index), = matches.items()
    replay = {
        "crossing": origin["crossings"][index],
        "start": recorded_point(clip.start),
        "enter": recorded_point(clip.enter),
        "waits": list(clip.waits),
        "arrival": recorded_point(clip.arrival),
    }
    replays = link.setdefault("replays", [])
    if replay not in replays:
        replays.append(replay)


def import_replays(server, catalog, recordings, destination):
    manifest = read_manifest(catalog, server)
    if manifest.get("kind") != KIND:
        raise ValueError("Use the matching cave teleport catalog")
    for source, target, recording in recordings:
        raw = bounded_read(recording, MAX_RECORDING_BYTES)
        attach_recording(manifest, source, target, raw)
    encoded = (json.dumps(manifest, ensure_ascii=False, allow_nan=False) + "\n").encode("utf-8")
    if len(encoded) > MAX_MANIFEST_BYTES:
        raise ValueError("Cave teleport manifest exceeds its maximum size")
    destination.parent.mkdir(parents=True, exist_ok=True)
    atomic_write(destination, encoded)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--server", required=True)
    parser.add_argument("--catalog", required=True, type=Path, help="Private cave teleport catalog")
    parser.add_argument("--recording", action="append", nargs=3, metavar=("SOURCE", "DESTINATION", "PATH"), required=True,
                        help="Native gate codes and the saved phBot recording for that direction")
    parser.add_argument("--destination", required=True, type=Path, help="Private catalog with recorded replay segments")
    args = parser.parse_args()
    try:
        import_replays(args.server, args.catalog, ((a, b, Path(path)) for a, b, path in args.recording), args.destination)
    except (OSError, ValueError, TypeError, KeyError) as error:
        parser.exit(1, f"{error}\n")
    print(f"Matched {len(args.recording)} phBot recordings for {args.server}.")


if __name__ == "__main__":
    main()
