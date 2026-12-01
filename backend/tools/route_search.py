"""Find ordered walking and directed teleport itineraries over the client mesh."""

from collections import defaultdict
from dataclasses import dataclass
from functools import lru_cache
from heapq import heappop, heappush
from itertools import chain, count
import math
import time

from route_dungeon import CAVE_BIT, cave_region
from route_terrain import TILE_WIDTH, WIDTH, shared_connections
from route_walk import ICE_PLANE, Face, MAX_STEP_HEIGHT, Portal, WalkingSection, ice_height, interpolate, segment_crossing


SECTION_WIDTH = WIDTH / 10
WALK_SPEED = 5.0
TELEPORT_WAIT_MS = 5000
TELEPORT_TIME = 15 + 2 * TELEPORT_WAIT_MS / 1000
PORTAL_SPACING = 40
MAX_PORTAL_SAMPLES = 72
INSET = 0.25
CORNER_CLEARANCE = 0.8
HEIGHT_MATCH = 0.05
MAX_EXPANSIONS = 120_000


def region_origin(region):
    x_origin, y_origin = (128, 128) if region >= CAVE_BIT else (135, 92)
    return ((region & 255) - x_origin) * SECTION_WIDTH, ((region >> 8) - y_origin) * SECTION_WIDTH


def valid_world(x, y, z):
    return all(type(value) in (int, float) and math.isfinite(value) and abs(value) <= 1_000_000
               for value in (x, y) + ((z,) if z is not None else ()))


@dataclass(frozen=True, slots=True)
class WorldPoint:
    region: int
    position: tuple[float, float, float | None]

    @classmethod
    def from_world(cls, x, y, z=None):
        if not valid_world(x, y, z):
            raise ValueError("Use finite outdoor world coordinates")
        column, row = math.floor(x / SECTION_WIDTH) + 135, math.floor(y / SECTION_WIDTH) + 92
        if not 0 <= column <= 255 or not 0 <= row <= 127 or (row, column) == (0, 0):
            raise ValueError("Coordinates are outside the outdoor section grid")
        region = row * 256 + column
        ox, oy = region_origin(region)
        return cls(region, ((x - ox) * 10, (y - oy) * 10, None if z is None else z * 10))

    @classmethod
    def from_cave(cls, region, x, y, z=None):
        if not valid_world(x, y, z):
            raise ValueError("Use finite phBot cave coordinates")
        region = cave_region(region)
        ox, oy = region_origin(region)
        return cls(region, ((x - ox) * 10, (y - oy) * 10, None if z is None else z * 10))

    def world(self):
        ox, oy = region_origin(self.region)
        x, y, z = self.position
        return ox + x / 10, oy + y / 10, None if z is None else z / 10


def manifest_point(raw, *, cave=False):
    if not isinstance(raw, dict) or set(raw) != {"region", "x", "y", "z"}:
        raise ValueError("Invalid teleport position")
    region = raw["region"]
    if type(region) is not int or not 0 < region <= 65535 or raw["z"] is None:
        raise ValueError("Teleport positions need a native region and height")
    if cave and region >= CAVE_BIT:
        return WorldPoint.from_cave(region, raw["x"], raw["y"], raw["z"])
    point = WorldPoint.from_world(raw["x"], raw["y"], raw["z"])
    if point.region != region:
        raise ValueError("Teleport position is outside its native region")
    return point


@dataclass(frozen=True, slots=True)
class Site:
    face: Face
    point: WorldPoint


@dataclass(frozen=True, slots=True)
class PortalReplay:
    enter: WorldPoint
    waits: tuple[int, ...]
    seconds: float


@dataclass(frozen=True, slots=True)
class Teleport:
    departure: WorldPoint
    arrival: WorldPoint
    source_code: str
    destination_code: str
    source_name: str
    destination_name: str
    gold: int
    reverse_gold: int | None
    trigger: WorldPoint | None = None
    replay: PortalReplay | None = None

    @property
    def seconds(self):
        return TELEPORT_TIME if self.replay is None else self.replay.seconds


