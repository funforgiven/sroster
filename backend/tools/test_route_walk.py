from dataclasses import replace
import unittest

from route_objects import NO_CELL, ObjectEdge, ObjectMesh, OutlineGrid, Triangle
from route_terrain import LOCAL, Cell, Placement, Section
from route_walk import Face, WalkingSection, grid_intervals, terrain_height


def mesh(vertices, *, triangles=((0, 1, 2),), outline=(), inline=()):
    return ObjectMesh(vertices, (0,) * len(vertices), tuple(Triangle(ids, 0, None) for ids in triangles),
                      tuple(outline), tuple(inline), (), OutlineGrid((0, 0), 0, 0, ()), 0)


def placement(asset, uid=0, links=()):
    return Placement(asset, (0, 0, 0), -1, 0, uid, 0x61A8, False, False, links)


def section(objects=(), *, blocked_tiles=(), height=0):
    return Section(
        0x61A8, tuple(objects), (Cell((0, 0, 1920, 1920), tuple(range(len(objects)))),), 1, (), (),
        tuple((0, int((x, y) in blocked_tiles), None) for y in range(96) for x in range(96)),
        (height,) * (97 * 97), None, None,
    )


class Catalog:
    def __init__(self, values):
        self.values = values

    def mesh(self, asset):
        if asset not in self.values:
            raise FileNotFoundError
        return self.values[asset]


