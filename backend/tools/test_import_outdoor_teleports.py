from contextlib import closing
from pathlib import Path
import json
import sqlite3
from tempfile import TemporaryDirectory
import unittest

from import_outdoor_teleports import import_outdoor_teleports
from plan_job_route import teleport_network


class OutdoorTeleportImportTests(unittest.TestCase):
    def write(self, path, rows):
        path.write_text("\n".join("\t".join(map(str, row)) for row in rows), encoding="utf-16")

    def test_reads_building_boarding_in_a_different_section_and_preserves_directed_requirements(self):
        with TemporaryDirectory() as directory:
            root = Path(directory)
            catalog, manifest = root / "game.db3", root / "teleports.json"
            self.write(root / "teleportdata.txt", [
                (1, 2, "GATE_WC", 2095, "ZONE", 26265, 957, -80, 1508, 200, 1, 0, 1),
                (1, 1, "GATE_CH", 2094, "ZONE", 25000, 969, 0, 1369, 150, 1, 0, 1),
            ])
            buildings = []
            for model, region, x, z, y in [(2095, 26521, 962, -35, 8), (2094, 25000, 1254, -6, 1374)]:
                row = [0] * 58
                row[:2] = [1, model]
                row[41], row[43:46] = region, [x, z, y]
                buildings.append(row)
            self.write(root / "teleportbuilding.txt", buildings)
            self.write(root / "teleportlink.txt", [
                (1, 2, 1, 5000, 0, 0, 0, 2, 0, 0, *([0] * 12)),
                (1, 1, 2, 9000, 0, 0, 0, 1, 20, 40, *([0] * 12)),
            ])
            with closing(sqlite3.connect(catalog)) as conn, conn:
                conn.executescript("""
                    CREATE TABLE npcpos(id,region,x,z,y);
                    CREATE TABLE teleport(id,model,servername,name,destination,gold,level,region,spawn_x,spawn_y,pos_x,pos_y);
                    INSERT INTO teleport VALUES(2,2095,'GATE_WC','Donwhang',1,5000,0,26265,3551.7,2070.8,3552.2,2112.8);
                    INSERT INTO teleport VALUES(1,2094,'GATE_CH','Jangan',2,9000,0,25000,6432.9,1096.9,6461.4,1097.4);
                """)
            self.assertEqual(import_outdoor_teleports("Legion", catalog, root, manifest), (2, 2))
            data = json.loads(manifest.read_text())
            donwhang = data["stations"][1]
            self.assertEqual(donwhang["arrival"]["region"], 26265)
            self.assertEqual(donwhang["boarding"], {"region": 26521, "x": 3552.2, "y": 2112.8, "z": -3.5})
            self.assertEqual(len(teleport_network(data, "Legion", None, None)), 0)
            active = teleport_network(data, "Legion", 20, False)
            self.assertEqual([(link.source_code, link.gold, link.reverse_gold) for link in active],
                             [("GATE_CH", 9000, None)])
            both = teleport_network(data, "Legion", 40, True)
            self.assertEqual([link.reverse_gold for link in both], [5000, 9000])
            self.assertEqual([link.source_code for link in teleport_network(data, "Legion", 41, True)], ["GATE_WC"])

            original = manifest.read_bytes()
            with closing(sqlite3.connect(catalog)) as conn, conn:
                conn.execute("UPDATE teleport SET gold=999 WHERE id=2")
            with self.assertRaisesRegex(ValueError, "disagree on the fare"):
                import_outdoor_teleports("Legion", catalog, root, manifest)
            self.assertEqual(manifest.read_bytes(), original)
