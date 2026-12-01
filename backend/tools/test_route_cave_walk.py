from dataclasses import replace
from math import pi
from pathlib import PurePosixPath
import unittest

from import_cave_replays import attach_recording
from plan_job_route import cave_network, inspect_itinerary, preview, regional_position, worker_result
from route_cave_search import CaveRouteSearch
from route_cave_walk import Obstacle, WalkingDungeon
from route_dungeon import Block, CollisionObject, Dungeon
from route_objects import CELL_EVENTS, EVENT_LIST, NO_CELL, ObjectEdge, ObjectMesh, OutlineGrid, Triangle
from route_regions import RegionalRouteSearch
from route_search import RouteSearch, WorldPoint
from route_terrain import BLOCK_SOURCE_TO_TARGET, GLOBAL, LOCAL
from route_walk import Face
from test_route_walk import Catalog as OutdoorCatalog, mesh as outdoor_mesh, placement, section


def mesh(vertices, rim, flags=GLOBAL):
    return ObjectMesh(vertices, (), (Triangle((0, 1, 2), 0, None),),
                      (ObjectEdge(rim, (0, NO_CELL), flags, None),), (),
                      (), OutlineGrid((0, 0), 0, 0, ()), 0)


class Catalog:
    def __init__(self):
        first = mesh(((0, 0, 0), (100, 0, 0), (100, 100, 0)), (1, 2))
        second = mesh(((0, 0, 0), (0, 100, 0), (100, 0, 0)), (0, 1),
                      GLOBAL | BLOCK_SOURCE_TO_TARGET)
        self.meshes = {"a.bsr": first, "b.bsr": second}

    def mesh_reference(self, reference):
        return self.meshes[reference.name]

    def collision_bounds(self, reference):
        return ((0, -10, -50), (0, 10, 25))


def dungeon(*, obstacles=()):
    first = PurePosixPath("a.bsr")
    second = PurePosixPath("b.bsr")
    return Dungeon(32769, ((0, 0, 0), (200, 100, 140)), (
        Block(first, (0, 0, 0), 0, 0, 0, (1,), obstacles),
        Block(second, (100, 0, 0), 0, 1, 0, (0,), ()),
        Block(first, (0, 0, 140), 0, 0, 1, (), ()),
    ))


