from contextlib import closing
import json
from pathlib import Path
import sqlite3
from tempfile import TemporaryDirectory
import unittest

from import_job_ferries import import_job_ferries


class ImportJobFerriesTests(unittest.TestCase):
    def setUp(self):
        folder = TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.catalog = self.root / "game.db3"
        self.output = self.root / "out" / "Legion.json"
        self.stations = [
            (1, 9101, "GATE_TOWN", "Town", 25000, 2, 800),
            (2, 9102, "GATE_NPC_WC_FERRY", "Boat Ticket Seller", 25000, 3, 0),
            (3, 9103, "GATE_NPC_KT_FERRY3", "Harbor Manager", 24999, 0, 0),
            (4, 9104, "GATE_NPC_EU_FERRY1", "Ferry A", 25000, 2, 25),
            (5, 9105, "GATE_NPC_OT_FERRY", "Ferry B", 25000, 0, 0),
        ]
        self.write_rows("teleportdata.txt", [
            (1, gate, f"{code:30}", model, "SN_ZONE", region, 400, -30, 600, 150, 0, 0, 1)
            for gate, model, code, _name, region, *_ in self.stations
        ])
        self.write_rows("teleportlink.txt", [
            self.link(2, 3, 0),
            self.link(3, 2, 120, service=0),
            self.link(1, 2, 800),
            self.link(4, 2, 25, restriction=2),
        ])
        with closing(sqlite3.connect(self.catalog)) as db, db:
            db.executescript("""
                CREATE TABLE teleport (id INTEGER, model INTEGER, servername TEXT, name TEXT,
                    destination INTEGER, gold INTEGER, level INTEGER, region INTEGER,
                    spawn_x REAL, spawn_y REAL, pos_x REAL, pos_y REAL);
                CREATE TABLE npcpos (id INTEGER, region INTEGER, x REAL, z REAL, y REAL);
            """)
            for gate, model, code, name, region, target, gold in self.stations:
                left = ((region & 255) - 135) * 192
                db.execute("INSERT INTO teleport VALUES (?,?,?,?,?,?,0,?,?,?,?,?)",
                           (gate, model, code, name, target, gold, region, left + 40, 1020, left + 39, 1019))
                db.execute("INSERT INTO npcpos VALUES (?,?,?,?,?)", (model, region, 390, 80, 590))

    @staticmethod
    def link(source, destination, gold, *, service=1, restriction=0):
        return (service, source, destination, gold, 0, 0, 0, restriction, *([0] * 14))

    def write_rows(self, filename, rows):
        content = ["// client catalog", ""]
        content += ["\t".join(map(str, row)) + "\t" for row in rows]
        (self.root / filename).write_text("\r\n".join(content) + "\r\n", encoding="utf-16")

    def import_ferries(self):
        return import_job_ferries("Legion", self.catalog, self.root, self.output)

    def test_native_code_and_directed_link_preserve_separate_coordinates(self):
        self.assertEqual(self.import_ferries(), (2, 1))
        data = json.loads(self.output.read_text(encoding="utf-8"))
        self.assertEqual((data["server"], data["locale"], data["version"]), ("Legion", "vSRO", 1))
        self.assertEqual(data["links"], [{"source": 2, "destination": 3, "gold": 0}])
        origin, destination = data["stations"]
        self.assertEqual((origin["id"], origin["model"], origin["code"], origin["name"]),
                         (2, 9102, "GATE_NPC_WC_FERRY", "Boat Ticket Seller"))
        self.assertEqual(origin["arrival"], {"region": 25000, "x": 6376, "y": 1020, "z": -3})
        self.assertEqual(destination["name"], "Harbor Manager")
        self.assertEqual(destination["boarding"], {"region": 24999, "x": 6183, "y": 1019, "z": 8})

    def test_rejects_mismatched_catalog_without_replacing_existing_manifest(self):
        self.import_ferries()
        before = self.output.read_bytes()
        with closing(sqlite3.connect(self.catalog)) as db, db:
            db.execute("UPDATE teleport SET gold=12 WHERE id=2")
        with self.assertRaisesRegex(ValueError, "directed ferry 2"):
            self.import_ferries()
        self.assertEqual(self.output.read_bytes(), before)
        with closing(sqlite3.connect(self.catalog)) as db, db:
            db.execute("UPDATE teleport SET gold=0, pos_x=pos_x+1 WHERE id=2")
        with self.assertRaisesRegex(ValueError, "ferry station 2"):
            self.import_ferries()
        self.assertEqual(self.output.read_bytes(), before)

    def test_duplicate_and_unknown_rows_do_not_import(self):
        self.write_rows("teleportlink.txt", [self.link(2, 3, 0), self.link(2, 3, 1)])
        with self.assertRaisesRegex(ValueError, "duplicate directed ferry"):
            self.import_ferries()
        self.write_rows("teleportlink.txt", [self.link(2, 3, 0)[:-1]])
        with self.assertRaisesRegex(ValueError, "unsupported vSRO row width"):
            self.import_ferries()
        self.write_rows("teleportlink.txt", [self.link(2, 3, 0, restriction=10), self.link(1, 2, 800)])
        with self.assertRaisesRegex(ValueError, "No supported ferry links"):
            self.import_ferries()
        self.assertFalse(self.output.exists())
