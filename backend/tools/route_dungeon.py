"""Read the matched native cave definition for private route calculation."""

import argparse
from dataclasses import dataclass
import json
import math
from pathlib import Path, PurePosixPath
from struct import Struct

from nav_binary import Cursor
from route_objects import ObjectCatalog, U8, U16, U32, bounded_read, client_path, project_vertices, read_text


SIGNATURE = b"JMXVDOF 0101"
CAVE_BIT = 0x8000
MAX_DUNGEON_BYTES = 16 * 1024 * 1024
MAX_BLOCKS = 4096
MAX_DECORATIONS = 16384
OFFSETS = Struct("<8I")
PLACEMENT = Struct("<I4fI6f")
DECORATION = Struct("<9fI")
VECTOR = Struct("<3f")
COLLISION = 2
WATER = 4
XYZ = tuple[float, float, float]


@dataclass(frozen=True, slots=True)
class CollisionObject:
    asset: PurePosixPath
    position: XYZ
    rotation: XYZ
    scale: XYZ


@dataclass(frozen=True, slots=True)
class Block:
    asset: PurePosixPath
    position: XYZ
    yaw: float
    room: int
    floor: int
    connected: tuple[int, ...]
    objects: tuple[CollisionObject, ...]

    def project(self, vertices):
        return project_vertices(vertices, self.position, self.yaw)


@dataclass(frozen=True, slots=True)
class Dungeon:
    region: int
    bounds: tuple[XYZ, XYZ]
    blocks: tuple[Block, ...]


def cave_region(value):
    if -CAVE_BIT <= value < 0:
        value += 2 * CAVE_BIT
    if not CAVE_BIT <= value < 2 * CAVE_BIT:
        raise ValueError("Use a native cave region")
    return value


def dungeon_paths(path):
    raw = bounded_read(path, 128 * 1024)
    table = raw.decode("utf-16" if raw.startswith((b"\xff\xfe", b"\xfe\xff")) else "cp949")
    active = {}
    for line in table.splitlines():
        if not line.strip() or line.lstrip().startswith("//"):
            continue
        service, slot, name = (field.strip() for field in line.split("\t"))
        if service not in ("0", "1") or not slot.isascii() or not slot.isdecimal():
            raise ValueError("invalid native dungeon table row")
        region = CAVE_BIT + int(slot)
        if not CAVE_BIT <= region < 2 * CAVE_BIT:
            raise ValueError("invalid native dungeon slot")
        if service == "0":
            continue
        if region in active or not name.startswith('"') or not name.endswith('"'):
            raise ValueError("invalid or repeated enabled dungeon")
        reference = client_path(name[1:-1])
        if reference.suffix != ".dof" or reference.parts[0] != "dungeon":
            raise ValueError("invalid native dungeon resource")
        active[region] = reference
    return active


def coordinates(values):
    x, z, y = values
    if not all(math.isfinite(value) for value in values):
        raise ValueError("invalid native dungeon coordinate")
    return x, y, z


def read_indices(cursor, count):
    size, = cursor.read(U32)
    if size > count:
        raise ValueError("invalid native dungeon block reference count")
    values = tuple(index for (index,) in cursor.array(U32, size))
    if any(index >= count for index in values):
        raise ValueError("invalid native dungeon block reference")
    return values


def read_objects(cursor):
    count, = cursor.read(U32)
    collision_count, = cursor.read(U32)
    if not collision_count <= count <= MAX_DECORATIONS:
        raise ValueError("invalid native dungeon decoration count")
    result = []
    for _ in range(count):
        read_text(cursor)
        asset = read_text(cursor)
        *values, flags = cursor.read(DECORATION)
        if flags & ~(COLLISION | WATER):
            raise ValueError("unsupported native dungeon decoration flags")
        if flags & WATER:
            cursor.take(4)
        cursor.take(8)
        if flags & COLLISION:
            # The rotation arrives as roll, yaw, pitch. Keep that order.
            rotation = tuple(values[3:6])
            if not all(math.isfinite(angle) for angle in rotation):
                raise ValueError("invalid native dungeon object rotation")
            result.append(CollisionObject(client_path(asset), coordinates(values[:3]), rotation, coordinates(values[6:])))
    if len(result) != collision_count:
        raise ValueError("native dungeon collision count disagrees with decoration flags")
    return tuple(result)