@dataclass(frozen=True, slots=True)
class Itinerary:
    status: str
    start: Site | None = None
    steps: tuple[tuple[Site, Teleport | None], ...] = ()


def walk_seconds(source, destination):
    return math.dist(source.world()[:2], destination.world()[:2]) / WALK_SPEED


def relaxed_distances(teleports, end):
    """Admissible lower bound using straight walking plus directed teleports."""
    costs = [walk_seconds(link.arrival, end) for link in teleports]
    queue = sorted((cost, index) for index, cost in enumerate(costs))
    while queue:
        cost, index = heappop(queue)
        if cost != costs[index]:
            continue
        boarding = teleports[index].departure
        for i, link in enumerate(teleports):
            candidate = cost + teleports[index].seconds + walk_seconds(link.arrival, boarding)
            if candidate < costs[i]:
                costs[i] = candidate
                heappush(queue, (candidate, i))
    return costs


def face_center(walking, face):
    if face.placement is None:
        left, bottom, right, top = walking.section.cells[face.cell].bounds
        return (left + right) / 2, (bottom + top) / 2
    triangle = walking.objects[face.placement].triangle(face.cell)
    return tuple(sum(vertex[axis] for vertex in triangle) / 3 for axis in (0, 1))


def site_at(walking, face, point):
    if (face.placement is None and walking.ground_face(point) != face
            or walking.region < CAVE_BIT and not all(0 <= coord < WIDTH for coord in point)):
        return None
    height = walking.height_on(face, point)
    if height is None:
        return None
    return Site(face, WorldPoint(walking.region, (*point, height)))


def inset_site(walking, face, seam, edge, beside=None):
    center = face_center(walking, face)
    if beside is not None:
        # On the terrain side of an outline, move perpendicular away from
        # the object even when its triangle is entirely within a ground cell.
        a, b = edge
        dx, dy = b[0] - a[0], b[1] - a[1]
        sign = math.copysign(1, dx * (beside[1] - a[1]) - dy * (beside[0] - a[0]))
        center = seam[0] + sign * dy, seam[1] - sign * dx
    distance = math.dist(seam, center)
    point = interpolate(seam, center, min(1.0, INSET / distance)) if distance else seam
    return site_at(walking, face, point)


def portal_sites(source, target, portal):
    amount = min(MAX_PORTAL_SAMPLES, max(1, math.ceil(
        math.dist(portal.from_edge[0][:2], portal.from_edge[1][:2]) / PORTAL_SPACING)))
    for i in range(amount):
        ratio = (i + 0.5) / amount
        a, b = (interpolate(*edge, ratio)[:2] for edge in (portal.from_edge, portal.to_edge))
        local = source is target
        if local:
            other = face_center(target, portal.destination) if portal.destination.placement is not None else None
            origin = face_center(source, portal.source) if portal.source.placement is not None else None
            step_from = inset_site(source, portal.source, a, portal.from_edge, other if portal.source.placement is None else None)
            step_to = inset_site(target, portal.destination, b, portal.to_edge, origin if portal.destination.placement is None else None)
        else:
            dx, dy = neighbor_delta(source.section.region, target.section.region)
            step_from = site_at(source, portal.source, (a[0] - dx * INSET, a[1] - dy * INSET))
            step_to = site_at(target, portal.destination, (b[0] + dx * INSET, b[1] + dy * INSET))
        if (step_from is not None and step_to is not None
                and abs(step_from.point.position[2] - step_to.point.position[2]) <= MAX_STEP_HEIGHT):
            yield step_from, step_to


def face_bounds(walking, face):
    if face.placement is None:
        return walking.section.cells[face.cell].bounds
    xs, ys, _ = zip(*walking.objects[face.placement].triangle(face.cell))
    return min(xs), min(ys), max(xs), max(ys)


