from dataclasses import replace
import unittest

from plan_job_route import ferry_network, preview
from route_search import Face, RouteSearch, WorldPoint
from route_terrain import Cell, Edge
from test_route_walk import Catalog, mesh, placement, section


WEST = 0x61A8
EAST = WEST + 1
HARBOR = WEST + 8


def point(region, x, y, height=0):
    return WorldPoint(region, (x, y, height))


def network():
    def coords(p):
        x, y, z = p.world()
        return {"region": p.region, "x": x, "y": y, "z": z}

    return {
        "version": 1, "server": "Legion", "locale": "vSRO",
        "stations": [
            {"id": 7, "code": "GATE_NPC_A_FERRY", "name": "Boat Seller",
             "boarding": coords(point(WEST, 500, 500)), "arrival": coords(point(WEST, 520, 540))},
            {"id": 4, "code": "GATE_NPC_B_FERRY2", "name": "Harbor Master",
             "boarding": coords(point(HARBOR, 200, 500)), "arrival": coords(point(HARBOR, 250, 540))},
        ],
        "links": [{"source": 7, "destination": 4, "gold": 500}],
    }


def planner(sections, *, catalog=None, ferries=()):
    def read(region):
        if region not in sections:
            raise FileNotFoundError
        return sections[region]

    return RouteSearch(read, catalog if catalog is not None else Catalog({}), ferries)


