"""Read-only discovery fixtures for the phBot clientless asset source."""

import json
from contextlib import closing
from pathlib import Path
import sqlite3
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import native_asset_worker as worker


class NativeAssetDiscoveryTests(unittest.TestCase):
    def test_clientless_discovery_rejects_ambiguous_and_mismatched_sources(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            data = root / "Data"
            data.mkdir()
            client = root / "client"
            client.mkdir()
            media = client / "Media.pk2"
            media.write_bytes(b"media")
            (client / "Data.pk2").write_bytes(b"data")
            profile = {"path": str(client), "version": 788, "media": "", "servers": ["Legion"]}
            (root / "vSRO.json").write_text(json.dumps({"profile": profile}))
            for name, saved_path, version in (("matching.db3", client, 788), ("old.db3", client, 787),
                                                ("other.db3", root / "somewhere", 788)):
                with closing(sqlite3.connect(data / name)) as db, db:
                    db.execute("CREATE TABLE data (k TEXT, v TEXT)")
                    db.executemany("INSERT INTO data VALUES (?,?)", [("path", str(saved_path)), ("version", str(version))])
            picked = worker.discover(root, "Legion", worker.VSRO, None)
            self.assertEqual(Path(worker.matching_catalog(picked["catalogs"], 788)).name, "matching.db3")
            self.assertEqual(Path(worker.matching_catalog(picked["catalogs"], 787)).name, "old.db3")
            self.assertIsNone(worker.matching_catalog(picked["catalogs"], 789))
            self.assertEqual(picked["build"], worker.discover(root, "Legion", worker.VSRO, str(client))["build"])
            self.assertIsNone(worker.discover(root, "Legion", worker.VSRO, str(root / "other.exe")))
            self.assertIsNone(worker.discover(root, "Other", worker.VSRO, None))
            self.assertIsNone(worker.discover(root, "Legion", 18, None))
            media.write_bytes(b"new media")
            self.assertNotEqual(worker.discover(root, "Legion", worker.VSRO, None)["build"], picked["build"])
            (data / "duplicate.db3").write_bytes((data / "matching.db3").read_bytes())
            ambiguous = worker.discover(root, "Legion", worker.VSRO, None)["catalogs"]
            self.assertIsNone(worker.matching_catalog(ambiguous, 788))
            (root / "vSRO.json").write_text(json.dumps({"profile": profile, "duplicate": profile}))
            self.assertIsNone(worker.discover(root, "Legion", worker.VSRO, None))


if __name__ == "__main__":
    unittest.main()
