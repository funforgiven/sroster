"""Resolve private cave walk surfaces from the client's room collision assets."""

import argparse
from dataclasses import dataclass
from functools import lru_cache
import json
import math
from pathlib import Path

from route_dungeon import XYZ, read_dungeon
from route_objects import NO_CELL, ObjectCatalog
from route_terrain import GLOBAL
from route_walk import (
    EPSILON,
    STANDING_HEIGHT,
    WALL_HEIGHT_BAND,
    Face,
    Portal,
    ProjectedObject,
    SurfacePoint,
    cross,
    edge_permits,
    inline_portals,
    interpolate,
    same_edge,
    touches_gate_rim,
    triangle_height,
)


@dataclass(frozen=True, slots=True)
class Obstacle:
    position: XYZ
    yaw: float
    scale: XYZ
    bounds: tuple[XYZ, XYZ]

    def footprint(self, padding=0):
        lower, upper = self.bounds
        cosine, sine = math.cos(self.yaw), math.sin(self.yaw)
        sx, sy, _ = self.scale
        ox, oy, _ = self.position
        return tuple((ox + x * cosine - y * sine, oy + x * sine + y * cosine)
                     for x in (lower[0] * sx - padding, upper[0] * sx + padding)
                     for y in (lower[1] * sy - padding, upper[1] * sy + padding))

    def overlaps(self, box):
        xs, ys = zip(*self.footprint())
        left, bottom, right, top = box
        return left <= max(xs) and right >= min(xs) and bottom <= max(ys) and top >= min(ys)

    def intersects(self, start, end):
        cosine, sine = math.cos(self.yaw), math.sin(self.yaw)

        def local(point):
            x, y, z = (actual - offset for actual, offset in zip(point, self.position))
            sx, sy, sz = self.scale
            return (x * cosine + y * sine) / sx, (y * cosine - x * sine) / sy, z / sz

        # Test the segment against the rotated box in the asset's local axes.
        # Feet below the box can still put the walking character inside it.
        lower, upper = self.bounds
        bottom = (lower[0], lower[1], lower[2] - WALL_HEIGHT_BAND / self.scale[2])
        enter, leave = 0.0, 1.0
        for lo, hi, a, b in zip(bottom, upper, local(start), local(end)):
            lo, hi = lo - EPSILON, hi + EPSILON
            delta = b - a
            if abs(delta) <= EPSILON:
                if not lo <= a <= hi:
                    return False
                continue
            first, last = sorted(((lo - a) / delta, (hi - a) / delta))
            enter, leave = max(enter, first), min(leave, last)
            if enter > leave:
                return False
        return True


def place_room(block, mesh):
    return ProjectedObject(block.project(mesh.vertices), mesh)


def obstacle_boxes(block, catalog):
    for prop in block.objects:
        roll, yaw, pitch = prop.rotation
        if roll != 0 or pitch != 0 or any(scale <= 0 for scale in prop.scale):
            raise ValueError("unsupported native cave obstacle transform")
        bounds = catalog.collision_bounds(prop.asset)
        if bounds is None:
            raise ValueError("native cave obstacle bounds are unavailable")
        # DOF decorations already use the dungeon's coordinate origin.
        yield Obstacle(prop.position, yaw, prop.scale, bounds)


def rim_edges(obj):
    for edge in obj.mesh.outline:
        cell, target = edge.cells
        if target == NO_CELL and edge.flags & GLOBAL and obj.uses_edge(cell, edge):
            yield edge, obj.segment(edge)


def center(triangle):
    return tuple(sum(values) / 3 for values in zip(*triangle))


def room_portals(index, obj, neighbor, destination):
    entries = tuple(rim_edges(destination))
    for edge, rim in rim_edges(obj):
        cell = edge.cells[0]
        source_side = cross(*rim, center(obj.triangle(cell)))
        for next_edge, next_rim in entries:
            next_cell = next_edge.cells[0]
            aligned = same_edge(rim, next_rim)
            if aligned is None or source_side * cross(*rim, center(destination.triangle(next_cell))) >= 0:
                continue
            allowed = (edge_permits(edge.flags, leaving=True, outline=True)
                       and edge_permits(next_edge.flags, leaving=False, outline=True))
            yield Portal(Face(cell, index), Face(next_cell, neighbor), rim, aligned), allowed


