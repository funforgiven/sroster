"""Tests for 3D scene telemetry, walk_to / use_teleport commands, and PK2 3D asset extraction."""

import importlib.util
from pathlib import Path
import tempfile
from types import ModuleType
import unittest
from unittest.mock import MagicMock, patch


class World3dPluginTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        (self.root / "Config").mkdir()
        self.token_file = self.root / "Config" / "sroster.token"
        self.token_file.write_text("sroster_fixture_token", encoding="utf-8")
        self.phbot = ModuleType("phBot")
        self.me = {
            "server": "Legion",
            "name": "Blade",
            "level": 115,
            "region": 25038,
            "x": 6400.0,
            "y": 1100.0,
            "z": 5.0,
            "hp": 42000,
            "dead": False,
            "account_id": 17,
            "model": 1907,
        }
        fixtures = {
            "get_config_dir": str(self.root / "Config"),
            "get_character_data": self.me,
            "get_position": {"region": 25038, "x": 6400.0, "y": 1100.0, "z": 5.0},
            "get_inventory": {"items": [None] * 16, "size": 16},
            "get_profile": "Default",
            "get_training_area": {"name": "Camp", "radius": 35, "x": 6400.0, "y": 1100.0, "region": 25038},
            "get_zone_name": "Mirror Dimension",
            "get_party": {1: {"name": "Blade", "x": 6400, "y": 1100, "region": 25038}, 2: {"name": "Bard", "x": 6405, "y": 1102, "region": 25038}},
            "get_active_skills": {10: {"name": "Fire Shield"}},
            "get_mastery": {},
            "get_monsters": {50: {"name": "Niya Sniper", "level": 108, "model": 2001, "x": 6415, "y": 1110, "region": 25038}},
            "get_npcs": {101: {"name": "Jangan Gate", "servername": "STORE_CH_GATE", "model": 199, "x": 6405, "y": 1095, "region": 25038}},
            "get_pets": {900: {"name": "Gold Pig", "type": "pick", "hp": 100, "hp_max": 100}},
            "get_teleport_data": [101, 202],
            "get_storage": {"size": 1, "items": [None], "gold": 0},
            "get_status": "stopped",
            "move_to": True,
            "use_teleport": True,
            "log": None,
            "start_bot": True,
            "stop_bot": True,
        }
        for name, value in fixtures.items():
            setattr(self.phbot, name, MagicMock(return_value=value))
        spec = importlib.util.spec_from_file_location("phbot_sroster_3d", Path(__file__).resolve().parents[1] / "Sroster.py")
        self.plugin = importlib.util.module_from_spec(spec)
        with patch.dict("sys.modules", phBot=self.phbot):
            spec.loader.exec_module(self.plugin)
        self.cfg = {
            "endpoint": "https://sroster.example/v1/report",
            "token_file": str(self.token_file),
            "command_characters": [{
                "server": "Legion",
                "name": "Blade",
                "actions": ["walk_to", "use_teleport"],
            }],
        }
        scope = self.plugin.event_scope(self.cfg, "Legion", "Blade", 17)
        self.plugin.active_game_frame = (scope, 100)
        self.session = (scope, self.plugin.game_epoch)

    def test_world3d_snapshot_collects_buffs_entities_pets_and_teleports(self):
        snap = self.plugin.world3d_snapshot(self.cfg, self.me)
        self.assertEqual(snap["region"], 25038)
        self.assertEqual(snap["buffs"][0]["name"], "Fire Shield")
        self.assertEqual(snap["monsters"][0]["name"], "Niya Sniper")
        self.assertEqual(snap["pets"][0]["name"], "Gold Pig")
        self.assertEqual(snap["teleports"][0]["source_id"], 101)
        self.assertEqual(snap["teleports"][0]["name"], "Jangan Gate")

    def test_world3d_snapshot_enriches_ranks_targets_effects_and_teleport_destinations(self):
        import sqlite3, struct

        data_dir = self.plugin.CONFIG.parent.resolve().parent / "Data"
        data_dir.mkdir(exist_ok=True)
        db_path = data_dir / "Legion.db3"
        self.addCleanup(lambda: db_path.unlink(missing_ok=True))
        db = sqlite3.connect(db_path)
        db.execute("CREATE TABLE teleport(id INTEGER, servername TEXT, name TEXT, destination INTEGER, gold INTEGER)")
        db.execute("INSERT INTO teleport VALUES(101, 'STORE_CH_GATE', 'Jangan Gate', 202, 500)")
        db.execute("INSERT INTO teleport VALUES(202, 'STORE_KT_GATE', 'Donwhang', 101, 500)")
        db.commit()
        db.close()

        self.me["player_id"] = 777
        self.phbot.get_party.return_value = {
            2: {"name": "RooftrollenW", "player_id": 8149132, "level": 126, "hp_percent": 8, "x": 6412, "y": 1104, "region": 25038}
        }
        self.phbot.get_monsters.return_value = {
            50: {"name": "Shade", "level": 132, "model": 2111, "type": 1, "hp": 18000, "max_hp": 25000, "x": 6415, "y": 1110, "z": 5.0, "region": 25038}
        }
        self.phbot.get_skill = MagicMock(return_value={"name": "Flame Body", "servername": "SKILL_CH_FIRE_GONGUP_A"})
        # Select monster 50 via 0xB045 and cast skill 11302 from 777 onto 50 via 0xB070
        self.plugin.world3d_combat.capture(0xB045, struct.pack("<BI", 1, 50))
        self.plugin.world3d_combat.capture(0xB070, struct.pack("<BBBIIII", 1, 2, 0, 11302, 777, 99, 50))

        snap = self.plugin.world3d_snapshot(self.cfg, self.me)
        self.assertEqual(snap["monsters"][0]["uid"], 50)
        self.assertEqual(snap["monsters"][0]["kind"], "champion")
        self.assertEqual(snap["monsters"][0]["hp"], 18000.0)
        self.assertEqual(snap["monsters"][0]["hp_max"], 25000.0)
        self.assertEqual(snap["party"][0]["hp"], 80.0)
        self.assertEqual(snap["party"][0]["hp_max"], 100.0)
        self.assertEqual(snap["target"]["uid"], 50)
        self.assertEqual(snap["target"]["kind"], "champion")
        self.assertEqual(snap["target"]["hp_max"], 25000.0)
        self.assertEqual(snap["teleports"][0]["destinations"], [{"id": 202, "name": "Donwhang", "gold": 500}])
        self.assertEqual(len(snap["effects"]), 1)
        self.assertEqual(snap["effects"][0]["skill_id"], 11302)
        self.assertEqual(snap["effects"][0]["element"], "fire")
        self.assertEqual(snap["effects"][0]["source_uid"], 777)
        self.assertEqual(snap["effects"][0]["target_uid"], 50)

    def test_world3d_damage_numbers_party_mp_berserk_and_sp(self):
        import struct

        self.me["player_id"] = 777
        self.me["sp"] = 480000
        self.me["berserk"] = 4
        self.me["gold"] = 55000000
        self.phbot.get_party.return_value = {
            2: {"name": "RooftrollenB", "player_id": 8149133, "level": 126, "hp_percent": 9, "mp_percent": 7, "x": 6406, "y": 1102, "region": 25038}
        }
        self.phbot.get_skill = MagicMock(return_value={"name": "Soul Cut Blade", "servername": "SKILL_CH_SWORD_SMASH_A"})
        # 0xB070 with instant hit: action_flag=1, hit_count=1, target_count=1, target_uid=50, hit_flag=0x02(crit), damage=13702, effect=0
        pkt = struct.pack("<BBBIIIIBBBIBII", 1, 2, 0, 256, 777, 1001, 50, 1, 1, 1, 50, 0x02, 13702, 0)
        self.plugin.world3d_combat.capture(0xB070, pkt)

        snap = self.plugin.world3d_snapshot(self.cfg, self.me)
        self.assertEqual(snap["sp"], 480000)
        self.assertEqual(snap["berserk"], 4)
        self.assertEqual(snap["gold"], 55000000)
        self.assertEqual(snap["active_skill"], 256)
        self.assertEqual(snap["party"][0]["mp"], 70.0)
        self.assertEqual(snap["party"][0]["mp_max"], 100.0)
        self.assertEqual(snap["effects"][0]["damage"], 13702)
        self.assertTrue(snap["effects"][0]["critical"])

    def test_walk_to_requires_stopped_bot_and_bounds_distance(self):
        cmd = {
            "action": "walk_to",
            "parameters": {"expected_region": 25038, "x": 6420.0, "y": 1110.0, "z": 5.0},
            "_local_session": self.session,
        }
        # Refused while bot is running
        self.phbot.get_status.return_value = "botting"
        self.assertFalse(self.plugin.execute_walk_to(self.cfg, self.me, cmd))
        self.phbot.move_to.assert_not_called()

        # Refused when too far (>500 units)
        self.phbot.get_status.return_value = "stopped"
        far_cmd = dict(cmd, parameters={"expected_region": 25038, "x": 7500.0, "y": 1100.0})
        self.assertFalse(self.plugin.execute_walk_to(self.cfg, self.me, far_cmd))
        self.phbot.move_to.assert_not_called()

        # Accepted when stopped and nearby
        self.assertTrue(self.plugin.execute_walk_to(self.cfg, self.me, cmd))
        self.phbot.move_to.assert_called_once_with(6420.0, 1110.0, 5.0)

    def test_use_teleport_validates_target_and_dispatches(self):
        cmd = {
            "action": "use_teleport",
            "parameters": {"expected_region": 25038, "source_id": 101, "destination_id": 202, "label": "Donwhang"},
            "_local_session": self.session,
        }
        self.assertTrue(self.plugin.execute_use_teleport(self.cfg, self.me, cmd))
        self.phbot.use_teleport.assert_called_once_with(101, 202)

        bad_cmd = dict(cmd, parameters={"expected_region": 25038, "source_id": 0, "destination_id": 202, "label": "Invalid"})
        self.assertFalse(self.plugin.execute_use_teleport(self.cfg, self.me, bad_cmd))


if __name__ == "__main__":
    unittest.main()