def read_block(cursor, count):
    asset = client_path(read_text(cursor))
    if asset.suffix != ".bsr":
        raise ValueError("unsupported native dungeon room asset")
    read_text(cursor)
    _, x, z, y, yaw, *_ = cursor.read(PLACEMENT)
    if not math.isfinite(yaw):
        raise ValueError("invalid native dungeon block yaw")
    cursor.take(20)  # Native fixed fog parameters and reserved field.
    for expected_flag, size in ((1, 16), (2, 28)):
        flag, = cursor.read(U8)
        if flag == expected_flag:
            cursor.take(size)
        elif flag != 0:
            raise ValueError("unsupported native dungeon fog layout")
    read_text(cursor)
    room, = cursor.read(U32)
    floor, = cursor.read(U32)
    connected = read_indices(cursor, count)
    read_indices(cursor, count)  # Visibility and walking have separate index lists.
    objects = read_objects(cursor)
    points, = cursor.read(U32)
    if points > MAX_DECORATIONS:
        raise ValueError("invalid native dungeon point count")
    for _ in range(points):
        read_text(cursor)
        cursor.take(60)
    return Block(asset, coordinates((x, z, y)), yaw, room, floor, connected, objects)


def decode_dungeon(raw, expected_region):
    if not raw.startswith(SIGNATURE):
        raise ValueError("unsupported native dungeon definition")
    cursor = Cursor(raw, len(SIGNATURE))
    offsets = cursor.read(OFFSETS)
    cursor.take(4)  # Object type.
    read_text(cursor)
    cursor.take(8)
    region, = cursor.read(U16)
    blocks_offset, *_other_offsets, bounds_offset = offsets
    if region != expected_region:
        raise ValueError("native dungeon header and enabled region disagree")
    if (not all(not offset or cursor.offset <= offset < len(raw) for offset in offsets)
            or not blocks_offset or not bounds_offset):
        raise ValueError("invalid native dungeon offsets")

    lower, upper = bounds = tuple(coordinates(values) for values in Cursor(raw, bounds_offset).array(VECTOR, 2))
    if any(lo > hi for lo, hi in zip(lower, upper)):
        raise ValueError("invalid native dungeon bounds")
    # Only the first vector pair is the dungeon AABB. The second box is kept
    # out of route calculations. The next table delimits the block bytes.
    block_end = min((offset for offset in offsets if offset > blocks_offset), default=len(raw))
    cursor = Cursor(raw[:block_end], blocks_offset)
    count, = cursor.read(U32)
    if not 1 <= count <= MAX_BLOCKS:
        raise ValueError("invalid native dungeon block count")
    blocks = tuple(read_block(cursor, count) for _ in range(count))
    if cursor.offset != block_end or any(index in block.connected for index, block in enumerate(blocks)):
        raise ValueError("invalid native dungeon block table")
    return Dungeon(region, bounds, blocks)


def read_dungeon(catalog, region):
    region = cave_region(region)
    table = catalog.asset_path(PurePosixPath("dungeon/dungeoninfo.txt"))
    path = dungeon_paths(table).get(region)
    if path is None:
        raise ValueError("no enabled native dungeon for this region")
    return decode_dungeon(bounded_read(catalog.asset_path(path), MAX_DUNGEON_BYTES), region)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("client_assets", type=Path, help="Matching private Data.pk2 export")
    parser.add_argument("region", type=lambda value: int(value, 0), help="Native cave region in decimal or hexadecimal")
    args = parser.parse_args()
    try:
        dungeon = read_dungeon(ObjectCatalog(args.client_assets), args.region)
    except (OSError, ValueError) as error:
        parser.exit(1, f"{error}\n")
    print(json.dumps({
        "region": dungeon.region,
        "blocks": len(dungeon.blocks),
        "directed_connections": sum(len(block.connected) for block in dungeon.blocks),
        "collision_objects": sum(len(block.objects) for block in dungeon.blocks),
    }))


if __name__ == "__main__":
    main()
