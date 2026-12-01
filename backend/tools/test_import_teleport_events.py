from dataclasses import replace
import json
from pathlib import Path
from struct import pack, pack_into
from tempfile import TemporaryDirectory
import unittest

from import_teleport_events import event_crossings, import_teleport_events, teleport_zones
from route_objects import CELL_EVENTS, EDGE_EVENTS, EVENT_LIST, ObjectEdge, ObjectMesh, OutlineGrid, Triangle
from route_terrain import BLOCK_TARGET_TO_SOURCE, LOCAL
from test_route_dungeon import definition
from test_route_objects import reference


EVENT = "GATE_JINSI_02x02_12-1"
STATION = "GATE_JINSI_01x01_12"


def ring():
    vertices = ((0, 0, 0), (10, 0, 0), (10, 10, 0), (0, 10, 0),
                (5, -5, 0), (15, 5, 0), (5, 15, 0), (-5, 5, 0))
    triangles = tuple(Triangle(v, 0, None) for v in (
        (0, 1, 2), (0, 2, 3), (0, 1, 4), (1, 2, 5), (2, 3, 6), (3, 0, 7),
    ))
    edges = (
        ObjectEdge((0, 1), (2, 0), LOCAL, 0x40),
        ObjectEdge((1, 2), (0, 3), LOCAL | BLOCK_TARGET_TO_SOURCE, 0x40),
        ObjectEdge((2, 3), (4, 1), LOCAL, 0x40),
        ObjectEdge((3, 0), (1, 5), LOCAL, 0x40),
    )
    return ObjectMesh(vertices, (), triangles, (), edges, (EVENT.lower(),), OutlineGrid((0, 0), 0, 0, ()),
                      EDGE_EVENTS | EVENT_LIST)


def cell_ring():
    mesh = ring()
    inside = tuple(replace(cell, event=0xC1) for cell in mesh.triangles[:2])
    rim = tuple(replace(edge, event=None) for edge in mesh.inline)
    interior = ObjectEdge((0, 2), (0, 1), LOCAL, None)
    return replace(mesh, triangles=(*inside, *mesh.triangles[2:]), inline=(*rim, interior),
                   events=("NON_GATE_EVENT", *mesh.events), flags=CELL_EVENTS | EVENT_LIST)


def mesh_bytes(mesh):
    header = bytearray(64)
    header[:12] = b"JMXVBMS 0110"
    pack_into("<I", header, 40, len(header))
    pack_into("<I", header, 56, mesh.flags)
    vertices = b"".join(pack("<fffB", x, z, y, 0) for x, y, z in mesh.vertices)
    cells = b"".join(pack("<4H", *cell.vertices, cell.flags)
                     + (bytes((cell.event or 0,)) if mesh.flags & CELL_EVENTS else b"")
                     for cell in mesh.triangles)
    inline = b"".join(pack("<4HB", *edge.vertices, *edge.cells, edge.flags)
                      + (bytes((edge.event or 0,)) if mesh.flags & EDGE_EVENTS else b"")
                      for edge in mesh.inline)
    events = b"".join(pack("<I", len(name)) + name.encode("ascii") for name in mesh.events)
    return (bytes(header) + pack("<I", len(mesh.vertices)) + vertices + pack("<I", len(mesh.triangles)) + cells
            + pack("<II", 0, len(mesh.inline)) + inline + pack("<I", len(mesh.events)) + events
            + pack("<ffIII", 0, 0, 0, 0, 0))


def write_zones(path):
    template = "1\t1\t{}\tTELEPORT\t0\t0\t0\t0\t0\t{}\txxx\txxx\txxx\txxx\t\n"
    path.write_text(template.format(EVENT, STATION) + template.format("GATE_A", "GATE_A").replace("TELEPORT", "OBJECT"),
                    encoding="utf-16")


class TeleportEventTests(unittest.TestCase):
    def test_closed_inline_rim_uses_native_gate_name_and_enforces_entering_direction(self):
        mesh = ring()
        zones = {EVENT.lower(): STATION}
        crossings = tuple(event_crossings(mesh, zones))
        self.assertEqual(len(crossings), 3)
        self.assertTrue(all(crossing.code == STATION for crossing in crossings))
        self.assertLess(crossings[0].approach[1], 0)
        self.assertGreater(crossings[0].trigger[1], 0)
        self.assertFalse(any(crossing.approach[0] > 10 for crossing in crossings))
        self.assertEqual(tuple(event_crossings(replace(mesh, inline=mesh.inline[:-1]), zones)), ())
        exit_only = tuple(replace(edge, event=0x80) for edge in mesh.inline)
        self.assertEqual(tuple(event_crossings(replace(mesh, inline=exit_only), zones)), ())
        unknown_event = tuple(replace(edge, event=0x41) for edge in mesh.inline)
        self.assertEqual(tuple(event_crossings(replace(mesh, inline=unknown_event), zones)), ())

    def test_import_projects_cave_event_into_exact_phbot_region_and_height(self):
        with TemporaryDirectory() as directory:
            root = Path(directory)
            write_zones(root / "eventzonedata.txt")
            self.assertEqual(teleport_zones(root / "eventzonedata.txt"), {EVENT.lower(): STATION})
            (root / "dungeon").mkdir()
            (root / "dungeon/dungeoninfo.txt").write_text('1\t1\t"dungeon\\main.dof"\n', encoding="ascii")
            (root / "dungeon/main.dof").write_bytes(definition(32769))
            (root / "res/dungeon").mkdir(parents=True)
            (root / "res/dungeon/hall.bsr").write_bytes(reference(b"JMXVRES 0109", 40, "portal.bms"))
            portal = root / "portal.bms"
            portal.write_bytes(mesh_bytes(ring()))
            manifest = root / "out/events.json"
            self.assertEqual(import_teleport_events("Legion", root, root, manifest), 3)
            payload = json.loads(manifest.read_text())
            self.assertEqual((payload["version"], payload["locale"], payload["server"]), (1, "vSRO", "Legion"))
            for item in payload["events"]:
                self.assertEqual(item["code"], STATION)
                for name in ("approach", "trigger"):
                    point = item[name]
                    self.assertEqual(point["region"], 32769)
                    self.assertEqual(point["z"], 30)
                    self.assertTrue(-24383 < point["x"] < -24379)
                self.assertNotEqual(item["approach"], item["trigger"])
                self.assertEqual(len(item["rim"]), 2)
                self.assertTrue(all(end["region"] == 32769 and end["z"] == 30 for end in item["rim"]))
            portal.write_bytes(mesh_bytes(cell_ring()))
            self.assertEqual(import_teleport_events("Legion", root, root, manifest), 3)
            self.assertEqual(json.loads(manifest.read_text()), payload)

    def test_cell_event_requires_a_closed_boundary_at_the_matching_name_index(self):
        mesh = cell_ring()
        zones = {EVENT.lower(): STATION}
        self.assertEqual(tuple(event_crossings(mesh, zones)), tuple(event_crossings(ring(), zones)))
        unknown = replace(mesh, triangles=tuple(replace(cell, event=0xC2) for cell in mesh.triangles))
        self.assertEqual(tuple(event_crossings(unknown, zones)), ())
        exit_only = replace(mesh, triangles=tuple(replace(cell, event=0x81) for cell in mesh.triangles))
        self.assertEqual(tuple(event_crossings(exit_only, zones)), ())
        self.assertEqual(tuple(event_crossings(replace(mesh, inline=mesh.inline[1:]), zones)), ())
