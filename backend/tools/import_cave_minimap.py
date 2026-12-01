"""Place native vSRO dungeon minimaps using matched Media and Data exports."""

import argparse
from collections import Counter, defaultdict
from dataclasses import dataclass, field
import math
from pathlib import Path, PurePosixPath
import re

from import_minimap import manifest_for, publish_manifest, publish_tile, tile_bounds
from route_dungeon import CAVE_BIT, MAX_DUNGEON_BYTES, decode_dungeon, dungeon_paths
from route_objects import ObjectCatalog, bounded_read
from route_search import SECTION_WIDTH, region_origin
from route_walk import STANDING_HEIGHT


CAVE_GRID_ORIGIN = 128
FOLDER_NAME = re.compile(r"[a-z0-9_]{1,64}")
TILE_NAME = re.compile(r"([a-z0-9_]+_)([0-9]{1,3})x([0-9]{1,3})\.ddj", re.IGNORECASE)
MAP_FLOOR = re.compile(r"_floor([0-9]{1,2})_$")
DUNGEON_FLOOR = re.compile(r"_floor([0-9]{1,2})$")


def minimap_folders(path):
    raw = bounded_read(path, 512 * 1024)
    lines = raw.decode("utf-16" if raw.startswith((b"\xff\xfe", b"\xfe\xff")) else "cp949").splitlines()
    folders = defaultdict(set)
    folder = None
    for line in lines:
        fields = line.strip().split()
        if not fields or fields[0].startswith("//"):
            continue
        if fields[0].startswith("#"):
            # Names can contain spaces. The archive folder is the third tab-separated column.
            header = line.split("\t")
            name = header[2].strip().casefold() if len(header) >= 3 else ""
            folder = name if fields[0] == "#FIELD" and FOLDER_NAME.fullmatch(name) else None
            continue
        if folder and len(fields) == 3 and fields[2] == "ALL":
            column, row = fields[:2]
            if all(value.isascii() and value.isdecimal() and len(value) <= 3 for value in (column, row)):
                column, row = int(column), int(row)
                if 0 <= column <= 255 and CAVE_BIT // 256 <= row <= 255:
                    folders[row * 256 + column].add(folder)
    return folders


def tile_groups(directory):
    groups = defaultdict(dict)
    for path in sorted(directory.iterdir()):
        match = TILE_NAME.fullmatch(path.name)
        if not match or not path.is_file():
            continue
        if not path.resolve(strict=True).is_relative_to(directory):
            raise ValueError(f"{path.name}: tile leaves the cave export")
        prefix, column, row = match[1].casefold(), int(match[2]), int(match[3])
        if column > 255 or row > 255:
            continue
        if (column, row) in groups[prefix]:
            raise ValueError(f"{path.name}: duplicate cave section")
        groups[prefix][column, row] = path
    return groups


@dataclass
class FloorGeometry:
    tiles: set[tuple[int, int]] = field(default_factory=set)
    low: float = math.inf
    high: float = -math.inf

    def add(self, x, y, z):
        self.tiles.add((math.floor(x / (SECTION_WIDTH * 10)) + CAVE_GRID_ORIGIN,
                        math.floor(y / (SECTION_WIDTH * 10)) + CAVE_GRID_ORIGIN))
        self.low = min(self.low, z / 10)
        self.high = max(self.high, z / 10)


def floor_geometry(dungeon, catalog):
    floors = defaultdict(FloorGeometry)
    for block in dungeon.blocks:
        mesh = catalog.mesh_reference(block.asset)
        if mesh is None:
            continue
        vertices = {i for triangle in mesh.triangles if triangle.flags == 0 for i in triangle.vertices}
        for point in block.project(mesh.vertices[i] for i in vertices):
            floors[block.floor].add(*point)
    if set(floors) != {block.floor for block in dungeon.blocks}:
        raise ValueError("No collision geometry for a declared cave floor")
    return floors


