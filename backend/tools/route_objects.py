"""Resolve placed objects to native collision triangles and edges."""

from dataclasses import dataclass
from functools import lru_cache
import math
from pathlib import PurePosixPath
import re
from struct import Struct

from nav_binary import Cursor


INDEX_SIGNATURE = "JMXVOBJI1000"
INDEX_ROW = re.compile(r'\s*([0-9]+)\s+0x[0-9a-fA-F]{1,8}\s+"([^"]+)"\s*')
MAX_ASSET_BYTES = 32 * 1024 * 1024
MAX_TEXT_BYTES = 4096
NO_CELL = 0xFFFF
EDGE_EVENTS = 0x01
CELL_EVENTS = 0x02
EVENT_LIST = 0x04
# Legion files with this bit have the same record widths and no extra tail.
OBSERVED_NAV_FLAGS = EDGE_EVENTS | CELL_EVENTS | EVENT_LIST | 0x08

U8 = Struct("<B")
U16 = Struct("<H")
U32 = Struct("<I")
VERTEX = Struct("<fffB")
TRIANGLE = Struct("<HHHH")
EDGE = Struct("<HHHHB")
GRID = Struct("<ffIII")
COLLISION_BOXES = Struct("<12f")


@dataclass(frozen=True, slots=True)
class Triangle:
    vertices: tuple[int, int, int]
    flags: int
    event: int | None


@dataclass(frozen=True, slots=True)
class ObjectEdge:
    vertices: tuple[int, int]
    cells: tuple[int, int]
    flags: int
    event: int | None


@dataclass(frozen=True, slots=True)
class OutlineGrid:
    origin: tuple[float, float]
    width: int
    height: int
    cells: tuple[tuple[int, ...], ...]


@dataclass(frozen=True, slots=True)
class ObjectMesh:
    vertices: tuple[tuple[float, float, float], ...]
    bisectors: tuple[int, ...]
    triangles: tuple[Triangle, ...]
    outline: tuple[ObjectEdge, ...]
    inline: tuple[ObjectEdge, ...]
    events: tuple[str, ...]
    outline_grid: OutlineGrid
    flags: int


def project_vertices(vertices, position, yaw):
    x, y, z = position
    cosine, sine = math.cos(yaw), math.sin(yaw)
    return tuple((x + ox * cosine - oy * sine, y + ox * sine + oy * cosine, z + oz)
                 for ox, oy, oz in vertices)


def bounded_read(path, limit):
    with path.open("rb") as stream:
        data = stream.read(limit + 1)
    if len(data) > limit:
        raise ValueError(f"{path.name}: native asset exceeds the size limit")
    return data


def client_path(value):
    parts = value.replace("\\", "/").split("/")
    if not value.isprintable() or any(part in ("", ".", "..") or ":" in part for part in parts):
        raise ValueError("invalid client asset reference")
    return PurePosixPath(*(part.casefold() for part in parts))


def read_index(path):
    lines = bounded_read(path, 4 * 1024 * 1024).decode("cp949").splitlines()
    if len(lines) < 2 or lines[0] != INDEX_SIGNATURE or not lines[1].strip().isdecimal():
        raise ValueError("unsupported native object index")
    assets = {}
    for number, line in enumerate(lines[2:], 3):
        if not line.strip():
            continue
        match = INDEX_ROW.fullmatch(line)
        if match is None:
            raise ValueError(f"invalid object index row {number}")
        ident = int(match[1])
        if ident > 0xFFFFFFFF or ident in assets:
            raise ValueError(f"invalid or repeated asset ID at object index row {number}")
        assets[ident] = client_path(match[2])
    if len(assets) != int(lines[1]):
        raise ValueError("object index does not match its native row count")
    return assets


def read_text(cursor):
    size, = cursor.read(U32)
    if size > MAX_TEXT_BYTES:
        raise ValueError("unsupported native asset string length")
    return bytes(cursor.take(size)).decode("cp949")


def reference_cursor(raw, signature, field):
    if len(raw) < field + U32.size or raw[:12] != signature:
        raise ValueError("unsupported native object resource")
    offset, = U32.unpack_from(raw, field)
    if offset == 0:
        return None
    if offset < field + U32.size or offset + U32.size > len(raw):
        raise ValueError("invalid collision resource offset")
    return Cursor(raw, offset)


def read_reference(raw, signature, field):
    cursor = reference_cursor(raw, signature, field)
    if cursor is None:
        return None
    target = read_text(cursor)
    return client_path(target) if target else None


def read_triangles(cursor, vertices, flags):
    count, = cursor.read(U32)
    if count > NO_CELL:
        raise ValueError("invalid object mesh triangle count")
    result = []
    for _ in range(count):
        a, b, c, kind = cursor.read(TRIANGLE)
        if max(a, b, c) >= vertices or len({a, b, c}) != 3:
            raise ValueError("invalid object mesh triangle vertices")
        event = cursor.read(U8)[0] if flags & CELL_EVENTS else None
        result.append(Triangle((a, b, c), kind, event))
    return tuple(result)


