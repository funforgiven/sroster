"""Probe outdoor walking surfaces and directed seams from local client data."""

import argparse
from dataclasses import asdict, dataclass, field
import json
import math
from pathlib import Path

from route_events import gate_entries
from route_objects import NO_CELL, ObjectCatalog, ObjectEdge, ObjectMesh
from route_terrain import (
    BLOCK_SOURCE_TO_TARGET,
    BLOCK_TARGET_TO_SOURCE,
    TILE_WIDTH,
    TILES,
    WIDTH,
    local_connections,
    read_section,
)


# The geometry is in native tenths of a phBot world unit. Height tolerances
# follow the documented OpenRoad movement model until live comparison.
STANDING_HEIGHT = 20.0
WALL_HEIGHT_BAND = 100.0
MAX_STEP_HEIGHT = 30.0
LINK_ALIGNMENT = 3.0
BOUNDARY_PROBE = 0.05
EPSILON = 1e-6
ICE_PLANE = 2
PLANE_WIDTH = WIDTH // 6
UNDERPASS = 0x10
UNRESOLVED_EDGE_FLAGS = 0xE0

XYZ = tuple[float, float, float]


@dataclass(frozen=True, slots=True)
class Face:
    cell: int
    placement: int | None = None


@dataclass(frozen=True, slots=True)
class SurfacePoint:
    face: Face
    position: XYZ


@dataclass(frozen=True, slots=True)
class Portal:
    source: Face
    destination: Face
    from_edge: tuple[XYZ, XYZ]
    to_edge: tuple[XYZ, XYZ]


@dataclass(frozen=True, slots=True)
class ProjectedObject:
    vertices: tuple[XYZ, ...]
    mesh: ObjectMesh
    gate_events: dict[ObjectEdge, tuple[int, ...]] = field(init=False, compare=False, repr=False)
    gate_rim: tuple[tuple[XYZ, XYZ], ...] = field(init=False)

    def __post_init__(self):
        events = dict(gate_entries(self.mesh))
        object.__setattr__(self, "gate_events", events)
        object.__setattr__(self, "gate_rim", tuple(self.segment(edge) for edge in events))

    def triangle(self, index):
        return tuple(self.vertices[i] for i in self.mesh.triangles[index].vertices)

    def segment(self, edge):
        return tuple(self.vertices[i] for i in edge.vertices)

    def uses_edge(self, cell, edge):
        triangle = self.mesh.triangles[cell]
        return triangle.flags == 0 and set(edge.vertices).issubset(triangle.vertices)


def cross(a, b, c):
    return (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])


def triangle_height(triangle, point):
    a, b, c = triangle
    area = cross(a, b, c)
    if abs(area) <= EPSILON:
        return None
    weights = (cross(b, c, point) / area, cross(c, a, point) / area, cross(a, b, point) / area)
    if min(weights) < -EPSILON:
        return None
    return sum(vertex[2] * weight for vertex, weight in zip(triangle, weights))


