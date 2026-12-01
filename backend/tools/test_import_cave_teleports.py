from contextlib import closing
import json
from pathlib import Path
import sqlite3
from tempfile import TemporaryDirectory
import unittest

from import_cave_teleports import import_cave_teleports
from plan_job_route import cave_network


def write_rows(path, rows):
    path.write_text("\n".join("\t".join(map(str, row)) for row in rows), encoding="utf-16")


def write_manifest(path, **data):
    path.write_text(json.dumps({"version": 1, "locale": "vSRO", "server": "Legion", **data}), encoding="utf-8")


def gate(station_id, code, model, region, x, z, y):
    return 1, station_id, code, model, "ZONE", region, x, z, y, 90, 0, 0, 1


def link(source, destination, requirements=()):
    return 1, source, destination, 0, 0, 0, 0, *requirements, *([0] * (15 - len(requirements)))


class CaveTeleportsTest(unittest.TestCase):
    def test_joins_model_zero_events_and_outbound_only_object(self):
        with TemporaryDirectory() as directory:
            root = Path(directory)
            cave, events, db, output = (root / name for name in ("caves.json", "events.json", "game.db3", "teleports.json"))
            write_manifest(cave, regions=[32769])
            required = {"without_job_transport": True, "level": {"minimum": 50, "maximum": 999}}
            entrance = {"code": "GATE_DUNGEON_DH_IN",
                        "approach": {"region": 27028, "x": 2500.0, "y": 2590.0, "z": 45.2},
                        "trigger": {"region": 27028, "x": 2500.3, "y": 2590.0, "z": 45.2}}
            exit = {"code": "GATE_DUNGEON_DH_OUT",
                    "approach": {"region": 32769, "x": -24285.0, "y": -86.3, "z": 0.0},
                    "trigger": {"region": 32769, "x": -24284.7, "y": -86.3, "z": 0.0}}
            write_manifest(events, events=[entrance, exit, entrance])
            write_rows(root / "teleportdata.txt", [
                gate(10, "GATE_DUNGEON_DH_OUT", 0, -32767, 1011, 0, -862),
                gate(11, "GATE_DUNGEON_DH_IN", 0, 27027, 1814, 452, 1834),
                gate(137, "GATE_JINSI_06x01-bldg2", 22897, -32767, 0, 0, 0),
            ])
            building = [0] * 58
            building[:2] = [1, 22897]
            building[41], building[43:46] = -32767, [60, 0, 100]
            write_rows(root / "teleportbuilding.txt", [building])
            links = [link(10, 11, (2, 0, 0)), link(11, 10, (1, 50, 999, 2, 0, 0)),
                     link(137, 10), link(10, 137)]
            # The portal has no ambiguity while the second target is disabled.
            links[-1] = 0, *links[-1][1:]
            write_rows(root / "teleportlink.txt", links)
            with closing(sqlite3.connect(db)) as conn, conn:
                conn.executescript("""
                    CREATE TABLE npcpos(id,region,x,z,y);
                    CREATE TABLE teleport(id,model,servername,name,destination,gold,level,region,spawn_x,spawn_y,pos_x,pos_y);
                    INSERT INTO teleport VALUES(10,0,'GATE_DUNGEON_DH_OUT','Cave exit',11,0,0,-32767,-24282.9,-86.2,0,0);
                    INSERT INTO teleport VALUES(11,0,'GATE_DUNGEON_DH_IN','Cave entrance',10,0,0,27027,2485.4,2679.4,0,0);
                    INSERT INTO teleport VALUES(137,22897,'GATE_JINSI_06x01-bldg2','Tomb',10,0,0,32769,-24384,0,-24378,10);
                """)
            self.assertEqual(import_cave_teleports("Legion", db, root, cave, events, output), (3, 3))
            data = json.loads(output.read_bytes())
            self.assertEqual(data["kind"], "cave_teleports")
            stations = {row["id"]: row for row in data["stations"]}
            self.assertEqual(stations[11]["arrival"]["region"], 27027)
            self.assertEqual(stations[11]["crossings"], [{key: entrance[key] for key in ("approach", "trigger")}])
            self.assertEqual(stations[137]["boarding"], {"region": 32769, "x": -24378.0, "y": 10.0, "z": 0.0})
            self.assertNotIn("arrival", stations[137])
            self.assertIn({"source": 11, "destination": 10, "gold": 0, **required}, data["links"])
            self.assertNotIn("boarding", stations[10])
            named, unresolved = cave_network(data, "Legion", 90, True)
            self.assertTrue(unresolved)
            self.assertEqual([(edge.source_code, edge.destination_code, edge.reverse_gold) for edge in named],
                             [("GATE_JINSI_06x01-bldg2", "GATE_DUNGEON_DH_OUT", None)])
            self.assertEqual(cave_network(data, "Legion", 40, False), (named, False))

            # A walk-on source with two enabled destinations becomes ambiguous
            # even if one destination has an unsupported arrival.
            write_rows(root / "teleportlink.txt", [*links[:-1], link(10, 137)])
            self.assertEqual(import_cave_teleports("Legion", db, root, cave, events, output), (3, 2))
            self.assertTrue(all(row["source"] != 10 for row in json.loads(output.read_bytes())["links"]))

            write_manifest(cave, regions=[32770])
            before = output.read_bytes()
            with self.assertRaisesRegex(ValueError, "No supported cave teleport"):
                import_cave_teleports("Legion", db, root, cave, events, output)
            self.assertEqual(output.read_bytes(), before)
