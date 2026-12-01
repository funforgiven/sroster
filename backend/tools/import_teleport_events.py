"""Locate native walk-on teleport events in a private vSRO client export."""

import argparse
from collections import defaultdict
from dataclasses import dataclass
from functools import lru_cache
import json
import math
from pathlib import Path, PurePosixPath
import re

from client_textures import atomic_write
from import_job_ferries import native_rows
from route_cave_walk import center
from route_dungeon import MAX_DUNGEON_BYTES, decode_dungeon, dungeon_paths
from route_events import GATE_CODE
from route_objects import NO_CELL, ObjectCatalog, bounded_read
from route_search import WorldPoint
from route_terrain import read_section
from route_walk import EPSILON, ProjectedObject, cross, edge_permits, interpolate


SECTION_FILE = re.compile(r"nv_([0-9a-f]{4})\.nvm")
ENTRY_INSET = 2.0


@dataclass(frozen=True, slots=True)
class EventCrossing:
    code: str
    approach: tuple[float, float, float]
    trigger: tuple[float, float, float]
    rim: tuple[tuple[float, float, float], tuple[float, float, float]]


def teleport_zones(path):
    zones = {}
    for service, _id, event, kind, *fields in native_rows(path, 14):
        if service != "1" or kind != "TELEPORT" or fields[:5] != ["0"] * 5:
            continue
        code = fields[5]
        if not GATE_CODE.fullmatch(code) or len(code) > 120 or not GATE_CODE.fullmatch(event) or len(event) > 120:
            continue
        key = event.casefold()
        if key in zones:
            raise ValueError(f"{path.name}: repeated enabled teleport event")
        zones[key] = code
    return zones


def rim_loops(edges):
    by_vertex = defaultdict(list)
    for i, edge in enumerate(edges):
        for vertex in edge.vertices:
            by_vertex[vertex].append(i)
    if any(len(members) != 2 for members in by_vertex.values()):
        return
    pending = set(range(len(edges)))
    while pending:
        first = min(pending)
        start, following = edges[first].vertices
        vertices, indices = [start], [first]
        pending.remove(first)
        while following != start:
            vertices.append(following)
            next_edge = next(i for i in by_vertex[following] if i != indices[-1])
            if next_edge not in pending:
                return
            pending.remove(next_edge)
            a, b = edges[next_edge].vertices
            following = b if a == following else a
            indices.append(next_edge)
        if len(vertices) >= 3:
            yield vertices, [edges[i] for i in indices]


def contains_xy(polygon, point):
    x, y, _ = point
    inside = False
    for a, b in zip(polygon, (*polygon[1:], polygon[0])):
        if (a[1] > y) != (b[1] > y) and x < a[0] + (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]):
            inside = not inside
    return inside


def crossing_side(obj, edge, polygon):
    source, target = edge.cells
    if NO_CELL in edge.cells or source == target or not all(obj.uses_edge(cell, edge) for cell in edge.cells):
        return None
    a, b = obj.segment(edge)
    centers = tuple(center(obj.triangle(cell)) for cell in edge.cells)
    if cross(a, b, centers[0]) * cross(a, b, centers[1]) >= -EPSILON:
        return None
    source_inside, target_inside = (contains_xy(polygon, point) for point in centers)
    if source_inside == target_inside:
        return None
    return centers[::-1] if source_inside else centers, not source_inside


def crossings_in_rim(code, obj, vertices, edges):
    polygon = tuple(obj.vertices[index] for index in vertices)
    directions = [crossing_side(obj, edge, polygon) for edge in edges]
    if any(direction is None for direction in directions):
        return
    for edge, (centers, leaving) in zip(edges, directions):
        if not edge_permits(edge.flags, leaving=leaving):
            continue
        rim = obj.segment(edge)
        middle = interpolate(*rim, 0.5)
        approach, trigger = (interpolate(middle, p, min(0.5, ENTRY_INSET / math.dist(middle, p))) for p in centers)
        yield EventCrossing(code, approach, trigger, rim)


def event_crossings(mesh, zones):
    obj = ProjectedObject(mesh.vertices, mesh)
    names = tuple(zones.get(name.casefold()) for name in mesh.events)
    by_event = defaultdict(list)
    for edge, indices in obj.gate_events.items():
        for index in indices:
            if names[index] is not None:
                by_event[index].append(edge)
    for index, edges in by_event.items():
        for vertices, rim in rim_loops(edges):
            yield from crossings_in_rim(names[index], obj, vertices, rim)