def read_edges(cursor, vertices, triangles, flags):
    count, = cursor.read(U32)
    result = []
    for _ in range(count):
        a, b, source, target, kind = cursor.read(EDGE)
        if (max(a, b) >= vertices or a == b or source >= triangles
                or (target != NO_CELL and target >= triangles)):
            raise ValueError("invalid object mesh edge indices")
        event = cursor.read(U8)[0] if flags & EDGE_EVENTS else None
        result.append(ObjectEdge((a, b), (source, target), kind, event))
    return tuple(result)


def read_outline_grid(cursor, outline_count):
    x, y, width, height, count = cursor.read(GRID)
    if not math.isfinite(x) or not math.isfinite(y) or width * height != count:
        raise ValueError("invalid object mesh outline grid")
    cells = []
    for _ in range(count):
        size, = cursor.read(U32)
        refs = tuple(index for (index,) in cursor.array(U16, size))
        if any(index >= outline_count for index in refs):
            raise ValueError("invalid object mesh outline grid index")
        cells.append(refs)
    return OutlineGrid((x, y), width, height, tuple(cells))


def decode_mesh(raw):
    if len(raw) < 60 or raw[:12] != b"JMXVBMS 0110":
        raise ValueError("unsupported native object mesh signature")
    offset, skinned_offset = Struct("<II").unpack_from(raw, 40)
    flags, = U32.unpack_from(raw, 56)
    if skinned_offset or flags & ~OBSERVED_NAV_FLAGS:
        raise ValueError("unsupported native object collision mode")
    if offset == 0:
        return None
    if not 60 <= offset < len(raw):
        raise ValueError("invalid native object mesh offset")
    cursor = Cursor(raw, offset)
    count, = cursor.read(U32)
    if count > 0x10000:
        raise ValueError("invalid object mesh vertex count")
    vertices = []
    bisectors = []
    for x, height, y, bisector in cursor.array(VERTEX, count):
        if not all(math.isfinite(coord) for coord in (x, y, height)):
            raise ValueError("invalid object mesh position")
        vertices.append((x, y, height))
        bisectors.append(bisector)
    triangles = read_triangles(cursor, count, flags)
    outline = read_edges(cursor, count, len(triangles), flags)
    inline = read_edges(cursor, count, len(triangles), flags)
    events = tuple(read_text(cursor) for _ in range(cursor.read(U32)[0])) if flags & EVENT_LIST else ()
    grid = read_outline_grid(cursor, len(outline))
    if cursor.offset != len(raw):
        raise ValueError("unrecognized native object mesh tail")
    return ObjectMesh(tuple(vertices), tuple(bisectors), triangles, outline, inline, events, grid, flags)


class ObjectCatalog:
    def __init__(self, root, index=None):
        self.root = root.resolve(strict=True)
        if not self.root.is_dir():
            raise ValueError("native client asset root must be a directory")
        self.assets = read_index(index) if index is not None else {}

    @lru_cache(maxsize=256)
    def directory(self, path):
        entries = {}
        for child in path.iterdir():
            key = child.name.casefold()
            entries[key] = None if key in entries else child
        return entries

    def asset_path(self, reference):
        path = self.root
        for part in reference.parts:
            directory = self.directory(path)
            if part not in directory:
                raise FileNotFoundError(f"native asset is missing: {reference}")
            child = directory[part]
            if child is None:
                raise ValueError(f"ambiguous native asset reference: {reference}")
            path = child.resolve(strict=True)
            if not path.is_relative_to(self.root):
                raise ValueError("native asset reference leaves the configured root")
        return path

    def mesh(self, asset):
        path = self.assets.get(asset)
        if path is None:
            raise FileNotFoundError(f"unknown native asset ID {asset}")
        return self.mesh_reference(path)

    @lru_cache(maxsize=128)
    def collision_bounds(self, reference):
        raw = bounded_read(self.asset_path(reference), MAX_ASSET_BYTES)
        cursor = reference_cursor(raw, b"JMXVRES 0109", 40)
        if cursor is None:
            return None
        read_text(cursor)
        boxes = cursor.read(COLLISION_BOXES)
        matrix, = cursor.read(U32)
        if matrix or not all(math.isfinite(value) for value in boxes):
            return None
        limits = tuple((boxes[index], boxes[index + 3], boxes[index + 6], boxes[index + 9]) for index in (0, 2, 1))
        if any(a > b or c > d for a, b, c, d in limits):
            return None
        return tuple(min(a, c) for a, _, c, _ in limits), tuple(max(b, d) for _, b, _, d in limits)

    @lru_cache(maxsize=512)
    def mesh_reference(self, path):
        # An index entry names a resource or compound. A compound can name a
        # collision BSR, and a resource can name a collision BMS.
        if path.suffix == ".cpd":
            path = read_reference(bounded_read(self.asset_path(path), MAX_ASSET_BYTES), b"JMXVCPD 0101", 12)
            if path is None:
                return None
            if path.suffix != ".bsr":
                raise ValueError("unsupported native compound collision reference")
        if path.suffix == ".bsr":
            path = read_reference(bounded_read(self.asset_path(path), MAX_ASSET_BYTES), b"JMXVRES 0109", 40)
            if path is None:
                return None
        if path.suffix != ".bms":
            raise ValueError("unsupported native mesh reference")
        return decode_mesh(bounded_read(self.asset_path(path), MAX_ASSET_BYTES))