class WalkingDungeon:
    def __init__(self, dungeon, catalog):
        self.dungeon = dungeon
        self.region = dungeon.region
        self.objects = {}
        self.xy_bounds = {}
        obstacles = []
        for index, block in enumerate(dungeon.blocks):
            try:
                mesh = catalog.mesh_reference(block.asset)
                if mesh is None or not any(triangle.flags == 0 for triangle in mesh.triangles):
                    continue
                obstacle_list = tuple(obstacle_boxes(block, catalog))
            except (OSError, ValueError):
                continue
            obj = place_room(block, mesh)
            xs, ys, _ = zip(*obj.vertices)
            self.objects[index] = obj
            obstacles.extend(obstacle_list)
            self.xy_bounds[index] = min(xs), min(ys), max(xs), max(ys)
        self.obstacles = {room: tuple(box for box in obstacles if box.overlaps(bounds))
                          for room, bounds in self.xy_bounds.items()}
        self.gate_rim = tuple(edge for room in self.objects.values() for edge in room.gate_rim)

    @property
    def incomplete(self):
        return len(self.objects) != len(self.dungeon.blocks)

    def height_on(self, face, point):
        obj = self.objects.get(face.placement)
        if obj is None or not 0 <= face.cell < len(obj.mesh.triangles) or obj.mesh.triangles[face.cell].flags != 0:
            return None
        return triangle_height(obj.triangle(face.cell), point)

    def surfaces_at(self, point, observed_height):
        x, y = point
        surfaces = []
        for index, (left, bottom, right, top) in self.xy_bounds.items():
            if not (left <= x <= right and bottom <= y <= top):
                continue
            for cell, _ in enumerate(self.objects[index].mesh.triangles):
                face = Face(cell, index)
                height = self.height_on(face, point)
                if height is not None and (observed_height is None or abs(height - observed_height) <= STANDING_HEIGHT):
                    surfaces.append(SurfacePoint(face, (x, y, height)))
        if observed_height is not None:
            surfaces.sort(key=lambda item: abs(item.position[2] - observed_height))
        return surfaces

    def direct_leg(self, face, start, end):
        if face.placement not in self.objects:
            return "unavailable"
        a, b = (self.height_on(face, point) for point in (start, end))
        if a is None or b is None:
            return "blocked"
        return self.handoff((face.placement,), (*start, a), (*end, b))

    def handoff(self, rooms, start, end):
        if any(room not in self.objects for room in rooms):
            return "unavailable"
        if any(box.intersects(start, end) for room in rooms for box in self.obstacles[room]):
            return "unavailable"
        if touches_gate_rim(self.gate_rim, start[:2], end[:2], lambda at: interpolate(start, end, at)[2]):
            return "blocked"
        return "walkable"

    @lru_cache(maxsize=256)
    def portals(self, room):
        obj = self.objects.get(room)
        if obj is None:
            return (), True
        links = list(inline_portals(room, obj))
        unresolved = False
        for neighbor in self.dungeon.blocks[room].connected:
            other = self.objects.get(neighbor)
            matches = tuple(room_portals(room, obj, neighbor, other)) if other is not None else ()
            unresolved |= not matches
            links.extend(portal for portal, allowed in matches if allowed)
        return tuple(links), unresolved

    def probe(self, start, end):
        source, destination = (self.surfaces_at(point[:2], point[2]) for point in (start, end))
        goals = {surface.face for surface in destination}
        return {
            "start": [surface.position for surface in source],
            "end": [surface.position for surface in destination],
            "direct_legs": [self.direct_leg(surface.face, start[:2], end[:2])
                            for surface in source if surface.face in goals],
            "rooms_with_unavailable_geometry": len(self.dungeon.blocks) - len(self.objects),
            "rooms_with_unresolved_links": sum(self.portals(room)[1] for room in self.objects),
        }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("client_assets", type=Path, help="Matching private Data.pk2 export")
    parser.add_argument("region", type=lambda value: int(value, 0), help="Exact native cave region")
    parser.add_argument("--start", nargs=3, type=float, required=True, metavar=("X", "Y", "Z"))
    parser.add_argument("--end", nargs=3, type=float, required=True, metavar=("X", "Y", "Z"))
    args = parser.parse_args()
    if not all(math.isfinite(value) for value in (*args.start, *args.end)):
        parser.error("Use finite native tenths for the two points")
    try:
        catalog = ObjectCatalog(args.client_assets)
        dungeon = read_dungeon(catalog, args.region)
        result = WalkingDungeon(dungeon, catalog).probe(args.start, args.end)
    except (OSError, ValueError) as error:
        parser.exit(1, f"{error}\n")
    print(json.dumps(result, allow_nan=False))


if __name__ == "__main__":
    main()
