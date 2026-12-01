from math import pi
from pathlib import Path, PurePosixPath
from struct import pack, pack_into
from tempfile import TemporaryDirectory
import unittest
from types import SimpleNamespace

from route_objects import ObjectCatalog, decode_mesh
from route_terrain import Placement, inspect_collision


def reference(header, field, target):
    data = bytearray(64)
    data[:12] = header
    pack_into("<I", data, field, len(data))
    text = target.encode("cp949")
    return bytes(data) + pack("<I", len(text)) + text


def mesh_bytes(*, flags=15, bad_edge=False, bad_grid=False):
    header = bytearray(64)
    header[:12] = b"JMXVBMS 0110"
    pack_into("<I", header, 40, len(header))
    pack_into("<I", header, 56, flags)
    vertices = b"".join(pack("<fffB", x, height, y, index) for index, (x, height, y) in enumerate(
        [(10, 20, 30), (20, 20, 30), (10, 25, 40), (20, 25, 40)]
    ))
    cells = pack("<HHHH", 0, 1, 2, 0)
    if flags & 2:
        cells += b"\x41"
    cells += pack("<HHHH", 1, 3, 2, 0)
    if flags & 2:
        cells += b"\x00"
    outline = pack("<HHHHB", 0, 1, 3 if bad_edge else 0, 0xFFFF, 3)
    inline = pack("<HHHHB", 1, 2, 0, 1, 4)
    if flags & 1:
        outline += b"\x82"
        inline += b"\x03"
    events = pack("<II", 1, 4) + b"door" if flags & 4 else b""
    return (bytes(header) + pack("<I", 4) + vertices + pack("<I", 2) + cells
            + pack("<I", 1) + outline + pack("<I", 1) + inline + events
            + pack("<ffIIIIH", -5, 7, 1, 1, 1, 1, int(bad_grid)))


