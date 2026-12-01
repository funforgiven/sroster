"""Inspect native outdoor terrain for the private route planner."""

import argparse
from dataclasses import dataclass
from functools import lru_cache
import json
import math
from pathlib import Path
from struct import Struct

from nav_binary import Cursor
from route_objects import ObjectCatalog


SIGNATURE = b"JMXVNVM 1000"
LIMIT = 2 * 1024 * 1024
TILES = 96
TILE_WIDTH = 20
WIDTH = TILES * TILE_WIDTH
NO_INDEX = 0xFFFF
BLOCK_SOURCE_TO_TARGET = 0x02
BLOCK_TARGET_TO_SOURCE = 0x01
LOCAL = 0x04
GLOBAL = 0x08

WORD = Struct("<H")
COUNT = Struct("<I")
COUNTS = Struct("<II")
OBJECT = Struct("<IfffhfHHBBHH")
LINK = Struct("<HHH")
CELL = Struct("<ffffB")
LOCAL_EDGE = Struct("<ffffBbbHH")
GLOBAL_EDGE = Struct("<ffffBbbHHHH")
TILE = Struct("<IHH")
COMPACT_TILE = Struct("<HH")
HEIGHT = Struct("<f")
PLANE_COUNT = 36


@dataclass(frozen=True, slots=True)
class Placement:
    asset: int
    position: tuple[float, float, float]
    kind: int
    yaw: float
    uid: int
    region: int
    large: bool
    structure: bool
    links: tuple[tuple[int, int, int], ...]

    def project(self, vertices):
        """Project object-local XYZ into the containing mesh section."""
        # The NVM stores the pose relative to the file's section. The object
        # owner region is part of its identity even when another file lists it.
        x, y, z = self.position
        cosine, sine = math.cos(self.yaw), math.sin(self.yaw)
        return tuple((x + ox * cosine - oy * sine, y + ox * sine + oy * cosine, z + oz)
                     for ox, oy, oz in vertices)


@dataclass(frozen=True, slots=True)
class Cell:
    bounds: tuple[float, float, float, float]
    objects: tuple[int, ...]

    def has_side_segment(self, side, segment):
        left, bottom, right, top = self.bounds
        x0, y0, x1, y1 = segment
        if side in (0, 2):
            side_y = top if side == 0 else bottom
            return y0 == y1 == side_y and all(left <= x <= right for x in (x0, x1))
        side_x = right if side == 1 else left
        return x0 == x1 == side_x and all(bottom <= y <= top for y in (y0, y1))


@dataclass(frozen=True, slots=True)
class Edge:
    segment: tuple[float, float, float, float]
    flags: int
    sides: tuple[int, int]
    cells: tuple[int, int]
    regions: tuple[int, int]

    def reverse_key(self):
        origin, target = self.regions
        x0, y0, x1, y1 = self.segment
        dx = ((origin & 255) - (target & 255)) * WIDTH
        dy = ((origin >> 8) - (target >> 8)) * WIDTH
        return (x0 + dx, y0 + dy, x1 + dx, y1 + dy), self.sides[::-1], self.cells[::-1], self.regions[::-1]

    def key(self):
        return self.segment, self.sides, self.cells, self.regions