class OutdoorRouteSearchTests(unittest.TestCase):
    def test_routes_around_a_blocked_tile_between_open_endpoints(self):
        search = planner({WEST: section(blocked_tiles=[(2, 2)])})
        start, end = point(WEST, 10, 50), point(WEST, 90, 50)
        result = search.find(start, end)
        self.assertEqual(result.status, "ready")
        self.assertGreater(len(result.steps), 1)
        self.assertEqual(result.steps[-1][0].point, end)
        previous = result.start
        for step, ferry in result.steps:
            self.assertIsNone(ferry)
            self.assertEqual(search.section(WEST).direct_leg(
                Face(0), previous.point.position[:2], step.point.position[:2]), "walkable")
            previous = step

    def test_walks_across_reciprocal_section_boundary_and_handles_missing_neighbor(self):
        west = replace(section(), global_edges=(Edge((1920, 0, 1920, 1920), 8, (1, 3), (0, 0), (WEST, EAST)),))
        east = replace(section(), region=EAST,
                       global_edges=(Edge((0, 0, 0, 1920), 8, (3, 1), (0, 0), (EAST, WEST)),))
        start, end = point(WEST, 1880, 1200), point(EAST, 40, 1200)
        result = planner({WEST: west, EAST: east}).find(start, end)
        self.assertEqual(result.status, "ready")
        self.assertEqual(result.steps[-1][0].point, end)
        self.assertTrue(all(ferry is None for _, ferry in result.steps))
        self.assertEqual(planner({WEST: west}).find(start, end).status, "unavailable")
        self.assertEqual(planner({WEST: west, EAST: replace(east, global_edges=())}).find(start, end).status, "no_path")

    def test_uses_native_directed_ferry_and_serializes_waits_fares_and_arrival(self):
        data = network()
        ferries = ferry_network(data, "Legion")
        regions = {WEST: section(), HARBOR: replace(section(), region=HARBOR)}
        start, end = point(WEST, 200, 500), point(HARBOR, 600, 540)
        result = planner(regions, ferries=ferries).find(start, end)
        self.assertEqual(result.status, "ready")
        result = preview(result)
        self.assertIn("wait,5000\nteleport,GATE_NPC_A_FERRY,GATE_NPC_B_FERRY2\nwait,5000\nwalk,", result["script"])
        self.assertEqual(result["teleport_fares"], [{
            "gold": 500, "source_name": "Boat Seller", "destination_name": "Harbor Master",
        }])
        self.assertEqual(planner(regions, ferries=ferries).find(end, start).status, "no_path")
        data["links"].append({"source": 4, "destination": 7, "gold": 600})
        reverse = preview(planner(regions, ferries=ferry_network(data, "Legion")).find(end, start))
        self.assertEqual(reverse["teleport_fares"][0]["gold"], 600)
        self.assertEqual(reverse["teleport_fares"][0]["reverse_gold"], 500)

    def test_refuses_town_gate_foreign_server_and_out_of_scope_ferry_coordinates(self):
        data = network()
        with self.assertRaisesRegex(ValueError, "exact server"):
            ferry_network(data, "Other")
        data["stations"][0]["code"] = "GATE_CH"
        with self.assertRaisesRegex(ValueError, "ferry station"):
            ferry_network(data, "Legion")
        data = network()
        data["stations"][0]["arrival"]["region"] = EAST
        with self.assertRaisesRegex(ValueError, "native region"):
            ferry_network(data, "Legion")

    def test_search_preserves_elevated_surface_over_two_copies_of_same_bridge(self):
        bridge = mesh(((1820, 550, 200), (2020, 550, 200), (1920, 650, 200)))
        p = placement(77, uid=8)
        west = section([p])
        east = replace(section([replace(p, position=(-1920, 0, 0))]), region=EAST)
        start, end = point(WEST, 1850, 565, 200), point(EAST, 55, 565, 200)
        route = planner({WEST: west, EAST: east}, catalog=Catalog({77: bridge})).find(start, end)
        self.assertEqual(route.status, "ready")
        for step, _ in route.steps:
            self.assertEqual(step.face.placement, 0)
            self.assertAlmostEqual(step.point.position[2], 200)

    def test_automatic_height_selects_a_reachable_elevated_surface(self):
        deck = mesh(((1820, 550, 200), (1910, 550, 200), (1820, 640, 200)))
        native = section([placement(88)])
        route = planner({WEST: native}, catalog=Catalog({88: deck})).find(
            point(WEST, 1830, 560, 200), point(WEST, 1840, 570, None),
        )
        self.assertEqual(route.status, "ready")
        self.assertEqual(route.steps[-1][0].face.placement, 0)
        self.assertAlmostEqual(route.steps[-1][0].point.position[2], 200)

    def test_walks_across_closed_terrain_cells_only_when_ice_is_present(self):
        terrain = replace(section(), cells=(Cell((0, 0, 20, 1920), ()), Cell((20, 0, 1920, 1920), ())),
                          open_cells=0, tiles=tuple((int(x != 0), 1, None) for _ in range(96) for x in range(96)))
        start, end = point(WEST, 5, 10, 40), point(WEST, 25, 10, 40)
        self.assertEqual(planner({WEST: terrain}).find(start, end).status, "no_path")
        frozen = replace(terrain, surfaces=bytes([2, *([0] * 35)]), surface_heights=(40,) * 36)
        self.assertEqual(planner({WEST: frozen}).find(start, end).status, "ready")

    def test_search_limits_return_unavailable_without_a_script(self):
        result = planner({WEST: section()}).find(point(WEST, 10, 20), point(WEST, 30, 20), max_expansions=0)
        self.assertEqual(preview(result), {"status": "unavailable", "script": None})

    def test_visits_ordered_waypoints_before_finishing(self):
        search = planner({WEST: section()})
        start, first, second, end = (point(WEST, *xy) for xy in [(10,10),(180,10),(30,180),(180,180)])
        route = search.find(start, end, stops=(first, second, second))
        self.assertEqual(route.status, "ready")
        self.assertEqual(route.start.point, start)
        self.assertEqual([step.point for step, _ in route.steps], [first, second, end])

    def test_automatic_stop_cannot_switch_to_a_disconnected_surface(self):
        deck = mesh(((20,20,250),(100,20,250),(20,100,250)))
        native = section([placement(88)])
        start, end = point(WEST, 30, 30, 0), point(WEST, 45, 45, 250)
        waypoint = point(WEST, 40, 40, None)
        search = planner({WEST: native}, catalog=Catalog({88: deck}))
        self.assertEqual(search.find(start, end, stops=(waypoint,)).status, "no_path")

    def test_walking_only_cannot_use_the_same_ferry_shortcut(self):
        regions = {WEST: section(), HARBOR: replace(section(), region=HARBOR)}
        start, stop, end = point(WEST, 200, 500), point(WEST, 360, 500), point(HARBOR, 600, 540)
        ferries = ferry_network(network(), "Legion")
        self.assertEqual(planner(regions, ferries=ferries).find(start, end, stops=(stop,)).status, "ready")
        self.assertEqual(planner(regions).find(start, end, stops=(stop,)).status, "no_path")