def phbot_point(region, position):
    x, y, z = (round(value, 4) for value in WorldPoint(region, position).world())
    if region < 0x8000:
        region = WorldPoint.from_world(x, y, z).region
    return region, x, y, z


def placed_crossing(crossing, region, project):
    start, end, a, b = project((crossing.approach, crossing.trigger, *crossing.rim))
    return crossing.code, *(phbot_point(region, point) for point in (start, end, a, b))


def point_fields(point):
    return dict(zip(("region", "x", "y", "z"), point))


def outdoor_events(catalog, assets, crossings_for):
    navmesh = assets / "navmesh"
    copies = defaultdict(dict)
    for path in sorted(navmesh.glob("nv_*.nvm")):
        match = SECTION_FILE.fullmatch(path.name)
        if not match:
            continue
        region = int(match[1], 16)
        try:
            section = read_section(navmesh, region)
        except (OSError, ValueError):
            continue
        for placement in section.objects:
            reference = catalog.assets.get(placement.asset)
            matches = crossings_for(reference)
            if matches:
                key = placement.region, placement.uid, placement.asset
                try:
                    copies[key][region] = tuple(placed_crossing(crossing, region, placement.project) for crossing in matches)
                except ValueError:
                    # The projected occurrence needs valid outdoor sections.
                    continue
    for (owner, _uid, _asset), observations in copies.items():
        if owner in observations:
            yield from observations[owner]
        elif len(choices := set(observations.values())) == 1:
            yield from next(iter(choices))


def cave_events(catalog, crossings_for):
    try:
        table = catalog.asset_path(PurePosixPath("dungeon/dungeoninfo.txt"))
    except FileNotFoundError:
        return
    for region, reference in sorted(dungeon_paths(table).items()):
        try:
            dungeon = decode_dungeon(bounded_read(catalog.asset_path(reference), MAX_DUNGEON_BYTES), region)
        except (OSError, ValueError):
            continue
        for block in dungeon.blocks:
            for match in crossings_for(block.asset):
                yield placed_crossing(match, region, block.project)


def import_teleport_events(server, assets, source, destination):
    if not server or server != server.strip() or len(server) > 120 or not server.isprintable():
        raise ValueError("Use the exact server name reported by phBot")
    zones = teleport_zones(source / "eventzonedata.txt")
    index = assets / "navmesh/object.ifo"
    catalog = ObjectCatalog(assets, index if index.is_file() else None)

    @lru_cache(maxsize=8192)
    def crossings_for(reference):
        if reference is None:
            return ()
        try:
            mesh = catalog.mesh_reference(reference)
        except (OSError, ValueError):
            return ()
        return tuple(event_crossings(mesh, zones)) if mesh is not None else ()

    all_crossings = set(outdoor_events(catalog, assets, crossings_for))
    all_crossings.update(cave_events(catalog, crossings_for))
    if not all_crossings:
        raise ValueError("No matching walk-on teleport events found in this export")
    events = [{
        "code": code,
        "approach": point_fields(start),
        "trigger": point_fields(end),
        "rim": [point_fields(a), point_fields(b)],
    } for code, start, end, a, b in sorted(all_crossings)]
    manifest = {"version": 1, "server": server, "locale": "vSRO", "events": events}
    destination.parent.mkdir(parents=True, exist_ok=True)
    atomic_write(destination, (json.dumps(manifest, allow_nan=False) + "\n").encode("utf-8"))
    return len(events)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--server", required=True)
    parser.add_argument("--client-assets", type=Path, required=True, help="Matching private Data.pk2 export")
    parser.add_argument("--source", type=Path, required=True, help="Matching Media server_dep/silkroad/textdata export")
    parser.add_argument("--destination", required=True, type=Path, help="Private output JSON file")
    args = parser.parse_args()
    try:
        count = import_teleport_events(args.server, args.client_assets, args.source, args.destination)
    except (OSError, ValueError) as error:
        parser.exit(1, f"{error}\n")
    print(f"Prepared {count} native event crossings for {args.server}.")


if __name__ == "__main__":
    main()