class ObjectCollisionTests(unittest.TestCase):
    def setUp(self):
        directory = TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name) / "Data"
        self.root.mkdir()
        self.index = self.root / "object.ifo"
        self.index.write_text(
            'JMXVOBJI1000\n3\n'
            '00077 0x00000001 "Compound\\Example.cpd"\n'
            '00078 0x00000000 "Res\\Empty.bsr"\n'
            '00079 0x00000000 "Res\\Missing.bsr"\n',
            encoding="ascii",
        )
        self.write("Compound/Example.CPD", reference(b"JMXVCPD 0101", 12, "res\\Example.bsr"))
        self.write("Res/Example.bsr", reference(b"JMXVRES 0109", 40, "prim\\Object Floor.bms"))
        self.write("Res/Empty.bsr", reference(b"JMXVRES 0109", 40, ""))
        self.write("Prim/Object Floor.BMS", mesh_bytes())

    def write(self, relative, content):
        file = self.root / relative
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_bytes(content)

    def test_resolves_collision_chain_and_projects_foreign_placement_in_native_axes(self):
        catalog = ObjectCatalog(self.root, self.index)
        mesh = catalog.mesh(77)
        self.assertIs(mesh, catalog.mesh(77))
        self.assertEqual(mesh.vertices[0], (10, 30, 20))
        self.assertEqual(mesh.bisectors, (0, 1, 2, 3))
        self.assertEqual(mesh.triangles[0].event, 0x41)
        self.assertEqual(mesh.outline[0].cells, (0, 0xFFFF))
        self.assertEqual(mesh.outline[0].flags, 3)
        self.assertEqual(mesh.outline[0].event, 0x82)
        self.assertEqual(mesh.inline[0].cells, (0, 1))
        self.assertEqual(mesh.events, ("door",))
        self.assertEqual(mesh.outline_grid.cells, ((0,),))
        placement = Placement(77, (2020, 200, 50), -1, pi / 2, 33, 0x61A9, True, False, ())
        in_owner = Placement(77, (100, 200, 50), -1, pi / 2, 33, 0x61A9, True, False, ())
        x, y, height = placement.project(mesh.vertices)[0]
        self.assertAlmostEqual(x, in_owner.project(mesh.vertices)[0][0] + 1920)
        self.assertAlmostEqual(y, 210)
        self.assertAlmostEqual(height, 70)
        self.assertIsNone(catalog.mesh(78))
        with self.assertRaises(FileNotFoundError):
            catalog.mesh(79)

    def test_optional_event_layout_and_corrupt_indices(self):
        mesh = decode_mesh(mesh_bytes(flags=8))
        self.assertIsNone(mesh.triangles[0].event)
        self.assertIsNone(mesh.inline[0].event)
        self.assertEqual(mesh.events, ())
        self.assertEqual(mesh.flags, 8)
        byte_data = bytearray(mesh_bytes())
        pack_into("<I", byte_data, 40, 0)
        self.assertIsNone(decode_mesh(bytes(byte_data)))
        pack_into("<I", byte_data, 44, 64)
        bad = [bytes(byte_data), mesh_bytes(bad_edge=True), mesh_bytes(bad_grid=True),
               mesh_bytes() + bytes(1), mesh_bytes()[:-1]]
        for raw in bad:
            with self.assertRaises(ValueError):
                decode_mesh(raw)

    def test_route_inspection_distinguishes_no_mesh_missing_and_projected_geometry(self):
        section = SimpleNamespace(
            objects=[Placement(asset, (x, 100, 0), -1, 0, uid, region, False, False, ())
                     for uid, (asset, x, region) in enumerate(
                         [(77, 100, 0x61A8), (77, 2020, 0x61A9), (78, 100, 0x61A8), (79, 100, 0x61A8)])],
        )
        self.assertEqual(inspect_collision(section, ObjectCatalog(self.root, self.index)), {
            "placed_meshes": 2,
            "placements_explicitly_without_mesh": 1,
            "meshes_outside_section": 1,
            "unavailable_asset_ids": [79],
        })

    def test_reading_native_bounds_does_not_require_a_navigation_mesh(self):
        header = reference(b"JMXVRES 0109", 40, "")
        boxes = pack("<12f", 0, -50, -30, 0, 20, 30, -1, -52, -35, 1, 22, 35)
        self.write("Res/Door.bsr", header + boxes + pack("<I", 0))
        self.write("Res/Matrix.bsr", header + boxes + pack("<I", 1) + bytes(64))
        catalog = ObjectCatalog(self.root, self.index)
        prop = PurePosixPath("res/door.bsr")
        self.assertIsNone(catalog.mesh_reference(prop))
        self.assertEqual(catalog.collision_bounds(prop), ((-1, -35, -52), (1, 35, 22)))
        self.assertIsNone(catalog.collision_bounds(PurePosixPath("res/matrix.bsr")))

    def test_rejects_escaping_resources_and_duplicate_object_ids(self):
        self.write("Res/Example.bsr", reference(b"JMXVRES 0109", 40, "prim\\..\\outside.bms"))
        with self.assertRaisesRegex(ValueError, "invalid client asset reference"):
            ObjectCatalog(self.root, self.index).mesh(77)
        outside = self.root.parent / "outside.bms"
        outside.write_bytes(mesh_bytes())
        local = self.root / "Prim" / "Object Floor.BMS"
        local.unlink()
        local.symlink_to(outside)
        self.write("Res/Example.bsr", reference(b"JMXVRES 0109", 40, "prim\\Object Floor.bms"))
        with self.assertRaisesRegex(ValueError, "leaves the configured root"):
            ObjectCatalog(self.root, self.index).mesh(77)
        self.index.write_text('JMXVOBJI1000\n2\n1 0x1 "a.bsr"\n1 0x0 "b.bsr"\n', encoding="ascii")
        with self.assertRaisesRegex(ValueError, "repeated asset ID"):
            ObjectCatalog(self.root, self.index)
