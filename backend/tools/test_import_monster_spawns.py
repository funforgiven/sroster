from contextlib import closing
import json
from pathlib import Path
import sqlite3
from tempfile import TemporaryDirectory
import unittest

from import_monster_spawns import FIELDS, import_monster_spawns


class MonsterSpawnImportTests(unittest.TestCase):
    def test_projects_signed_caves_and_outdoor_anchors_and_validates_native_identity(self):
        with TemporaryDirectory() as directory:
            root = Path(directory)
            catalog, source, caves, output = (root / name for name in ("game.db3", "nests.csv", "caves.json", "spawns.json"))
            with closing(sqlite3.connect(catalog)) as db, db:
                db.execute("CREATE TABLE monsters(id INTEGER PRIMARY KEY,servername TEXT,name TEXT,level INTEGER)")
                db.execute("INSERT INTO monsters VALUES(30,'MOB_NATIVE','Native wolf',31)")
            caves.write_text(json.dumps({"server": "Legion", "locale": "vSRO", "version": 1, "regions": [32769]}))
            header = ",".join(FIELDS) + "\n"
            outside = "2,30,MOB_NATIVE,25000,928,-320,1260\n"
            inside = "1,30,MOB_NATIVE,-32767,-60,-20,20\n"
            source.write_text(header + outside + inside)
            with self.assertRaisesRegex(ValueError, "unqualified cave"):
                import_monster_spawns("Legion", catalog, source, output)
            self.assertEqual(import_monster_spawns("Legion", catalog, source, output, caves), 2)
            result = json.loads(output.read_text())
            self.assertEqual(result["server"], "Legion")
            cave, outdoor = result["spawns"]
            self.assertEqual(cave, {"id": 1, "model": 30, "name": "Native wolf", "level": 31,
                                    "region": 32769, "x": -24390.0, "y": 2.0, "z": -2.0})
            self.assertEqual(outdoor["region"], 25000)
            self.assertAlmostEqual(outdoor["x"], 6428.8)
            self.assertAlmostEqual(outdoor["y"], 1086.0)
            self.assertAlmostEqual(outdoor["z"], -32.0)
            original = output.read_bytes()

            source.write_text(header + outside + outside)
            with self.assertRaisesRegex(ValueError, "duplicate nest"):
                import_monster_spawns("Legion", catalog, source, output)
            source.write_text(header + outside.replace("MOB_NATIVE", "MOB_DIFFERENT"))
            with self.assertRaisesRegex(ValueError, "disagrees"):
                import_monster_spawns("Legion", catalog, source, output)
            self.assertEqual(output.read_bytes(), original)


if __name__ == "__main__":
    unittest.main()