def ice_height(section, point):
    x, y = point
    plane = min(int(y // PLANE_WIDTH), 5) * 6 + min(int(x // PLANE_WIDTH), 5)
    if section.surfaces is not None and section.surfaces[plane] == ICE_PLANE:
        return section.surface_heights[plane]
    return None


def terrain_height(section, point):
    x, y = point
    if not (0 <= x <= WIDTH and 0 <= y <= WIDTH):
        return None
    tx, ty = x / TILE_WIDTH, y / TILE_WIDTH
    col, row = min(int(tx), TILES - 1), min(int(ty), TILES - 1)
    offset = row * (TILES + 1) + col
    x_ratio, y_ratio = tx - col, ty - row
    first = section.heights[offset:offset + 2]
    second = section.heights[offset + TILES + 1:offset + TILES + 3]
    low = first[0] + (first[1] - first[0]) * x_ratio
    high = second[0] + (second[1] - second[0]) * x_ratio
    height = low + (high - low) * y_ratio
    ice = ice_height(section, point)
    return max(height, ice) if ice is not None else height


def interpolate(start, end, ratio):
    return tuple(lo + (hi - lo) * ratio for lo, hi in zip(start, end))


def grid_intervals(start, end):
    low, high = 0.0, 1.0
    for a, b in zip(start, end):
        delta = b - a
        if delta == 0:
            if not 0 <= a <= WIDTH:
                return iter(())
            continue
        left, right = sorted((-a / delta, (WIDTH - a) / delta))
        low, high = max(low, left), min(high, right)
    if high <= low:
        return iter(())
    breaks = {low, high}
    for lo, hi in zip(start, end):
        first = max(1, math.floor(min(lo, hi) / TILE_WIDTH) + 1)
        last = min(TILES, math.ceil(max(lo, hi) / TILE_WIDTH))
        if first < last:
            breaks.update(ratio for line in range(first, last)
                          if low < (ratio := (line * TILE_WIDTH - lo) / (hi - lo)) < high)
    ordered = sorted(breaks)
    return zip(ordered, ordered[1:])


def segment_crossing(start, end, a, b):
    """Return movement and edge fractions at a transverse crossing."""
    from_side, to_side = cross(a, b, start), cross(a, b, end)
    if from_side * to_side >= 0:
        return None
    ratio = from_side / (from_side - to_side)
    point = interpolate(start, end, ratio)
    axis = 0 if abs(b[0] - a[0]) > abs(b[1] - a[1]) else 1
    edge_ratio = (point[axis] - a[axis]) / (b[axis] - a[axis])
    return (ratio, edge_ratio, from_side) if 0 <= edge_ratio <= 1 else None


def on_segment_ratio(point, start, end):
    axis = 0 if abs(end[0] - start[0]) > abs(end[1] - start[1]) else 1
    delta = end[axis] - start[axis]
    if abs(delta) <= EPSILON:
        return 0.0 if math.dist(point[:2], start[:2]) <= EPSILON else None
    ratio = (point[axis] - start[axis]) / delta
    if 0 <= ratio <= 1 and math.dist(point[:2], interpolate(start[:2], end[:2], ratio)) <= EPSILON:
        return ratio
    return None


def rim_contacts(start, end, a, b):
    if crossing := segment_crossing(start, end, a, b):
        yield crossing[:2]
        return
    # Reject waypoints on the boundary and collinear traversal as well as
    # transverse crossings. Splitting a segment at the rim cannot bypass it.
    for at, point in ((0.0, start), (1.0, end)):
        if (edge_at := on_segment_ratio(point, a, b)) is not None:
            yield at, edge_at
    for edge_at, point in ((0.0, a), (1.0, b)):
        if (at := on_segment_ratio(point, start, end)) is not None:
            yield at, edge_at


def touches_gate_rim(rim, start, end, height_at):
    for a, b in rim:
        low, high = math.inf, -math.inf
        for at, edge_at in rim_contacts(start, end, a, b):
            foot = height_at(at)
            if foot is None:
                continue
            gap = interpolate(a, b, edge_at)[2] - foot
            low, high = min(low, gap), max(high, gap)
            if low <= MAX_STEP_HEIGHT and high >= -MAX_STEP_HEIGHT:
                return True
    return False


def edge_leaves_triangle(edge, triangle, side):
    a, b = edge
    interior = max((cross(a, b, point) for point in triangle), key=abs)
    if abs(interior) <= EPSILON:
        return None
    return side * interior > 0


def edge_permits(flags, *, leaving, outline=False):
    if flags & UNRESOLVED_EDGE_FLAGS or flags & UNDERPASS and (leaving or not outline):
        return False
    mask = BLOCK_SOURCE_TO_TARGET if leaving else BLOCK_TARGET_TO_SOURCE
    return flags & mask == 0


def same_edge(source, target):
    for reverse in (False, True):
        candidate = target[::-1] if reverse else target
        if all(math.dist(a, b) <= LINK_ALIGNMENT for a, b in zip(source, candidate)):
            return candidate
    return None


def inline_portals(index, obj):
    for edge in obj.mesh.inline:
        source, target = edge.cells
        if target == NO_CELL or source == target or edge.flags & UNDERPASS:
            continue
        if not all(obj.uses_edge(cell, edge) for cell in (source, target)):
            continue
        if edge in obj.gate_events:
            continue
        segment = obj.segment(edge)
        if edge_permits(edge.flags, leaving=True):
            yield Portal(Face(source, index), Face(target, index), segment, segment)
        if edge_permits(edge.flags, leaving=False):
            yield Portal(Face(target, index), Face(source, index), segment, segment)


class WalkingSection:
    def __init__(self, section, catalog):
        self.section = section
        self.region = section.region
        self.objects = {}
        self.unavailable = set()
        for index, placement in enumerate(section.objects):
            try:
                mesh = catalog.mesh(placement.asset)
            except (OSError, ValueError):
                self.unavailable.add(index)
                continue
            if mesh is not None and mesh.triangles:
                self.objects[index] = ProjectedObject(placement.project(mesh.vertices), mesh)
        self.gate_rim = tuple(edge for obj in self.objects.values() for edge in obj.gate_rim)

    def height_on(self, face, point):
        if face.placement is None:
            if not 0 <= face.cell < len(self.section.cells):
                return None
            left, bottom, right, top = self.section.cells[face.cell].bounds
            if left <= point[0] <= right and bottom <= point[1] <= top:
                return terrain_height(self.section, point)
            return None
        obj = self.objects.get(face.placement)
        if obj is None or not 0 <= face.cell < len(obj.mesh.triangles) or obj.mesh.triangles[face.cell].flags != 0:
            return None
        return triangle_height(obj.triangle(face.cell), point)

    def ground_face(self, point):
        tile = self.section.tile(*point)
        if tile and (self.section.is_open(*point) or ice_height(self.section, point) is not None):
            return Face(tile[0])
        return None

    def surfaces_at(self, point, observed_height):
        x, y = point
        tile = self.section.tile(x, y)
        if tile is None:
            return ()
        ground = self.ground_face(point)
        faces = [ground] if ground is not None else []
        for index in self.section.cells[tile[0]].objects:
            if (obj := self.objects.get(index)) is not None:
                faces.extend(Face(i, index) for i, tri in enumerate(obj.mesh.triangles) if tri.flags == 0)
        surfaces = []
        for face in faces:
            height = self.height_on(face, point)
            if height is not None and (observed_height is None or abs(height - observed_height) <= STANDING_HEIGHT):
                surfaces.append(SurfacePoint(face, (x, y, height)))
        if observed_height is not None:
            surfaces.sort(key=lambda p: abs(p.position[2] - observed_height))
        return tuple(surfaces)

    def direct_leg(self, face, start, end):
        """Check a segment within one known surface, including other objects' walls."""
        if any(not 0 <= coord <= WIDTH for point in (start, end) for coord in point):
            return "unavailable"
        if self.height_on(face, start) is None or self.height_on(face, end) is None:
            return "blocked"
        objects = {face.placement} if face.placement is not None else set()
        for lo, hi in grid_intervals(start, end):
            point = interpolate(start, end, (lo + hi) / 2)
            tile = self.section.tile(*point)
            if tile is None:
                return "unavailable"
            if face.placement is None and self.ground_face(point) != face:
                return "blocked"
            objects.update(self.section.cells[tile[0]].objects)
        if self.unavailable.intersection(objects):
            return "unavailable"
        height_at = lambda at: self.height_on(face, interpolate(start, end, at))
        return self.edge_clearance(objects, face.placement, start, end, height_at)

    def handoff_leg(self, placement, start, end):
        """Check blocking edges over a short native seam between two surfaces."""
        objects = {placement} if placement is not None else set()
        for lo, hi in grid_intervals(start[:2], end[:2]):
            tile = self.section.tile(*interpolate(start[:2], end[:2], (lo + hi) / 2))
            if tile is not None:
                objects.update(self.section.cells[tile[0]].objects)
        if self.unavailable.intersection(objects):
            return "unavailable"
        height_at = lambda at: start[2] + (end[2] - start[2]) * at
        return self.edge_clearance(objects, placement, start[:2], end[:2], height_at)

    def edge_clearance(self, objects, placement, start, end, height_at):
        for index in objects:
            if (obj := self.objects.get(index)) is not None and self.wall_crossed(
                    obj, index == placement, start, end, height_at):
                return "blocked"
        return "walkable"

    def wall_crossed(self, obj, standing_on, start, end, height_at):
        if touches_gate_rim(obj.gate_rim, start, end, height_at):
            return True
        for edges, outline in ((obj.mesh.outline, True), (obj.mesh.inline, False)):
            for edge in edges:
                flags = edge.flags
                if outline and not standing_on:
                    flags &= ~UNDERPASS
                if not flags & (BLOCK_SOURCE_TO_TARGET | BLOCK_TARGET_TO_SOURCE | UNDERPASS | UNRESOLVED_EDGE_FLAGS):
                    continue
                a, b = obj.segment(edge)
                crossing = segment_crossing(start, end, a, b)
                if crossing is None:
                    continue
                at, edge_at, side = crossing
                foot = height_at(at)
                if foot is None or abs(interpolate(a, b, edge_at)[2] - foot) > WALL_HEIGHT_BAND:
                    continue
                leaving = edge_leaves_triangle((a, b), obj.triangle(edge.cells[0]), side)
                if leaving is None or not edge_permits(flags, leaving=leaving, outline=outline):
                    return True
        return False

    def object_portals(self):
        for index, obj in self.objects.items():
            yield from inline_portals(index, obj)
            yield from self.linked_portals(index, obj)
            yield from self.ground_portals(index, obj)

    def linked_portals(self, index, obj):
        placement = self.section.objects[index]
        for other, to_edge, from_edge in placement.links:
            target = self.objects.get(other)
            if target is None or other == index or from_edge >= len(obj.mesh.outline) or to_edge >= len(target.mesh.outline):
                continue
            if (index, from_edge, to_edge) not in self.section.objects[other].links:
                continue
            left, right = obj.mesh.outline[from_edge], target.mesh.outline[to_edge]
            a, b = left.cells[0], right.cells[0]
            if not (obj.uses_edge(a, left) and target.uses_edge(b, right)
                    and edge_permits(left.flags, leaving=True, outline=True)
                    and edge_permits(right.flags, leaving=False, outline=True)):
                continue
            start = obj.segment(left)
            end = same_edge(start, target.segment(right))
            if end is not None:
                yield Portal(Face(a, index), Face(b, other), start, end)

    def terrain_portals(self):
        for source, target, (x0, y0, x1, y1) in local_connections(self.section):
            heights = tuple((x, y, terrain_height(self.section, (x, y))) for x, y in ((x0, y0), (x1, y1)))
            yield Portal(Face(source), Face(target), heights, heights)

    def ground_portals(self, index, obj):
        for edge in obj.mesh.outline:
            cell, target = edge.cells
            if target != NO_CELL or not obj.uses_edge(cell, edge):
                continue
            entering = edge_permits(edge.flags, leaving=False, outline=True)
            leaving = edge_permits(edge.flags, leaving=True, outline=True)
            if not entering and not leaving:
                continue
            a, b = obj.segment(edge)
            area = max((cross(a, b, corner) for corner in obj.triangle(cell)), key=abs)
            length = math.dist(a[:2], b[:2])
            if abs(area) <= EPSILON or length <= EPSILON:
                continue
            margin = math.copysign(BOUNDARY_PROBE / length, area)
            ox, oy = (b[1] - a[1]) * margin, (a[0] - b[0]) * margin
            # Split the outside probe by tile instead of guessing which terrain
            # cell lies next to a long or slanted outline.
            outside_a, outside_b = (a[0] + ox, a[1] + oy), (b[0] + ox, b[1] + oy)
            for lo, hi in grid_intervals(outside_a, outside_b):
                ground = self.ground_face(interpolate(outside_a, outside_b, (lo + hi) / 2))
                if ground is None:
                    continue
                rim = (interpolate(a, b, lo), interpolate(a, b, hi))
                floor = tuple((x, y, self.height_on(ground, (x, y))) for x, y, _ in rim)
                middle = interpolate(*rim, 0.5)
                height_checks = ((floor[0][2], rim[0][2]), (floor[1][2], rim[1][2]),
                                 (self.height_on(ground, middle[:2]), middle[2]))
                if any(raw is None or abs(raw - surface) > MAX_STEP_HEIGHT
                       for raw, surface in height_checks):
                    continue
                face = Face(cell, index)
                if entering:
                    yield Portal(ground, face, floor, rim)
                if leaving:
                    yield Portal(face, ground, rim, floor)

    def probe(self, start, end):
        from_points, to_points = (self.surfaces_at(p[:2], p[2]) for p in (start, end))
        return {
            "start": [{"face": p.face, "position": p.position} for p in from_points],
            "end": [{"face": p.face, "position": p.position} for p in to_points],
            "direct_legs": [
                {"face": p.face, "status": self.direct_leg(p.face, start[:2], end[:2])}
                for p in from_points if any(p.face == q.face for q in to_points)
            ],
            "terrain_portals": sum(1 for _ in self.terrain_portals()),
            "object_portals": sum(1 for _ in self.object_portals()),
            "unavailable_placements": sorted(self.unavailable),
        }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("client_assets", type=Path, help="Authorized Data.pk2 export preserving archive-relative paths")
    parser.add_argument("region", type=lambda text: int(text, 16), help="Hex outdoor section")
    parser.add_argument("--start", required=True, type=float, nargs=3, metavar=("X", "Y", "Z"))
    parser.add_argument("--end", required=True, type=float, nargs=3, metavar=("X", "Y", "Z"))
    args = parser.parse_args()
    if not all(math.isfinite(value) for point in (args.start, args.end) for value in point):
        parser.error("Use finite section-local coordinates in native tenths")
    try:
        navmesh = args.client_assets / "navmesh"
        section = read_section(navmesh, args.region)
        walking = WalkingSection(section, ObjectCatalog(args.client_assets, navmesh / "object.ifo"))
        result = walking.probe(tuple(args.start), tuple(args.end))
    except (OSError, ValueError) as error:
        parser.exit(1, f"{error}\n")
    print(json.dumps(result, default=asdict, indent=2))


if __name__ == "__main__":
    main()
