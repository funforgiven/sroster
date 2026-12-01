import hashlib
import sqlite3
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

from import_item_quality import TEXTDATA, prepare


def item(model, code, item_class, hit_rate_increment=0):
    return "\t".join(["1", str(model), code] + ["0"] * 58 + [str(item_class)] + ["0"] * 53 + [str(hit_rate_increment)])


class Archive:
    def __init__(self, tables):
        self.files = {TEXTDATA + key: value.encode("utf-16") for key, value in tables.items()}

    def get_file(self, name):
        if raw := self.files.get(name):
            return SimpleNamespace(size=len(raw), get_content=lambda: raw)


class ItemQualityImportTests(unittest.TestCase):
    def test_matches_client_version_item_classes_and_option_bounds(self):
        code = "ITEM_EU_M_CLOTHES_12_CA_C"
        with tempfile.TemporaryDirectory() as root:
            catalog = Path(root) / "Legion.db3"
            with sqlite3.connect(catalog) as db:
                db.executescript("""
                    CREATE TABLE data(k TEXT,v TEXT);
                    INSERT INTO data VALUES ('version','787');
                    CREATE TABLE items(id INTEGER PRIMARY KEY,servername TEXT,tid1 INTEGER,tid2 INTEGER);
                    CREATE TABLE magicoption(id INTEGER PRIMARY KEY,name TEXT,degree INTEGER,inc_dec INTEGER);
                    INSERT INTO magicoption VALUES (70,'MATTR_STR',10,1),(71,'MATTR_DUR',10,1);
                """)
                db.executemany("INSERT INTO items VALUES (?, ?, 1, 9)", [(731, code), (732, "OTHER"), (733, "DUP")])
                db.execute("INSERT INTO items VALUES (734, 'WEAPON', 1, 6)")
            archive = Archive({
                "itemdata.txt": "ItemData_5000.txt\nItemData_Legion.txt\n../not-a-table.txt",
                "itemdata_5000.txt": "\n".join([item(731, code, 28), item(732, "WRONG", 28), item(733, "DUP", 28)]),
                "itemdata_legion.txt": "\n".join([item(731, code, 28), item(733, "DUP", 34), item(734, "WEAPON", 12, 1.5)]),
                "magicoption.txt": "\n".join([
                    "1\t70\tMATTR_STR\t+\t10\t1\t0\t0\t65538\t196612\t327686\t1949131624",
                    "1\t71\tMATTR_DUR\t+\t9\t1\t0\t0\t65538\t196612\t327686\t1949131624",
                ]),
            })
            with patch("import_item_quality.client_version", return_value=787):
                self.assertEqual(prepare(archive, catalog), {
                    "version": 1, "catalog_sha256": hashlib.sha256(catalog.read_bytes()).hexdigest(),
                    "items": [[731, code, 10], [734, "WEAPON", 4]], "options": [[70, "MATTR_STR", 10, 1, 6]],
                    "hit_rate_increments": [[734, "WEAPON", 1.5]],
                })
            with patch("import_item_quality.client_version", return_value=788):
                with self.assertRaisesRegex(ValueError, "different versions"):
                    prepare(archive, catalog)