def detour_sites(walking, face):
    left, bottom, right, top = face_bounds(walking, face)
    if face.placement is None:
        nearby = walking.section.cells[face.cell].objects
    else:
        nearby = set()
        for cell in walking.section.cells:
            x0, y0, x1, y1 = cell.bounds
            if x0 <= right and x1 >= left and y0 <= top and y1 >= bottom:
                nearby.update(cell.objects)
    points = set()
    for index in nearby:
        if (obj := walking.objects.get(index)) is not None:
            points.update(p[:2] for edge in obj.gate_rim for p in edge
                          if left <= p[0] <= right and bottom <= p[1] <= top)
            for edge in chain(obj.mesh.outline, obj.mesh.inline):
                if edge.flags & 0xF3:
                    points.update(p[:2] for p in obj.segment(edge)
                                  if left <= p[0] <= right and bottom <= p[1] <= top)
    if face.placement is None:
        for col in range(int(left // TILE_WIDTH), math.ceil(right / TILE_WIDTH)):
            for row in range(int(bottom // TILE_WIDTH), math.ceil(top / TILE_WIDTH)):
                x, y = col * TILE_WIDTH, row * TILE_WIDTH
                center = x + TILE_WIDTH / 2, y + TILE_WIDTH / 2
                if walking.ground_face(center) != face:
                    points.update((x + dx, y + dy) for dx in (0, TILE_WIDTH) for dy in (0, TILE_WIDTH))
    for x, y in sorted(points):
        for dx in (-CORNER_CLEARANCE, CORNER_CLEARANCE):
            for dy in (-CORNER_CLEARANCE, CORNER_CLEARANCE):
                if (site := site_at(walking, face, (x + dx, y + dy))) is not None:
                    yield site


def neighbor_delta(first, second):
    return (second & 255) - (first & 255), (second >> 8) - (first >> 8)


def neighbor_ids(region, face_box):
    col, row = region & 255, region >> 8
    left, bottom, right, top = face_box
    if left <= 0 and col > 0 and region > 1:
        yield region - 1
    if right >= WIDTH and col < 255:
        yield region + 1
    if bottom <= 0 and row > 0 and region != 256:
        yield region - 256
    if top >= WIDTH and row < 127:
        yield region + 256


def grounded_portal(source, target, first, second, start, end, ox=0, oy=0):
    a = tuple((x, y, source.height_on(first, (x, y))) for x, y in (start, end))
    b = tuple((x + ox, y + oy, target.height_on(second, (x + ox, y + oy))) for x, y, _ in a)
    if all(z is not None for _, _, z in (*a, *b)):
        return Portal(first, second, a, b)
    return None


def boundary_portals(source, target):
    dx, dy = neighbor_delta(source.section.region, target.section.region)
    if abs(dx) + abs(dy) != 1:
        return
    for start, end, (x0, y0, x1, y1) in shared_connections(source.section, target.section):
        if portal := grounded_portal(source, target, Face(start), Face(end), (x0, y0), (x1, y1), -dx * WIDTH, -dy * WIDTH):
            yield portal
    yield from shared_object_portals(source, target, dx, dy)
    yield from ice_portals(source, target, dx, dy)


def triangle_border(triangle, axis, line):
    values = [p[axis] for p in triangle]
    if not min(values) < line < max(values):
        return ()
    points = set()
    for a, b in zip(triangle, (*triangle[1:], triangle[0])):
        if a[axis] == line:
            points.add(a)
        if (a[axis] - line) * (b[axis] - line) < 0:
            points.add(interpolate(a, b, (line - a[axis]) / (b[axis] - a[axis])))
    return tuple(sorted(points))


def object_key(placement):
    return placement.region, placement.uid, placement.asset


def shared_object_portals(source, target, dx, dy):
    axis = 0 if dx else 1
    line = WIDTH if dx + dy > 0 else 0
    destination_objects = defaultdict(list)
    for index in target.objects:
        destination_objects[object_key(target.section.objects[index])].append(index)
    for index, obj in source.objects.items():
        peers = destination_objects.get(object_key(source.section.objects[index]), ())
        if len(peers) != 1:
            continue
        other_index, = peers
        other = target.objects[other_index]
        for cell, shape in enumerate(obj.mesh.triangles):
            if shape.flags or cell >= len(other.mesh.triangles) or shape != other.mesh.triangles[cell]:
                continue
            triangle = obj.triangle(cell)
            second = other.triangle(cell)
            if any(math.dist(a, (b[0] + dx * WIDTH, b[1] + dy * WIDTH, b[2])) > 0.1 for a, b in zip(triangle, second)):
                continue
            span = triangle_border(triangle, axis, line)
            if len(span) != 2:
                continue
            # Clip the triangle/section seam to the section's other axis.
            axis_range = [point[1 - axis] for point in span]
            if min(axis_range) < 0 or max(axis_range) > WIDTH:
                low, high = max(0, min(axis_range)), min(WIDTH, max(axis_range))
                if low >= high or axis_range[0] == axis_range[1]:
                    continue
                span = tuple(interpolate(*span, (coord - axis_range[0]) / (axis_range[1] - axis_range[0])) for coord in (low, high))
            shifted = tuple((x - dx * WIDTH, y - dy * WIDTH, z) for x, y, z in span)
            yield Portal(Face(cell, index), Face(cell, other_index), span, shifted)


def ice_portals(source, target, dx=0, dy=0):
    if not any(w.section.surfaces is not None and ICE_PLANE in w.section.surfaces for w in (source, target)):
        return
    boundaries = []
    if source is target:
        for x in range(0, WIDTH, TILE_WIDTH):
            for y in range(0, WIDTH, TILE_WIDTH):
                if x:
                    boundaries.append(((x, y), (x, y + TILE_WIDTH), 1, 0))
                if y:
                    boundaries.append(((x, y), (x + TILE_WIDTH, y), 0, 1))
    elif dx:
        x = WIDTH if dx > 0 else 0
        boundaries.extend(((x, y), (x, y + TILE_WIDTH), dx, dy) for y in range(0, WIDTH, TILE_WIDTH))
    else:
        y = WIDTH if dy > 0 else 0
        boundaries.extend(((x, y), (x + TILE_WIDTH, y), dx, dy) for x in range(0, WIDTH, TILE_WIDTH))
    ox, oy = -dx * WIDTH, -dy * WIDTH
    for start, end, across_x, across_y in boundaries:
        x, y = interpolate(start, end, 0.5)
        half = TILE_WIDTH / 2
        a = (x - across_x * half, y - across_y * half)
        b = (x + ox + across_x * half, y + oy + across_y * half)
        if ice_height(source.section, a) is None and ice_height(target.section, b) is None:
            continue
        first, second = source.ground_face(a), target.ground_face(b)
        if first is None or second is None or source is target and first == second:
            continue
        if portal := grounded_portal(source, target, first, second, start, end, ox, oy):
            yield portal
            if source is target:
                yield Portal(second, first, portal.to_edge, portal.from_edge)


def in_section(point, region):
    x, y, z = point.position
    first_x, first_y = region_origin(point.region)
    other_x, other_y = region_origin(region)
    return x + (first_x - other_x) * 10, y + (first_y - other_y) * 10, z


class ItinerarySearch:
    def __init__(self, teleports):
        self.teleports = tuple(teleports)
        self.incomplete = False

    def locate(self, point):
        walking = self.section(point.region)
        if walking is None:
            self.incomplete = True
            return ()
        x, y, height = point.position
        on_surface = walking.surfaces_at((x, y), height)
        if not on_surface:
            return ()
        if height is not None:
            nearest = abs(on_surface[0].position[2] - height)
            on_surface = tuple(p for p in on_surface if abs(p.position[2] - height) <= nearest + HEIGHT_MATCH)
        candidates = [Site(p.face, WorldPoint(point.region, p.position)) for p in on_surface]
        return tuple(site for site in candidates if self.walk_status(walking, site, site) == "walkable")

    def walk_status(self, walking, source, destination):
        status = walking.direct_leg(source.face, source.point.position[:2], destination.point.position[:2])
        self.incomplete |= status == "unavailable"
        return status

    def gate_crossing(self, board, trigger):
        for region in {board.region, trigger.region}:
            walking = self.section(region)
            if walking is None:
                continue
            start, end = (in_section(point, region) for point in (board, trigger))
            for a, b in walking.gate_rim:
                crossing = segment_crossing(start[:2], end[:2], a, b)
                if crossing is not None:
                    at, edge_at, _side = crossing
                    if abs(interpolate(start, end, at)[2] - interpolate(a, b, edge_at)[2]) <= MAX_STEP_HEIGHT:
                        return True
        return False

    def find(self, start, end, *, stops=(), timeout=30.0, max_expansions=MAX_EXPANSIONS):
        deadline = time.monotonic() + timeout
        targets = (*stops, end)
        initial = self.locate(start)
        goals = [set(self.locate(target)) for target in targets]
        if not initial or any(not choices for choices in goals):
            return Itinerary("unavailable" if self.incomplete else "no_path")
        goal_sites = []
        boarding = defaultdict(dict)
        teleport_steps = defaultdict(list)
        for choices in goals:
            scoped = defaultdict(dict)
            for goal in choices:
                scoped[(goal.point.region, goal.face)][goal] = None
            goal_sites.append(scoped)
        # Resolve boarding and arrival locations only once for this search.
        for link in self.teleports:
            boards, arrivals = (self.locate(point) for point in (link.departure, link.arrival))
            if link.replay is not None:
                boards = tuple(board for board in boards if self.gate_crossing(board.point, link.replay.enter))
            elif link.trigger is not None:
                triggers = self.locate(link.trigger)
                boards = tuple(board for board in boards if any(self.gate_crossing(board.point, trigger.point)
                                                               for trigger in triggers))
            if not boards or not arrivals:
                self.incomplete = True
                continue
            for board in boards:
                boarding[(board.point.region, board.face)][board] = None
                teleport_steps[board].extend((arrival, link) for arrival in arrivals)
        lower = [relaxed_distances(self.teleports, target) for target in targets]

        def leg_bound(point, stage):
            return min([walk_seconds(point, targets[stage])] + [
                walk_seconds(point, link.departure) + link.seconds + cost
                for link, cost in zip(self.teleports, lower[stage])
            ])

        suffix = [0.0] * len(targets)
        for stage in range(len(targets) - 2, -1, -1):
            suffix[stage] = leg_bound(targets[stage], stage + 1) + suffix[stage + 1]

        items = []
        serial = count()
        best = {}
        parents = {}

        def visit(site, stage, cost, previous=None, teleport=None):
            state = (site, stage)
            if cost < best.get(state, math.inf):
                best[state] = cost
                if previous is not None:
                    parents[state] = (previous, teleport)
                estimate = leg_bound(site.point, stage) + suffix[stage]
                heappush(items, (cost + estimate, next(serial), cost, state))

        for site in initial:
            visit(site, 0, 0.0)
        expanded = 0
        while items:
            if expanded >= max_expansions or time.monotonic() >= deadline:
                return Itinerary("unavailable")
            _, _, spent, state = heappop(items)
            if spent != best[state]:
                continue
            site, stage = state
            if site in goals[stage]:
                if stage == len(goals) - 1:
                    return reconstruct(state, parents)
                # Keep the actual surface through the stop. Another layer at
                # the same XY may only be reached via a legitimate connection.
                visit(site, stage + 1, spent, state)
                continue
            expanded += 1
            region, face = site.point.region, site.face
            walking = self.section(region)
            crossings, detours = self.connections(region, face)
            candidates = dict.fromkeys(chain(crossings, detours, boarding.get((region, face), ()),
                                             goal_sites[stage].get((region, face), ())))
            moves = chain(
                ((destination, None) for destination in crossings.get(site, ())),
                teleport_steps.get(site, ()),
                ((destination, None) for destination in candidates
                 if destination != site and self.walk_status(walking, site, destination) == "walkable"),
            )
            for destination, teleport in moves:
                cost = spent + (teleport.seconds if teleport else walk_seconds(site.point, destination.point))
                visit(destination, stage, cost, state, teleport)
        return Itinerary("unavailable" if self.incomplete else "no_path")


class RouteSearch(ItinerarySearch):
    def __init__(self, read_native_section, catalog, teleports):
        super().__init__(teleports)
        self.read_native_section = read_native_section
        self.catalog = catalog

    @lru_cache(maxsize=64)
    def section(self, region):
        try:
            return WalkingSection(self.read_native_section(region), self.catalog)
        except FileNotFoundError:
            return None
        except (OSError, ValueError):
            self.incomplete = True
            return None

    @lru_cache(maxsize=64)
    def portals_by_face(self, region):
        walking = self.section(region)
        local = defaultdict(list)
        boundary = defaultdict(set)
        for portal in chain(walking.terrain_portals(), walking.object_portals(), ice_portals(walking, walking)):
            local[portal.source].append(portal)
        for edge in walking.section.global_edges:
            target = edge.regions[1]
            if 0 < target < 0x8000 and edge.cells[0] < walking.section.open_cells:
                boundary[Face(edge.cells[0])].add(target)
        # Closed terrain cells can carry an ice plane, and object triangles
        # may extend into a neighboring copy of the same native placement.
        for i, cell in enumerate(walking.section.cells):
            boundary[Face(i)].update(neighbor_ids(region, cell.bounds))
        for index, obj in walking.objects.items():
            for cell, triangle in enumerate(obj.mesh.triangles):
                if triangle.flags == 0:
                    face = Face(cell, index)
                    boundary[face].update(neighbor_ids(region, face_bounds(walking, face)))
        return local, boundary

    @lru_cache(maxsize=96)
    def cross_portals(self, first, second):
        result = defaultdict(list)
        source = self.section(first)
        target = self.section(second)
        if target is not None:
            for portal in boundary_portals(source, target):
                result[portal.source].append(portal)
        elif any(edge.regions[1] == second for edge in source.section.global_edges):
            self.incomplete = True
        return result

    @lru_cache(maxsize=8192)
    def connections(self, region, face):
        walking = self.section(region)
        local, boundary = self.portals_by_face(region)
        hops = defaultdict(list)

        def add(portals, target):
            for portal in portals:
                for depart, arrive in portal_sites(walking, target, portal):
                    if (self.walk_status(walking, depart, depart) == "walkable"
                            and self.walk_status(target, arrive, arrive) == "walkable"
                            and self.handoff_status(walking, target, depart, arrive)):
                        hops[depart].append(arrive)

        add(local.get(face, ()), walking)
        for neighbor in sorted(boundary.get(face, ())):
            matches = self.cross_portals(region, neighbor).get(face)
            if matches:
                add(matches, self.section(neighbor))
        return hops, tuple(detour_sites(walking, face))

    def handoff_status(self, walking, target, depart, arrive):
        region = depart.point.region
        statuses = [walking.handoff_leg(depart.face.placement, depart.point.position, in_section(arrive.point, region))]
        if walking is not target:
            other = arrive.point.region
            statuses.append(target.handoff_leg(None, in_section(depart.point, other), arrive.point.position))
        self.incomplete |= "unavailable" in statuses
        return all(status == "walkable" for status in statuses)


def reconstruct(state, parents):
    itinerary = []
    while state in parents:
        previous, teleport = parents[state]
        if previous[0] != state[0] or teleport is not None:
            itinerary.append((state[0], teleport))
        state = previous
    return Itinerary("ready", state[0], tuple(reversed(itinerary)))
