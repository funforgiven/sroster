from contextlib import closing
import json
from pathlib import Path, PurePosixPath
import sqlite3
from struct import pack
from tempfile import TemporaryDirectory
import unittest

from import_cave_routes import cave_labels, import_cave_routes
from route_dungeon import decode_dungeon, read_dungeon
from route_objects import ObjectCatalog
from test_route_objects import mesh_bytes, reference


def text(value):
    raw = value.encode("cp949")
    return pack("<I", len(raw)) + raw


def block(name, floor, neighbor, *, collidable=False):
    room = text(f"RES\\DUNGEON\\{name}.bsr") + text("방")
    placement = pack("<I4fI6f", 0, floor * 20, floor * 300, 15, 0.5, 0, *([0.] * 6))
    fog = bytes(20) + b"\x01" + bytes(16) + b"\x02" + bytes(28)
    labels = text("") + pack("<II", 3, floor)
    connectivity = pack("<4I", 1, neighbor, 1, neighbor)
    objects = pack("<II", 1, int(collidable))
    objects += text("Door") + text("RES\\DUNGEON\\door.bsr")
    objects += pack("<9fI", 10, 20, 30, 0, 1, 0, 1, 2, 3, 2 if collidable else 4)
    objects += bytes(8 if collidable else 12)
    points = pack("<I", 1) + text("Light") + bytes(60)
    return room + placement + fog + labels + connectivity + objects + points


def definition(region):
    info = pack("<I", 0) + text("Noname") + bytes(8) + pack("<H", region)
    bounds_offset = 44 + len(info)
    bounds = pack("<6f", 0, 0, -10, 100, 600, 200) + bytes(24)
    block_offset = bounds_offset + len(bounds)
    offsets = pack("<8I", block_offset, 0, 0, 0, 0, 0, 0, bounds_offset)
    return b"JMXVDOF 0101" + offsets + info + bounds + pack("<I", 2) + (
        block("Hall", 1, 1, collidable=True) + block("Stairs", 2, 0)
    )


class DungeonTests(unittest.TestCase):
    def test_uses_enabled_client_paths_and_keeps_native_floors_and_collision(self):
        with TemporaryDirectory() as directory:
            root = Path(directory)
            dungeon_dir = root / "Dungeon"
            dungeon_dir.mkdir()
            (dungeon_dir / "DungeonInfo.txt").write_bytes(
                '//리젼ID\n0\t2\t"Dungeon\\Unused.dof"\n1\t1\t"Dungeon\\Main.dof"\n'.encode("cp949")
            )
            (dungeon_dir / "Main.dof").write_bytes(definition(32769))
            (dungeon_dir / "Unused.dof").write_bytes(definition(32770))
            catalog = ObjectCatalog(root)
            dungeon = read_dungeon(catalog, -32767)
            self.assertEqual(dungeon.region, 32769)
            self.assertEqual(dungeon.bounds, ((0, -10, 0), (100, 200, 600)))
            hall, stairs = dungeon.blocks
            self.assertEqual(hall.asset, PurePosixPath("res/dungeon/hall.bsr"))
            self.assertEqual(hall.position, (20, 15, 300))
            self.assertEqual((hall.yaw, hall.room, hall.floor, hall.connected), (0.5, 3, 1, (1,)))
            self.assertEqual(stairs.connected, (0,))
            self.assertEqual((hall.visible, stairs.visible), ((1,), (0,)))
            self.assertEqual(stairs.objects, ())
            door, = hall.objects
            self.assertEqual((door.position, door.rotation, door.scale), ((10, 30, 20), (0, 1, 0), (1, 3, 2)))
            with self.assertRaisesRegex(ValueError, "no enabled native dungeon"):
                read_dungeon(catalog, 32770)

    def test_rejects_mismatched_native_region_and_a_truncated_block(self):
        raw = definition(32769)
        with self.assertRaisesRegex(ValueError, "header and enabled region disagree"):
            decode_dungeon(raw, 32772)
        with self.assertRaisesRegex(ValueError, "truncated native navigation data"):
            decode_dungeon(raw[:-1], 32769)

    def test_manifest_qualifies_matching_regions_with_known_room_geometry(self):
        with TemporaryDirectory() as directory:
            root = Path(directory)
            cave_dir, resources = root / "dungeon", root / "res" / "dungeon"
            cave_dir.mkdir()
            resources.mkdir(parents=True)
            (cave_dir / "dungeoninfo.txt").write_text(
                '1\t1\t"dungeon\\main.dof"\n1\t2\t"dungeon\\alias.dof"\n'
                '1\t3\t"dungeon\\missing.dof"\n0\t4\t"dungeon\\disabled.dof"\n',
                encoding="ascii",
            )
            (cave_dir / "main.dof").write_bytes(definition(32769))
            (cave_dir / "alias.dof").write_bytes(definition(32769))
            (cave_dir / "disabled.dof").write_bytes(definition(32772))
            (resources / "stairs.bsr").write_bytes(reference(b"JMXVRES 0109", 40, "floor.bms"))
            (root / "floor.bms").write_bytes(mesh_bytes())
            manifest = root / "private" / "caves.json"
            self.assertEqual(import_cave_routes("Legion", root, manifest), (1, 2))
            self.assertEqual(json.loads(manifest.read_text()), {
                "version": 1, "server": "Legion", "locale": "vSRO", "regions": [32769],
            })

            catalog = root / "phbot.db3"
            with closing(sqlite3.connect(catalog)) as db:
                self.assertEqual(cave_labels(catalog, {32769}), [])
                db.execute("CREATE TABLE zones (id, location, name)")
                db.executemany("INSERT INTO zones VALUES (?, ?, ?)", [
                    (32769, "Cave code", "Stone Cave "),
                    (-32767, "Other cave code", "Stone Cave"),
                    (32770, "Cave code", "Name for missing geometry"),
                    (-32766, "Cave code", "Conflicting floor name"),
                    (32771, "Cave code", ""),
                    (32772, "Cave code", "Bad\nlabel"),
                    ("CAVE_ROOM_01", "Cave room code", "Room name"),
                    (92769, "Floor display ID", "Room floor name"),
                ])
                db.commit()
            expected = [{"region": 32769, "name": "Stone Cave"}]
            self.assertEqual(cave_labels(catalog, {32769, 32770, 32771, 32772}), expected)
            self.assertEqual(import_cave_routes("Legion", root, manifest, phbot_catalog=catalog), (1, 2))
            self.assertEqual(json.loads(manifest.read_text()), {
                "version": 1, "server": "Legion", "locale": "vSRO", "regions": [32769], "labels": expected,
            })
