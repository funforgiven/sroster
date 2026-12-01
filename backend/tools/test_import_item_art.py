import hashlib
import io
import json
import sqlite3
import tempfile
import unittest
from pathlib import Path

from PIL import Image

from client_textures import DDJ_HEADER
from import_item_art import import_item_art


class ItemArtImportTests(unittest.TestCase):
    def test_import_matches_catalog_paths_and_deduplicates_identical_art(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            db_path, source, destination = root / "Data.db3", root / "textures", root / "art"
            with sqlite3.connect(db_path) as db:
                db.execute("CREATE TABLE items(id INTEGER PRIMARY KEY,servername TEXT,name TEXT,icon TEXT)")
                db.executemany("INSERT INTO items VALUES(?,?,?,?)", [
                    (19, "ITEM_TEST_A", "Charm", r"item\etc\charm.ddj"),
                    (20, "ITEM_TEST_B", "Rare Charm", r"item\etc\charm.ddj"),
                    (21, "ITEM_TEST_C", "Missing", r"item\etc\missing.ddj"),
                    (22, "ITEM_TEST_D", "Traversal", r"..\charm.ddj"),
                ])
            native_dir = source / "ITEM" / "Etc"
            native_dir.mkdir(parents=True)
            texture = io.BytesIO()
            Image.new("RGBA", (24, 32), (255, 0, 0, 255)).save(texture, format="DDS")
            dds = texture.getvalue()
            raw = DDJ_HEADER + len(dds).to_bytes(4, "little") + bytes(4) + dds
            (native_dir / "CHARM.ddj").write_bytes(raw)
            (root / "charm.ddj").write_bytes(raw)
            self.assertEqual(import_item_art("Legion", db_path, source, destination), 2)
            manifest = json.loads((destination / "manifest.json").read_text())
            self.assertEqual(manifest["version"], 1)
            current, = manifest["sets"]
            self.assertFalse(current["public"])
            first, second = current["items"]
            self.assertEqual((first["model"], first["code"], first["name"]), (19, "ITEM_TEST_A", "Charm"))
            self.assertEqual((second["model"], second["code"], second["name"]), (20, "ITEM_TEST_B", "Rare Charm"))
            self.assertEqual(first["file"], second["file"])
            icon, = destination.glob("*.png")
            self.assertEqual(icon.stem, hashlib.sha256(icon.read_bytes()).hexdigest())
            with Image.open(icon) as image:
                self.assertEqual(image.size, (24, 32))
                self.assertEqual(image.getpixel((0, 0)), (255, 0, 0, 255))
            self.assertEqual(import_item_art("Another server", db_path, source, destination, public=True), 2)
            sets = json.loads((destination / "manifest.json").read_text())["sets"]
            self.assertEqual(sets[0], current)
            self.assertTrue(sets[1]["public"])