def floor_altitudes(floors):
    if len(floors) == 1:
        return {next(iter(floors)): None}
    ordered = sorted(floors.items(), key=lambda pair: pair[1].low)
    if any(a.low >= b.low or a.high >= b.high for (_, a), (_, b) in zip(ordered, ordered[1:])):
        return {}
    result = {}
    for index, (floor, extent) in enumerate(ordered):
        low = extent.low - STANDING_HEIGHT / 10
        high = extent.high + STANDING_HEIGHT / 10
        if index > 0:
            previous = ordered[index - 1][1]
            boundary = (previous.high + extent.low) / 2 if previous.high < extent.low else math.nextafter(previous.high, math.inf)
            low = max(low, boundary)
        if index + 1 < len(ordered):
            following = ordered[index + 1][1]
            boundary = (extent.high + following.low) / 2 if extent.high < following.low else following.low
            high = min(high, boundary)
        if low < high:
            result[floor] = {"min": low, "max": high}
    return result


def match_tiles(resource, floors, groups, shared_folder):
    by_number = defaultdict(list)
    for prefix, tiles in groups.items():
        if match := MAP_FLOOR.search(prefix):
            by_number[int(match[1])].append(tiles)
    numbered_file = DUNGEON_FLOOR.search(resource.stem)
    for floor, geometry in sorted(floors.items()):
        if shared_folder:
            if len(floors) != 1 or not numbered_file:
                continue
            candidates = by_number[int(numbered_file[1])]
        elif len(floors) == 1 and len(groups) == 1:
            candidates = list(groups.values())
        else:
            candidates = by_number[floor + 1]
        if len(candidates) == 1 and geometry.tiles <= candidates[0].keys():
            yield floor, candidates[0]


def import_caves(server, source, client_assets, region_info, destination):
    manifest_path, manifest = manifest_for(server, destination)
    native = ObjectCatalog(client_assets)
    media = ObjectCatalog(source)
    paths = dungeon_paths(native.asset_path(PurePosixPath("dungeon/dungeoninfo.txt")))
    declared = minimap_folders(region_info)
    counts = Counter(folder for folders in declared.values() for folder in folders)
    assets = {}
    tiles = []
    regions = set()
    for region, folders in sorted(declared.items()):
        if len(folders) != 1 or region not in paths:
            continue
        folder, = folders
        resource = paths[region]
        try:
            if folder not in assets:
                assets[folder] = tile_groups(media.asset_path(PurePosixPath(folder)))
            definition = decode_dungeon(bounded_read(native.asset_path(resource), MAX_DUNGEON_BYTES), region)
            floors = floor_geometry(definition, native)
        except (OSError, ValueError):
            continue
        altitudes = floor_altitudes(floors)
        layers = list(match_tiles(resource, floors, assets[folder], counts[folder] > 1))
        if len(layers) != len(floors) or len(altitudes) != len(floors):
            continue
        for floor, used in layers:
            for (column, row), path in sorted(used.items()):
                tile_id = publish_tile(path, destination, f"cave-{region}-{floor}-{column}x{row}")
                bounds = tile_bounds(column, row, origin=(CAVE_GRID_ORIGIN, CAVE_GRID_ORIGIN), offset=region_origin(region))
                tiles.append({"server": server, "id": tile_id, "region": region, "bounds": bounds, "altitude": altitudes[floor]})
        regions.add(region)
    if not tiles:
        raise ValueError("No native cave minimap could be joined to its enabled geometry")
    manifest["tiles"] = [tile for tile in manifest["tiles"] if tile["server"] != server or tile.get("region") not in regions] + tiles
    publish_manifest(manifest_path, manifest)
    return len(tiles), len(regions), len(declared) - len(regions)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--server", required=True)
    parser.add_argument("--source", required=True, type=Path, help="Matching Media/minimap_d export")
    parser.add_argument("--client-assets", required=True, type=Path, help="Matching Data.pk2 export")
    parser.add_argument("--region-info", required=True, type=Path, help="Matching Media textdata/regioninfo.txt")
    parser.add_argument("--destination", required=True, type=Path, help="SROSTER_MAP_ASSETS directory")
    args = parser.parse_args()
    try:
        tiles, caves, skipped = import_caves(args.server, args.source, args.client_assets, args.region_info, args.destination)
    except (OSError, ValueError, KeyError, TypeError) as error:
        parser.exit(1, f"{error}\n")
    print(f"Prepared {tiles} tiles for {caves} cave regions on {args.server}. Unresolved regions: {skipped}.")


if __name__ == "__main__":
    main()