@dataclass(frozen=True, slots=True)
class Section:
    region: int
    objects: tuple[Placement, ...]
    cells: tuple[Cell, ...]
    open_cells: int
    local_edges: tuple[Edge, ...]
    global_edges: tuple[Edge, ...]
    tiles: tuple[tuple[int, int, int | None], ...]
    heights: tuple[float, ...]
    surfaces: bytes | None
    surface_heights: tuple[float, ...] | None

    def tile(self, x, y):
        if 0 <= x < WIDTH and 0 <= y < WIDTH:
            return self.tiles[int(y // TILE_WIDTH) * TILES + int(x // TILE_WIDTH)]
        return None

    def is_open(self, x, y):
        tile = self.tile(x, y)
        return tile is not None and tile[0] < self.open_cells and tile[1] & 1 == 0


def placement(cursor):
    asset, x, z, y, kind, yaw, uid, _reserved, large, structure, region, count = cursor.read(OBJECT)
    if not all(math.isfinite(value) for value in (x, y, z, yaw)) or large not in (0, 1) or structure not in (0, 1):
        raise ValueError("invalid native object placement")
    return Placement(asset, (x, y, z), kind, yaw, uid, region, bool(large), bool(structure),
                     tuple(cursor.array(LINK, count)))


def rectangle(cursor, object_count):
    x0, y0, x1, y1, count = cursor.read(CELL)
    objects = tuple(index for (index,) in cursor.array(WORD, count))
    if not (0 <= x0 < x1 <= WIDTH and 0 <= y0 < y1 <= WIDTH) or any(index >= object_count for index in objects):
        raise ValueError("invalid native terrain cell")
    return Cell((x0, y0, x1, y1), objects)


def edges(cursor, region, cell_count, *, global_edge):
    count, = cursor.read(COUNT)
    layout = GLOBAL_EDGE if global_edge else LOCAL_EDGE
    values = {}
    for x0, y0, x1, y1, flags, left, right, source, target, *regions in cursor.array(layout, count):
        if not regions:
            regions = (region, region)
        if (regions[0] != region or source >= cell_count
                or (regions[1] == region and target != NO_INDEX and target >= cell_count)
                or not all(0 <= p <= WIDTH for p in (x0, y0, x1, y1))
                or (x0 == x1) == (y0 == y1)):
            raise ValueError("invalid native terrain edge")
        edge = Edge((x0, y0, x1, y1), flags, (left, right), (source, target), tuple(regions))
        prior = values.setdefault(edge.key(), edge)
        if prior.flags != edge.flags:
            raise ValueError("conflicting native terrain edges")
    return tuple(values.values())


def terrain_grids(cursor, cells):
    grid_bytes = len(cursor.raw) - cursor.offset
    height_count = (TILES + 1)**2
    plane_bytes = PLANE_COUNT * (1 + HEIGHT.size)
    standard_size = TILES**2 * TILE.size + height_count * HEIGHT.size
    compact_size = TILES**2 * COMPACT_TILE.size + height_count * HEIGHT.size
    if grid_bytes == standard_size + plane_bytes:
        tiles = tuple(cursor.array(TILE, TILES**2))
    elif grid_bytes in (compact_size, compact_size + plane_bytes):
        # Compact Legion sections keep a 16-bit cell index and flags but omit
        # the texture index. Some also omit the entire surface plane map.
        tiles = tuple((cell, flags, None) for cell, flags in cursor.array(COMPACT_TILE, TILES**2))
    else:
        raise ValueError("unsupported native terrain grid layout")
    heights = tuple(value for (value,) in cursor.array(HEIGHT, height_count))
    surfaces = surface_heights = None
    if cursor.offset < len(cursor.raw):
        surfaces = bytes(cursor.take(PLANE_COUNT))
        surface_heights = tuple(value for (value,) in cursor.array(HEIGHT, PLANE_COUNT))
    if not all(math.isfinite(value) for grid in (heights, surface_heights or ()) for value in grid):
        raise ValueError("invalid native terrain height")
    for index, (cell, _flags, _texture) in enumerate(tiles):
        if cell >= len(cells):
            raise ValueError("invalid native terrain tile cell")
        x, y = (index % TILES) * TILE_WIDTH, (index // TILES) * TILE_WIDTH
        x0, y0, x1, y1 = cells[cell].bounds
        if not (x0 <= x and x + TILE_WIDTH <= x1 and y0 <= y and y + TILE_WIDTH <= y1):
            raise ValueError("terrain tile lies outside its native cell")
    return tiles, heights, surfaces, surface_heights


def decode_section(region, raw):
    if not 1 <= region < 0x8000 or len(raw) > LIMIT:
        raise ValueError("unsupported outdoor terrain section")
    cursor = Cursor(raw)
    if cursor.take(len(SIGNATURE)) != SIGNATURE:
        raise ValueError("unsupported terrain signature")
    count, = cursor.read(WORD)
    objects = tuple(placement(cursor) for _ in range(count))
    count, open_count = cursor.read(COUNTS)
    if not 0 <= open_count <= count <= TILES * TILES:
        raise ValueError("invalid native terrain cell counts")
    cells = tuple(rectangle(cursor, len(objects)) for _ in range(count))
    global_edges = edges(cursor, region, count, global_edge=True)
    local_edges = edges(cursor, region, count, global_edge=False)
    grids = terrain_grids(cursor, cells)
    return Section(region, objects, cells, open_count, local_edges, global_edges, *grids)


def read_section(root, region):
    if not 1 <= region < 0x8000:
        raise ValueError("use an outdoor section ID")
    with (root / f"nv_{region:04x}.nvm").open("rb") as stream:
        return decode_section(region, stream.read(LIMIT + 1))


def can_cross(edge, flag, direction):
    # Underpasses, entrances, siege flags and unknown bits need other
    # native evidence before treating them as plain terrain connections.
    return (edge.flags & flag == flag
            and edge.flags & ~(flag | BLOCK_SOURCE_TO_TARGET | BLOCK_TARGET_TO_SOURCE) == 0
            and edge.flags & direction == 0 and NO_INDEX not in edge.cells
            and edge.sides[0] in range(4) and edge.sides[1] == (edge.sides[0] + 2) % 4)


def local_connections(section):
    for edge in section.local_edges:
        source, target = edge.cells
        if (source == target or max(source, target) >= section.open_cells
                or not section.cells[source].has_side_segment(edge.sides[0], edge.segment)
                or not section.cells[target].has_side_segment(edge.sides[1], edge.segment)):
            continue
        if can_cross(edge, LOCAL, BLOCK_SOURCE_TO_TARGET):
            yield source, target, edge.segment
        if can_cross(edge, LOCAL, BLOCK_TARGET_TO_SOURCE):
            yield target, source, edge.segment


def shared_connections(section, neighbor):
    row_delta = (neighbor.region >> 8) - (section.region >> 8)
    col_delta = (neighbor.region & 255) - (section.region & 255)
    if abs(row_delta) + abs(col_delta) != 1:
        return
    # 0 is +Y, 1 is +X, 2 is -Y and 3 is -X in the observed vSRO sections.
    side = {(1, 0): 0, (0, 1): 1, (-1, 0): 2, (0, -1): 3}[row_delta, col_delta]
    reciprocal = {edge.key(): edge for edge in neighbor.global_edges if edge.regions[1] == section.region}
    for edge in section.global_edges:
        source, target = edge.cells
        if (edge.regions[1] != neighbor.region or edge.sides[0] != side
                or source >= section.open_cells or target >= neighbor.open_cells
                or not can_cross(edge, GLOBAL, BLOCK_SOURCE_TO_TARGET)):
            continue
        other = reciprocal.get(edge.reverse_key())
        if (other is not None and can_cross(other, GLOBAL, BLOCK_TARGET_TO_SOURCE)
                and section.cells[source].has_side_segment(side, edge.segment)
                and neighbor.cells[target].has_side_segment(other.sides[0], other.segment)):
            yield source, target, edge.segment


def inspect(root, regions, *, catalog=None):
    @lru_cache(maxsize=32)
    def load(region):
        try:
            return read_section(root, region)
        except FileNotFoundError:
            return None

    for region in regions:
        section = load(region)
        if section is None:
            raise ValueError(f"terrain section {region:04x} is missing")
        neighbors = {}
        for target in sorted({edge.regions[1] for edge in section.global_edges if 1 <= edge.regions[1] < 0x8000}):
            neighbor = load(target)
            neighbors[f"{target:04x}"] = None if neighbor is None else sum(1 for _ in shared_connections(section, neighbor))
        result = {
            "region": f"{region:04x}", "cells": len(section.cells), "open_cells": section.open_cells,
            "object_placements": len(section.objects), "object_link_records": sum(len(obj.links) for obj in section.objects),
            "open_cells_with_objects": sum(bool(cell.objects) for cell in section.cells[:section.open_cells]),
            "has_tile_textures": section.tiles[0][2] is not None, "has_surface_planes": section.surfaces is not None,
            "local_connections": sum(1 for _ in local_connections(section)), "neighbor_connections": neighbors,
        }
        if catalog is not None:
            result["collision"] = inspect_collision(section, catalog)
        yield result


def inspect_collision(section, catalog):
    resolved = empty = outside_section = 0
    unavailable = set()
    for placement in section.objects:
        try:
            mesh = catalog.mesh(placement.asset)
        except (OSError, ValueError):
            unavailable.add(placement.asset)
            continue
        if mesh is None or not mesh.vertices:
            empty += 1
            continue
        resolved += 1
        vertices = placement.project(mesh.vertices)
        xs, ys, _ = zip(*vertices)
        outside_section += max(xs) < 0 or min(xs) > WIDTH or max(ys) < 0 or min(ys) > WIDTH
    return {
        "placed_meshes": resolved, "placements_explicitly_without_mesh": empty,
        "meshes_outside_section": outside_section, "unavailable_asset_ids": sorted(unavailable),
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path, help="Authorized export of Data.pk2/navmesh")
    parser.add_argument("regions", nargs="+", help="Hex outdoor region IDs, for example 61a8")
    parser.add_argument("--client-assets", type=Path, help="Matching Data.pk2 export root for placed collision meshes")
    args = parser.parse_args()
    try:
        catalog = ObjectCatalog(args.client_assets, args.source / "object.ifo") if args.client_assets else None
        result = list(inspect(args.source, (int(region, 16) for region in args.regions), catalog=catalog))
    except (OSError, ValueError) as error:
        parser.exit(1, f"{error}\n")
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