class OutdoorWalkingTests(unittest.TestCase):
    def test_bilinear_height_and_frozen_surface_when_terrain_underneath_is_closed(self):
        native = section(blocked_tiles=[(0, 0)])
        heights = list(native.heights)
        for i, h in ((0, 0), (1, 20), (97, 40), (98, 60)):
            heights[i] = h
        native = replace(native, heights=tuple(heights))
        self.assertEqual(terrain_height(native, (10, 10)), 30)
        self.assertEqual(WalkingSection(native, Catalog({})).surfaces_at((10, 10), 30), ())
        frozen = replace(native, surfaces=bytes([2, *([0] * 35)]), surface_heights=(80,) * 36)
        probe = WalkingSection(frozen, Catalog({}))
        self.assertEqual(probe.surfaces_at((10, 10), 80)[0].position, (10, 10, 80))
        self.assertEqual(probe.direct_leg(Face(0), (9, 10), (11, 10)), "walkable")

    def test_same_face_segment_checks_direction_and_ignores_walls_on_other_levels(self):
        edge = ObjectEdge((0, 1), (0, NO_CELL), 1, None)
        current_floor = mesh(((60, 20, 0), (60, 80, 0), (80, 20, 0)), outline=[edge])
        native = section([placement(4)])
        from_left, from_right = (20, 30), (90, 30)
        walking = WalkingSection(native, Catalog({4: current_floor}))
        self.assertEqual(walking.direct_leg(Face(0), from_left, from_right), "blocked")
        self.assertEqual(walking.direct_leg(Face(0), from_right, from_left), "walkable")
        overhead = replace(current_floor, vertices=tuple((x, y, 250) for x, y, z in current_floor.vertices))
        elevated = WalkingSection(native, Catalog({4: overhead}))
        self.assertEqual(elevated.direct_leg(Face(0), from_left, from_right), "walkable")
        self.assertEqual([p.face for p in elevated.surfaces_at((67, 35), 0)], [Face(0)])
        self.assertEqual([p.face for p in elevated.surfaces_at((67, 35), 250)], [Face(0, 0)])
        self.assertEqual(list(elevated.object_portals()), [])

    def test_swept_leg_catches_blocked_intermediate_tile_and_unavailable_mesh(self):
        start, end = (10, 50), (90, 50)
        walking = WalkingSection(section(blocked_tiles=[(2, 2)]), Catalog({}))
        self.assertEqual(walking.direct_leg(Face(0), start, end), "blocked")
        missing = WalkingSection(section([placement(5)]), Catalog({}))
        self.assertEqual(missing.direct_leg(Face(0), start, end), "unavailable")
        self.assertEqual(list(grid_intervals((-192000, 30), (192000, 30)))[0][0], 0.5)

    def test_ground_ramp_has_height_qualified_passage_and_underpass_has_no_exit(self):
        rim = ObjectEdge((0, 1), (0, NO_CELL), 0, None)
        ramp = mesh(((40, 40, 5), (40, 80, 25), (80, 40, 45)), outline=[rim])
        walking = WalkingSection(section([placement(1)]), Catalog({1: ramp}))
        portals = list(walking.object_portals())
        self.assertEqual({(p.source, p.destination) for p in portals}, {(Face(0), Face(0, 0)), (Face(0, 0), Face(0))})
        landing = next(p for p in portals if p.source == Face(0))
        self.assertEqual((landing.from_edge[0][2], landing.to_edge[0][2]), (0, 5))
        railing = replace(ramp, outline=(replace(rim, flags=0x10),))
        guarded = WalkingSection(section([placement(1)]), Catalog({1: railing}))
        self.assertEqual({(p.source, p.destination) for p in guarded.object_portals()}, {(Face(0), Face(0, 0))})

    def test_native_object_links_require_both_references_and_level_alignment(self):
        edge = ObjectEdge((0, 1), (0, NO_CELL), 8, None)
        first = mesh(((60, 20, 180), (60, 80, 180), (20, 20, 180)), outline=[edge])
        second = mesh(((61, 80, 180), (61, 20, 180), (100, 20, 180)), outline=[edge])
        values = Catalog({1: first, 2: second})
        a = placement(1, 1, ((1, 0, 0),))
        b = placement(2, 2, ((0, 0, 0),))
        walking = WalkingSection(section([a, b]), values)
        portals = list(walking.object_portals())
        self.assertEqual([(p.source, p.destination) for p in portals], [(Face(0, 0), Face(0, 1)), (Face(0, 1), Face(0, 0))])
        self.assertEqual(portals[0].to_edge, ((61, 20, 180), (61, 80, 180)))
        one_way_data = WalkingSection(section([a, replace(b, links=())]), values)
        self.assertEqual(list(one_way_data.object_portals()), [])
        mismatched = WalkingSection(section([a, replace(b, position=(0, 0, 25))]), values)
        self.assertEqual(list(mismatched.object_portals()), [])

    def test_inline_object_triangle_crossing_obeys_native_direction(self):
        edge = ObjectEdge((1, 2), (0, 1), 6, None)
        stairs = mesh(((10, 10, 150), (30, 10, 155), (10, 30, 160), (30, 30, 180)),
                      triangles=((0, 1, 2), (1, 3, 2)), inline=[edge])
        walking = WalkingSection(section([placement(8)]), Catalog({8: stairs}))
        self.assertEqual([(p.source, p.destination) for p in walking.object_portals()], [(Face(1, 0), Face(0, 0))])

    def test_gate_entry_seam_cannot_be_used_as_an_ordinary_walk(self):
        edge = ObjectEdge((1, 2), (0, 1), LOCAL, 0x40)
        native = section([placement(5)])
        floor = mesh(((10, 10, 0), (40, 10, 0), (10, 40, 0), (40, 40, 0)),
                     triangles=((0, 1, 2), (1, 3, 2)), inline=[edge])
        gate = replace(floor, events=("gate_dungeon_sample",))
        walking = WalkingSection(native, Catalog({5: gate}))
        self.assertEqual(list(walking.object_portals()), [])
        self.assertEqual(walking.direct_leg(Face(0), (20, 20), (30, 30)), "blocked")
        self.assertEqual(walking.direct_leg(Face(0), (25, 25), (25, 25)), "blocked")
        self.assertEqual(walking.direct_leg(Face(0), (20, 30), (30, 20)), "blocked")
        self.assertEqual(walking.direct_leg(Face(0), (20, 20), (23, 23)), "walkable")
        self.assertEqual(walking.handoff_leg(0, (20, 20, 0), (30, 30, 0)), "blocked")
        self.assertEqual(walking.handoff_leg(0, (20, 20, 40), (30, 30, 40)), "walkable")
        for unqualified in (replace(gate, events=("OTHER_EVENT",)),
                            replace(gate, inline=(replace(edge, event=0x80),)),
                            replace(gate, inline=(replace(edge, event=0x41),))):
            other = WalkingSection(native, Catalog({5: unqualified}))
            self.assertEqual(len(list(other.object_portals())), 2)
            self.assertEqual(other.direct_leg(Face(0), (20, 20), (30, 30)), "walkable")
