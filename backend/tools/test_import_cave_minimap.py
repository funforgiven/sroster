import io
import json
from pathlib import Path, PurePosixPath
from tempfile import TemporaryDirectory
import unittest

from PIL import Image

from client_textures import DDJ_HEADER
from import_cave_minimap import FloorGeometry, floor_altitudes, import_caves, match_tiles, minimap_folders
from test_route_dungeon import definition
from test_route_objects import mesh_bytes, reference


def texture():
    output = io.BytesIO()
    image = Image.new("RGBA", (2, 2), (0, 0, 255, 255))
    image.putpixel((0, 0), (255, 0, 0, 255))
    image.save(output, format="DDS")
    payload = output.getvalue()
    return DDJ_HEADER + len(payload).to_bytes(4, "little") + bytes(4) + payload


class CaveMinimapTests(unittest.TestCase):
    def test_import_places_two_native_floors_and_preserves_other_maps(self):
        with TemporaryDirectory() as directory:
            root = Path(directory)
            source, data, destination = root / "Minimap_D", root / "Data", root / "out"
            dungeon = data / "Dungeon"
            dungeon.mkdir(parents=True)
            (dungeon / "DungeonInfo.txt").write_text(
                '1\t1\t"Dungeon\\Main.dof"\n1\t2\t"Dungeon\\Wrong.dof"\n', encoding="ascii")
            (dungeon / "Main.dof").write_bytes(definition(32769))
            (dungeon / "Wrong.dof").write_bytes(definition(32769))
            rooms = data / "Res/Dungeon"
            rooms.mkdir(parents=True)
            for name in ("hall.bsr", "stairs.bsr"):
                (rooms / name).write_bytes(reference(b"JMXVRES 0109", 40, "mesh.bms"))
            (data / "mesh.bms").write_bytes(mesh_bytes())
            (source / "Ancient").mkdir(parents=True)
            (source / "Another").mkdir()
            for file in ("test_floor02_128x128.ddj", "test_floor03_128x128.ddj"):
                (source / "Ancient" / file).write_bytes(texture())
            region_info = root / "regioninfo.txt"
            region_info.write_text("#FIELD\t동굴 A\tancient\n1\t128\tALL\t\n"
                                   "#FIELD\t다른 동굴\tAnother\n2\t128\tALL\n"
                                   "#TOWN\tOutdoors\tancient\n3\t128\tALL\n", encoding="utf-16")
            self.assertEqual(dict(minimap_folders(region_info)), {32769: {"ancient"}, 32770: {"another"}})
            destination.mkdir()
            manifest = destination / "manifest.json"
            bounds = {"left": 0, "bottom": 0, "right": 192, "top": 192}
            preserved = [{"server": "Other", "id": "cave", "region": 32769, "bounds": bounds},
                         {"server": "Legion", "id": "outdoor", "bounds": bounds},
                         {"server": "Legion", "id": "manual", "region": 32770, "bounds": bounds}]
            prior = {"server": "Legion", "id": "replace", "region": 32769, "bounds": bounds}
            manifest.write_text(json.dumps({"version": 1, "tiles": [*preserved, prior]}), encoding="utf-8")

            self.assertEqual(import_caves("Legion", source, data, region_info, destination), (2, 1, 1))
            saved = json.loads(manifest.read_bytes())["tiles"]
            self.assertEqual(saved[:3], preserved)
            for tile, lower, upper in zip(saved[3:], (30, 60), (34.5, 64.5)):
                self.assertEqual(tile["region"], 32769)
                self.assertEqual(tile["bounds"], {"left": -24384, "right": -24192, "bottom": 0, "top": 192})
                self.assertEqual(tile["altitude"], {"min": lower, "max": upper})
                with Image.open(destination / f"{tile['id']}.png") as image:
                    self.assertEqual(image.getpixel((0, 0)), (255, 0, 0, 255))
            before = manifest.read_bytes()
            (source / "Ancient/test_floor03_128x128.ddj").write_bytes(b"corrupt native tile")
            with self.assertRaisesRegex(ValueError, "unsupported client texture"):
                import_caves("Legion", source, data, region_info, destination)
            self.assertEqual(manifest.read_bytes(), before)

    def test_shared_folder_requires_numbered_dungeon_and_complete_tile_coverage(self):
        geometry = FloorGeometry({(127, 128), (128, 128)}, 0, 5)
        covered = {(127, 128): Path("west.ddj"), (128, 128): Path("east.ddj")}
        groups = {"cave_floor01_": covered, "cave_floor02_": {(128, 128): Path("another.ddj")}}
        self.assertEqual(list(match_tiles(PurePosixPath("native_floor01.dof"), {0: geometry}, groups, True)),
                         [(0, covered)])
        self.assertEqual(list(match_tiles(PurePosixPath("native_floor02.dof"), {0: geometry}, groups, True)), [])
        self.assertEqual(list(match_tiles(PurePosixPath("unmatched.dof"), {0: geometry}, groups, True)), [])

    def test_overlapping_floor_heights_leave_an_unqualified_band(self):
        extents = {0: FloorGeometry(low=-3, high=11.5), 1: FloorGeometry(low=10.75, high=25.3)}
        bands = floor_altitudes(extents)
        self.assertEqual(bands[0], {"min": -5, "max": 10.75})
        self.assertGreater(bands[1]["min"], 11.5)
        self.assertEqual(bands[1]["max"], 27.3)
        self.assertEqual(floor_altitudes({1: extents[1]}), {1: None})
        self.assertEqual(floor_altitudes({1: extents[1], 2: extents[1]}), {})
