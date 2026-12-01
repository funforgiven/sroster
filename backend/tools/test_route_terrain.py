from pathlib import Path
from struct import pack
from tempfile import TemporaryDirectory
import unittest

from route_terrain import decode_section, inspect, local_connections, shared_connections


WEST = 0x61A8
EAST = 0x61A9
JOIN = (960, 0, 960, 1920)
ACROSS = (1920, 0, 1920, 1920)


def section_bytes(global_edges=(), local_edges=(), *, cell_count=2, tile_object=0, bad_tile=False, height=-12.5,
                  compact=False, planes=True):
    placement = pack("<IfffhfHHBBHH", 403, -10, 4, 8, -1, 0.25, 33, 0, 1, 0, EAST, 1)
    objects = pack("<H", 1) + placement + pack("<HHH", 0xFFFF, 0xFFFF, 7)
    cells = pack("<ffffBH", 0, 0, 960, 1920, 1, tile_object) + pack("<ffffB", 960, 0, 1920, 1920, 0)
    globals_raw = b"".join(pack("<ffffBbbHHHH", *edge) for edge in global_edges)
    locals_raw = b"".join(pack("<ffffBbbHH", *edge) for edge in local_edges)
    tiles = bytearray()
    for y in range(96):
        for x in range(96):
            index = 2 if bad_tile and x == y == 0 else int(x >= 48)
            flags = int(x == y == 0)
            tiles.extend(pack("<HH", index, flags) if compact else pack("<IHH", index, flags, 7))
    surface = b"\x01" + bytes(35) + pack("<f", -8) * 36 if planes else b""
    return (b"JMXVNVM 1000" + objects + pack("<II", 2, cell_count) + cells
            + pack("<I", len(global_edges)) + globals_raw + pack("<I", len(local_edges)) + locals_raw
            + bytes(tiles) + pack("<f", height) * (97**2) + surface)


class OutdoorTerrainTests(unittest.TestCase):
    def test_reads_terrain_planes_and_foreign_object_references(self):
        section = decode_section(WEST, section_bytes(local_edges=[(*JOIN, 4, 1, 3, 0, 1)]))
        self.assertEqual(section.open_cells, 2)
        self.assertEqual(section.cells[0].objects, (0,))
        self.assertEqual(section.objects[0].asset, 403)
        self.assertEqual(section.objects[0].position, (-10, 8, 4))
        self.assertEqual(section.objects[0].region, EAST)
        self.assertEqual(section.objects[0].links, ((0xFFFF, 0xFFFF, 7),))
        self.assertEqual(section.heights[-1], -12.5)
        self.assertEqual(section.surfaces[0], 1)
        self.assertEqual(section.surface_heights[-1], -8)
        self.assertEqual(section.tile(960, 19), (1, 0, 7))
        self.assertIsNone(section.tile(1920, 19))
        self.assertFalse(section.is_open(12, 12))
        self.assertTrue(section.is_open(20, 12))
        self.assertEqual(list(local_connections(section)), [(0, 1, JOIN), (1, 0, JOIN)])

    def test_keeps_directionality_and_excludes_out_of_scope_crossings(self):
        edge = (*ACROSS, 8, 1, 3, 1, 0, WEST, EAST)
        reciprocal = (0, 0, 0, 1920, 9, 3, 1, 0, 1, EAST, WEST)
        west = decode_section(WEST, section_bytes(global_edges=[edge]))
        east = decode_section(EAST, section_bytes(global_edges=[reciprocal]))
        self.assertEqual(list(shared_connections(west, east)), [])
        self.assertEqual(list(shared_connections(east, west)), [(0, 1, (0, 0, 0, 1920))])
        self.assertEqual(list(shared_connections(west, decode_section(EAST, section_bytes()))), [])
        offset = (0, 20, 0, 1920, 8, 3, 1, 0, 1, EAST, WEST)
        unpaired = decode_section(EAST, section_bytes(global_edges=[offset]))
        self.assertEqual(list(shared_connections(west, unpaired)), [])
        one_way = decode_section(WEST, section_bytes(local_edges=[(*JOIN, 6, 1, 3, 0, 1)]))
        self.assertEqual(list(local_connections(one_way)), [(1, 0, JOIN)])
        for args in [
            {"local_edges": [(*JOIN, 0x84, 1, 3, 0, 1)]},
            {"local_edges": [(940, 0, 940, 1920, 4, 1, 3, 0, 1)]},
            {"local_edges": [(*JOIN, 4, 1, 3, 0, 1)], "cell_count": 1},
        ]:
            self.assertEqual(list(local_connections(decode_section(WEST, section_bytes(**args)))), [])

    def test_fails_closed_on_invalid_indices_truncation_and_schema_drift(self):
        raw = section_bytes()
        for broken in [b"X" + raw[1:], raw[:-1], raw + b"\x00", section_bytes(tile_object=1),
                       section_bytes(bad_tile=True), section_bytes(height=float("nan"))]:
            with self.assertRaises(ValueError):
                decode_section(WEST, broken)
        with self.assertRaisesRegex(ValueError, "conflicting native terrain edges"):
            decode_section(WEST, section_bytes(local_edges=[(*JOIN, 4, 1, 3, 0, 1), (*JOIN, 6, 1, 3, 0, 1)]))

    def test_reads_compact_tiles_without_inventing_textures_or_surface_planes(self):
        for planes in (True, False):
            section = decode_section(WEST, section_bytes(compact=True, planes=planes))
            self.assertEqual(section.tile(980, 1), (1, 0, None))
            self.assertEqual(section.heights[-1], -12.5)
            self.assertEqual(section.surfaces is not None, planes)
            self.assertEqual(section.surface_heights is not None, planes)
        blocked = decode_section(WEST, section_bytes(cell_count=0))
        self.assertFalse(blocked.is_open(20, 12))

    def test_inspection_distinguishes_missing_neighbor_from_zero_connections(self):
        with TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "nv_61a8.nvm").write_bytes(section_bytes(global_edges=[(*ACROSS, 8, 1, 3, 1, 0, WEST, EAST)]))
            self.assertEqual(list(inspect(root, [WEST]))[0]["neighbor_connections"], {"61a9": None})
            (root / "nv_61a9.nvm").write_bytes(section_bytes())
            self.assertEqual(list(inspect(root, [WEST]))[0]["neighbor_connections"], {"61a9": 0})
