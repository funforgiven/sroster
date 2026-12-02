import hashlib
import sqlite3
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

from import_item_quality import TEXTDATA, native_items, prepare


def item(model, code, item_class, hit_rate_increment=0, rarity=0, country=3, gender=2, levels=()):
    fields = ["1", str(model), code] + ["0"] * 58 + [str(item_class)] + ["0"] * 53 + [str(hit_rate_increment)]
    fields[14] = str(country)
    fields[15] = str(rarity)
    fields[58] = str(gender)
    for index, (kind, level) in enumerate(levels):
        fields[32 + 2 * index:34 + 2 * index] = [str(kind), str(level)]
    return "\t".join(fields)


def ui_text(symbol, label):
    return "\t".join(["1", symbol] + ["0"] * 7 + [label])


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
                    CREATE TABLE items(id INTEGER PRIMARY KEY,servername TEXT,tid1 INTEGER,tid2 INTEGER,rare INTEGER DEFAULT 0);
                    CREATE TABLE magicoption(id INTEGER PRIMARY KEY,name TEXT,degree INTEGER,inc_dec INTEGER);
                    INSERT INTO magicoption VALUES (70,'MATTR_STR',10,1),(71,'MATTR_DUR',10,1);
                    CREATE TABLE mastery(id INTEGER PRIMARY KEY,name TEXT);
                    INSERT INTO mastery VALUES (514,'Wizard'),(518,'Native Cleric');
                """)
                db.executemany("INSERT INTO items (id,servername,tid1,tid2) VALUES (?, ?, 1, 9)",
                               [(731, code), (732, "OTHER"), (733, "DUP")])
                db.execute("INSERT INTO items (id,servername,tid1,tid2) VALUES (734, 'WEAPON', 1, 6)")
            armor = item(731, code, 28, country=1, gender=1, levels=((514, 101), (518, 101), (999, 101)))
            weapon = item(734, "WEAPON", 12, 1.5, country=0, levels=((1, 33),))
            archive = Archive({
                "itemdata.txt": "ItemData_5000.txt\nItemData_Legion.txt\n../not-a-table.txt",
                "itemdata_5000.txt": "\n".join([armor, item(732, "WRONG", 28), item(733, "DUP", 28)]),
                "itemdata_legion.txt": "\n".join([armor, item(733, "DUP", 34), weapon]),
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
                    "seal_grades": [],
                    "requirements": [
                        [731, code, {"race": "european", "gender": "male", "masteries": [
                            {"id": 514, "name": "Wizard", "level": 101}, {"id": 518, "name": "Native Cleric", "level": 101},
                        ]}],
                        [734, "WEAPON", {"race": "chinese", "level": 33}],
                    ],
                })
            with patch("import_item_quality.client_version", return_value=788):
                with self.assertRaisesRegex(ValueError, "different versions"):
                    prepare(archive, catalog)

    def test_seal_labels_require_matching_model_rarity_and_grade(self):
        rows = [
            (1, "ITEM_CH_BLADE_01_A_RARE", 1, 2, 1),
            (2, "ITEM_CH_BLADE_01_B_RARE", 2, 2, 1),
            (3, "ITEM_CH_BLADE_01_C_RARE", 3, 2, 1),
            (4, "ITEM_CH_BLADE_11_A_RARE", 31, 2, 1),
            (5, "ITEM_CH_BLADE_12_A_RARE", 34, 2, 1),
            (6, "ITEM_CH_BLADE_12_B_RARE", 35, 2, 1),
            (7, "ITEM_CH_BLADE_12_C_RARE", 36, 2, 1),
            (8, "ITEM_CH_SWORD_12_B_RARE", 36, 2, 1),
            (9, "ITEM_CH_SWORD_01_A_RARE", 1, 2, 0),
            (10, "ITEM_CH_SWORD_01_B_RARE", 2, 6, 1),
            (11, "ITEM_CH_SWORD_11_C_RARE", 33, 2, 1),
            (12, "ITEM_CH_SWORD_12_C_RARE", 36, 2, 1),
        ]
        archive = Archive({
            "itemdata.txt": "ItemData_5000.txt\nItemData_Legion.txt",
            "itemdata_5000.txt": "\n".join(item(model, code, item_class, rarity=rarity, country=2 if model == 10 else 0)
                                          for model, code, item_class, rarity, _ in rows),
            "itemdata_legion.txt": item(12, "ITEM_CH_SWORD_12_C_RARE", 35, rarity=2),
            "textuisystem.txt": "\n".join(ui_text(symbol, label) for symbol, label in [
                ("PARAM_RARE_FIRST", "Seal of Star"), ("PARAM_RARE_SECOND", "Native Moon"),
                ("PARAM_RARE_THIRD", "Seal of Sun"), ("PARAM_RARE_FIRST2", "Seal of Nova"),
                ("UIIT_CTL_WARENETWORK_DETAIL_MAGIC", "Magic"), ("UIIT_CTL_WARENETWORK_DETAIL_RARE", "Rare"),
            ]),
        })
        _, _, grades, _ = native_items(archive, {model: (code, 6, rare) for model, code, _, _, rare in rows}, {})
        self.assertEqual(grades, [[model, code, label] for (model, code, _, _, _), label in zip(rows, [
            "Seal of Star", "Native Moon", "Seal of Sun", "Seal of Nova", "Magic", "Rare", "Legend",
        ])])
