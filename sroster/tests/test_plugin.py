import importlib.util
import json
import secrets
import tempfile
import time
from pathlib import Path
from types import ModuleType
from unittest.mock import MagicMock, patch

from django.conf import settings
from django.test import Client, TestCase

from sroster.models import Character, Installation, Player
from sroster.roster import digest


class PublisherTests(TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        phbot = ModuleType("phBot")
        me = dict(server="Legion", name="Blade", level=51, region=12, hp=100,
                  current_exp=20, max_exp=100, account_id=17, account="private-fixture")
        slots = [None] * 16
        slots[6] = dict(name="Dao", plus=7, servername="ITEM_CH_BLADE_10_A", durability=98)
        slots[13] = dict(name="HP potion", servername="ITEM_ETC_HP_POTION_01", quantity=19)
        fixtures = {
            "get_config_dir": str(self.root), "get_character_data": me,
            "get_inventory": {"items": slots, "size": 16}, "get_profile": "Default",
            "get_training_area": {"name": "Field", "radius": 35}, "get_zone_name": "Zone",
            "get_party": {1: {"name": "Blade"}, 2: {"name": "Bard"}},
            "get_active_skills": {4: {"name": "Shield"}},
            "get_mastery": {3: {"name": "Fire", "level": 51}},
            "get_monsters": {5: {"name": "Wolf"}, 6: {"name": "Wolf"}},
            "get_storage": {"size": 1, "items": [None], "gold": 1000}, "log": None, "start_bot": True, "stop_bot": True,
        }
        for name, result in fixtures.items():
            setattr(phbot, name, MagicMock(return_value=result))
        spec = importlib.util.spec_from_file_location("phbot_sroster", settings.BASE_DIR / "plugin/Sroster.py")
        self.plugin = importlib.util.module_from_spec(spec)
        with patch.dict("sys.modules", phBot=phbot):
            spec.loader.exec_module(self.plugin)
        self.token = "sroster_" + secrets.token_urlsafe(32)
        (self.root / "credential").write_text(self.token)
        self.config = {"endpoint": "https://local.example/v1/report", "token_file": "credential",
                       "characters": [{"server": "Legion", "name": "Blade"}]}
        self.plugin.CONFIG.write_text(json.dumps(self.config))

    def test_native_report_is_accepted_by_receiver(self):
        owner = Player.objects.create(issuer="https://example.org", subject="owner", display_name="Owner")
        Installation.objects.create(owner=owner, credential_digest=digest(self.token), name="fixture")
        report = self.plugin.collect(self.plugin.get_character_data())
        self.assertLess(abs(report["at"] - time.time()), 2)
        self.assertNotIn("account", report)
        opener = MagicMock()
        def receive(req, timeout):
            self.assertEqual(req.full_url, self.config["endpoint"])
            reply = Client(enforce_csrf_checks=True).post(
                "/v1/report", req.data, content_type=req.get_header("Content-type"),
                headers={"Authorization": req.get_header("Authorization")},
            )
            result = MagicMock()
            result.__enter__.return_value.status = reply.status_code
            return result
        opener.open.side_effect = receive
        with patch.object(self.plugin.request, "build_opener", return_value=opener) as build:
            self.plugin.send(self.config, report)
        self.assertEqual(self.plugin.outcome, "sent")
        guard, https = build.call_args.args
        self.assertIsNone(guard.redirect_request(None, None, 302, "", {}, "https://other.example"))
        self.assertTrue(https._context.check_hostname)
        character = Character.objects.get()
        self.assertEqual(character.account.number, 17)
        self.assertNotIn("game_account_id", character.latest)
        stored = character.latest
        expected = {"role": "Blade", "weapon": "Dao +7", "xp": 20, "max_xp": 100,
                    "party_size": 2, "masteries": {"Fire": 51}, "buffs": ["Shield"],
                    "potions": {"hp": 19, "mp": 0}, "free_slots": 2, "durability": 98,
                    "mobs": ["Wolf"], "bank_gold": 1000,
                    "inventory": [{"slot": 13, "name": "HP potion", "quantity": 19}]}
        for field, value in expected.items():
            self.assertEqual(stored[field], value, field)

    def test_staged_enrollment_reloads_config_and_obeys_interval(self):
        with patch.object(self.plugin.threading, "Thread") as worker, patch.object(
            self.plugin.time, "monotonic", side_effect=[100, 119, 120, 141, 162]
        ):
            worker.return_value.is_alive.return_value = False
            self.plugin.CONFIG.write_text(json.dumps({**self.config, "characters": [{"name": "Blade", "server": "Other"}]}))
            self.plugin.event_loop()
            self.plugin.CONFIG.write_text(json.dumps(self.config))
            self.plugin.event_loop()
            worker.assert_not_called()
            self.plugin.event_loop()
            worker.return_value.start.assert_called_once()
            worker.return_value.is_alive.return_value = True
            self.plugin.event_loop()
            worker.return_value.is_alive.return_value = False
            self.plugin.CONFIG.write_text(json.dumps({**self.config, "characters": []}))
            self.plugin.event_loop()
            worker.return_value.start.assert_called_once()

    def test_invalid_destinations_or_credentials_never_open_a_connection(self):
        with patch.object(self.plugin.request, "build_opener") as build:
            for url in ("http://example.org", "https://x:y@example.org/path", "https://example.org/?token=x"):
                self.plugin.send({**self.config, "endpoint": url}, {})
                self.assertEqual(self.plugin.outcome, "ValueError")
            (self.root / "credential").write_text("invalid")
            self.plugin.send(self.config, {})
            self.assertEqual(self.plugin.outcome, "ValueError")
            build.assert_not_called()

    def test_command_dispatch_rechecks_target_expiry_configuration_and_acknowledges(self):
        from uuid import uuid4
        cfg = {**self.config, "command_characters": [{"name": "Blade", "server": "Legion"}]}
        self.plugin.CONFIG.write_text(json.dumps(cfg))
        me = {"name": "Blade", "server": "Legion"}
        cmd = {**me, "id": str(uuid4()), "action": "stop_bot", "expires": int(time.time()) + 40}
        with patch.object(self.plugin.threading, "Thread") as worker:
            self.plugin.pending.put((cfg, me, {**cmd, "name": "Bard"}))
            self.plugin.handle_command()
            self.plugin.stop_bot.assert_not_called()
            self.assertFalse(worker.call_args.kwargs["args"][-1])
            self.plugin.pending.put((cfg, me, {**cmd, "expires": 0}))
            self.plugin.handle_command()
            self.plugin.stop_bot.assert_not_called()
            self.plugin.pending.put((cfg, me, cmd))
            self.plugin.handle_command()
            self.plugin.stop_bot.assert_called_once()
            self.assertTrue(worker.call_args.kwargs["args"][-1])
            self.plugin.CONFIG.write_text(json.dumps(self.config))
            self.plugin.pending.put((cfg, me, cmd))
            self.plugin.handle_command()
            self.plugin.stop_bot.assert_called_once()

    def test_container_snapshots_distinguish_empty_unavailable_and_changed(self):
        with patch.object(self.plugin.phBot, "get_pets", create=True, return_value={
            5: {"type":"pick", "items":[None, {"name":"Elixir","quantity":3,"secret":"private"}]}
        }):
            captured = {}
            report = self.plugin.collect(self.plugin.get_character_data(), captured)
        self.assertEqual(captured["equipment"]["items"][0]["slot"], 6)
        self.assertEqual(captured["storage"]["items"], [])
        self.assertIsNone(captured["transport"])
        self.assertEqual(captured["pickup_pet"]["items"], [{"slot":1,"name":"Elixir","quantity":3}])
        with patch.object(self.plugin, "post") as post, patch.object(self.plugin.time, "monotonic", side_effect=[100,120,140,401]):
            self.plugin.publish(self.config, report, captured)
            self.plugin.publish(self.config, report, captured)
            changed = {**captured, "pickup_pet":None}
            self.plugin.publish(self.config, report, changed)
            self.plugin.publish(self.config, report, changed)
            uploads = [call.args[1]["containers"] for call in post.call_args_list if len(call.args)==3]
            self.assertEqual(uploads, [captured, {"pickup_pet":None}, changed])