class CaveWalkTests(unittest.TestCase):
    def test_keeps_floors_separate_and_honors_direction_of_a_matching_rim(self):
        cave = WalkingDungeon(dungeon(), Catalog())
        self.assertEqual([p.position[2] for p in cave.surfaces_at((60, 20), None)], [0, 140])
        self.assertEqual([p.face for p in cave.surfaces_at((60, 20), 140)], [Face(0, 2)])
        forward, unresolved = cave.portals(0)
        self.assertFalse(unresolved)
        self.assertEqual([(p.source, p.destination) for p in forward], [(Face(0, 0), Face(0, 1))])
        self.assertEqual(cave.portals(1), ((), False))
        self.assertEqual(cave.portals(2), ((), False))

    def test_scopes_uncertain_door_by_native_position_and_height(self):
        door = CollisionObject(PurePosixPath("door.bsr"), (90, 20, 50), (0, 0, 0), (1, 1, 1))
        cave = WalkingDungeon(dungeon(obstacles=(door,)), Catalog())
        self.assertEqual(cave.direct_leg(Face(0, 0), (80, 20), (95, 20)), "unavailable")
        self.assertEqual(cave.direct_leg(Face(0, 0), (80, 50), (95, 50)), "walkable")
        self.assertEqual(cave.direct_leg(Face(0, 2), (80, 20), (95, 20)), "walkable")

    def test_cave_walk_avoids_a_gate_rim_at_its_own_height(self):
        catalog = Catalog()
        vertices = ((0, 0, 0), (100, 0, 0), (100, 100, 0), (0, 100, 0))
        gate = replace(catalog.meshes["a.bsr"], vertices=vertices,
                       triangles=(Triangle((0, 1, 2), 0, None), Triangle((0, 2, 3), 0, None)),
                       inline=(ObjectEdge((0, 2), (0, 1), LOCAL, 0x40),), events=("gate_cave",))
        catalog.meshes["a.bsr"] = gate
        # An independent floor at the same XY has no event rim.
        catalog.meshes["upper.bsr"] = replace(gate, inline=())
        native = dungeon()
        upper = replace(native.blocks[2], asset=PurePosixPath("upper.bsr"))
        cave = WalkingDungeon(replace(native, blocks=(*native.blocks[:2], upper)), catalog)
        self.assertEqual(len(cave.portals(0)[0]), 1)
        self.assertEqual(cave.handoff((0,), (60, 30, 0), (30, 60, 0)), "blocked")
        self.assertEqual(cave.direct_leg(Face(0, 0), (60, 30), (50, 50)), "blocked")
        self.assertEqual(cave.handoff((2,), (60, 30, 140), (30, 60, 140)), "walkable")

    def test_tagged_cave_cells_block_entry_and_keep_their_internal_seam(self):
        catalog = Catalog()
        vertices = ((40, 40, 0), (80, 40, 0), (80, 80, 0), (40, 80, 0), (20, 60, 0))
        center_left = Triangle((0, 2, 3), 0, 0xC0)
        center_right = Triangle((0, 1, 2), 0, 0xC0)
        outside = Triangle((0, 3, 4), 0, 0)
        boundary = ObjectEdge((0, 3), (2, 0), LOCAL, None)
        interior = ObjectEdge((0, 2), (0, 1), LOCAL, None)
        catalog.meshes["a.bsr"] = ObjectMesh(vertices, (), (center_left, center_right, outside),
                                             (), (boundary, interior), ("gate_sample",),
                                             OutlineGrid((0, 0), 0, 0, ()), CELL_EVENTS | EVENT_LIST)
        native = dungeon()
        only = replace(native.blocks[0], connected=())
        cave = WalkingDungeon(replace(native, blocks=(only,)), catalog)
        portals, unresolved = cave.portals(0)
        self.assertFalse(unresolved)
        self.assertEqual({(p.source, p.destination) for p in portals},
                         {(Face(0, 0), Face(1, 0)), (Face(1, 0), Face(0, 0))})
        self.assertEqual(cave.handoff((0,), (30, 60, 0), (50, 60, 0)), "blocked")
        self.assertEqual(cave.handoff((0,), (50, 70, 0), (70, 50, 0)), "walkable")

    def test_rotates_a_door_box_and_leaves_adjacent_motion_clear(self):
        door = Obstacle((90, 20, 50), pi / 2, (1, 1, 1), ((0, -10, -50), (0, 10, 25)))
        self.assertTrue(door.intersects((90, 5, 0), (90, 35, 0)))
        self.assertFalse(door.intersects((105, 5, 0), (105, 35, 0)))

    def test_ordered_stops_keep_the_connected_floor_and_export_regional_coordinates(self):
        cave = WalkingDungeon(dungeon(), Catalog())
        start = WorldPoint.from_cave(-32767, -24378, 2, 0)
        stop = WorldPoint.from_cave(32769, -24377, 2)
        end = WorldPoint.from_cave(32769, -24368, 2, 0)
        route = CaveRouteSearch(cave).find(start, end, stops=(stop,))
        self.assertEqual(start.position, (60, 20, 0))
        self.assertEqual(route.status, "ready")
        lines = preview(route)["script"].splitlines()
        self.assertEqual(lines[0], "walk,32769,-24378.0000,2.0000,0.0000")
        self.assertIn("walk,32769,-24377.0000,2.0000,0.0000", lines)
        self.assertEqual(lines[-1], "walk,32769,-24368.0000,2.0000,0.0000")
        self.assertTrue(all(line.startswith("walk,32769,") for line in lines))
        self.assertEqual(CaveRouteSearch(cave).find(end, start).status, "no_path")
        upstairs = WorldPoint.from_cave(32769, -24377, 2, 14)
        self.assertEqual(CaveRouteSearch(cave).find(start, end, stops=(upstairs,)).status, "no_path")

    def test_regional_search_preserves_ordered_stops_across_a_named_gate(self):
        def at(region, x, y, z=0):
            return {"region": region, "x": x, "y": y, "z": z}

        data = {"version": 1, "locale": "vSRO", "server": "Legion", "kind": "cave_teleports",
                "stations": [{"id": 1, "name": "Outdoor gate", "code": "GATE_OUT",
                              "boarding": at(25000, 6344, 965)},
                             {"id": 2, "name": "Cave gate", "code": "GATE_JINSI_06x01-bldg2",
                              "arrival": at(32769, -24378, 2)}],
                "links": [{"source": 1, "destination": 2, "gold": 500, "without_job_transport": True}]}
        catalog = Catalog()
        outdoor = RouteSearch(lambda _: section(), catalog, ())
        links, pending = cave_network(data, "Legion", 90, True)
        search = RegionalRouteSearch(outdoor, catalog, lambda _: dungeon(), links, incomplete=pending)
        start = regional_position((25000, 6340, 965, 0))
        before = regional_position((25000, 6342, 965))
        after = regional_position((32769, -24377, 2))
        end = regional_position((32769, -24368, 2, 0))
        result = preview(search.find(start, end, stops=(before, after)))
        self.assertEqual(result["status"], "ready")
        script = result["script"]
        gate = "teleport,GATE_OUT,GATE_JINSI_06x01-bldg2"
        self.assertLess(script.index("walk,6342.0000,965.0000,0.0000"), script.index(gate))
        self.assertLess(script.index(gate), script.index("walk,32769,-24377.0000,2.0000,0.0000"))
        self.assertEqual(result["teleport_fares"], [{"gold": 500, "source_name": "Outdoor gate", "destination_name": "Cave gate"}])
        self.assertEqual(cave_network(data, "Legion", 90, None), ((), False))

    def test_walk_on_inspection_resolves_the_rim_and_exports_no_script(self):
        region = 0x61A8
        approach = {"region": region, "x": 6340.85, "y": 965, "z": 0}
        trigger = {**approach, "x": 6341.15}
        arrival = {"region": 32769, "x": -24378, "y": 2, "z": 0}
        data = {"version": 1, "locale": "vSRO", "server": "Legion", "kind": "cave_teleports",
                "stations": [{"id": 1, "name": "Entrance", "code": "GATE_SAMPLE_IN",
                              "crossings": [{"approach": approach, "trigger": trigger}]},
                             {"id": 2, "name": "Exit", "code": "GATE_SAMPLE_OUT", "arrival": arrival}],
                "links": [{"source": 1, "destination": 2, "gold": 0, "without_job_transport": True,
                           "level": {"minimum": 50, "maximum": 999}}]}
        seam = ObjectEdge((0, 1), (0, 1), LOCAL, 0x40)
        ground = outdoor_mesh(((50, 20, 0), (50, 80, 0), (20, 50, 0), (80, 50, 0)),
                              triangles=((0, 1, 2), (1, 0, 3)), inline=(seam,))
        gate = replace(ground, events=("gate_sample_in",))
        start = WorldPoint.from_world(6340, 965, 0)
        stop = WorldPoint.from_world(6340.5, 965, 0)
        end = WorldPoint.from_cave(32769, -24377, 2, 0)
        self.assertEqual(cave_network(data, "Legion", 90, True), ((), True))
        self.assertEqual(cave_network(data, "Legion", 49, True, inspect_walk_on=True), ((), False))
        self.assertEqual(cave_network(data, "Legion", 90, None, inspect_walk_on=True), ((), False))
        ambiguous = {
            **data,
            "stations": [*data["stations"], {"id": 3, "name": "Other exit", "code": "GATE_OTHER", "arrival": arrival}],
            "links": [*data["links"], {**data["links"][0], "destination": 3}],
        }
        with self.assertRaisesRegex(ValueError, "one directed destination"):
            cave_network(ambiguous, "Legion", 90, True, inspect_walk_on=True)
        links, pending = cave_network(data, "Legion", 90, True, inspect_walk_on=True)
        self.assertFalse(pending)

        native = section([placement(4)])
        outdoor = RouteSearch(lambda _: native, OutdoorCatalog({4: gate}), ())
        search = RegionalRouteSearch(outdoor, Catalog(), lambda _: dungeon(), links)
        route = search.find(start, end, stops=(stop,))
        report = inspect_itinerary(route)
        self.assertEqual(report["status"], "ready")
        steps = report["steps"]
        portal_index = next(i for i, step in enumerate(steps) if step["kind"] == "walk_on")
        portal = steps[portal_index]
        self.assertTrue(any(step.get("point", {}).get("x") == 6340.5 for step in steps[:portal_index]))
        self.assertEqual(portal["source"], {"code": "GATE_SAMPLE_IN", "name": "Entrance"})
        self.assertEqual(portal["approach"], approach)
        self.assertEqual(portal["trigger"], trigger)
        self.assertEqual(portal["arrival"], arrival)
        self.assertEqual(steps[-1]["point"]["x"], -24377)
        self.assertEqual(preview(route), {"status": "unavailable", "script": None})
        self.assertEqual(worker_result(route, True), {"status": "ready", "script": None, "inspection": report})
        self.assertEqual(search.find(end, start).status, "no_path")

        shifted = replace(gate, vertices=tuple((x, y, z + 180) for x, y, z in gate.vertices))
        other_floor = RouteSearch(lambda _: native, OutdoorCatalog({4: shifted}), ())
        self.assertEqual(RegionalRouteSearch(other_floor, Catalog(), lambda _: dungeon(), links)
                         .find(start, end).status, "unavailable")

        self.assertEqual(cave_network(data, "Legion", 90, True, replay_walk_on=True), ((), True))
        data["stations"][0]["crossings"][0]["rim"] = [
            {**approach, "x": 6341, "y": 962}, {**approach, "x": 6341, "y": 968},
        ]
        attach_recording(data, "GATE_SAMPLE_IN", "GATE_SAMPLE_OUT",
                         b"walk,6340.7,965,0\nwalk,6341.4,965,0\nwait,3000\nwait,4500\nwalk,32769,-24378,2,0\n")
        self.assertEqual(cave_network(data, "Legion", 49, True, replay_walk_on=True), ((), False))
        self.assertEqual(cave_network(data, "Legion", 90, None, replay_walk_on=True), ((), False))
        links, unresolved = cave_network(data, "Legion", 90, True, replay_walk_on=True)
        self.assertFalse(unresolved)
        replay_search = RegionalRouteSearch(outdoor, Catalog(), lambda _: dungeon(), links)
        result = preview(replay_search.find(start, end, stops=(stop,)))
        self.assertEqual(result["status"], "ready")
        steps = result["walk_on_steps"]
        self.assertEqual(len(steps), 1)
        portal = steps[0]
        self.assertEqual((portal["source"], portal["destination"]), ("GATE_SAMPLE_IN", "GATE_SAMPLE_OUT"))
        script = result["script"].splitlines()
        self.assertEqual(script[portal["approach_line"] - 1:portal["arrival_line"]], [
            "walk,6340.7000,965.0000,0.0000", "walk,6341.4000,965.0000,0.0000",
            "wait,3000", "wait,4500", "walk,32769,-24378.0000,2.0000,0.0000",
        ])
        self.assertIn("walk,6340.5000,965.0000,0.0000", script[:portal["approach_line"] - 1])
        self.assertEqual(script[-1], "walk,32769,-24377.0000,2.0000,0.0000")
        self.assertNotIn("reverse_gold", result["teleport_fares"][0])
        recorded = data["links"][0]["replays"][0]
        recorded["enter"]["y"] = 978
        with self.assertRaisesRegex(ValueError, "no longer match"):
            cave_network(data, "Legion", 90, True, replay_walk_on=True)
